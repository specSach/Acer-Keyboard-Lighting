fn main() {
    cc::Build::new().file("src/image.c").compile("kbd_image");
    println!("cargo:rerun-if-changed=src/image.c");
    println!("cargo:rustc-link-lib=webp");
    println!("cargo:rustc-link-lib=swscale");
    println!("cargo:rustc-link-lib=turbojpeg");
}
