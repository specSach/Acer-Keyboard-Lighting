use acer_kbd_core::policy::{self, Document, Edit};
use acer_kbd_core::{Applied, options::Change, power::Supply};
use serde_json::{Value, json};

use acer_kbd_core::{
    Action, Color, Failure, Level, Mode, Profile, Settings, apply, palette, restore_at_login,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cli {
    Status,
    Settings,
    Info,
    Algorithms,
    Monitor,
    Preview(Mode),
    Action(Action),
}

pub fn parse_command(args: &[&str]) -> Result<Cli, Failure> {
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

pub fn session_info(settings: Settings) -> Value {
    json!({
        "enabled": settings.enabled,
        "effective_brightness": settings.effective().map_or(0, |p| p.brightness.get()),
        "state": settings.state
    })
}

pub fn info(settings: Settings, library: &policy::Library, power_details: bool) -> Value {
    let supply = (settings.power.enabled || settings.effect.enabled || power_details)
        .then(Supply::read)
        .flatten();
    let mut value = json!(settings);
    value["effective_brightness"] = json!(settings.effective().map_or(0, |p| p.brightness.get()));
    value["algorithm"] = json!(settings.wallpaper.algorithm);
    value["effect_failed"] = json!(settings.effect.enabled && acer_kbd_core::effects::failed());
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

pub fn algorithms(force: bool, thumbnail: bool) -> Value {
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

pub fn execute(action: Action, login: bool) -> Result<Applied, Failure> {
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

// systemctl may be waiting on an unresponsive session bus. Only the single
// ControlGroup property is captured, so the child cannot fill its pipe.
fn system_command(cmd: &mut std::process::Command) -> Result<std::process::Output, Failure> {
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .spawn()
        .map_err(|_| Failure::MonitorUnavailable)?;
    acer_kbd_core::wait_bounded(&mut child, std::time::Duration::from_secs(5))?;
    child
        .wait_with_output()
        .map_err(|_| Failure::MonitorUnavailable)
}

pub fn active(unit: &str) -> bool {
    system_command(std::process::Command::new("/usr/bin/systemctl").args([
        "--user",
        "is-active",
        "--quiet",
        unit,
    ]))
    .is_ok_and(|o| o.status.success())
}

pub fn monitor(s: Settings, restart: bool) -> Result<(), Failure> {
    let command = if !s.monitor() {
        "stop"
    } else if restart {
        "restart"
    } else {
        "start"
    };
    let ok = system_command(std::process::Command::new("/usr/bin/systemctl").args([
        "--user",
        command,
        "acer-kbd-power.service",
    ]))?
    .status
    .success();
    if !ok {
        return Err(Failure::MonitorUnavailable);
    }
    Ok(())
}

pub fn revise(edit: Option<Edit>, replacement: Option<Document>) -> Result<Applied, Failure> {
    let result = acer_kbd_core::revise(edit, replacement)?;
    if result.save_failed {
        return Err(Failure::SaveFailed);
    }
    if result.monitor_changed {
        monitor(result.settings, true)?;
    }
    Ok(result)
}

pub fn measure_service() -> Result<Value, Failure> {
    // cgroup v2 accounts for the service and its helper, including kernel
    // time. Two snapshots only; do not keep the monitor awake for statistics.
    let output = system_command(
        std::process::Command::new("/usr/bin/systemctl")
            .args([
                "--user",
                "show",
                "acer-kbd-power.service",
                "--value",
                "-p",
                "ControlGroup",
            ])
            .stdout(std::process::Stdio::piped()),
    )?;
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

pub fn off_timer(minutes: u16) -> Result<(), Failure> {
    if minutes > 1440 {
        return Err(Failure::InvalidInput);
    }
    let stop = system_command(
        std::process::Command::new("/usr/bin/systemctl")
            .args(["--user", "stop", "acer-kbd-off.timer"])
            .stderr(std::process::Stdio::null()),
    )?
    .status;
    if minutes == 0 {
        return stop
            .success()
            .then_some(())
            .ok_or(Failure::MonitorUnavailable);
    }
    let ok = system_command(std::process::Command::new("/usr/bin/systemd-run").args([
        "--user",
        "--collect",
        "--quiet",
        "--unit=acer-kbd-off",
        "--timer-property=AccuracySec=1s",
        &format!("--on-active={minutes}min"),
        "/usr/bin/acer-kbd",
        "off",
    ]))?
    .status
    .success();
    ok.then_some(()).ok_or(Failure::MonitorUnavailable)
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
