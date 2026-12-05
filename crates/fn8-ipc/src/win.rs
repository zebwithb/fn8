//! Windows security for the pipe: only the current user can open it.

use std::{
    ffi::c_void,
    io,
    os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
};

use interprocess::os::windows::security_descriptor::{
    AsSecurityDescriptorExt, BorrowedSecurityDescriptor, SecurityDescriptor,
};
use windows::{
    Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::{PCWSTR, PWSTR},
};

struct LocalFreeGuard(*mut c_void);

impl Drop for LocalFreeGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by a Win32 API that transfers LocalAlloc ownership.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0)));
            }
        }
    }
}

/// Returns the current Windows user's SID string (e.g. `"S-1-5-21-..."`).
fn current_user_sid_string() -> io::Result<String> {
    let mut raw_token = HANDLE::default();
    // SAFETY: `GetCurrentProcess()` returns a pseudo-handle; `raw_token` is initialized on success
    // and immediately wrapped in `OwnedHandle` so it is always closed.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw_token) }
        .map_err(io::Error::from)?;
    // SAFETY: `OpenProcessToken` succeeded and returned an owned valid token handle.
    let token = unsafe { OwnedHandle::from_raw_handle(raw_token.0) };

    let mut needed = 0u32;
    // SAFETY: Querying required buffer size with `None` buffer and `0` length is valid.
    let size_res = unsafe {
        GetTokenInformation(
            HANDLE(token.as_handle().as_raw_handle()),
            TokenUser,
            None,
            0,
            &mut needed,
        )
    };
    if let Err(err) = size_res
        && err.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult()
    {
        return Err(err.into());
    }
    if needed < std::mem::size_of::<TOKEN_USER>() as u32 {
        return Err(io::Error::other(
            "GetTokenInformation returned too-small size",
        ));
    }

    // Use u64-aligned storage so casting to `*const TOKEN_USER` satisfies pointer alignment.
    let word_len = (needed as usize).div_ceil(std::mem::size_of::<u64>());
    let mut buf = vec![0u64; word_len];
    // SAFETY: `buf` is at least `needed` bytes and 8-byte aligned; `token` is a valid open handle.
    unsafe {
        GetTokenInformation(
            HANDLE(token.as_handle().as_raw_handle()),
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
    }
    .map_err(io::Error::from)?;

    // SAFETY: `GetTokenInformation(TokenUser)` initializes a `TOKEN_USER` at the start of `buf`.
    let token_user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };

    let mut sid_pwstr = PWSTR::null();
    // SAFETY: `token_user.User.Sid` points into `buf`, which stays alive for this call.
    unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pwstr) }
        .map_err(io::Error::from)?;
    let _sid_guard = LocalFreeGuard(sid_pwstr.0.cast());

    // SAFETY: `ConvertSidToStringSidW` produces a valid NUL-terminated UTF-16 string.
    unsafe { sid_pwstr.to_string() }.map_err(io::Error::other)
}

/// The SDDL text of the pipe DACL: protected (`D:P`), one Allow Generic-All ACE for the
/// current user's SID. No Everyone, Anonymous or other ACEs.
fn current_user_only_sddl() -> io::Result<String> {
    Ok(format!("D:P(A;;GA;;;{})", current_user_sid_string()?))
}

/// Builds a Windows [`SecurityDescriptor`] granting full access exclusively to the current user.
pub(crate) fn current_user_only_sd() -> io::Result<SecurityDescriptor> {
    let sddl_utf16: Vec<u16> = current_user_only_sddl()?
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut sd_ptr = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `sddl_utf16` is NUL-terminated UTF-16; `sd_ptr` is freed by `LocalFreeGuard`.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl_utf16.as_ptr()),
            SDDL_REVISION_1,
            &mut sd_ptr,
            None,
        )
    }
    .map_err(io::Error::from)?;
    let _sd_guard = LocalFreeGuard(sd_ptr.0);

    // SAFETY: `sd_ptr.0` is a valid self-relative security descriptor from SDDL conversion, and
    // `to_owned_sd()` deep-clones its ACL/control bits before `_sd_guard` frees `sd_ptr.0`.
    unsafe { BorrowedSecurityDescriptor::from_ptr(sd_ptr.0.cast_const()) }.to_owned_sd()
}

#[cfg(test)]
mod tests {
    use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows::Win32::Security::{DACL_SECURITY_INFORMATION, PSID};

    use super::*;

    /// The SID string of a trustee in SDDL text. SDDL writes some accounts as an alias (the
    /// built-in Administrator is `LA`), so compare SIDs, not text.
    fn canonical_sid(trustee: &str) -> String {
        let wide: Vec<u16> = trustee.encode_utf16().chain(std::iter::once(0)).collect();
        let mut sid = PSID::default();
        // SAFETY: `wide` is NUL-terminated and lives for the call; `sid` is a valid out pointer.
        unsafe { ConvertStringSidToSidW(PCWSTR(wide.as_ptr()), &mut sid) }.unwrap();
        let _sid_guard = LocalFreeGuard(sid.0);
        let mut text = PWSTR::null();
        // SAFETY: `sid` is a valid SID from `ConvertStringSidToSidW`; `text` is a valid out pointer.
        unsafe { ConvertSidToStringSidW(sid, &mut text) }.unwrap();
        let _text_guard = LocalFreeGuard(text.0.cast());
        // SAFETY: `ConvertSidToStringSidW` produces a valid NUL-terminated UTF-16 string.
        unsafe { text.to_string() }.unwrap()
    }

    #[test]
    fn pipe_dacl_grants_only_current_user() {
        let sid = current_user_sid_string().unwrap();
        assert!(sid.starts_with("S-1-5-"), "{sid}");
        let sd = current_user_only_sd().unwrap();
        let dacl = sd
            .serialize(DACL_SECURITY_INFORMATION.0, |s| s.to_string_lossy())
            .unwrap();
        let trustee = dacl
            .strip_prefix("D:P(A;;GA;;;")
            .and_then(|rest| rest.strip_suffix(')'))
            .unwrap_or_else(|| panic!("not one Allow Generic-All ACE: {dacl}"));
        assert_eq!(canonical_sid(trustee), sid, "{dacl}");
    }
}
