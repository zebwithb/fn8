//! Windows clipboard file copy (`CF_HDROP` + `Preferred DropEffect`).

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use crate::error::ShellError;

/// Size in bytes of the Win32 `DROPFILES` structure (`pFiles`, `pt`, `fNC`, `fWide`).
pub const DROPFILES_HEADER_SIZE: usize = 20;

/// Windows shell clipboard format name specifying the preferred drop effect.
pub const PREFERRED_DROP_EFFECT_FORMAT: &str = "Preferred DropEffect";

/// Shell drop effect flag for a copy operation (`DROPEFFECT_COPY`).
pub const DROPEFFECT_COPY: u32 = 1;

/// Builds a Windows `CF_HDROP` payload: a `DROPFILES` header with `fWide = 1`,
/// followed by each path encoded in UTF-16LE with a NUL terminator, and a final
/// NUL terminator (double NUL at the end).
pub fn build_dropfiles_buffer(paths: &[&Path]) -> Result<Vec<u8>, ShellError> {
    if paths.is_empty() {
        return Err(ShellError::InvalidPath(
            "at least one path is required for CF_HDROP".into(),
        ));
    }

    let mut wide_paths: Vec<Vec<u16>> = Vec::with_capacity(paths.len());
    let mut wide_units: usize = 1; // Final list-terminating NUL.

    for path in paths {
        let os = path.as_os_str();
        if os.is_empty() {
            return Err(ShellError::InvalidPath("path must not be empty".into()));
        }
        let encoded: Vec<u16> = os.encode_wide().collect();
        if encoded.contains(&0) {
            return Err(ShellError::InvalidPath(
                "path must not contain an interior NUL character".into(),
            ));
        }
        wide_units = wide_units
            .checked_add(encoded.len())
            .and_then(|n| n.checked_add(1))
            .ok_or_else(|| ShellError::InvalidPath("path list is too large".into()))?;
        wide_paths.push(encoded);
    }

    let payload_bytes = wide_units
        .checked_mul(2)
        .and_then(|n| n.checked_add(DROPFILES_HEADER_SIZE))
        .ok_or_else(|| ShellError::InvalidPath("DROPFILES buffer size overflow".into()))?;

    let mut buf = Vec::with_capacity(payload_bytes);

    // DROPFILES header (20 bytes):
    //   DWORD pFiles = 20
    //   POINT pt     = { 0, 0 }
    //   BOOL  fNC    = 0
    //   BOOL  fWide  = 1
    buf.extend_from_slice(&(DROPFILES_HEADER_SIZE as u32).to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes());
    buf.extend_from_slice(&1i32.to_le_bytes());
    debug_assert_eq!(buf.len(), DROPFILES_HEADER_SIZE);

    for wide in wide_paths {
        for unit in wide {
            buf.extend_from_slice(&unit.to_le_bytes());
        }
        // Per-path NUL terminator.
        buf.extend_from_slice(&0u16.to_le_bytes());
    }
    // Final list-terminating NUL (creating the double NUL at the end).
    buf.extend_from_slice(&0u16.to_le_bytes());

    Ok(buf)
}

/// Returns the 4-byte little-endian payload for the `Preferred DropEffect` clipboard format.
pub const fn preferred_drop_effect_copy_bytes() -> [u8; 4] {
    DROPEFFECT_COPY.to_le_bytes()
}

