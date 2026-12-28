//! One event-driven owner per user session. All clients already serialize
//! profile updates via profile.lock. The owner never takes that lock: it
//! acknowledges the last RGB frame before the client starts its transition,
//! and arms the new cycle only after the client commits the profile.
use super::Program;
use crate::{Color, Failure, config_dir, runtime_path, wait_bounded};
use std::{
    fs,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(3);

// Blocking AF_UNIX connect can hang indefinitely on a full accept queue;
// SO_RCVTIMEO does not cover it. Linux returns EAGAIN for that case.
fn connect(path: &Path) -> io::Result<UnixStream> {
    let bytes = path.as_os_str().as_encoded_bytes();
    // SAFETY: sockaddr_un consists of integer fields only.
    let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    if bytes.len() >= addr.sun_path.len() || bytes.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    addr.sun_family = libc::AF_UNIX as _;
    for (out, byte) in addr.sun_path.iter_mut().zip(bytes) {
        *out = *byte as _;
    }
    // SAFETY: the descriptor is fresh and transferred exactly once. The
    // initialized address remains live for the duration of connect.
    let fd = unsafe {
        libc::socket(
            libc::AF_UNIX,
            libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
            0,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let stream = unsafe { UnixStream::from_raw_fd(fd) };
    if unsafe {
        libc::connect(
            fd,
            std::ptr::addr_of!(addr).cast(),
            std::mem::size_of_val(&addr) as _,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    stream.set_nonblocking(false)?;
    Ok(stream)
}

fn socket(app: &Path) -> Option<PathBuf> {
    Some(runtime_path(app)?.with_extension("sock"))
}

fn write<T: serde::Serialize>(stream: &mut UnixStream, item: &T) -> io::Result<()> {
    let data = serde_json::to_vec(item)?;
    stream.write_all(&(data.len() as u16).to_be_bytes())?;
    stream.write_all(&data)
}

fn read<T: serde::de::DeserializeOwned>(stream: &mut UnixStream) -> io::Result<T> {
    let mut len = [0; 2];
    stream.read_exact(&mut len)?;
    let len = usize::from(u16::from_be_bytes(len));
    if len > 512 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut data = [0; 512];
    stream.read_exact(&mut data[..len])?;
    Ok(serde_json::from_slice(&data[..len])?)
}

pub(crate) struct Handoff {
    stream: UnixStream,
    pub frame: Option<Color>,
}

impl Handoff {
    pub fn commit(mut self) -> Result<(), Failure> {
        self.stream
            .write_all(&[1])
            .map_err(|_| Failure::MonitorUnavailable)
    }
}

pub(crate) fn handoff(
    app: &Path,
    next: Option<Program>,
    force: bool,
) -> Result<Option<Handoff>, Failure> {
    let Some(path) = socket(app) else {
        return Ok(None);
    };
    exchange(&path, next, force)
}

fn exchange(path: &Path, next: Option<Program>, force: bool) -> Result<Option<Handoff>, Failure> {
    let mut stream = match connect(path) {
        Ok(s) => s,
        // The first update starts systemd after the new profile is saved.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Ok(None);
        }
        Err(_) => return Err(Failure::MonitorUnavailable),
    };
    let timeout = if force && next.is_none() {
        Duration::from_millis(650)
    } else {
        TIMEOUT
    };
    let frame = stream
        .set_read_timeout(Some(timeout))
        .and_then(|_| stream.set_write_timeout(Some(timeout)))
        .and_then(|_| write(&mut stream, &(next, force)))
        .and_then(|_| read(&mut stream))
        .map_err(|_| Failure::MonitorUnavailable)?;
    Ok(Some(Handoff { stream, frame }))
}

struct Running {
    program: Program,
    child: Child,
}

impl Running {
    fn start(program: Program, from: Option<Color>) -> io::Result<Self> {
        let mut launch = program.clone();
        launch.from = from;
        let child = Command::new("/usr/bin/pkexec")
            .args([
                "--disable-internal-agent",
                "/usr/lib/acer-kbd/acer-kbd-hw",
                "effect",
            ])
            .arg(serde_json::to_string(&launch)?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        Ok(Self { program, child })
    }

    fn stop(mut self) -> io::Result<Color> {
        drop(self.child.stdin.take());
        let status = wait_bounded(&mut self.child, TIMEOUT).map_err(|_| io::ErrorKind::TimedOut)?;
        if !status.success() {
            return Err(io::Error::other("effect helper failed"));
        }
        let mut data = String::new();
        self.child
            .stdout
            .take()
            .unwrap()
            .take(32)
            .read_to_string(&mut data)?;
        Color::parse(data.trim()).map_err(|e| io::Error::other(e.code()))
    }
}

fn update(mut stream: UnixStream, running: &mut Option<Running>) -> io::Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let (mut next, force): (Option<Program>, bool) = read(&mut stream)?;
    if next.as_ref().is_some_and(|p| !p.valid()) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let change = force || running.as_ref().map(|r| &r.program) != next.as_ref();
    let frame = if change {
        running.take().and_then(|r| r.stop().ok())
    } else {
        None
    };
    // Switch effects directly from the last acknowledged frame. Keep the
    // original static base for error recovery and plan equality.
    let blend = if !force && next.is_some() {
        frame
    } else {
        None
    };
    write(&mut stream, &frame.filter(|_| blend.is_none()))?;
    // Power previews can include two 3s fades plus firmware initialization.
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    let mut commit = [0];
    if stream.read(&mut commit)? == 1
        && commit == [1]
        && change
        && let Some(program) = next.take()
    {
        *running = Some(Running::start(program, blend)?);
    }
    Ok(())
}

pub fn failed() -> bool {
    let Some(path) = config_dir().and_then(|d| socket(&d.join("acer-kbd"))) else {
        return false;
    };
    // The owner lock is held for the life of the event loop. A socket file
    // alone survives SIGKILL and cannot tell the UI whether Retry is needed.
    path.with_extension("failed").is_file()
        || !path.exists()
        || fs::File::open(path.with_extension("owner")).is_ok_and(|f| f.try_lock_shared().is_ok())
}

fn serve(listener: UnixListener, failed: &Path) -> io::Result<()> {
    let mut running: Option<Running> = None;
    let _ = fs::remove_file(failed);
    loop {
        let output = running.as_ref().and_then(|r| r.child.stdout.as_ref());
        let mut fds =
            [listener.as_raw_fd(), output.map_or(-1, AsRawFd::as_raw_fd)].map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
        // SAFETY: both descriptors remain owned until poll returns.
        if unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) } < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if fds[1].revents != 0
            && let Some(old) = running.take()
            && let Err(e) = old.stop()
        {
            let _ = fs::write(failed, b"helper");
            eprintln!("Effect stopped: {e}");
        }
        if fds[0].revents != 0 {
            match update(listener.accept()?.0, &mut running) {
                Ok(()) if running.is_some() && failed.exists() => {
                    let _ = fs::remove_file(failed);
                }
                Err(e) => {
                    if running.is_none() {
                        let _ = fs::write(failed, b"update");
                    }
                    eprintln!("Effect update: {e}");
                }
                _ => {}
            }
        }
    }
}

pub fn listen() -> Result<(), Failure> {
    let path = socket(&config_dir().ok_or(Failure::IoError)?.join("acer-kbd"))
        .ok_or(Failure::MonitorUnavailable)?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|_| Failure::IoError)?;
    let owner = fs::File::create(path.with_extension("owner")).map_err(|_| Failure::IoError)?;
    owner.try_lock().map_err(|_| Failure::ControllerBusy)?;
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).map_err(|_| Failure::MonitorUnavailable)?;
    std::thread::Builder::new()
        .name("kbd-effects".into())
        .spawn(move || {
            let _owner = owner;
            if let Err(e) = serve(listener, &path.with_extension("failed")) {
                eprintln!("Effect monitor: {e}");
                std::process::exit(1);
            }
        })
        .map_err(|_| Failure::MonitorUnavailable)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopped_owner_does_not_block_an_off_forever() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let start = std::time::Instant::now();
        let result = exchange(&path, None, true);
        assert!(matches!(result, Err(Failure::MonitorUnavailable)));
        assert!(start.elapsed() < Duration::from_secs(2));
        drop(listener);
        assert!(exchange(&path, None, true).unwrap().is_none());
    }

    #[test]
    fn unchanged_plan_keeps_child_and_stop_waits_for_last_frame() {
        let s = crate::Settings::default();
        let program = s.effect_preview(s.effect, vec![]).unwrap();
        let child = Command::new("/usr/bin/sh")
            .args(["-c", "read line; echo '#124abc'"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let id = child.id();
        let mut running = Some(Running {
            program: program.clone(),
            child,
        });
        for next in [Some(program), None] {
            let (mut client, server) = UnixStream::pair().unwrap();
            let keep = next.is_some();
            std::thread::scope(|scope| {
                scope.spawn(|| update(server, &mut running).unwrap());
                write(&mut client, &(next, false)).unwrap();
                let frame: Option<Color> = read(&mut client).unwrap();
                assert_eq!(frame, (!keep).then(|| Color::parse("#124abc").unwrap()));
                client.write_all(&[1]).unwrap();
            });
            assert_eq!(running.as_ref().map(|r| r.child.id()), keep.then_some(id));
        }
    }
}
