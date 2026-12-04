//! Windows autostart via the per-user `HKCU\...\Run` registry key.

use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegGetValueW,
    RegOpenKeyExW, RegSetValueExW,
};
use windows::core::PCWSTR;

use crate::error::ShellError;

/// Registry subkey under `HKEY_CURRENT_USER` for per-user startup applications.
pub const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Registry value name under [`RUN_SUBKEY`] for fn8.
pub const RUN_VALUE_NAME: &str = "fn8";

/// Formats an executable path as a quoted Windows `Run` registry value: `"<exe path>"`.
pub fn format_run_value(exe: &Path) -> Result<String, ShellError> {
    let raw = exe
        .to_str()
        .ok_or_else(|| ShellError::InvalidPath("executable path is not valid UTF-8".into()))?;

    if raw.is_empty() {
        return Err(ShellError::InvalidPath(
            "executable path must not be empty".into(),
        ));
    }
    if raw.contains('\0') {
        return Err(ShellError::InvalidPath(
            "executable path must not contain a NUL character".into(),
        ));
    }
    if raw.contains('"') {
        return Err(ShellError::InvalidPath(
            "executable path must not contain double quotes".into(),
        ));
    }
    if raw.contains('\r') || raw.contains('\n') {
        return Err(ShellError::InvalidPath(
            "executable path must not contain newline characters".into(),
        ));
    }

    Ok(format!("\"{raw}\""))
}

/// Enables or disables starting fn8 with Windows by writing or deleting the
/// `fn8` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub fn set_start_with_windows(enabled: bool, exe: &Path) -> Result<(), ShellError> {
    if enabled {
        let value = format_run_value(exe)?;
        write_hkcu_string(RUN_SUBKEY, RUN_VALUE_NAME, &value)
    } else {
        delete_hkcu_value(RUN_SUBKEY, RUN_VALUE_NAME)
    }
}

/// Returns `true` if the `fn8` value currently exists under the per-user `Run` key.
pub fn is_start_with_windows_enabled() -> Result<bool, ShellError> {
    Ok(read_hkcu_string(RUN_SUBKEY, RUN_VALUE_NAME)?.is_some())
}

/// RAII guard that closes an opened Windows registry key handle on drop.
struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: `self.0` is an owned `HKEY` opened by `RegCreateKeyExW` or `RegOpenKeyExW`
            // and is closed exactly once here.
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }
}

fn to_wide_nul(text: &str) -> Result<Vec<u16>, ShellError> {
    if text.contains('\0') {
        return Err(ShellError::Registry(
            "registry string must not contain an interior NUL character".into(),
        ));
    }
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    Ok(wide)
}

fn win32_err(action: &str, status: WIN32_ERROR) -> ShellError {
    ShellError::Registry(format!("{action} failed with Win32 error {}", status.0))
}

/// Writes a `REG_SZ` string value under `HKCU\<subkey>`. Creates the subkey if missing.
pub fn write_hkcu_string(subkey: &str, name: &str, value: &str) -> Result<(), ShellError> {
    let subkey_w = to_wide_nul(subkey)?;
    let name_w = to_wide_nul(name)?;
    let value_w = to_wide_nul(value)?;

    let mut hkey = HKEY::default();
    // SAFETY: `subkey_w` is NUL-terminated UTF-16 and `hkey` is a valid out-pointer.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(win32_err("RegCreateKeyExW", status));
    }
    let key = RegKeyGuard(hkey);

    let mut bytes = Vec::with_capacity(value_w.len() * 2);
    for unit in value_w {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }

    // SAFETY: `key.0` is a valid open `HKEY`, `name_w` is NUL-terminated UTF-16, and
    // `bytes` contains the NUL-terminated UTF-16LE `REG_SZ` payload.
    let status =
        unsafe { RegSetValueExW(key.0, PCWSTR(name_w.as_ptr()), None, REG_SZ, Some(&bytes)) };
    if status != ERROR_SUCCESS {
        return Err(win32_err("RegSetValueExW", status));
    }
    Ok(())
}

