use acer_kbd_core::{Action, Failure};
use std::process::ExitCode;

fn main() -> Result<ExitCode, Failure> {
    let s = acer_kbd_core::Settings::read()?;
    if !s.monitor() {
        return Ok(ExitCode::SUCCESS);
    }
    let a = s.automation;
    let effects = s.effect.enabled;
    if effects {
        acer_kbd_core::effects::listen()?;
    }
    let lock_mode = match (effects, a.lock, a.display) {
        (true, true, false) => 3,
        (true, _, _) | (false, true, true) => 2,
        (false, true, false) => 1,
        (false, false, _) => 0,
    };
    Ok(ExitCode::from(ffi::run_power_monitor(
        if a.idle {
            i32::from(a.dim_after)
        } else if effects {
            60
        } else {
            0
        },
        if a.idle { i32::from(a.off_after) } else { 0 },
        lock_mode,
        a.sleep || effects,
        a.night || a.periods,
        a.panel,
        a.shutdown,
        s.power.enabled || effects,
    ) as u8))
}
#[cxx::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("gui.h");
        // Keep the Qt entry point ABI explicit across the CXX bridge.
        #[allow(clippy::too_many_arguments)]
        fn run_power_monitor(
            dim: i32,
            off: i32,
            lock_mode: i32,
            sleep: bool,
            clock: bool,
            panel: bool,
            shutdown: bool,
            power: bool,
        ) -> i32;
    }

    extern "Rust" {
        fn next_boundary() -> i32;
        fn session_update(idle: u8, locked: bool, sleeping: bool, resume: bool) -> bool;
        fn interrupt_update();
    }
}
fn interrupt_update() {
    acer_kbd_core::cancel_transition();
}
fn next_boundary() -> i32 {
    acer_kbd_core::schedule::seconds_until_boundary()
}

// Called on the monitor's single background thread. No GUI access here.
fn session_update(idle: u8, locked: bool, sleeping: bool, resume: bool) -> bool {
    use std::io::Write;
    let action = Action::Session {
        idle,
        locked,
        sleeping,
        resume,
    };
    let result = acer_kbd_core::apply(action).and_then(|applied| {
        if applied.save_failed {
            Err(Failure::SaveFailed)
        } else {
            Ok(applied.settings)
        }
    });
    match result {
        Ok(settings) => {
            if std::env::var_os("ACER_KBD_QUIET").is_none() {
                let _ = writeln!(
                    std::io::stdout().lock(),
                    "{}",
                    acer_kbd_cli::session_info(settings)
                );
            }
            true
        }
        Err(error) => {
            eprintln!("Keyboard session: {error}");
            false
        }
    }
}
