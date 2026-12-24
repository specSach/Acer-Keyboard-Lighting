//! Linux child completion and cancellation without a periodic wake-up.
use std::{
    ffi::CString,
    fs::File,
    io::{self, Read},
    os::fd::{AsRawFd, FromRawFd},
    path::Path,
    process::{Child, ExitStatus},
    time::{Duration, Instant},
};

pub struct Changes(File);

impl Changes {
    pub fn new(path: &Path) -> Option<Self> {
        // SAFETY: the returned descriptor is fresh and owned by this object.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let watch = Self(unsafe { File::from_raw_fd(fd) });
        watch.add(path)?;
        Some(watch)
    }

    pub fn add(&self, path: &Path) -> Option<()> {
        let name = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        let mask = libc::IN_ATTRIB
            | libc::IN_MODIFY
            | libc::IN_MOVE_SELF
            | libc::IN_DELETE_SELF
            | libc::IN_MOVED_TO
            | libc::IN_MOVED_FROM
            | libc::IN_CREATE
            | libc::IN_DELETE;
        // SAFETY: `name` is NUL terminated and lives through the call.
        let result = unsafe { libc::inotify_add_watch(self.0.as_raw_fd(), name.as_ptr(), mask) };
        (result >= 0).then_some(())
    }
}

/// None means cancellation or timeout. The caller owns termination policy:
/// close stdin for a privileged transition, kill a stalled decoder.
pub fn until(
    child: &mut Child,
    timeout: Duration,
    mut changes: Option<Changes>,
    cancelled: impl Fn() -> bool,
    fallback_ms: u64,
) -> io::Result<Option<ExitStatus>> {
    let deadline = Instant::now() + timeout;
    // SAFETY: pidfd_open takes a PID and zero flags, no pointers.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, child.id(), 0) };
    let pid = (raw >= 0).then(|| unsafe { File::from_raw_fd(raw as i32) });
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if cancelled() || Instant::now() >= deadline {
            return Ok(None);
        }
        let mut remaining = deadline.saturating_duration_since(Instant::now());
        // Older kernels, exhausted watch quotas and missing paths retain a
        // bounded fallback. A zero interval denotes a non-cancellable wait.
        if pid.is_none() || (changes.is_none() && fallback_ms != 0) {
            remaining = remaining.min(Duration::from_millis(fallback_ms.max(15)));
        }
        let mut fds = [pid.as_ref(), changes.as_ref().map(|w| &w.0)].map(|file| libc::pollfd {
            fd: file.map_or(-1, AsRawFd::as_raw_fd),
            events: libc::POLLIN,
            revents: 0,
        });
        let ms = remaining.as_millis().clamp(1, i32::MAX as u128) as i32;
        // SAFETY: both entries are initialized, and poll borrows them only for this call.
        if unsafe { libc::poll(fds.as_mut_ptr(), 2, ms) } < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err);
        }
        if fds[1].revents != 0
            && let Some(watch) = &mut changes
        {
            let mut events = [0; 4096];
            if !matches!(watch.0.read(&mut events), Ok(n) if n > 0) {
                changes = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn change_interrupts_a_wait_without_killing_the_helper() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let watch = Changes::new(file.path()).unwrap();
        let mut child = Command::new("/usr/bin/cat")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let path = file.path().to_owned();
        let signal = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            std::fs::write(path, b"stop").unwrap();
        });
        let start = Instant::now();
        let result = until(
            &mut child,
            Duration::from_secs(3),
            Some(watch),
            || file.as_file().metadata().unwrap().len() > 0,
            0,
        )
        .unwrap();
        let latency = start.elapsed();
        drop(child.stdin.take());
        assert!(
            crate::wait_bounded(&mut child, Duration::from_secs(2))
                .unwrap()
                .success()
        );
        signal.join().unwrap();
        assert!(result.is_none() && latency < Duration::from_secs(2));
    }
}
