use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    println!("cargo:rustc-link-lib=udev");
    println!("cargo:rerun-if-changed=pkgbuild/acer-kbd.svg");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("wayland");
    std::fs::create_dir_all(&out).unwrap();
    for (protocol, stem) in [
        (
            "/usr/share/wayland-protocols/staging/ext-idle-notify/ext-idle-notify-v1.xml",
            "idle",
        ),
        ("src/output-power.xml", "output_power"),
    ] {
        for (mode, file) in [("client-header", "h"), ("private-code", "c")] {
            assert!(
                std::process::Command::new("wayland-scanner")
                    .args([mode, protocol])
                    .arg(out.join(format!("{stem}.{file}")))
                    .status()
                    .unwrap()
                    .success()
            );
        }
        cc::Build::new()
            .file(out.join(format!("{stem}.c")))
            .compile(&format!("{stem}_protocol"));
        println!("cargo:rustc-link-lib=wayland-client");
        println!("cargo:rerun-if-changed={protocol}");
    }
    let builder = CxxQtBuilder::new_qml_module(QmlModule::new("Acer.Keyboard"))
        .include_dir(out)
        .file("src/controller.rs")
        .cpp_files([
            "src/main.cpp",
            "src/studio.cpp",
            "src/studio.h",
            "src/theme.cpp",
            "src/theme.h",
            "src/portal.cpp",
            "src/portal.h",
            "src/power_monitor.cpp",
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
