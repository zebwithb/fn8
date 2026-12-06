//! Puts the fn8 app icon (`icons/icon.ico`), the version info and the application manifest
//! into `fn8-ui.exe`, through `tauri-build`.

fn main() {
    // `tauri-build` reads the icon file, but it does not tell cargo about it. Without this
    // line, a build after a new icon keeps the old icon in `fn8-ui.exe`, while `fn8.exe` and
    // `fn8-update.exe` get the new one (`tests/window_icon.rs` fails then).
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build();
}
