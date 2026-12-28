use acer_kbd_core::{
    Color, Failure, Level, Reply, Request, effects::Program, transition::Transition, wait_bounded,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
    process::{Command, ExitCode, Stdio},
    thread,
    time::{Duration, Instant},
};

const FIRMWARE: &str = "2fc41bf3710d1bf5703978e4968398c16e62525bc1e2d0139006009c0c45d7ec";
const ACPI: &str = "/proc/acpi/call";
const KBD_LOCK: &str = "/run/lock/acer-kbd.lock";
const FAN_LOCK: &str = "/run/acer-fan-control/acpi.lock";
const DMI: &str = "/sys/class/dmi/id";
const RGB_ENABLE: u32 = 0xe007f001;
const RGB_LEGACY_INTENSITY_FULL: u32 = 0xd0000000;
const RGB_INTENSITY_FULL: u32 = 0xf40000ff;

fn check_machine() -> Result<(), Failure> {
    // SAFETY: geteuid takes no arguments and has no memory or session side effects.
    if unsafe { libc::geteuid() } != 0 {
        return Err(Failure::PermissionDenied);
    }
    for (key, expected) in [
        ("sys_vendor", "Acer"),
        ("product_name", "Aspire A715-59G"),
        ("board_name", "RTH"),
    ] {
        if fs::read_to_string(Path::new(DMI).join(key))
            .map_err(|_| Failure::IoError)?
            .trim()
            != expected
        {
            return Err(Failure::UnsupportedMachine);
        }
    }
    let dsdt = fs::read("/sys/firmware/acpi/tables/DSDT").map_err(|_| Failure::IoError)?;
    if format!("{:x}", Sha256::digest(dsdt)) != FIRMWARE {
        return Err(Failure::UnsupportedFirmware);
    }
    if !Path::new(ACPI).is_file() {
        let mut child = Command::new("/usr/bin/modprobe")
            .arg("acpi_call")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Failure::MissingDriver)?;
        if !wait_bounded(&mut child, Duration::from_secs(2)).is_ok_and(|status| status.success())
            || !Path::new(ACPI).is_file()
        {
            return Err(Failure::MissingDriver);
        }
    }
    Ok(())
}

fn take_lock(path: &str, create: bool) -> Result<Option<File>, Failure> {
    let file = match OpenOptions::new()
        .read(true)
        .write(create)
        .create(create)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if !create && error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Failure::UnsafeLock),
    };
    let info = file.metadata().map_err(|_| Failure::IoError)?;
    if info.uid() != 0 || !info.is_file() || info.mode() & 0o022 != 0 {
        return Err(Failure::UnsafeLock);
    }
    let start = Instant::now();
    loop {
        // File::try_lock uses flock on Linux, like the existing fan controller.
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(1) => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(TryLockError::WouldBlock) => return Err(Failure::ControllerBusy),
            Err(TryLockError::Error(_)) => return Err(Failure::IoError),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Method {
    SetPower = 0x27,
    ReadPower = 0x3D,
    SetRgb = 0x67,
}

fn command(method: Method, argument: u32) -> String {
    let [a, b, c, d] = argument.to_le_bytes();
    format!(
        r"\_SB.WMI.WMBB 0 {:#x} b{a:02x}{b:02x}{c:02x}{d:02x}",
        method as u8
    )
}

fn read_response(data: &[u8]) -> Result<u32, Failure> {
    let text = std::str::from_utf8(data)
        .map_err(|_| Failure::FirmwareError)?
        .trim_end_matches('\0');
    let hex = text.strip_prefix("0x").ok_or(Failure::FirmwareError)?;
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Failure::FirmwareError);
    }
    u32::from_str_radix(hex, 16).map_err(|_| Failure::FirmwareError)
}

fn evaluate(method: Method, argument: u32) -> Result<u32, Failure> {
    OpenOptions::new()
        .write(true)
        .open(ACPI)
        .and_then(|mut file| file.write_all(command(method, argument).as_bytes()))
        .map_err(|_| Failure::IoError)?;
    read_response(&fs::read(ACPI).map_err(|_| Failure::IoError)?)
}

fn read_power(call: &mut impl FnMut(Method, u32) -> Result<u32, Failure>) -> Result<u8, Failure> {
    match call(Method::ReadPower, 0)? {
        level @ 0..=2 => Ok(level as u8),
        _ => Err(Failure::FirmwareError),
    }
}

