//! The release signature: an Ed25519 signature of the exact bytes of `manifest.json`, in
//! `manifest.sig` next to it.
//!
//! The updater trusts only the public keys in [`TRUSTED_KEYS`]. A package whose manifest has
//! no valid signature of one of these keys never installs, so a changed release, a taken-over
//! GitHub account or a changed download cannot install other code: the files must match the
//! SHA-256 values of the signed manifest.
//!
//! The private key stays on the PC of the integrator, in a file that only the user can read
//! ([`generate_key`]).

use std::fs::File;
use std::io::{self, Write};
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE, FILE_SHARE_NONE,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

/// The signature file next to `manifest.json`: 128 hex digits.
pub const SIGNATURE_FILE: &str = "manifest.sig";

/// The public keys (64 hex digits each) whose signature the updater accepts. A list, so a
/// new key can be added before the old one is removed. `fn8-update --keygen` prints the line
/// for a new key.
pub const TRUSTED_KEYS: &[&str] = &[
    // The fn8 release key of 2026-12-05.
    "a99c308ff6e651fc89e6816083fd9194720b56dec836a0f7bc745cc81b6fb3e2",
];

/// Debug builds only (tests): one more trusted public key, 64 hex digits. Release builds
/// ignore this variable.
pub const TEST_KEY_ENV: &str = "FN8_TEST_TRUSTED_KEY";

/// Why a signature is refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SignError {
    /// The signature file is not 128 hex digits.
    #[error("manifest.sig is not a signature")]
    Malformed,
    /// No trusted key signed these bytes.
    #[error("the signature is invalid: no trusted release key signed this manifest")]
    Invalid,
    /// This build has no trusted key.
    #[error("this build has no trusted release key")]
    NoTrustedKey,
}

/// The public keys that this build trusts: [`TRUSTED_KEYS`], in a debug build also
/// [`TEST_KEY_ENV`], and in unit tests the test key.
pub fn trusted_keys() -> Vec<VerifyingKey> {
    #[allow(unused_mut)]
    let mut keys: Vec<VerifyingKey> = TRUSTED_KEYS
        .iter()
        .filter_map(|text| parse_public_key(text))
        .collect();
    #[cfg(debug_assertions)]
    if let Some(key) = std::env::var(TEST_KEY_ENV)
        .ok()
        .and_then(|text| parse_public_key(&text))
    {
        keys.push(key);
    }
    #[cfg(test)]
    keys.push(tests::test_key().verifying_key());
    keys
}

/// True if `key` is one of the [`trusted_keys`].
pub fn is_trusted(key: &VerifyingKey) -> bool {
    trusted_keys().contains(key)
}

/// Parses a public key of 64 hex digits.
pub fn parse_public_key(text: &str) -> Option<VerifyingKey> {
    let bytes: [u8; 32] = decode_hex(text.trim())?;
    VerifyingKey::from_bytes(&bytes).ok()
}

/// The public key as 64 hex digits.
pub fn public_key_hex(key: &SigningKey) -> String {
    hex(key.verifying_key().as_bytes())
}

/// The signature of `message` as 128 hex digits, the content of [`SIGNATURE_FILE`].
pub fn sign(key: &SigningKey, message: &[u8]) -> String {
    hex(&key.sign(message).to_bytes())
}

/// Checks that one of the [`trusted_keys`] signed `message`. `signature` is the content of
/// [`SIGNATURE_FILE`].
pub fn verify(message: &[u8], signature: &[u8]) -> Result<(), SignError> {
    let text = std::str::from_utf8(signature).map_err(|_| SignError::Malformed)?;
    let bytes: [u8; 64] = decode_hex(text.trim()).ok_or(SignError::Malformed)?;
    let signature = Signature::from_bytes(&bytes);
    let keys = trusted_keys();
    if keys.is_empty() {
        return Err(SignError::NoTrustedKey);
    }
    if keys
        .iter()
        .any(|key| key.verify_strict(message, &signature).is_ok())
    {
        Ok(())
    } else {
        Err(SignError::Invalid)
    }
}

