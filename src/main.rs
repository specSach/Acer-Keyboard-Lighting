mod controller;
mod studio;
use acer_kbd_cli::*;
use acer_kbd_core::policy::{Document, Edit};
use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(controller::ffi::run_gui(
        std::env::args_os().nth(1).is_some_and(|s| s == "quick"),
    ) as u8)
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