fn expect_power(
    call: &mut impl FnMut(Method, u32) -> Result<u32, Failure>,
    level: u8,
) -> Result<(), Failure> {
    if read_power(call)? != level {
        thread::sleep(Duration::from_millis(60));
        if read_power(call)? != level {
            return Err(Failure::BrightnessMismatch);
        }
    }
    Ok(())
}

fn ack(
    call: &mut impl FnMut(Method, u32) -> Result<u32, Failure>,
    method: Method,
    argument: u32,
) -> Result<(), Failure> {
    if call(method, argument)? != method as u32 {
        return Err(Failure::FirmwareError);
    }
    Ok(())
}

fn set_rgb(
    call: &mut impl FnMut(Method, u32) -> Result<u32, Failure>,
    [r, g, b]: [u8; 3],
) -> Result<(), Failure> {
    ack(call, Method::SetRgb, u32::from_be_bytes([0xf0, b, r, g]))
}

fn perform(
    request: Request,
    mut call: impl FnMut(Method, u32) -> Result<u32, Failure>,
) -> Result<Reply, Failure> {
    let (level, requested_brightness): (u8, Option<Level>) = match request {
        Request::Fade { .. } | Request::FadeOff { .. } => return Err(Failure::InvalidInput),
        Request::Status => (read_power(&mut call)?, None),
        Request::Off => {
            // The power level can read zero while the RGB LEDs remain lit.
            // Clear the channels before lowering the firmware power level.
            // Only the hardware output changes; the app keeps its profile.
            let rgb = set_rgb(&mut call, [0; 3]);
            ack(&mut call, Method::SetPower, 0)?;
            expect_power(&mut call, 0)?;
            rgb?;
            (0, None)
        }
        Request::Set(profile) | Request::Enable(profile) => {
            // On this model, the firmware's Low mode is not reliable. Keep
            // the LEDs powered at High and scale their RGB channels instead.
            if matches!(request, Request::Enable(_)) {
                // A fresh boot can report High while the RGB controller is
                // still dark. Restore its enable and intensity settings
                // before applying the user's color.
                for argument in [RGB_ENABLE, RGB_LEGACY_INTENSITY_FULL, RGB_INTENSITY_FULL] {
                    ack(&mut call, Method::SetRgb, argument)?;
                    thread::sleep(Duration::from_millis(80));
                }
                ack(&mut call, Method::SetPower, 2)?;
                thread::sleep(Duration::from_millis(100));
            } else if read_power(&mut call)? != 2 {
                ack(&mut call, Method::SetPower, 2)?;
                expect_power(&mut call, 2)?;
            }
            set_rgb(&mut call, profile.color.scaled(profile.brightness))?;
            expect_power(&mut call, 2)?;
            (2, Some(profile.brightness))
        }
    };
    Ok(Reply {
        interrupted_rgb: None,
        enabled: level != 0,
        firmware_level: level,
        requested_brightness,
    })
}

fn with_acpi<T>(operation: impl FnOnce() -> Result<T, Failure>) -> Result<T, Failure> {
    let fan_lock = take_lock(FAN_LOCK, false)?;
    if fan_lock.is_none() && Path::new("/run/acer-fan-control").exists() {
        return Err(Failure::ControllerBusy);
    }
    operation()
}

fn cancelled(timeout_ms: i32) -> bool {
    interrupted(timeout_ms, -1)
}

fn interrupted(timeout_ms: i32, revoke: i32) -> bool {
    let mut fds = [libc::STDIN_FILENO, revoke].map(|fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    });
    // SAFETY: poll borrows both entries. EOF, input and errors
    // all cancel; the privileged helper never parses data from the caller.
    unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout_ms) != 0 }
}

// Under the keyboard lock, revoke older effect writers even if their session
// owner is wedged. This changes metadata in /run once, never on a frame.
fn revoke(lock: &File) -> Result<(), Failure> {
    lock.set_modified(std::time::SystemTime::now())
        .map_err(|_| Failure::IoError)
}

