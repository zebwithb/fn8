//! Without its default feature `webview`, `fn8-ui` is the backend of the app with no web view
//! (WP-GP2, acceptance 1): its normal and build dependencies have no Tauri, no `wry`, no `tao`
//! and no WebView2.

use std::os::windows::process::CommandExt;
use std::process::Command;

/// `CREATE_NO_WINDOW`: `cargo tree` never shows a console, also when the test has none.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The crates of the web view: Tauri and its window and WebView2 libraries.
const WEB_VIEW_PREFIXES: [&str; 4] = ["tauri", "wry", "tao", "webview2"];

#[test]
fn without_webview_the_dependency_tree_has_no_web_view_crate() {
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "fn8-ui",
            "--no-default-features",
            "-e",
            "normal,build",
            "--prefix",
            "none",
            "--format",
            "{p}",
            "--offline",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .expect("run cargo tree");
    let tree = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        tree.lines().any(|line| line.starts_with("fn8-ui ")),
        "the tree has no fn8-ui:\n{tree}"
    );
    let web_view: Vec<&str> = tree
        .lines()
        .filter(|line| {
            WEB_VIEW_PREFIXES
                .iter()
                .any(|prefix| line.starts_with(prefix))
        })
        .collect();
    assert!(
        web_view.is_empty(),
        "crates of the web view without the feature `webview`: {web_view:?}"
    );
}
