use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    println!("cargo:rerun-if-changed=pkgbuild/acer-kbd.svg");
    let builder = CxxQtBuilder::new_qml_module(QmlModule::new("Acer.Keyboard"))
        .file("src/controller.rs")
        .cpp_files([
            "src/main.cpp",
            "src/studio.cpp",
            "src/studio.h",
            "src/theme.cpp",
            "src/theme.h",
            "src/portal.cpp",
            "src/portal.h",
            "src/power_events.cpp",
            "src/power_monitor.h",
        ])
        .qrc("src/resources.qrc")
        .qt_module("Gui")
        .qt_module("Concurrent")
        .qt_module("DBus")
        .qt_module("Network")
        .qt_module("Quick")
        .qt_module("QuickControls2");
    if cfg!(feature = "ui-tests") {
        builder.cpp_file("tests/ui.cpp").qt_module("Test").build();
    } else {
        builder.build();
    }
    println!("cargo:rerun-if-changed=src/gui.h");
    println!("cargo:rerun-if-changed=src");
}
