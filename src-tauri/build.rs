fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        link_widget_reload();
    }
    tauri_build::build()
}

/// Compile macos-widget/Reload.swift into a static library. `swiftc` comes with
/// the Xcode Command Line Tools, which Rust already needs on macOS.
fn link_widget_reload() {
    use std::process::Command;

    const SOURCE: &str = "macos-widget/Reload.swift";
    println!("cargo:rerun-if-changed={SOURCE}");

    let out = std::env::var("OUT_DIR").unwrap();
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        _ => "x86_64",
    };

    let status = Command::new("xcrun")
        .args(["swiftc", "-O", "-parse-as-library", "-emit-library"])
        .args(["-static", "-module-name", "GitVerseReload"])
        .args(["-runtime-compatibility-version", "none"])
        .args(["-target", &format!("{arch}-apple-macos11.0")])
        .args(["-o", &format!("{out}/libgitverse_reload.a"), SOURCE])
        .status()
        .expect("could not run swiftc; install the Xcode Command Line Tools");
    assert!(status.success(), "compiling {SOURCE} failed");

    let sdk = Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .output()
        .expect("could not find the macOS SDK");
    let sdk = String::from_utf8_lossy(&sdk.stdout);

    println!("cargo:rustc-link-search=native={out}");
    println!(
        "cargo:rustc-link-search=native={}/usr/lib/swift",
        sdk.trim()
    );
    println!("cargo:rustc-link-lib=static=gitverse_reload");
}
