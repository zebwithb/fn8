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
    /// Failed to send a clip to the recycler, or to bring it back.
    #[error("recycle error: {0}")]
    Recycle(String),
    /// Failed to start a drag operation.
    #[error("drag error: {0}")]
    Drag(String),
    /// The clip library index failed.
    #[error("library error: {0}")]
    Library(#[from] fn8_library::LibraryError),
    /// Failed to put files on the clipboard.
    #[error("clipboard error: {0}")]
    Clipboard(String),
    /// The recorder (`fn8.exe`) does not run, so it cannot take the request.
    #[error("the recorder is not running")]
    RecorderNotRunning,
    /// The pipe to the recorder failed.
    #[error("recorder connection error: {0}")]
    Ipc(#[from] fn8_ipc::IpcError),
    /// This build cannot export clips yet. Work package WP-X1 adds the export.
    #[error("export is not available in this build")]
    ExportUnavailable,
    /// A Windows call failed.
    #[error("Windows error: {0}")]
    Windows(#[from] windows::core::Error),
}
