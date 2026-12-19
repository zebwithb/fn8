//! Puts the fn8 app icon into `fn8-app.exe`: resource 1 (the icon of the window class of
//! GPUI) and resource 32512 (`fn8_ui::window_icon::APP_ICON_RESOURCE_ID`, the small and the
//! large icon of the exact size). The icon is `crates/fn8-ui/icons/icon.ico`, the same file as
//! `fn8.exe` and `fn8-ui.exe`. GPUI embeds its own manifest, so this adds none.

use std::path::{Path, PathBuf};

fn main() {
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fn8-ui/icons/icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    // A resource script string needs each backslash twice.
    let absolute = std::path::absolute(&icon).expect("an absolute path");
    let quoted = format!(
        "\"{}\"",
        absolute.display().to_string().replace('\\', "\\\\")
    );
    let rc = out.join("fn8-app.rc");
    let script = format!("1 ICON {quoted}\n32512 ICON {quoted}\n");
    std::fs::write(&rc, script).expect("the resource script");
    match embed_resource::compile(&rc, embed_resource::NONE) {
        embed_resource::CompilationResult::NotAttempted(why) => {
            println!("cargo:warning=fn8-app.exe has no icon: {why}");
        }
        result => result
            .manifest_optional()
            .expect("the icon resource compiles"),
    }
}
