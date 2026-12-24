//! Short-lived, unprivileged systemd.path job. Keep Qt out of desktop sync.
use std::process::ExitCode;

fn main() -> ExitCode {
    match acer_kbd_core::sync(true) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Keyboard sync: {error}");
            ExitCode::FAILURE
        }
    }
}
