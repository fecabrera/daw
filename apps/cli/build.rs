#[path = "../../tools/app_version.rs"]
mod app_version;

fn main() {
    app_version::configure(Some(env!("CARGO_PKG_VERSION")));
}
