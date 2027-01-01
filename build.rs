fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app_res.ico");
    let target_windows = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() == "windows";
    // Windows' own parts are loaded from Windows' own folder.
    if target_windows && std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default() == "msvc" {
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    // rc.exe only exists on Windows hosts; cross `cargo check` from Linux skips the icon.
    let host_windows = std::env::var("HOST").unwrap_or_default().contains("windows");
    if target_windows && host_windows {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/app_res.ico");
        res.compile().expect("Failed to compile Windows icon resource");
    }
}