fn watch_revocation(lock: &File) -> Result<File, Failure> {
    let path = std::ffi::CString::new(format!("/proc/self/fd/{}", lock.as_raw_fd())).unwrap();
    // SAFETY: the returned fd is fresh, and path is NUL terminated.
    let raw = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if raw < 0 {
        return Err(Failure::IoError);
    }
    let watch = unsafe { File::from_raw_fd(raw) };
    if unsafe {
        libc::inotify_add_watch(
            raw,
            path.as_ptr(),
            libc::IN_ATTRIB | libc::IN_MODIFY | libc::IN_DELETE_SELF,
        )
    } < 0
    {
        return Err(Failure::IoError);
    }
    Ok(watch)
}

fn animate(
    from: Color,
    to: Color,
    transition: Transition,
    mut write: impl FnMut(Color) -> Result<(), Failure>,
    mut stop: impl FnMut(i32) -> bool,
) -> Result<Option<Color>, Failure> {
    let start = Instant::now();
    // At most 60 samples. Skip repeated RGB values before sleeping and use
    // absolute deadlines so ACPI latency cannot accumulate over the fade.
    let duration = u32::from(transition.duration_ms);
    let frames = (duration / 50).max(1);
    let sample = |i: u32| {
        transition
            .easing
            .interpolate(from, to, f64::from(i) / f64::from(frames))
    };
    let mut last = from;
    let mut i = 1;
    while i <= frames {
        if i < frames && sample(i) == last {
            i += 1;
            continue;
        }
        let due = Duration::from_millis(u64::from((duration * i).div_ceil(frames)));
        let delay = due
            .saturating_sub(start.elapsed())
            .as_nanos()
            .div_ceil(1_000_000);
        if stop(delay as i32) {
            return Ok(Some(last));
        }
        // If a write took more than one frame, jump to the current sample.
        let elapsed = start.elapsed().as_millis().min(u128::from(duration)) as u32;
        i = i.max(elapsed * frames / duration);
        let next = sample(i);
        if next != last {
            write(next)?;
            last = next;
        }
        i += 1;
    }
    Ok(None)
}

fn run(request: Request) -> Result<Reply, Failure> {
    check_machine()?;
    let keyboard_lock = take_lock(KBD_LOCK, true)?.ok_or(Failure::UnsafeLock)?;
    if !matches!(request, Request::Status) {
        revoke(&keyboard_lock)?;
    }
    let write = |color: Color| with_acpi(|| set_rgb(&mut evaluate, color.scaled(Level::FULL)));
    if let Request::FadeOff { from, transition } = request {
        if with_acpi(|| read_power(&mut evaluate))? != 2 {
            return with_acpi(|| perform(Request::Off, evaluate));
        }
        match animate(from, Color::DARK, transition, write, cancelled) {
            Ok(Some(frame)) => {
                return Ok(Reply {
                    enabled: true,
                    firmware_level: 2,
                    requested_brightness: None,
                    interrupted_rgb: Some(frame),
                });
            }
            Err(_) => return with_acpi(|| perform(Request::Off, evaluate)),
            Ok(None) => {
                return with_acpi(|| {
                    ack(&mut evaluate, Method::SetPower, 0)?;
                    expect_power(&mut evaluate, 0)?;
                    Ok(Reply {
                        enabled: false,
                        firmware_level: 0,
                        requested_brightness: None,
                        interrupted_rgb: None,
                    })
                });
            }
        }
    }
    let Request::Fade {
        mut from,
        to,
        transition,
        preview,
    } = request
    else {
        return with_acpi(|| perform(request, evaluate));
    };
    // Clear stale RGB before raising intensity or power. Never hold the fan
    // controller's lock across a firmware settling delay.
    if from == Color::DARK || with_acpi(|| read_power(&mut evaluate))? != 2 {
        from = Color::DARK;
        write(from)?;
        for (method, arg, delay) in [
            (Method::SetRgb, RGB_ENABLE, 80),
            (Method::SetRgb, RGB_LEGACY_INTENSITY_FULL, 80),
            (Method::SetRgb, RGB_INTENSITY_FULL, 80),
            (Method::SetPower, 2, 100),
        ] {
            with_acpi(|| ack(&mut evaluate, method, arg))?;
            thread::sleep(Duration::from_millis(delay));
        }
        with_acpi(|| expect_power(&mut evaluate, 2))?;
    }
    let output = to.output();
    let peak = if preview {
        let rgb = output.scaled(Level::FULL);
        let sample = if rgb[0] > rgb[2] { "2080ff" } else { "ff7620" };
        acer_kbd_core::Profile {
            color: Color::parse(sample)?,
            ..to
        }
        .output()
    } else {
        output
    };
    let result = animate(from, peak, transition, write, cancelled).and_then(|interrupted| {
        if preview && interrupted.is_none() {
            animate(peak, output, transition, write, cancelled)
        } else {
            Ok(interrupted)
        }
    });
    let interrupted_rgb = result.inspect_err(|_| {
        let _ = write(from);
    })?;
    with_acpi(|| expect_power(&mut evaluate, 2))?;
    Ok(Reply {
        enabled: true,
        firmware_level: 2,
        requested_brightness: Some(to.brightness),
        interrupted_rgb,
    })
}

