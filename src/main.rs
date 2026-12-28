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
    value["effect_supply"] = json!(
        settings
            .effect
            .allowed(supply, settings.power.critical.threshold)
    );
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
    if let Some(colors) = image.as_ref().and_then(|(i, _)| i.colors) {
        for (algo, color) in palette::Algorithm::ALL.into_iter().zip(colors) {
            values[algo.name()] = json!(color);
        }
    }
    let mut result = json!({"file":file.and_then(|f|f.canonicalize().ok()).and_then(|f| Some(f.file_name()?.to_str()?.to_owned())),
        "colors":values,"ms":started.elapsed().as_millis(),"cached":palette::cache_hit()});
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

fn main() -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| Failure::InvalidInput))
        .collect::<Result<Vec<_>, _>>();
    let result = args.and_then(|args| {
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        if matches!(args.as_slice(), [] | ["open"]) {
            return Ok(ExitCode::from(controller::ffi::run_gui() as u8));
        }
        if matches!(args.as_slice(), ["-h"] | ["--help"] | ["help"]) {
            println!(
                "acer-kbd [COMMAND] [--json]
open | info | status | on | off | restore | set '#RRGGBB' N% | sync
mode [manual|theme|wallpaper] | preview manual|theme|wallpaper|algorithms
algorithm dominant|vibrant|average|muted|dark-vibrant|complementary
effect on|off|breathing|gradient|rainbow|wallpaper|aurora|sunset|ocean|candle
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
                    if a.night { i32::from(a.start) } else { -1 },
                    i32::from(a.end),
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
