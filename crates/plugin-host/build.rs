#[path = "../../tools/app_version.rs"]
mod app_version;

fn main() {
    let version = app_version::configure(None);
    println!("cargo:rustc-env=SOUNDDESK_APP_VERSION={version}");
}
