//! Puts into `fn8-ui.exe` (the app) the fn8 app icon and the version info:
//!
//! - resource 1: the icon, which the window class of GPUI and File Explorer show;
//! - resource 32512 (`fn8_ui::window_icon::APP_ICON_RESOURCE_ID`): the same icon, for the small
//!   and the large icon of the exact size of the window;
//! - the version info: `fn8` as the product name, the company name and the file description
//!   (the name that the taskbar and Task Manager show), and the version of the workspace.
//!
//! The icon is `crates/fn8-ui/icons/icon.ico`, the same file as `fn8.exe` and `fn8-update.exe`.
//! GPUI embeds its own manifest (per-monitor DPI awareness V2, Common Controls 6, `asInvoker`),
//! so this adds none: a program has only 1 manifest.

use std::path::{Path, PathBuf};

/// The name of the app in the version info.
const NAME: &str = "fn8";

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
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version_numbers(version);
    let rc = out.join("fn8-ui.rc");
    let script = format!(
        "1 ICON {quoted}\n\
         32512 ICON {quoted}\n\
         1 VERSIONINFO\n\
         FILEVERSION {numbers}\n\
         PRODUCTVERSION {numbers}\n\
         FILEOS 0x40004\n\
         FILETYPE 0x1\n\
         BEGIN\n\
         BLOCK \"StringFileInfo\"\n\
         BEGIN\n\
         BLOCK \"040904b0\"\n\
         BEGIN\n\
         VALUE \"CompanyName\", \"{NAME}\"\n\
         VALUE \"FileDescription\", \"{NAME}\"\n\
         VALUE \"FileVersion\", \"{version}\"\n\
         VALUE \"OriginalFilename\", \"fn8-ui.exe\"\n\
         VALUE \"ProductName\", \"{NAME}\"\n\
         VALUE \"ProductVersion\", \"{version}\"\n\
         END\n\
         END\n\
         BLOCK \"VarFileInfo\"\n\
         BEGIN\n\
         VALUE \"Translation\", 0x409, 1200\n\
         END\n\
         END\n"
    );
    std::fs::write(&rc, script).expect("the resource script");
    match embed_resource::compile(&rc, embed_resource::NONE) {
        embed_resource::CompilationResult::NotAttempted(why) => {
            println!("cargo:warning=fn8-ui.exe has no icon: {why}");
        }
        result => result
            .manifest_optional()
            .expect("the icon resource compiles"),
    }
}

/// `0.1.0` as the 4 numbers of a resource script: `0,1,0,0`.
fn version_numbers(version: &str) -> String {
    let mut numbers: Vec<u16> = version
        .split(['.', '-', '+'])
        .take(3)
        .map(|part| part.parse().unwrap_or(0))
        .collect();
    numbers.resize(4, 0);
    numbers
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(",")
}
