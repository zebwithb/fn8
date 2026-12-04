use std::{
    ffi::c_void,
    io,
    os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
};

use interprocess::os::windows::security_descriptor::{
    BorrowedSecurityDescriptor, SecurityDescriptor,
};
use windows::{
    Win32::{
        Foundation::{
            ERROR_BROKEN_PIPE, ERROR_INSUFFICIENT_BUFFER, ERROR_PIPE_NOT_CONNECTED, HANDLE, HLOCAL,
            LocalFree,
        },
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        System::{
            Pipes::PeekNamedPipe,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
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
pub(crate) fn current_user_sid_string() -> io::Result<String> {
    let mut raw_token = HANDLE::default();
    // SAFETY: `GetCurrentProcess()` returns a pseudo-handle; `raw_token` is initialized on success
    // and immediately wrapped in `OwnedHandle` so it is always closed.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw_token) }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0))?;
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
        return Err(io::Error::from_raw_os_error(err.code().0));
    }
    if needed < std::mem::size_of::<TOKEN_USER>() as u32 {
        return Err(io::Error::other("GetTokenInformation returned too-small size"));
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
    .map_err(|e| io::Error::from_raw_os_error(e.code().0))?;

    // SAFETY: `GetTokenInformation(TokenUser)` initializes a `TOKEN_USER` at the start of `buf`.
    let token_user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };

    let mut sid_pwstr = PWSTR::null();
    // SAFETY: `token_user.User.Sid` points into `buf`, which stays alive for this call.
    unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pwstr) }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0))?;
    let _sid_guard = LocalFreeGuard(sid_pwstr.0.cast());

    // SAFETY: `ConvertSidToStringSidW` produces a valid NUL-terminated UTF-16 string.
    unsafe { sid_pwstr.to_string() }.map_err(io::Error::other)
}

/// Builds a Windows [`SecurityDescriptor`] granting full access exclusively to the current user.
pub(crate) fn current_user_only_sd() -> io::Result<SecurityDescriptor> {
    let sid = current_user_sid_string()?;
    // Protected DACL (`D:P`) with a single Allow Generic-All ACE for the current user's SID.
    // No Everyone, Anonymous, or other user ACEs are present.
    let sddl = format!("D:P(A;;GA;;;{sid})\0");
    let sddl_utf16: Vec<u16> = sddl.encode_utf16().collect();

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
    .map_err(|e| io::Error::from_raw_os_error(e.code().0))?;
    let _sd_guard = LocalFreeGuard(sd_ptr.0);

    // SAFETY: `sd_ptr.0` is a valid self-relative security descriptor from SDDL conversion, and
    // `to_owned_sd()` deep-clones its ACL/control bits before `_sd_guard` frees `sd_ptr.0`.
    unsafe { BorrowedSecurityDescriptor::from_ptr(sd_ptr.0.cast_const()) }.to_owned_sd()
}

/// Peeks a named pipe without blocking.
///
/// Returns `Ok(Some(bytes_avail))` if open (`0` means no bytes yet), or `Ok(None)` if the peer
/// closed the pipe.
pub(crate) fn peek_pipe_avail(stream: &interprocess::local_socket::Stream) -> io::Result<Option<u32>> {
    let interprocess::local_socket::Stream::NamedPipe(pipe) = stream;
    let handle = HANDLE(pipe.as_handle().as_raw_handle());
    let mut avail = 0u32;
    // SAFETY: `handle` is a valid open named-pipe handle and `avail` is a valid out-pointer.
    let res = unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut avail), None) };
    match res {
        Ok(()) => Ok(Some(avail)),
        Err(e) => {
            let code = e.code();
            if code == ERROR_BROKEN_PIPE.to_hresult()
                || code == ERROR_PIPE_NOT_CONNECTED.to_hresult()
            {
                Ok(None)
            } else {
                Err(io::Error::from_raw_os_error(code.0))
            }
        }
    }
}
