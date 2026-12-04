//! Clip files on the Windows clipboard, so Ctrl+V in Discord attaches them.
//!
//! One file goes through `fn8_shell::copy_file_to_clipboard`. A multi-select
//! uses the same `CF_HDROP` buffer of `fn8_shell` with all paths, because
//! `fn8-shell` has no call for more than one file yet (contract change
//! request in the WP-U2 report).

use std::path::PathBuf;

use crate::error::BackendError;

/// Put `paths` on the clipboard as one file drop with the "copy" effect.
pub fn copy_files(paths: &[PathBuf]) -> Result<(), BackendError> {
    let clipboard = |err: fn8_shell::ShellError| BackendError::Clipboard(err.to_string());
    match paths {
        [] => Err(BackendError::InvalidInput("no clip given".into())),
        [one] => fn8_shell::copy_file_to_clipboard(one).map_err(clipboard),
        many => {
            let refs: Vec<&std::path::Path> = many.iter().map(PathBuf::as_path).collect();
            let dropfiles = fn8_shell::build_dropfiles_buffer(&refs).map_err(clipboard)?;
            fn failed(what: &'static str) -> impl Fn(clipboard_win::ErrorCode) -> BackendError {
                move |err| BackendError::Clipboard(format!("{what}: {err}"))
            }
            let effect = clipboard_win::register_format(fn8_shell::PREFERRED_DROP_EFFECT_FORMAT)
                .ok_or_else(|| BackendError::Clipboard("cannot register the drop effect".into()))?;
            let _open = clipboard_win::Clipboard::new_attempts(10).map_err(failed("open"))?;
            clipboard_win::empty().map_err(failed("empty"))?;
            clipboard_win::raw::set_without_clear(clipboard_win::formats::CF_HDROP, &dropfiles)
                .map_err(failed("CF_HDROP"))?;
            clipboard_win::raw::set_without_clear(
                effect.get(),
                &fn8_shell::preferred_drop_effect_copy_bytes(),
            )
            .map_err(failed("drop effect"))?;
            Ok(())
        }
    }
}
