//! Thin, read-only access to the registry. fn8 never writes the keys of a launcher.

use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    HKEY, KEY_READ, REG_SAM_FLAGS, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey,
    RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{PCWSTR, PWSTR};

pub use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
};

/// The longest key name that the registry allows, in UTF-16 units, plus the end mark.
const MAX_KEY_NAME: usize = 256;
/// The largest text value that fn8 reads, in bytes. Paths and names are far shorter.
const MAX_VALUE_BYTES: u32 = 64 * 1024;
/// The first buffer for a text value, in UTF-16 units: most paths and names fit.
const FIRST_VALUE_UNITS: usize = 512;

/// An open registry key, closed on drop.
pub struct Key(HKEY);

impl Key {
    /// Opens `path` below `root` for reading. `view` picks the 64-bit or the 32-bit view
    /// (`KEY_WOW64_64KEY`, `KEY_WOW64_32KEY`), or none. `None` if the key is missing.
    pub fn open(root: HKEY, path: &str, view: REG_SAM_FLAGS) -> Option<Key> {
        let wide = to_wide(path);
        let mut key = HKEY::default();
        // SAFETY: `wide` is a null-terminated UTF-16 string that outlives the call, and `key`
        // is a valid out pointer. `KEY_READ` gives no write access.
        let status =
            unsafe { RegOpenKeyExW(root, PCWSTR(wide.as_ptr()), None, KEY_READ | view, &mut key) };
        (status == ERROR_SUCCESS).then_some(Key(key))
    }

    /// Opens the subkey `name` with the same view.
    pub fn open_sub(&self, name: &str, view: REG_SAM_FLAGS) -> Option<Key> {
        Key::open(self.0, name, view)
    }

    /// The names of the subkeys.
    pub fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut buffer = [0u16; MAX_KEY_NAME];
        for index in 0u32.. {
            let mut len = buffer.len() as u32;
            // SAFETY: `buffer` has room for `len` UTF-16 units, and `len` is a valid in/out
            // pointer. The other out pointers are not used.
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    Some(PWSTR(buffer.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&buffer[..len as usize]));
        }
        names
    }

    /// The text value `name` (`REG_SZ` or `REG_EXPAND_SZ`, not expanded), or `None`. One
    /// registry call for a value that fits the first buffer.
    pub fn text(&self, name: &str) -> Option<String> {
        let wide = to_wide(name);
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
        let mut data = vec![0u16; FIRST_VALUE_UNITS];
        loop {
            let mut len = (data.len() * 2) as u32;
            // SAFETY: `data` has room for `len` bytes, `len` is a valid in/out pointer, and
            // `wide` is a null-terminated UTF-16 string.
            let status = unsafe {
                RegGetValueW(
                    self.0,
                    PCWSTR::null(),
                    PCWSTR(wide.as_ptr()),
                    flags,
                    None,
                    Some(data.as_mut_ptr().cast()),
                    Some(&mut len),
                )
            };
            if status == ERROR_MORE_DATA && len <= MAX_VALUE_BYTES && len as usize > data.len() * 2
            {
                data = vec![0u16; (len as usize).div_ceil(2)];
                continue;
            }
            if status != ERROR_SUCCESS {
                return None;
            }
            let units = &data[..(len as usize / 2).min(data.len())];
            let end = units
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(units.len());
            return Some(String::from_utf16_lossy(&units[..end]));
        }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: `self.0` was opened by `RegOpenKeyExW` and is closed only here.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// `text` as a null-terminated UTF-16 string.
pub fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
