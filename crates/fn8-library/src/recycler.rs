//! Safe file removal through a recoverable [`Recycler`].
//!
//! fn8 never deletes clip files permanently. Every removal goes through
//! [`Recycler`], which moves files to the OS Recycle Bin in production
//! ([`TrashRecycler`]) and to an isolated fake recycler in tests.

use std::io;
use std::path::Path;

/// Moves clip files to a recoverable trash location instead of deleting them permanently.
pub trait Recycler {
    /// Moves the file at `path` to the trash or Recycle Bin.
    fn recycle(&self, path: &Path) -> io::Result<()>;
}

/// Sends clip files to the operating system Recycle Bin using the `trash` crate.
#[derive(Clone, Copy, Debug, Default)]
pub struct TrashRecycler;

impl Recycler for TrashRecycler {
    fn recycle(&self, path: &Path) -> io::Result<()> {
        trash::delete(path).map_err(io::Error::other)
    }
}
