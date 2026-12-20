//! fn8 has no web view (WP-GP2 acceptance 1, WP-GP25): the normal and build dependencies of
//! each crate of the workspace, with the app `fn8-ui.exe` of `crates/fn8-app`, have no Tauri,
//! no `wry`, no `tao` and no WebView2.

use std::os::windows::process::CommandExt;
use std::process::Command;

/// `CREATE_NO_WINDOW`: `cargo tree` never shows a console, also when the test has none.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The crates of the web view: Tauri and its window and WebView2 libraries.
const WEB_VIEW_PREFIXES: [&str; 4] = ["tauri", "wry", "tao", "webview2"];

#[test]
fn the_dependency_tree_of_the_workspace_has_no_web_view_crate() {
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--workspace",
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
    for program in ["fn8-ui ", "fn8-app ", "gpui "] {
        assert!(
            tree.lines().any(|line| line.starts_with(program)),
            "the tree has no {program}:\n{tree}"
        );
    }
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
        "crates of a web view in the workspace: {web_view:?}"
    );
}
