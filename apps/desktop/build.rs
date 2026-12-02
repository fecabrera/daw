//! Embed the Explorer icon and product details using the Windows SDK.
use std::{env, path::PathBuf, process::Command};

#[path = "../../tools/app_version.rs"]
mod app_version;

fn main() {
    app_version::configure(Some(env!("CARGO_PKG_VERSION")));
    println!("cargo:rerun-if-changed=../../crates/ui/assets/app-icon/SoundDesk.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let icon = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest"))
        .join("../../crates/ui/assets/app-icon/SoundDesk.ico");
    let script = output.join("app.rc");
    let major = env!("CARGO_PKG_VERSION_MAJOR");
    let minor = env!("CARGO_PKG_VERSION_MINOR");
    let patch = env!("CARGO_PKG_VERSION_PATCH");
    let version = env!("CARGO_PKG_VERSION");
    // RC quoted paths accept forward slashes, including paths with spaces.
    std::fs::write(
        &script,
        format!(
            r#"1 ICON "{}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x00040004
FILETYPE 0x00000001
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "SoundDesk"
            VALUE "FileVersion", "{version}"
            VALUE "ProductName", "SoundDesk"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#,
            icon.display().to_string().replace('\\', "/")
        ),
    )
    .expect("write application resource script");
    let resource = output.join("app.res");
    let status = Command::new("rc.exe")
        .arg("/nologo")
        .arg("/fo")
        .arg(&resource)
        .arg(&script)
        .status()
        .expect("Windows SDK rc.exe required; use the Visual Studio developer command prompt");
    assert!(
        status.success(),
        "Windows application resource compilation failed"
    );
    println!(
        "cargo:rustc-link-arg-bin=daw-desktop={}",
        resource.display()
    );
}
