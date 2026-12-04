//! Error types for the `fn8-ui` backend and Tauri commands.

use thiserror::Error;

/// Error returned by [`crate::Backend`] operations.
#[derive(Debug, Error)]
pub enum BackendError {
    /// Requested clip was not found in the library.
    #[error("clip not found: {0}")]
    NotFound(String),
    /// Caller supplied an invalid argument.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// Failed to parse or update the TOML config.
    #[error("config error: {0}")]
    Config(String),
    /// Filesystem or operating system I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Failed to send a clip to the recycler.
    #[error("recycle error: {0}")]
    Recycle(String),
    /// Failed to start a drag operation.
    #[error("drag error: {0}")]
    Drag(String),
}