/// Copies a single file path to the Windows clipboard as `CF_HDROP` with
/// `Preferred DropEffect` set to `DROPEFFECT_COPY`, so Ctrl+V in Discord attaches the file.
pub fn copy_file_to_clipboard(path: &Path) -> Result<(), ShellError> {
    let dropfiles = build_dropfiles_buffer(&[path])?;
    let drop_effect_fmt =
        clipboard_win::register_format(PREFERRED_DROP_EFFECT_FORMAT).ok_or_else(|| {
            ShellError::Clipboard(format!(
                "failed to register clipboard format '{PREFERRED_DROP_EFFECT_FORMAT}'"
            ))
        })?;

    let _clipboard = clipboard_win::Clipboard::new_attempts(10)
        .map_err(|err| ShellError::Clipboard(format!("failed to open clipboard: {err}")))?;

    clipboard_win::empty()
        .map_err(|err| ShellError::Clipboard(format!("failed to empty clipboard: {err}")))?;

    clipboard_win::raw::set_without_clear(clipboard_win::formats::CF_HDROP, &dropfiles)
        .map_err(|err| ShellError::Clipboard(format!("failed to write CF_HDROP data: {err}")))?;

    clipboard_win::raw::set_without_clear(
        drop_effect_fmt.get(),
        &preferred_drop_effect_copy_bytes(),
    )
    .map_err(|err| {
        ShellError::Clipboard(format!("failed to write Preferred DropEffect data: {err}"))
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::mem::{offset_of, size_of};
    use std::os::windows::ffi::OsStringExt;
    use std::path::Path;

    use windows::Win32::UI::Shell::DROPFILES;

    use super::*;

    fn decode_wide_units(bytes: &[u8]) -> Vec<u16> {
        assert_eq!(bytes.len() % 2, 0, "UTF-16 byte length must be even");
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect()
    }

    #[test]
    fn dropfiles_header_matches_win32_layout() {
        assert_eq!(size_of::<DROPFILES>(), DROPFILES_HEADER_SIZE);
        assert_eq!(offset_of!(DROPFILES, pFiles), 0);
        assert_eq!(offset_of!(DROPFILES, pt), 4);
        assert_eq!(offset_of!(DROPFILES, fNC), 12);
        assert_eq!(offset_of!(DROPFILES, fWide), 16);
    }

    #[test]
    fn dropfiles_builder_encodes_spaces_and_non_ascii_with_double_nul() {
        let path = Path::new(r"C:\Users\Sam\Videos\fn8\Café Game\clip 日本語 2026-12-04.mp4");
        let buf = build_dropfiles_buffer(&[path]).expect("valid path");

        // Verify DROPFILES header fields.
        assert!(buf.len() > DROPFILES_HEADER_SIZE);
        let p_files = u32::from_le_bytes(buf[0..4].try_into().unwrap()) as usize;
        let pt_x = i32::from_le_bytes(buf[4..8].try_into().unwrap());
        let pt_y = i32::from_le_bytes(buf[8..12].try_into().unwrap());
        let f_nc = i32::from_le_bytes(buf[12..16].try_into().unwrap());
        let f_wide = i32::from_le_bytes(buf[16..20].try_into().unwrap());

        assert_eq!(p_files, DROPFILES_HEADER_SIZE);
        assert_eq!(pt_x, 0);
        assert_eq!(pt_y, 0);
        assert_eq!(f_nc, 0);
        assert_eq!(f_wide, 1);

        // Verify payload at offset pFiles ends with double NUL (two u16 zeroes).
        let units = decode_wide_units(&buf[p_files..]);
        assert!(units.len() >= 3);
        assert_eq!(units[units.len() - 2], 0);
        assert_eq!(units[units.len() - 1], 0);
        assert_ne!(units[units.len() - 3], 0);

        let decoded = OsString::from_wide(&units[..units.len() - 2]);
        assert_eq!(decoded, path.as_os_str());
    }

    #[test]
    fn dropfiles_builder_handles_multiple_paths() {
        let p1 = Path::new(r"C:\clips\first clip.mp4");
        let p2 = Path::new(r"D:\Été\second clip.mp4");
        let buf = build_dropfiles_buffer(&[p1, p2]).expect("valid paths");

        let p_files = u32::from_le_bytes(buf[0..4].try_into().unwrap()) as usize;
        assert_eq!(p_files, DROPFILES_HEADER_SIZE);

        let units = decode_wide_units(&buf[p_files..]);
        assert_eq!(&units[units.len() - 2..], &[0, 0]);

        let parts: Vec<OsString> = units[..units.len() - 2]
            .split(|&u| u == 0)
            .map(OsString::from_wide)
            .collect();
        assert_eq!(
            parts,
            vec![p1.as_os_str().to_os_string(), p2.as_os_str().to_os_string()]
        );
    }

    #[test]
    fn dropfiles_builder_rejects_empty_and_interior_nul() {
        assert!(matches!(
            build_dropfiles_buffer(&[]),
            Err(ShellError::InvalidPath(_))
        ));
        assert!(matches!(
            build_dropfiles_buffer(&[Path::new("")]),
            Err(ShellError::InvalidPath(_))
        ));
        assert!(matches!(
            build_dropfiles_buffer(&[Path::new("C:\\bad\0path.mp4")]),
            Err(ShellError::InvalidPath(_))
        ));
    }

    #[test]
    fn preferred_drop_effect_is_copy_dword() {
        assert_eq!(PREFERRED_DROP_EFFECT_FORMAT, "Preferred DropEffect");
        assert_eq!(preferred_drop_effect_copy_bytes(), [1, 0, 0, 0]);
    }
}
