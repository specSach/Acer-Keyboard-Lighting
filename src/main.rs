mod controller;
mod studio;
use acer_kbd_core::policy::{self, Document, Edit};
use acer_kbd_core::{Applied, options::Change, power::Supply};
use serde_json::{Value, json};

use acer_kbd_core::{
    Action, Color, Failure, Level, Mode, Profile, Request, Settings, apply, palette,
    restore_at_login, send, sync,
};
use std::process::ExitCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cli {
    Status,
    Settings,
    Info,
    Algorithms,
    Monitor,
    Preview(Mode),
    Action(Action),
}

fn parse_command(args: &[&str]) -> Result<Cli, Failure> {
    match args {
        ["status"] => Ok(Cli::Status),
        ["mode"] => Ok(Cli::Settings),
        ["info"] | ["power", "status"] => Ok(Cli::Info),
        ["power", "watch"] => Ok(Cli::Monitor),
        ["power", "sync"] => Ok(Cli::Action(Action::PowerEvent)),
        [
            event @ ("session" | "resume"),
            idle @ ("0" | "1" | "2"),
            lock @ ("0" | "1"),
            sleep @ ("0" | "1"),
        ] => Ok(Cli::Action(Action::Session {
            idle: idle.as_bytes()[0] - b'0',
            locked: *lock == "1",
            sleeping: *sleep == "1",
            resume: *event == "resume",
        })),
        ["preview", "algorithms"] => Ok(Cli::Algorithms),
        ["transition", "preview"] => Ok(Cli::Action(Action::Preview)),
        ["algorithm" | "transition" | "power" | "effect", ..] => {
            Ok(Cli::Action(Action::Configure(Change::parse(args)?)))
        }
        ["mode", mode] => Ok(Cli::Action(Action::ChooseMode(Mode::parse(mode)?))),
        ["preview", mode] => Ok(Cli::Preview(Mode::parse(mode)?)),
        ["sync"] => Ok(Cli::Action(Action::Sync)),
        ["restore"] => Ok(Cli::Action(Action::Restore)),
        ["on"] => Ok(Cli::Action(Action::Power(true))),
        ["off"] => Ok(Cli::Action(Action::Power(false))),
        ["set", color, level] => {
            let color = Color::parse(color)?;
            let brightness = match *level {
                // Preserve older commands. Use a percent sign for literal 1% or 2%.
                "0" | "0%" => return Ok(Cli::Action(Action::Power(false))),
                "1" => Level::parse("50")?,
                "2" => Level::FULL,
                value => Level::parse(value.strip_suffix('%').unwrap_or(value))?,
            };
            Ok(Cli::Action(Action::Set(Profile { color, brightness })))
        }
        _ => Err(Failure::InvalidInput),
    }
}

fn session_info(settings: Settings) -> Value {
    json!({
        "enabled": settings.enabled,
        "effective_brightness": settings.effective().map_or(0, |p| p.brightness.get()),
        "state": settings.state
    })
}

fn info(settings: Settings, library: &policy::Library, power_details: bool) -> Value {
    let supply = (settings.power.enabled || settings.effect.enabled || power_details)
        .then(Supply::read)
        .flatten();
    let mut value = json!(settings);
    value["effective_brightness"] = json!(settings.effective().map_or(0, |p| p.brightness.get()));
    value["algorithm"] = json!(settings.wallpaper.algorithm);
    value["power_source"] = json!(supply.map(|s| if s.ac { "ac" } else { "battery" }));
    value["effect_supply"] = json!(settings.effect.allowed(
        supply,
        if settings.effect.conserve {
            settings.power.low.threshold
        } else {
            settings.power.critical.threshold
        }
    ));
    value["battery_percent"] = json!(supply.map(|s| s.percent));
    let current = palette::current_dir();
    value["theme"] = json!(policy::theme(current.as_deref()));
    value["wallpaper_key"] = json!(policy::wallpaper_key(current.as_deref()));
    value["output_color"] = json!(settings.output_color());
    value["library"] = json!(library);
    value
}

