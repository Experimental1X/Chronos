//! Application-wide error type.

use thiserror::Error;

/// Errors that can terminate the shell.
#[derive(Debug, Error)]
pub enum AppError {
    /// A WinRT call failed.
    #[error("windows runtime error: {0}")]
    Windows(#[from] windows_core::Error),

    /// The credential vault failed.
    #[error("vault error: {0}")]
    Vault(#[from] crate::vault::VaultError),

    /// The embedded browser engine failed.
    #[error("engine error: {0}")]
    Engine(String),

    /// The user interface layer failed.
    #[error("ui error: {0}")]
    Ui(String),

    /// Filesystem failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// Bad command line input.
    #[error("invalid arguments: {0}")]
    InvalidArguments(String),
}

/// Convenience alias used throughout the crate.
pub type AppResult<T> = Result<T, AppError>;
