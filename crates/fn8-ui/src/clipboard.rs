//! Clip files on the Windows clipboard, so Ctrl+V in Discord attaches them.
//!
//! One file goes through `fn8_shell::copy_file_to_clipboard`. A multi-select
//! uses the same `CF_HDROP` buffer of `fn8_shell` with all paths, because
//! `fn8-shell` has no call for more than one file yet (contract change
//! request in the WP-U2 report).
//!
//! The clipboard swap (WP-L2, [`swap_original`]): when a clip gets a new edited version and
//! the clipboard holds exactly the original file of that clip (the copy of F8), the edited
//! version replaces it. Any other content stays: fn8 reads the file list (`CF_HDROP`) and
//! writes only in that case, inside one open of the clipboard.

use std::path::{Path, PathBuf};

use crate::error::BackendError;

/// Put `paths` on the clipboard as one file drop with the "copy" effect.
pub fn copy_files(paths: &[PathBuf]) -> Result<(), BackendError> {
    let clipboard = |err: fn8_shell::ShellError| BackendError::Clipboard(err.to_string());
    match paths {
        [] => Err(BackendError::InvalidInput("no clip given".into())),
        [one] => fn8_shell::copy_file_to_clipboard(one).map_err(clipboard),
        many => {
            let _open = open()?;
            write_drop(many)
        }
    }
}

/// The clipboard swap on the Windows clipboard: when it holds exactly `original`, put
/// `replacement` there. True when it wrote.
pub fn swap_on_clipboard(original: &Path, replacement: &Path) -> Result<bool, BackendError> {
    let _open = open()?;
    swap_original(&mut WindowsFiles, original, replacement)
}

/// The file list of a clipboard: the part that the swap reads and writes.
pub trait FileClipboard {
    /// The files of the clipboard, or `None` when it holds no file list.
    fn files(&mut self) -> Option<Vec<PathBuf>>;
    /// Replace the content of the clipboard with `paths` as one file drop.
    fn set_files(&mut self, paths: &[PathBuf]) -> Result<(), BackendError>;
}

/// The rule of the clipboard swap: when `clipboard` holds exactly one file and it is
/// `original` (Windows letter case does not count), `replacement` takes its place. Anything
/// else stays, and nothing is written. True when it wrote.
pub fn swap_original(
    clipboard: &mut dyn FileClipboard,
    original: &Path,
    replacement: &Path,
) -> Result<bool, BackendError> {
    match clipboard.files().as_deref() {
        Some([only]) if same_file(only, original) => {
            clipboard.set_files(&[replacement.to_path_buf()])?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

fn failed(what: &'static str) -> impl Fn(clipboard_win::ErrorCode) -> BackendError {
    move |err| BackendError::Clipboard(format!("{what}: {err}"))
}

/// Open the clipboard for this thread until the guard drops.
fn open() -> Result<clipboard_win::Clipboard, BackendError> {
    clipboard_win::Clipboard::new_attempts(10).map_err(failed("open"))
}

/// Write `paths` as one file drop with the "copy" effect. The clipboard must be open.
fn write_drop(paths: &[PathBuf]) -> Result<(), BackendError> {
    let refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    let dropfiles = fn8_shell::build_dropfiles_buffer(&refs)
        .map_err(|err| BackendError::Clipboard(err.to_string()))?;
    let effect = clipboard_win::register_format(fn8_shell::PREFERRED_DROP_EFFECT_FORMAT)
        .ok_or_else(|| BackendError::Clipboard("cannot register the drop effect".into()))?;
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

/// The Windows clipboard while this thread holds it open.
struct WindowsFiles;

impl FileClipboard for WindowsFiles {
    fn files(&mut self) -> Option<Vec<PathBuf>> {
        if !clipboard_win::raw::is_format_avail(clipboard_win::formats::CF_HDROP) {
            return None;
        }
        let mut files: Vec<String> = Vec::new();
        clipboard_win::raw::get_file_list(&mut files).ok()?;
        Some(files.into_iter().map(PathBuf::from).collect())
    }

    fn set_files(&mut self, paths: &[PathBuf]) -> Result<(), BackendError> {
        write_drop(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clipboard in memory that counts its writes.
    #[derive(Default)]
    struct FakeClipboard {
        files: Option<Vec<PathBuf>>,
        writes: usize,
    }

    impl FileClipboard for FakeClipboard {
        fn files(&mut self) -> Option<Vec<PathBuf>> {
            self.files.clone()
        }

        fn set_files(&mut self, paths: &[PathBuf]) -> Result<(), BackendError> {
            self.files = Some(paths.to_vec());
            self.writes += 1;
            Ok(())
        }
    }

    #[test]
    fn the_swap_replaces_only_the_original_of_the_same_clip() {
        let original = PathBuf::from(r"C:\Users\Sam\Videos\fn8\Valorant\Valorant 1.mp4");
        let edited = original.with_file_name("Valorant 1.edit.mp4");

        // The F8 copy of the clip: the edited version takes its place.
        let mut clipboard = FakeClipboard {
            files: Some(vec![original.clone()]),
            ..FakeClipboard::default()
        };
        assert!(swap_original(&mut clipboard, &original, &edited).unwrap());
        assert_eq!(clipboard.files, Some(vec![edited.clone()]));
        assert_eq!(clipboard.writes, 1);

        // Windows paths: the letter case does not count.
        let upper = PathBuf::from(original.to_string_lossy().to_uppercase());
        let mut clipboard = FakeClipboard {
            files: Some(vec![upper]),
            ..FakeClipboard::default()
        };
        assert!(swap_original(&mut clipboard, &original, &edited).unwrap());

        // Anything else stays, and nothing is written.
        let other = original.with_file_name("Valorant 2.mp4");
        for content in [
            None,
            Some(vec![]),
            Some(vec![other.clone()]),
            Some(vec![original.clone(), other.clone()]),
            Some(vec![edited.clone()]),
        ] {
            let mut clipboard = FakeClipboard {
                files: content.clone(),
                ..FakeClipboard::default()
            };
            assert!(!swap_original(&mut clipboard, &original, &edited).unwrap());
            assert_eq!(clipboard.files, content);
            assert_eq!(clipboard.writes, 0, "no write for {content:?}");
        }
    }
}