fn algorithms(force: bool, thumbnail: bool) -> Value {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let current = palette::current_dir();
    let file = current.map(|d| d.join("background"));
    let started = std::time::Instant::now();
    let image = file
        .as_deref()
        .and_then(|path| palette::analysis(path, force, thumbnail));
    let mut values = json!({});
    let options = Settings::load().wallpaper;
    if let Some(colors) = image.as_ref().and_then(|(i, _)| i.colors(options)) {
        for (algo, color) in palette::Algorithm::ALL.into_iter().zip(colors) {
            values[algo.name()] = json!(color);
        }
    }
    let mut result = json!({"file":file.and_then(|f|f.canonicalize().ok()).and_then(|f| Some(f.file_name()?.to_str()?.to_owned())),
        "colors":values,"gradient":image.as_ref().map(|(i,_)|i.gradient(options)).unwrap_or_default(),
        "ms":started.elapsed().as_millis(),"cached":palette::cache_hit()});
    if let Some((_, jpeg)) = image
        && !jpeg.is_empty()
    {
        result["thumbnail"] = json!(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)));
    }
    result
}

fn execute(action: Action, login: bool) -> Result<Applied, Failure> {
    let result = if login {
        restore_at_login()?
    } else {
        apply(action)?
    };
    if !result.save_failed
        && (result.monitor_changed || action == Action::Restore && result.settings.monitor())
    {
        monitor(result.settings, action != Action::Restore)?;
    }
    Ok(result)
}

fn monitor(s: Settings, restart: bool) -> Result<(), Failure> {
    let command = if !s.monitor() {
        "stop"
    } else if restart {
        "restart"
    } else {
        "start"
    };
    let ok = std::process::Command::new("/usr/bin/systemctl")
        .args(["--user", command, "acer-kbd-power.service"])
        .status()
        .is_ok_and(|status| status.success());
    if !ok {
        return Err(Failure::MonitorUnavailable);
    }
    Ok(())
}

fn revise(edit: Option<Edit>, replacement: Option<Document>) -> Result<Applied, Failure> {
    let result = acer_kbd_core::revise(edit, replacement)?;
    if result.save_failed {
        return Err(Failure::SaveFailed);
    }
    if result.monitor_changed {
        monitor(result.settings, true)?;
    }
    Ok(result)
}

fn measure_service() -> Result<Value, Failure> {
    // cgroup v2 accounts for the service and its helper, including kernel
    // time. Two snapshots only; do not keep the monitor awake for statistics.
    let output = std::process::Command::new("/usr/bin/systemctl")
        .args([
            "--user",
            "show",
            "acer-kbd-power.service",
            "--value",
            "-p",
            "ControlGroup",
        ])
        .output()
        .map_err(|_| Failure::MonitorUnavailable)?;
    let group = std::str::from_utf8(&output.stdout)
        .map_err(|_| Failure::IoError)?
        .trim();
    if !output.status.success() || !group.ends_with("/acer-kbd-power.service") {
        return Err(Failure::MonitorUnavailable);
    }
    let dir = std::path::Path::new("/sys/fs/cgroup").join(group.trim_start_matches('/'));
    let usage = || {
        std::fs::read_to_string(dir.join("cpu.stat"))
            .ok()?
            .lines()
            .find_map(|s| s.strip_prefix("usage_usec ")?.parse::<u64>().ok())
    };
    let before = usage().ok_or(Failure::MonitorUnavailable)?;
    let start = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_secs(3));
    let delta = usage()
        .and_then(|v| v.checked_sub(before))
        .ok_or(Failure::MonitorUnavailable)?;
    let elapsed = start.elapsed().as_micros() as u64;
    let memory = std::fs::read_to_string(dir.join("memory.current"))
        .map_err(|_| Failure::IoError)?
        .trim()
        .parse::<u64>()
        .map_err(|_| Failure::IoError)?;
    Ok(
        json!({"elapsed_us":elapsed, "cpu_us":delta, "cpu_percent":delta as f64*100./elapsed as f64,
        "memory_bytes":memory}),
    )
}

