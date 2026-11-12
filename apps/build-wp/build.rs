//! Windows only: embed the app icon and version info (VERSIONINFO) into `build-wp.exe`.
//!
//! On every other target this does nothing. A missing resource compiler is a warning, so a
//! cross-compile from macOS or Linux still links, unless `BUILD_WP_REQUIRE_WINRES=1` (set by
//! the release workflow) turns it into an error.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../assets/app-icon/build-wp.ico");
    println!("cargo:rerun-if-env-changed=BUILD_WP_REQUIRE_WINRES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/app-icon/build-wp.ico")
        .set("ProductName", "Build WP")
        .set("FileDescription", "Build WP: find out how any software works")
        .set("LegalCopyright", "Copyright (c) the ArtCraft Team and the Build WP contributors. MIT OR Apache-2.0.")
        .set("OriginalFilename", "build-wp.exe")
        .set("InternalName", "build-wp");
    if let Err(e) = res.compile() {
        if std::env::var_os("BUILD_WP_REQUIRE_WINRES").is_some() {
            println!("cargo::error=embedding Windows resources failed: {e}");
            return;
        }
        println!("cargo:warning=build-wp.exe built without icon/version resources: {e}");
    }
}