fn play(
    program: &Program,
    mut write: impl FnMut(Color) -> Result<(), Failure>,
    mut stop: impl FnMut(i32) -> bool,
) -> Result<Color, Failure> {
    let frames = program.cycle();
    let step = program.duration_ms() / frames.len();
    let start = Instant::now();
    let initial = program.from.unwrap_or(program.base);
    let mut last = initial;
    let mut i = 1;
    let mut failures = 0;
    let mut interval = step;
    let mut earliest = 0;
    // Blend in from the actual static output. Do not replay late frames or
    // wake for runs of identical quantized colors (common at low brightness).
    let sample = |i: usize| {
        let next = frames[i % frames.len()];
        if i * step < 600 {
            acer_kbd_core::transition::Easing::EaseInOut.interpolate(
                initial,
                next,
                (i * step) as f64 / 600.0,
            )
        } else {
            next
        }
    };
    loop {
        let limit = i + frames.len();
        while i < limit && !program.significant(sample(i), last) && !i.is_multiple_of(frames.len())
        {
            i += 1;
        }
        if program.colors.len() == 1 && last == program.colors[0] {
            stop(-1);
            return Ok(last);
        }
        let due = (i * step).max(earliest);
        let delay = due.saturating_sub(start.elapsed().as_millis() as usize);
        if stop(delay as i32) {
            return Ok(last);
        }
        let now = start.elapsed().as_millis() as usize;
        i = i.max(now / step);
        let next = sample(i);
        i += 1;
        if next == last || next == Color::DARK {
            continue;
        }
        let cost_start = if program.eco() { cpu_us() } else { 0 };
        match write(next) {
            Ok(()) => {
                last = next;
                failures = 0;
                let cost = start.elapsed().as_millis() as usize - now;
                interval = if program.eco() {
                    // Budget about 4 ms of CPU per second, including kernel ACPI work.
                    ((cpu_us().saturating_sub(cost_start) / 4) as usize).clamp(step, 1500)
                } else if cost > step / 2 {
                    (interval * 2).min(500)
                } else {
                    interval.saturating_sub(step / 4).max(step)
                };
            }
            Err(error) => {
                failures += 1;
                if failures >= 3 {
                    if !stop(0) {
                        let _ = write(program.base);
                    }
                    return Err(error);
                }
                interval = 500;
            }
        }
        earliest = now + interval;
    }
}

fn cpu_us() -> u64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the kernel writes a single initialized timespec.
    unsafe {
        libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut time);
    }
    time.tv_sec as u64 * 1_000_000 + time.tv_nsec as u64 / 1000
}

fn effect(text: &str) -> Result<Color, Failure> {
    if text.len() > 512 {
        return Err(Failure::InvalidInput);
    }
    let program: Program = serde_json::from_str(text).map_err(|_| Failure::InvalidInput)?;
    if !program.valid() {
        return Err(Failure::InvalidInput);
    }
    check_machine()?;
    if cancelled(0) {
        return Ok(program.from.unwrap_or(program.base));
    }
    let watch = {
        let lock = take_lock(KBD_LOCK, true)?.ok_or(Failure::UnsafeLock)?;
        with_acpi(|| expect_power(&mut evaluate, 2))?;
        revoke(&lock)?;
        watch_revocation(&lock)?
    };
    let stop = |timeout| interrupted(timeout, watch.as_raw_fd());
    play(
        &program,
        |color| {
            // A running effect never raises the power level or monopolizes the
            // shared ACPI lock. EOF on the owner's pipe cancels even during a wait.
            let _keyboard_lock = take_lock(KBD_LOCK, true)?;
            with_acpi(|| {
                if stop(0) {
                    return Err(Failure::ControllerBusy);
                }
                set_rgb(&mut evaluate, color.scaled(Level::FULL))
            })
        },
        stop,
    )
}