fn off_timer(minutes: u16) -> Result<(), Failure> {
    if minutes > 1440 {
        return Err(Failure::InvalidInput);
    }
    let stop = std::process::Command::new("/usr/bin/systemctl")
        .args(["--user", "stop", "acer-kbd-off.timer"])
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|_| Failure::MonitorUnavailable)?;
    if minutes == 0 {
        return stop
            .success()
            .then_some(())
            .ok_or(Failure::MonitorUnavailable);
    }
    let ok = std::process::Command::new("/usr/bin/systemd-run")
        .args([
            "--user",
            "--collect",
            "--quiet",
            "--unit=acer-kbd-off",
            "--timer-property=AccuracySec=1s",
            &format!("--on-active={minutes}min"),
            "/usr/bin/acer-kbd",
            "off",
        ])
        .status()
        .is_ok_and(|s| s.success());
    ok.then_some(()).ok_or(Failure::MonitorUnavailable)
}

fn main() -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| Failure::InvalidInput))
        .collect::<Result<Vec<_>, _>>();
    let result = args.and_then(|args| {
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        if matches!(args.as_slice(), [] | ["open"] | ["quick"] | ["login"])
            && std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_none()
            && let Err(e) = acer_kbd_core::snapshot_on_upgrade()
        {
            eprintln!("Upgrade backup: {e}");
        }
        if matches!(args.as_slice(), [] | ["open"] | ["quick"]) {
            return Ok(ExitCode::from(
                controller::ffi::run_gui(args == ["quick"]) as u8
            ));
        }
        if args == ["--version"] {
            println!("acer-kbd {}", env!("CARGO_PKG_VERSION"));
            return Ok(ExitCode::SUCCESS);
        }
        if args==["performance"] {
            println!("{}",measure_service()?);
            return Ok(ExitCode::SUCCESS);
        }
        if let ["timer",value]=args.as_slice() {
            off_timer(value.parse().map_err(|_|Failure::InvalidInput)?)?;
            return Ok(ExitCode::SUCCESS);
        }
        if matches!(args.as_slice(), ["-h"] | ["--help"] | ["help"]) {
            println!(
                "acer-kbd [COMMAND] [--json]
open | quick | info | status | on | off | restore | set '#RRGGBB' N% | sync | timer 0..1440 | performance
mode [manual|theme|wallpaper] | preview manual|theme|wallpaper|algorithms
algorithm dominant|vibrant|average|muted|dark-vibrant|complementary
effect on|off|breathing|gradient|rainbow|wallpaper|aurora|sunset|ocean|candle
effect cyberpunk|sakura|forest|arctic|neon|lava|space
transition on|off|reset|preview | transition duration 300..3000
transition easing linear|ease-in-out|ease-out
transition in|out|shared on|off | transition in-ms|out-ms 300..3000
power on|off|status|reset | power ac|battery N%
power low|critical on|off | power low THRESHOLD% N% | power critical THRESHOLD% N%|off"
            );
            return Ok(ExitCode::SUCCESS);
        }
        let command = args.strip_suffix(&["--json"]).unwrap_or(&args);
        if command == ["login"] {
            if acer_kbd_core::preferences::Preferences::load()?.restore {
                if let Err(error) = execute(Action::Restore, true) {
                    // A late driver must not disable all future desktop events.
                    if let Ok(s) = Settings::read()
                        && s.monitor()
                    {
                        monitor(s, false)?;
                    }
                    return Err(error);
                }
            } else if let s = Settings::read()?
                && s.monitor()
            {
                monitor(s, false)?;
            }
            return Ok(ExitCode::SUCCESS);
        }
        if command == ["sync-settled"] {
            sync(true)?;
            return Ok(ExitCode::SUCCESS);
        }
        let reply = match parse_command(command)? {
            Cli::Status => serde_json::json!(send(Request::Status)?),
            Cli::Settings => json!(Settings::read()?),
            Cli::Info => {
                let d = Document::read()?;
                info(d.lighting, &d.library, true)
            }
            Cli::Algorithms => algorithms(false, false),
            Cli::Monitor => {
                let s = Settings::read()?;
                if !s.monitor() {
                    return Ok(ExitCode::SUCCESS);
                }
                let a = s.automation;
                let effects = s.effect.enabled;
                if effects {
                    acer_kbd_core::effects::listen()?;
                }
                return Ok(ExitCode::from(controller::ffi::run_power_monitor(
                    if a.idle {
                        i32::from(a.dim_after)
                    } else if effects {
                        60
                    } else {
                        0
                    },
                    if a.idle { i32::from(a.off_after) } else { 0 },
                    if effects && a.lock && !a.display {
                        3
                    } else if effects {
                        2
                    } else if !a.lock {
                        0
                    } else if a.display {
                        2
                    } else {
                        1
                    },
                    a.sleep || effects,
                    a.night || a.periods,
                    a.panel,
                    a.shutdown,
                    s.power.enabled || effects,
                ) as u8));
            }
            Cli::Preview(mode) => json!(Settings::read()?.preview(mode)),
            Cli::Action(Action::Sync) => serde_json::json!(sync(false)?),
            Cli::Action(action) => {
                let applied = execute(action, action == Action::Restore)?;
                if applied.save_failed {
                    return Err(Failure::SaveFailed);
                }
                if matches!(action, Action::Session { .. }) {
                    session_info(applied.settings)
                } else if matches!(
                    action,
                    Action::ChooseMode(_)
                        | Action::Configure(_)
                        | Action::PowerEvent
                        | Action::Preview
                ) || applied.reply.is_none()
                {
                    info(applied.settings, &applied.library, true)
                } else {
                    serde_json::json!(applied.reply.ok_or(Failure::FirmwareError)?)
                }
            }
        };
        println!("{reply}");
        Ok(ExitCode::SUCCESS)
    });
    result.unwrap_or_else(|error| {
        eprintln!("{}", serde_json::json!({ "error": error }));
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_can_decode_both_ui_snapshots() {
        let mut d = Document::default();
        d.lighting.mode = Mode::Manual;
        let before = info(d.lighting, &d.library, false);
        d.lighting.profile.brightness = Level::parse("37").unwrap();
        let after = info(d.lighting, &d.library, false);
        let snapshots: [Document; 2] =
            serde_json::from_str(&json!([before, after]).to_string()).unwrap();
        assert_eq!(snapshots[1], d);
        assert_ne!(snapshots[0].lighting.profile, d.lighting.profile);
    }

    #[cfg(feature = "ui-tests")]
    #[test]
    fn offscreen_window() {
        unsafe extern "C" {
            fn run_ui_tests() -> i32;
        }
        // The C++ harness owns the Qt event loop and temporary desktop.
        assert_eq!(unsafe { run_ui_tests() }, 0);
    }

    #[test]
    fn percent_and_legacy_brightness_are_unambiguous() {
        assert_eq!(
            parse_command(&["set", "#ff8000", "0"]),
            Ok(Cli::Action(Action::Power(false)))
        );
        let expected = |level| {
            Ok(Cli::Action(Action::Set(Profile {
                color: Color::parse("#ff8000").unwrap(),
                brightness: Level::parse(level).unwrap(),
            })))
        };
        assert_eq!(parse_command(&["set", "#ff8000", "2"]), expected("100"));
        assert_eq!(parse_command(&["set", "#ff8000", "1"]), expected("50"));
        assert_eq!(parse_command(&["set", "#ff8000", "1%"]), expected("1"));
        assert_eq!(parse_command(&["set", "#ff8000", "43%"]), expected("43"));
        assert_eq!(parse_command(&["on"]), Ok(Cli::Action(Action::Power(true))));
        assert_eq!(
            parse_command(&["restore"]),
            Ok(Cli::Action(Action::Restore))
        );
    }
}
