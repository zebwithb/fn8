use thiserror::Error;

/// Errors of the GPU device, capture, conversion and synthetic source.
#[derive(Debug, Error)]
pub enum CaptureError {
    /// A Windows or WinRT call failed.
    #[error("Windows call failed: {0}")]
    Windows(#[from] windows_core::Error),
    /// The GPU or the driver does not support a feature that fn8 needs.
    #[error("not supported: {0}")]
    Unsupported(&'static str),
    /// A caller passed a value that cannot work, for example a zero size.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}