/// Makes a new key pair and writes the private key to `path`, a new file that only the
/// current user can read and write (a protected access list with one entry). Refuses an
/// existing file. Returns the public key as 64 hex digits.
pub fn generate_key(path: &Path) -> io::Result<String> {
    let mut seed = [0u8; 32];
    // SAFETY: `seed` is a valid buffer; the system random generator needs no handle.
    let status = unsafe { BCryptGenRandom(None, &mut seed, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if status.is_err() {
        return Err(io::Error::other(format!(
            "no random bytes: NTSTATUS 0x{:08X}",
            status.0
        )));
    }
    let key = SigningKey::from_bytes(&seed);
    seed.fill(0);
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = create_private_file(path)?;
    let mut text = hex(key.as_bytes());
    text.push('\n');
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    text.replace_range(.., &"0".repeat(text.len()));
    if let Err(e) = written {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(public_key_hex(&key))
}

/// Reads a private key file of [`generate_key`].
pub fn read_key(path: &Path) -> Result<SigningKey, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let seed: [u8; 32] = decode_hex(text.trim())
        .ok_or_else(|| format!("{} is not an fn8 release key", path.display()))?;
    Ok(SigningKey::from_bytes(&seed))
}

/// Creates `path` (it must not exist) with an access list that allows only the current user.
fn create_private_file(path: &Path) -> io::Result<File> {
    let sddl = HSTRING::from(format!("D:P(A;;FA;;;{})", current_user_sid()?));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `sddl` is a NUL-terminated string; the descriptor is freed below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }
    .map_err(io::Error::other)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: the path is NUL-terminated and `attributes` points to a valid descriptor for
    // the call.
    let handle = unsafe {
        CreateFileW(
            &HSTRING::from(path.as_os_str()),
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            Some(&attributes),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    };
    // SAFETY: frees the descriptor of `ConvertStringSecurityDescriptorToSecurityDescriptorW`
    // once.
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    let handle = handle.map_err(io::Error::other)?;
    // SAFETY: `handle` is an open file handle that nothing else owns; `File` closes it.
    Ok(unsafe { File::from_raw_handle(handle.0 as RawHandle) })
}

/// The SID of the user of this process, for example `S-1-5-21-…-1001`.
pub fn current_user_sid() -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: opens the token of this process for queries; it is closed below.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(io::Error::other)?;
    let result = token_user_sid(token);
    // SAFETY: closes the token handle of `OpenProcessToken` once.
    let _ = unsafe { CloseHandle(token) };
    result
}

fn token_user_sid(token: HANDLE) -> io::Result<String> {
    let mut len = 0u32;
    // SAFETY: asks only for the needed size; the call fails with that size in `len`.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut len) };
    // `u64` elements keep the buffer aligned for `TOKEN_USER`.
    let mut buffer = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buffer` holds at least `len` bytes and lives for the call.
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            len,
            &mut len,
        )
    }
    .map_err(io::Error::other)?;
    // SAFETY: the call above filled the buffer with a `TOKEN_USER`, and the buffer is aligned.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: the SID points into `buffer`, which lives for the call; `text` is freed below.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }.map_err(io::Error::other)?;
    // SAFETY: `text` is a NUL-terminated string from the call above.
    let sid = unsafe { text.to_string() }.map_err(io::Error::other);
    // SAFETY: frees the string of `ConvertSidToStringSidW` once.
    unsafe { LocalFree(Some(HLOCAL(text.0.cast()))) };
    sid
}

/// Lowercase hex digits of `bytes`.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        text.push(DIGITS[usize::from(b >> 4)] as char);
        text.push(DIGITS[usize::from(b & 15)] as char);
    }
    text
}

/// Decodes exactly `N` bytes of hex digits (either case).
pub fn decode_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let digits = text.as_bytes();
    if digits.len() != N * 2 {
        return None;
    }
    let value = |d: u8| (d as char).to_digit(16).map(|v| v as u8);
    let mut out = [0u8; N];
    for (byte, [high, low]) in out.iter_mut().zip(digits.as_chunks::<2>().0) {
        *byte = value(*high)? << 4 | value(*low)?;
    }
    Some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The key of the unit tests. Never in [`TRUSTED_KEYS`].
    pub(crate) fn test_key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    #[test]
    fn the_shipped_keys_parse() {
        for key in TRUSTED_KEYS {
            assert!(parse_public_key(key).is_some(), "{key}");
        }
        assert!(
            !TRUSTED_KEYS.contains(&public_key_hex(&test_key()).as_str()),
            "the test key must never be trusted in a release"
        );
    }

    #[test]
    fn a_signature_verifies_only_for_its_bytes_and_a_trusted_key() {
        let message = br#"{"version":"0.1.5"}"#;
        let signature = sign(&test_key(), message);
        assert_eq!(signature.len(), 128);
        assert_eq!(verify(message, signature.as_bytes()), Ok(()));
        // One byte more, or one byte changed.
        assert_eq!(
            verify(br#"{"version":"0.1.5"} "#, signature.as_bytes()),
            Err(SignError::Invalid)
        );
        assert_eq!(
            verify(br#"{"version":"0.1.6"}"#, signature.as_bytes()),
            Err(SignError::Invalid)
        );
        // Another key.
        let other = SigningKey::from_bytes(&[9u8; 32]);
        assert!(!is_trusted(&other.verifying_key()));
        assert_eq!(
            verify(message, sign(&other, message).as_bytes()),
            Err(SignError::Invalid)
        );
        assert_eq!(verify(message, b"abc"), Err(SignError::Malformed));
        assert_eq!(verify(message, b""), Err(SignError::Malformed));
    }

    #[test]
    fn hex_round_trips() {
        let bytes = [0u8, 1, 0x7f, 0x80, 0xfe, 0xff];
        assert_eq!(hex(&bytes), "00017f80feff");
        assert_eq!(decode_hex::<6>("00017F80FEFF"), Some(bytes));
        assert_eq!(decode_hex::<6>("00017f80feff0"), None);
        assert_eq!(decode_hex::<1>("g0"), None);
    }

    #[test]
    fn keygen_writes_a_user_only_key_file_that_signs() {
        use windows::Win32::Security::Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
            SE_FILE_OBJECT,
        };
        use windows::Win32::Security::DACL_SECURITY_INFORMATION;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keys").join("release.key");
        let public = generate_key(&path).unwrap();
        let key = read_key(&path).unwrap();
        assert_eq!(public, public_key_hex(&key));
        assert_eq!(parse_public_key(&public), Some(key.verifying_key()));
        // A second keygen never replaces a key.
        assert!(generate_key(&path).is_err());

        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: reads the access list of the test file; the descriptor is freed below.
        let error = unsafe {
            GetNamedSecurityInfoW(
                &HSTRING::from(path.as_os_str()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                None,
                None,
                &mut descriptor,
            )
        };
        assert!(error.is_ok(), "{error:?}");
        let mut text = PWSTR::null();
        // SAFETY: `descriptor` is valid; `text` is freed below.
        unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                None,
            )
        }
        .unwrap();
        // SAFETY: `text` is a NUL-terminated string of the call above.
        let sddl = unsafe { text.to_string() }.unwrap();
        // SAFETY: frees both buffers once.
        unsafe {
            LocalFree(Some(HLOCAL(text.0.cast())));
            LocalFree(Some(HLOCAL(descriptor.0)));
        }
        // Protected (no inherited entries), one entry: full access for this user. SDDL writes
        // some accounts as an alias (the built-in Administrator is `LA`), so compare SIDs.
        let trustee = sddl
            .strip_prefix("D:P(A;;FA;;;")
            .and_then(|rest| rest.strip_suffix(')'))
            .unwrap_or_else(|| panic!("not one Allow Full-Access entry: {sddl}"));
        assert_eq!(
            canonical_sid(trustee),
            current_user_sid().unwrap(),
            "{sddl}"
        );
    }

    /// The SID string of a trustee in SDDL text: an alias such as `LA`, or a SID string.
    fn canonical_sid(trustee: &str) -> String {
        use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
        use windows::Win32::Security::PSID;

        let mut sid = PSID::default();
        // SAFETY: the string is NUL-terminated and lives for the call; `sid` is freed below.
        unsafe { ConvertStringSidToSidW(&HSTRING::from(trustee), &mut sid) }.unwrap();
        let mut text = PWSTR::null();
        // SAFETY: `sid` is a valid SID of the call above; `text` is freed below.
        unsafe { ConvertSidToStringSidW(sid, &mut text) }.unwrap();
        // SAFETY: `text` is a NUL-terminated string of the call above.
        let canonical = unsafe { text.to_string() }.unwrap();
        // SAFETY: frees both buffers once.
        unsafe {
            LocalFree(Some(HLOCAL(text.0.cast())));
            LocalFree(Some(HLOCAL(sid.0)));
        }
        canonical
    }
}