fn main() -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| Failure::InvalidInput))
        .collect::<Result<Vec<_>, _>>();
    if let Ok(args) = &args
        && let [cmd, value] = args.as_slice()
        && cmd == "effect"
    {
        return match effect(value) {
            Ok(frame) => {
                println!("{frame}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("Effect: {error}");
                ExitCode::FAILURE
            }
        };
    }
    match args
        .and_then(|args| Request::parse_helper(&args))
        .and_then(run)
    {
        Ok(reply) => {
            println!("{}", json!(reply));
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("{}", json!({ "error": error }));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn another_writer_revokes_a_stalled_effect_without_a_frame() {
        let lock = tempfile::tempfile().unwrap();
        let watch = watch_revocation(&lock).unwrap();
        let mut fd = libc::pollfd {
            fd: watch.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(unsafe { libc::poll(&mut fd, 1, 0) }, 0);
        revoke(&lock).unwrap();
        assert_eq!(unsafe { libc::poll(&mut fd, 1, 100) }, 1);
    }
    #[test]
    fn effect_skips_duplicates_and_reports_last_confirmed_frame() {
        let s = acer_kbd_core::Settings::default();
        let mut p = s.effect_preview(s.effect, vec![]).unwrap();
        let mut sent = Vec::new();
        let mut calls = 0;
        let frame = play(
            &p,
            |c| {
                sent.push(c);
                Ok(())
            },
            |_| {
                calls += 1;
                calls == 12
            },
        )
        .unwrap();
        assert_eq!(frame, *sent.last().unwrap());
        assert!(sent.windows(2).all(|pair| pair[0] != pair[1]));
        p.colors = vec![p.base];
        assert_eq!(
            play(
                &p,
                |_| panic!("duplicate write"),
                |wait| {
                    assert_eq!(wait, -1);
                    true
                }
            ),
            Ok(p.base)
        );
    }

    #[test]
    fn effect_stops_on_repeated_errors_and_restores_static_output() {
        let s = acer_kbd_core::Settings::default();
        let p = s.effect_preview(s.effect, vec![]).unwrap();
        let mut calls = Vec::new();
        let result = play(
            &p,
            |c| {
                calls.push(c);
                Err(Failure::FirmwareError)
            },
            |_| false,
        );
        assert_eq!(result, Err(Failure::FirmwareError));
        assert_eq!(calls.len(), 4);
        assert_eq!(calls[3], p.base);
    }

    #[test]
    #[ignore = "30 second real-time scheduler benchmark, no ACPI"]
    fn effect_scheduler_benchmark() {
        let s = acer_kbd_core::Settings::default();
        let p = s
            .effect_preview(
                acer_kbd_core::effects::Effect {
                    pattern: acer_kbd_core::effects::Pattern::Aurora,
                    seconds: 30,
                    ..Default::default()
                },
                vec![],
            )
            .unwrap();
        let mut frames = 0;
        let start = Instant::now();
        let mut last = p.base;
        let result = play(
            &p,
            |c| {
                assert_ne!(last, c);
                last = c;
                frames += 1;
                Ok(())
            },
            |delay| {
                let remaining = 30_000_i32.saturating_sub(start.elapsed().as_millis() as i32);
                if remaining <= 0 {
                    return true;
                }
                thread::sleep(Duration::from_millis(delay.min(remaining) as u64));
                start.elapsed() >= Duration::from_secs(30)
            },
        )
        .unwrap();
        assert_eq!(result, last);
        assert!((200..=300).contains(&frames));
        println!("30 s adaptive Aurora: {frames} simulated writes");
    }
    use acer_kbd_core::{Color, Profile};

    #[test]
    fn a_single_step_wakes_only_for_the_change_and_deadline() {
        let mut waits = 0;
        let mut frames = Vec::new();
        let minimum = Color::parse("000001").unwrap();
        let result = animate(
            minimum,
            Color::DARK,
            Transition::default(),
            |c| {
                frames.push(c);
                Ok(())
            },
            |_| {
                waits += 1;
                false
            },
        );
        assert_eq!(result, Ok(None));
        assert_eq!(frames, [Color::DARK]);
        assert!(waits <= 2);
    }

    #[test]
    fn interrupted_fade_returns_last_acknowledged_color() {
        let from = Color::parse("ff0000").unwrap();
        let to = Color::parse("0000ff").unwrap();
        let mut frames = vec![];
        let mut calls = 0;
        let result = animate(
            from,
            to,
            Transition::default(),
            |c| {
                frames.push(c);
                Ok(())
            },
            |ms| {
                calls += 1;
                if calls > 1 {
                    return true;
                }
                thread::sleep(Duration::from_millis(ms as u64));
                false
            },
        )
        .unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(result, frames.last().copied());
        assert_ne!(result, Some(to));
    }

    #[test]
    fn percent_dimming_uses_high_and_the_verified_rgb_byte_order() {
        let request = Request::Set(Profile {
            color: Color::parse("ff8000").unwrap(),
            brightness: Level::parse("15").unwrap(),
        });
        let mut calls = Vec::new();
        let mut responses = [0, 0x27, 2, 0x67, 2].into_iter();
        let reply = perform(request, |method, argument| {
            calls.push((method, argument));
            Ok(responses.next().unwrap())
        })
        .unwrap();
        assert_eq!(
            calls,
            [
                (Method::ReadPower, 0),
                (Method::SetPower, 2),
                (Method::ReadPower, 0),
                (Method::SetRgb, 0xf0002613),
                (Method::ReadPower, 0),
            ]
        );
        assert_eq!(
            command(Method::SetRgb, calls[3].1),
            r"\_SB.WMI.WMBB 0 0x67 b132600f0"
        );
        assert_eq!(
            reply.requested_brightness,
            Some(Level::parse("15").unwrap())
        );
        assert_eq!(reply.firmware_level, 2);
    }

    #[test]
    fn brightness_change_does_not_reset_power_if_already_high() {
        let mut calls = Vec::new();
        let mut responses = [2, 0x67, 2].into_iter();
        perform(Request::Set(Profile::default()), |method, _| {
            calls.push(method);
            Ok(responses.next().unwrap())
        })
        .unwrap();
        assert_eq!(
            calls,
            [Method::ReadPower, Method::SetRgb, Method::ReadPower]
        );
    }

    #[test]
    fn restore_reinitializes_power_even_when_the_controller_reports_high() {
        let mut calls = Vec::new();
        let mut responses = [0x67, 0x67, 0x67, 0x27, 0x67, 2].into_iter();
        perform(Request::Enable(Profile::default()), |method, argument| {
            calls.push((method, argument));
            Ok(responses.next().unwrap())
        })
        .unwrap();
        assert_eq!(
            calls,
            [
                (Method::SetRgb, 0xe007f001),
                (Method::SetRgb, 0xd0000000),
                (Method::SetRgb, 0xf40000ff),
                (Method::SetPower, 2),
                (Method::SetRgb, 0xf0e69254),
                (Method::ReadPower, 0),
            ]
        );
    }

    #[test]
    fn off_blanks_rgb_before_disabling_firmware_power() {
        let mut calls = Vec::new();
        let mut responses = [0x67, 0x27, 0].into_iter();
        let reply = perform(Request::Off, |method, arg| {
            calls.push((method, arg));
            Ok(responses.next().unwrap())
        })
        .unwrap();
        assert_eq!(
            calls,
            [
                (Method::SetRgb, 0xf0000000),
                (Method::SetPower, 0),
                (Method::ReadPower, 0),
            ]
        );
        assert!(!reply.enabled);
    }

    #[test]
    fn off_still_attempts_to_drop_power_if_rgb_blanking_fails() {
        let mut power_dropped = false;
        let result = perform(Request::Off, |method, arg| match (method, arg) {
            (Method::SetRgb, 0xf0000000) => Err(Failure::FirmwareError),
            (Method::SetPower, 0) => {
                power_dropped = true;
                Ok(0x27)
            }
            (Method::ReadPower, 0) => Ok(0),
            unexpected => panic!("unexpected call: {unexpected:?}"),
        });
        assert!(power_dropped);
        assert_eq!(result, Err(Failure::FirmwareError));
    }

    #[test]
    fn rejects_wrong_acknowledgement_and_non_hex_response() {
        assert_eq!(read_response(b"0x67\0"), Ok(0x67));
        assert_eq!(
            read_response(b"Error: AE_NOT_FOUND\0"),
            Err(Failure::FirmwareError)
        );
        assert_eq!(
            perform(Request::Off, |_, _| Ok(0x68)),
            Err(Failure::FirmwareError)
        );
    }
}
