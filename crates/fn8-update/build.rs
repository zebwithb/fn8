//! Puts the fn8 app icon and an application manifest into `fn8-update.exe`.
//!
//! The icon is `crates/fn8-ui/icons/icon.ico` (WP-D5 draws it), the same file as for
//! `fn8.exe` and `fn8-ui.exe`. The manifest says `asInvoker`: the updater writes only to the
//! folders of the user and never asks for administrator rights. It also asks for Common
//! Controls 6, as `fn8.exe` does.

use std::path::{Path, PathBuf};

/// Windows reads this manifest at the start.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;

fn main() {
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fn8-ui/icons/icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let manifest = out.join("fn8-update.manifest");
    std::fs::write(&manifest, MANIFEST).expect("the manifest");
    // A resource script string needs each backslash twice.
    let quoted = |path: &Path| {
        let absolute = std::path::absolute(path).expect("an absolute path");
        format!(
            "\"{}\"",
            absolute.display().to_string().replace('\\', "\\\\")
        )
    };
    let rc = out.join("fn8-update.rc");
    let script = format!("1 ICON {}\n1 24 {}\n", quoted(&icon), quoted(&manifest));
    std::fs::write(&rc, script).expect("the resource script");
    match embed_resource::compile(&rc, embed_resource::NONE) {
        embed_resource::CompilationResult::NotAttempted(why) => {
            println!("cargo:warning=fn8-update.exe has no icon: {why}");
        }
        result => result
            .manifest_optional()
            .expect("the icon resource compiles"),
    }
}
