use acer_kbd_cli::*;
use acer_kbd_core::{Action, Failure, Request, Settings, policy::Document, send, sync};
use serde_json::json;
use std::process::ExitCode;

// Replace the process so command-line callers keep the same PID and exit
// status. No Qt or Wayland libraries are needed for ordinary CLI commands.
fn launch(name: &str, args: &[&str]) -> Result<ExitCode, Failure> {
    use std::os::unix::process::CommandExt;
    let exe = std::env::current_exe().map_err(|_| Failure::Unavailable)?;
    let binary = match exe.parent() {
        Some(dir) if dir.ends_with("usr/bin") => dir.join("../lib/acer-kbd").join(name),
        _ => exe.with_file_name(name),
    };
    let error = std::process::Command::new(binary).args(args).exec();
    eprintln!("Keyboard Lighting: {error}");
    Err(Failure::Unavailable)
}

fn main() -> ExitCode {
    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().map_err(|_| Failure::InvalidInput))
        .collect::<Result<Vec<_>, _>>();
    args.and_then(run).unwrap_or_else(|error| {
        eprintln!("{}", serde_json::json!({ "error": error }));
        ExitCode::FAILURE
    })
}

fn run(args: Vec<String>) -> Result<ExitCode, Failure> {
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    if matches!(args.as_slice(), [] | ["open"] | ["quick"] | ["login"])
        && std::env::var_os("OMARCHY_LOOK_SCREENSHOT").is_none()
        && let Err(e) = acer_kbd_core::preferences::Preferences::repair()
            .and_then(|_| acer_kbd_core::snapshot_on_upgrade())
    {
        eprintln!("Upgrade backup: {e}");
    }
    if matches!(args.as_slice(), [] | ["open"] | ["quick"]) {
        return launch("acer-kbd-gui", &args);
    }
    if args == ["--version"] {
        println!("acer-kbd {}", env!("CARGO_PKG_VERSION"));
        return Ok(ExitCode::SUCCESS);
    }
    if args == ["performance"] {
        println!("{}", measure_service()?);
        return Ok(ExitCode::SUCCESS);
    }
    if let ["timer", value] = args.as_slice() {
        off_timer(value.parse().map_err(|_| Failure::InvalidInput)?)?;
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
        if acer_kbd_core::preferences::Preferences::load().is_ok_and(|p| p.restore) {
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
        Cli::Monitor => return launch("acer-kbd-watch", &[]),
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
                Action::ChooseMode(_) | Action::Configure(_) | Action::PowerEvent | Action::Preview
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
}
