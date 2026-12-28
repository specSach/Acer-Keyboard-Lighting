use std::process::Command;
fn main() {
    println!("cargo:rustc-link-lib=udev");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("wayland");
    std::fs::create_dir_all(&out).unwrap();
    for (protocol, stem) in [
        (
            "/usr/share/wayland-protocols/staging/ext-idle-notify/ext-idle-notify-v1.xml",
            "idle",
        ),
        ("../src/output-power.xml", "output_power"),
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

    let qmake = std::env::var_os("QMAKE").unwrap_or_else(|| "qmake6".into());
    let query = |key| {
        let output = Command::new(&qmake).args(["-query", key]).output().unwrap();
        assert!(output.status.success());
        std::path::PathBuf::from(String::from_utf8(output.stdout).unwrap().trim())
    };
    let qt = query("QT_INSTALL_HEADERS");
    let moc = out.join("moc_power_monitor.cpp");
    assert!(
        Command::new(query("QT_INSTALL_LIBEXECS").join("moc"))
            .args(["../src/power_monitor.h", "-o"])
            .arg(&moc)
            .status()
            .unwrap()
            .success()
    );
    cxx_build::bridge("src/monitor.rs")
        .std("c++17")
        .include(&qt)
        .include(qt.join("QtCore"))
        .include(qt.join("QtDBus"))
        .include("../src")
        .include(out)
        .file(moc)
        .file("../src/power_events.cpp")
        .file("../src/power_monitor.cpp")
        .compile("monitor");
    for lib in ["Qt6DBus", "Qt6Core"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    for file in [
        "src/monitor.rs",
        "../src/gui.h",
        "../src/power_monitor.cpp",
        "../src/power_monitor.h",
        "../src/power_events.cpp",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }
}
