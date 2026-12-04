//! Error types for `fn8-shell`.

/// Errors returned by desktop shell operations.
#[derive(Debug, thiserror::Error)]
pub enum ShellError {
    /// Invalid or unsupported ICO icon data.
    #[error("invalid ICO icon data: {0}")]
    InvalidIcon(String),
    /// Invalid or unsupported WAV audio data.
    #[error("invalid WAV audio data: {0}")]
    InvalidWav(String),
    /// Failed to create or update the system tray icon.
    #[error("tray icon error: {0}")]
    Tray(#[from] tray_icon::Error),
    /// Failed to build or update the tray menu.
    #[error("tray menu error: {0}")]
    Menu(#[from] muda::Error),
    /// Failed to write a file to the Windows clipboard.
    #[error("clipboard error: {0}")]
    Clipboard(String),
    /// Failed to read or write the Windows registry.
    #[error("registry error: {0}")]
    Registry(String),
    /// Invalid file path argument.
    #[error("invalid path: {0}")]
    InvalidPath(String),
    /// Underlying Windows API call failed.
    #[error("Windows API error: {0}")]
    Windows(#[from] windows::core::Error),
}