/// Reads a `REG_SZ` string value under `HKCU\<subkey>`. Returns `Ok(None)` if the key or value
/// does not exist.
pub fn read_hkcu_string(subkey: &str, name: &str) -> Result<Option<String>, ShellError> {
    let subkey_w = to_wide_nul(subkey)?;
    let name_w = to_wide_nul(name)?;

    let mut hkey = HKEY::default();
    // SAFETY: `subkey_w` is NUL-terminated UTF-16 and `hkey` is a valid out-pointer.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            None,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(win32_err("RegOpenKeyExW", status));
    }
    let key = RegKeyGuard(hkey);

    let mut byte_len: u32 = 0;
    // SAFETY: `key.0` is valid, `name_w` is NUL-terminated UTF-16, and passing `None` for the
    // buffer queries the required byte length into `byte_len`.
    let status = unsafe {
        RegGetValueW(
            key.0,
            None,
            PCWSTR(name_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut byte_len),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(win32_err("RegGetValueW (size query)", status));
    }

    if byte_len == 0 {
        return Ok(Some(String::new()));
    }

    let mut wide_buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let mut read_bytes = (wide_buf.len() * 2) as u32;
    // SAFETY: `wide_buf` has capacity for `read_bytes` bytes and is 2-byte aligned for UTF-16.
    let status = unsafe {
        RegGetValueW(
            key.0,
            None,
            PCWSTR(name_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(wide_buf.as_mut_ptr().cast::<c_void>()),
            Some(&mut read_bytes),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(win32_err("RegGetValueW", status));
    }

    let unit_len = (read_bytes as usize) / 2;
    let slice = &wide_buf[..unit_len.min(wide_buf.len())];
    let trimmed = slice
        .iter()
        .position(|&u| u == 0)
        .map_or(slice, |nul| &slice[..nul]);

    String::from_utf16(trimmed)
        .map(Some)
        .map_err(|err| ShellError::Registry(format!("registry value is not valid UTF-16: {err}")))
}

/// Deletes a named value under `HKCU\<subkey>`. Succeeds if the key or value does not exist.
pub fn delete_hkcu_value(subkey: &str, name: &str) -> Result<(), ShellError> {
    let subkey_w = to_wide_nul(subkey)?;
    let name_w = to_wide_nul(name)?;

    let mut hkey = HKEY::default();
    // SAFETY: `subkey_w` is NUL-terminated UTF-16 and `hkey` is a valid out-pointer.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            None,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    if status != ERROR_SUCCESS {
        return Err(win32_err("RegOpenKeyExW", status));
    }
    let key = RegKeyGuard(hkey);

    // SAFETY: `key.0` is a valid open `HKEY` and `name_w` is NUL-terminated UTF-16.
    let status = unsafe { RegDeleteValueW(key.0, PCWSTR(name_w.as_ptr())) };
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_SUCCESS {
        return Ok(());
    }
    Err(win32_err("RegDeleteValueW", status))
}

/// Deletes an empty subkey directly under `HKCU`. Succeeds if the key does not exist.
pub fn delete_hkcu_key(subkey: &str) -> Result<(), ShellError> {
    let subkey_w = to_wide_nul(subkey)?;
    // SAFETY: `subkey_w` is NUL-terminated UTF-16.
    let status = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(subkey_w.as_ptr())) };
    if status == ERROR_FILE_NOT_FOUND || status == ERROR_SUCCESS {
        return Ok(());
    }
    Err(win32_err("RegDeleteKeyW", status))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// Dedicated test registry key permitted by `docs/workplan/COMMON.md` section 2.4.
    const TEST_SUBKEY: &str = r"Software\fn8-test";

    struct TestKeyGuard;

    impl Drop for TestKeyGuard {
        fn drop(&mut self) {
            let _ = delete_hkcu_value(TEST_SUBKEY, RUN_VALUE_NAME);
            let _ = delete_hkcu_key(TEST_SUBKEY);
        }
    }

    #[test]
    fn format_run_value_quotes_paths_including_spaces() {
        let simple = format_run_value(Path::new(r"C:\fn8\fn8.exe")).unwrap();
        assert_eq!(simple, r#""C:\fn8\fn8.exe""#);

        let with_spaces =
            format_run_value(Path::new(r"C:\Program Files\fn8 Recorder\fn8.exe")).unwrap();
        assert_eq!(with_spaces, r#""C:\Program Files\fn8 Recorder\fn8.exe""#);
        assert!(with_spaces.starts_with('"'));
        assert!(with_spaces.ends_with('"'));

        let non_ascii = format_run_value(Path::new(r"C:\Users\Élodie\fn8\fn8.exe")).unwrap();
        assert_eq!(non_ascii, r#""C:\Users\Élodie\fn8\fn8.exe""#);
    }

    #[test]
    fn format_run_value_rejects_invalid_paths() {
        assert!(matches!(
            format_run_value(Path::new("")),
            Err(ShellError::InvalidPath(_))
        ));
        assert!(matches!(
            format_run_value(Path::new(r#"C:\Program Files\"fn8"\fn8.exe"#)),
            Err(ShellError::InvalidPath(_))
        ));
        assert!(matches!(
            format_run_value(Path::new("C:\\fn8\0.exe")),
            Err(ShellError::InvalidPath(_))
        ));
        assert!(matches!(
            format_run_value(Path::new("C:\\fn8\n.exe")),
            Err(ShellError::InvalidPath(_))
        ));
    }

    #[test]
    fn registry_helper_write_read_delete_under_fn8_test() {
        let _guard = TestKeyGuard;

        // Ensure clean starting state.
        delete_hkcu_value(TEST_SUBKEY, RUN_VALUE_NAME).unwrap();
        delete_hkcu_key(TEST_SUBKEY).unwrap();
        assert_eq!(read_hkcu_string(TEST_SUBKEY, RUN_VALUE_NAME).unwrap(), None);

        // Write formatted Run value with spaces and read it back.
        let value = format_run_value(Path::new(r"C:\Program Files\fn8\fn8.exe")).unwrap();
        write_hkcu_string(TEST_SUBKEY, RUN_VALUE_NAME, &value).unwrap();
        assert_eq!(
            read_hkcu_string(TEST_SUBKEY, RUN_VALUE_NAME).unwrap(),
            Some(value)
        );

        // Overwrite with non-ASCII path and verify update.
        let updated = format_run_value(Path::new(r"C:\Users\Café\fn8\fn8.exe")).unwrap();
        write_hkcu_string(TEST_SUBKEY, RUN_VALUE_NAME, &updated).unwrap();
        assert_eq!(
            read_hkcu_string(TEST_SUBKEY, RUN_VALUE_NAME).unwrap(),
            Some(updated)
        );

        // Delete value (and verify idempotency), then delete the test key itself.
        delete_hkcu_value(TEST_SUBKEY, RUN_VALUE_NAME).unwrap();
        assert_eq!(read_hkcu_string(TEST_SUBKEY, RUN_VALUE_NAME).unwrap(), None);
        delete_hkcu_value(TEST_SUBKEY, RUN_VALUE_NAME).unwrap();

        delete_hkcu_key(TEST_SUBKEY).unwrap();
        delete_hkcu_key(TEST_SUBKEY).unwrap();
        assert_eq!(read_hkcu_string(TEST_SUBKEY, RUN_VALUE_NAME).unwrap(), None);
    }
}
