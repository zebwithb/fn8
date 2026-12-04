//! Live Windows security checks for the `fn8-ipc` named pipe.
//!
//! Run with: `cargo test -p fn8-ipc --test live_security -- --ignored`

#![cfg(windows)]

use std::{
    ffi::c_void,
    io,
    os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle},
    sync::mpsc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use fn8_ipc::{Client, Server, pipe_name};
use windows::{
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, GENERIC_READ, GENERIC_WRITE, HANDLE,
            HLOCAL, LocalFree,
        },
        Security::{
            Authorization::{
                ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
                GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
            },
            CreateRestrictedToken, DACL_SECURITY_INFORMATION, DISABLE_MAX_PRIVILEGE,
            GetTokenInformation, ImpersonateLoggedOnUser, PSECURITY_DESCRIPTOR, RevertToSelf,
            SID_AND_ATTRIBUTES, TOKEN_DUPLICATE, TOKEN_QUERY, TOKEN_USER, TokenUser,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::{PCWSTR, PWSTR},
};

const WATCHDOG: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

struct LocalFreeGuard(*mut c_void);

impl Drop for LocalFreeGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by a Win32 API that transfers `LocalAlloc` ownership.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0)));
            }
        }
    }
}

struct RevertGuard;

impl Drop for RevertGuard {
    fn drop(&mut self) {
        // SAFETY: Always safe to revert impersonation on the current thread.
        let _ = unsafe { RevertToSelf() };
    }
}

fn to_wide_nul(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn unique_pipe_name() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{}-live-sec-{}-{nanos}", pipe_name(), std::process::id())
}

/// Reads the current process token's `TokenUser` buffer (8-byte aligned) and its SID string.
fn current_user_token_and_sid() -> io::Result<(OwnedHandle, Vec<u64>, String)> {
    let mut raw_token = HANDLE::default();
    // SAFETY: `GetCurrentProcess()` returns a valid pseudo-handle; `raw_token` is initialized on
    // success and wrapped in `OwnedHandle` so it is always closed.
    unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_DUPLICATE | TOKEN_QUERY,
            &mut raw_token,
        )
    }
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
    let word_len = (needed as usize).div_ceil(std::mem::size_of::<u64>());
    let mut buf = vec![0u64; word_len];
    // SAFETY: `buf` is at least `needed` bytes and 8-byte aligned; `token` is a valid handle.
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
    // SAFETY: `token_user.User.Sid` points into `buf`, which remains alive across this call.
    unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pwstr) }
        .map_err(io::Error::from)?;
    let _sid_guard = LocalFreeGuard(sid_pwstr.0.cast());
    // SAFETY: `ConvertSidToStringSidW` produces a valid NUL-terminated UTF-16 string.
    let sid_str = unsafe { sid_pwstr.to_string() }.map_err(io::Error::other)?;

    Ok((token, buf, sid_str))
}

/// Reads the live DACL SDDL of `\\.\pipe\<name>` via `GetNamedSecurityInfoW`.
fn read_live_pipe_dacl_sddl(pipe_path: &str) -> io::Result<String> {
    let wide = to_wide_nul(pipe_path);
    let mut sd_ptr = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `wide` is NUL-terminated UTF-16; `sd_ptr` is freed by `LocalFreeGuard` on success.
    let err = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(wide.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            &mut sd_ptr,
        )
    };
    err.ok().map_err(io::Error::from)?;
    let _sd_guard = LocalFreeGuard(sd_ptr.0);

    let mut sddl_pwstr = PWSTR::null();
    // SAFETY: `sd_ptr` is a valid security descriptor returned by `GetNamedSecurityInfoW`;
    // `sddl_pwstr` is freed by `LocalFreeGuard`.
    unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd_ptr,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut sddl_pwstr,
            None,
        )
    }
    .map_err(io::Error::from)?;
    let _sddl_guard = LocalFreeGuard(sddl_pwstr.0.cast());

    // SAFETY: `ConvertSecurityDescriptorToStringSecurityDescriptorW` produces a NUL-terminated
    // UTF-16 string.
    unsafe { sddl_pwstr.to_string() }.map_err(io::Error::other)
}

