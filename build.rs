fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app_res.ico");
    pack_toolbar_page();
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

/// The toolbar page is the largest thing in the EXE, so it is stored compressed (src/ui_chrome.rs).
fn pack_toolbar_page() {
    use std::io::Write;
    println!("cargo:rerun-if-changed=src/ui_chrome.rs");
    let source = std::fs::read_to_string("src/ui_chrome.rs").expect("src/ui_chrome.rs").replace("\r\n", "\n");
    let page = source
        .split_once("CHROME_HTML: &str = r##\"")
        .and_then(|(_, rest)| rest.split_once("\"##;"))
        .expect("CHROME_HTML in src/ui_chrome.rs")
        .0;
    let out = std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("chrome.html.z");
    let mut packer = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    packer.write_all(page.as_bytes()).expect("pack the toolbar page");
    std::fs::write(out, packer.finish().expect("pack the toolbar page")).expect("write the packed toolbar page");
}
