//! SHA-256 of a file through Windows CNG (`bcrypt.dll`), which uses the SHA instructions of
//! the CPU.

use std::io::{self, Read};
use std::path::Path;

use windows::Win32::Foundation::NTSTATUS;
use windows::Win32::Security::Cryptography::{
    BCRYPT_HASH_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptCreateHash, BCryptDestroyHash,
    BCryptFinishHash, BCryptHashData,
};

/// Read size for each hash step.
const CHUNK: usize = 1 << 20;

/// One running SHA-256, for data that arrives in parts (a download).
pub struct Hasher(BCRYPT_HASH_HANDLE);

impl Hasher {
    /// A new hash of no bytes.
    pub fn new() -> io::Result<Hasher> {
        let mut handle = BCRYPT_HASH_HANDLE::default();
        // SAFETY: `handle` is a valid out pointer. The SHA-256 pseudo handle needs no
        // algorithm provider and no hash object buffer (Windows 10 and later).
        check(unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut handle, None, None, 0) })?;
        Ok(Hasher(handle))
    }

    /// Adds `data` to the hash.
    pub fn update(&mut self, data: &[u8]) -> io::Result<()> {
        // SAFETY: `self.0` is a live hash handle and `data` is a valid slice for the call.
        check(unsafe { BCryptHashData(self.0, data, 0) })
    }

    /// The digest of all added bytes.
    pub fn finish(self) -> io::Result<[u8; 32]> {
        let mut digest = [0u8; 32];
        // SAFETY: `self.0` is a live hash handle and `digest` has the SHA-256 length.
        check(unsafe { BCryptFinishHash(self.0, &mut digest, 0) })?;
        Ok(digest)
    }

    /// The digest of all added bytes as 64 lowercase hex digits.
    pub fn finish_hex(self) -> io::Result<String> {
        Ok(hex(&self.finish()?))
    }
}

impl Drop for Hasher {
    fn drop(&mut self) {
        // SAFETY: `self.0` came from `BCryptCreateHash` and is destroyed once, here.
        let _ = unsafe { BCryptDestroyHash(self.0) };
    }
}

fn check(status: NTSTATUS) -> io::Result<()> {
    if status.is_ok() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "SHA-256 failed: NTSTATUS 0x{:08X}",
            status.0
        )))
    }
}

/// The SHA-256 of `data` as 64 lowercase hex digits.
pub fn hex_of_bytes(data: &[u8]) -> io::Result<String> {
    let mut hasher = Hasher::new()?;
    hasher.update(data)?;
    Ok(hex(&hasher.finish()?))
}

/// The SHA-256 of the file at `path` as 64 lowercase hex digits, and its size in bytes.
pub fn hex_of_file(path: &Path) -> io::Result<(String, u64)> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Hasher::new()?;
    let mut buffer = vec![0u8; CHUNK];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read])?;
        size += read as u64;
    }
    Ok((hex(&hasher.finish()?), size))
}

fn hex(digest: &[u8]) -> String {
    crate::sign::hex(digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vectors() {
        assert_eq!(
            hex_of_bytes(b"").unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_of_bytes(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_file_over_several_chunks_hashes_like_its_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let data: Vec<u8> = (0..CHUNK * 2 + 17).map(|i| (i % 251) as u8).collect();
        let path = dir.path().join("data.bin");
        std::fs::write(&path, &data).unwrap();
        assert_eq!(
            hex_of_file(&path).unwrap(),
            (hex_of_bytes(&data).unwrap(), data.len() as u64)
        );
    }
}
