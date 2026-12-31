fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/window.m");
        println!("cargo:rustc-link-lib=framework=AppKit");
        cc::Build::new()
            .file("src/window.m")
            .flag("-fobjc-arc")
            .compile("su_window");
    }
}