/// On a dedicated thread, impersonates a restricted token whose user SID is deny-only and tries
/// to open `pipe_path` with `CreateFileW`. Returns `Ok(())` when the open fails with
/// `ERROR_ACCESS_DENIED`, or an error describing why it did not.
fn open_as_restricted_token(pipe_path: String) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let handle = thread::Builder::new()
        .name("fn8-ipc-restricted-client".to_owned())
        .spawn(move || {
            let res = (|| -> Result<(), String> {
                let (token, token_user_buf, _sid_str) =
                    current_user_token_and_sid().map_err(|e| format!("read token failed: {e}"))?;
                // SAFETY: `token_user_buf` holds the `TOKEN_USER` structure returned by
                // `GetTokenInformation` and stays alive through `CreateRestrictedToken`.
                let token_user = unsafe { &*(token_user_buf.as_ptr().cast::<TOKEN_USER>()) };
                let deny_only = [SID_AND_ATTRIBUTES {
                    Sid: token_user.User.Sid,
                    Attributes: 0,
                }];

                let mut restricted_raw = HANDLE::default();
                // SAFETY: `token` is a valid process token with `TOKEN_DUPLICATE`, `deny_only`
                // references a live SID in `token_user_buf`, and `restricted_raw` is wrapped in
                // `OwnedHandle` on success.
                unsafe {
                    CreateRestrictedToken(
                        HANDLE(token.as_handle().as_raw_handle()),
                        DISABLE_MAX_PRIVILEGE,
                        Some(&deny_only),
                        None,
                        None,
                        &mut restricted_raw,
                    )
                }
                .map_err(|e| format!("CreateRestrictedToken failed: {e}"))?;
                // SAFETY: `CreateRestrictedToken` succeeded and returned an owned valid handle.
                let restricted = unsafe { OwnedHandle::from_raw_handle(restricted_raw.0) };

                // SAFETY: `restricted` is a valid primary token; `RevertGuard` guarantees
                // `RevertToSelf` runs before this thread does anything else or exits.
                unsafe {
                    ImpersonateLoggedOnUser(HANDLE(restricted.as_handle().as_raw_handle()))
                }
                .map_err(|e| format!("ImpersonateLoggedOnUser failed: {e}"))?;
                let revert = RevertGuard;

                let wide = to_wide_nul(&pipe_path);
                // SAFETY: `wide` is NUL-terminated UTF-16. Any returned handle is closed at once.
                let open_res = unsafe {
                    CreateFileW(
                        PCWSTR(wide.as_ptr()),
                        (GENERIC_READ | GENERIC_WRITE).0,
                        FILE_SHARE_NONE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAGS_AND_ATTRIBUTES(0),
                        None,
                    )
                };
                drop(revert);

                match open_res {
                    Ok(raw_handle) => {
                        // SAFETY: `CreateFileW` succeeded and returned an owned valid handle.
                        let _owned = unsafe { OwnedHandle::from_raw_handle(raw_handle.0) };
                        Err(format!(
                            "restricted token unexpectedly opened pipe {pipe_path} (expected ERROR_ACCESS_DENIED)"
                        ))
                    }
                    Err(err) if err.code() == ERROR_ACCESS_DENIED.to_hresult() => Ok(()),
                    Err(err) => Err(format!(
                        "expected ERROR_ACCESS_DENIED opening {pipe_path}, got {err}"
                    )),
                }
            })();
            let _ = tx.send(res);
        })
        .map_err(|e| format!("spawn restricted client thread failed: {e}"))?;

    let result = rx
        .recv_timeout(WATCHDOG)
        .map_err(|_| format!("restricted client check timed out after {WATCHDOG:?}"))?;
    handle
        .join()
        .map_err(|_| "restricted client thread panicked".to_owned())?;
    result
}

#[test]
#[ignore = "live Windows pipe security check"]
fn live_pipe_denies_other_principal() {
    let name = unique_pipe_name();
    let pipe_path = format!(r"\\.\pipe\{name}");
    let (_, _, user_sid) = current_user_token_and_sid().expect("read current user SID");
    // `fn8-ipc` passes `D:P(A;;GA;;;<sid>)` when creating the pipe. The Windows Object Manager
    // maps `GA` (`GENERIC_ALL`) to `FA` (`FILE_ALL_ACCESS`) for file/pipe objects.
    let expected_sddl = format!("D:P(A;;FA;;;{user_sid})");

    let server = Server::bind_to(&name).expect("bind live IPC server");

    // Control: a normal client running as the current user connects cleanly.
    let client = Client::connect_to(&name, CONNECT_TIMEOUT).expect("normal client must connect");
    let conn = server.accept().expect("server must accept normal client");
    drop(client);
    drop(conn);

    // Other principal: a restricted token with the current user's SID marked deny-only
    // must receive ERROR_ACCESS_DENIED when opening the pipe.
    open_as_restricted_token(pipe_path.clone()).expect("restricted token must be denied");

    // Live DACL verification: query the kernel security descriptor of the listening pipe.
    let actual_sddl = read_live_pipe_dacl_sddl(&pipe_path).expect("read live pipe DACL");
    assert_eq!(
        actual_sddl, expected_sddl,
        "live pipe DACL mismatch for {pipe_path}"
    );
}
