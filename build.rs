//! Build step (build M5b): put the program icon and the version information
//! into the program file, so that Explorer, Task Manager (Startup apps), and
//! Start show the SideClock icon and name. Only when building for Windows.

#[path = "src/icon.rs"]
#[allow(dead_code)]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
    // The build runs on Windows for Windows (automated build); the tests
    // also run on Linux, where nothing is embedded.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        #[cfg(windows)]
        embed();
    }
}

/// Text of the resource file: icon 1 (the program icon) and the version
/// information. No include files are necessary.
#[cfg_attr(not(windows), allow(dead_code))]
fn resource_text(icon_path: &str) -> String {
    let version = env!("CARGO_PKG_VERSION");
    let number = |name: &str| std::env::var(name).unwrap_or_else(|_| "0".into());
    let numbers = format!(
        "{},{},{},0",
        number("CARGO_PKG_VERSION_MAJOR"),
        number("CARGO_PKG_VERSION_MINOR"),
        number("CARGO_PKG_VERSION_PATCH")
    );
    // Resource files need each backslash twice.
    let icon_path = icon_path.replace('\\', "\\\\");
    format!(
        r#"1 ICON "{icon_path}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEFLAGSMASK 0x3F
FILEFLAGS 0x0
FILEOS 0x40004
FILETYPE 0x1
FILESUBTYPE 0x0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "SideClock"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "SideClock"
      VALUE "LegalCopyright", "Copyright (c) 2026 Aaron. MIT License."
      VALUE "OriginalFilename", "SideClock.exe"
      VALUE "ProductName", "SideClock"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    )
}

#[cfg(windows)]
fn embed() {
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR is set"));
    let icon_path = out_dir.join("sideclock.ico");
    std::fs::write(&icon_path, icon::ico_file()).expect("icon file written");
    let rc_path = out_dir.join("sideclock.rc");
    std::fs::write(&rc_path, resource_text(&icon_path.display().to_string()))
        .expect("resource file written");
    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_optional()
        .expect("resource compiled and linked");
}
