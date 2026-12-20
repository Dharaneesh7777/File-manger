//! Error taxonomy for NEXUS FILES.
//!
//! All [`Error`] variants guarantee:
//! - [`std::fmt::Display`] produces plain-language, user-safe messages with no
//!   raw Windows error codes and no full filesystem paths.
//! - [`std::fmt::Debug`] includes diagnostic details such as the underlying
//!   Windows error code, path, and operation where applicable.

use std::path::PathBuf;

use thiserror::Error;

use crate::operation::OperationKind;

/// Top-level error type for NEXUS FILES.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Error {
    // -------------------------------------------------------------------------
    // Filesystem
    // -------------------------------------------------------------------------
    /// Target file or directory does not exist.
    #[error("The requested file or folder could not be found.")]
    NotFound {
        path: PathBuf,
        os_error: Option<u32>,
        operation: Option<OperationKind>,
    },

    /// Permission to access the file or directory was denied.
    #[error("Access to the file or folder was denied.")]
    AccessDenied {
        path: PathBuf,
        os_error: Option<u32>,
        operation: Option<OperationKind>,
    },

    /// File is locked or in use by another process.
    #[error("The file is currently in use by another program.")]
    FileLocked {
        path: PathBuf,
        os_error: Option<u32>,
        operation: Option<OperationKind>,
    },

    /// Path syntax or length is invalid.
    #[error("The specified path is invalid.")]
    InvalidPath {
        path: PathBuf,
        os_error: Option<u32>,
        operation: Option<OperationKind>,
    },

    /// Destination volume does not have enough free space.
    #[error("There is not enough free space on the destination drive.")]
    DiskFull {
        path: PathBuf,
        os_error: Option<u32>,
        operation: Option<OperationKind>,
    },

    // -------------------------------------------------------------------------
    // Operations
    // -------------------------------------------------------------------------
    /// Copying an item failed.
    #[error("Failed to copy the item.")]
    CopyFailed {
        path: PathBuf,
        os_error: Option<u32>,
        operation: OperationKind,
    },

    /// Moving an item failed.
    #[error("Failed to move the item.")]
    MoveFailed {
        path: PathBuf,
        os_error: Option<u32>,
        operation: OperationKind,
    },

    /// Renaming an item failed.
    #[error("Failed to rename the item.")]
    RenameFailed {
        path: PathBuf,
        os_error: Option<u32>,
        operation: OperationKind,
    },

    /// Deleting an item failed.
    #[error("Failed to delete the item.")]
    DeleteFailed {
        path: PathBuf,
        os_error: Option<u32>,
        operation: OperationKind,
    },

    /// Operation was cancelled before completion.
    #[error("The operation was cancelled.")]
    Cancelled {
        operation: Option<OperationKind>,
        path: Option<PathBuf>,
    },

    // -------------------------------------------------------------------------
    // Network
    // -------------------------------------------------------------------------
    /// Network connection was lost or unreachable.
    #[error("The network connection was lost.")]
    Disconnected {
        target: String,
        os_error: Option<u32>,
        operation: Option<OperationKind>,
    },

    /// Network request timed out.
    #[error("The network operation timed out.")]
    Timeout {
        target: String,
        os_error: Option<u32>,
        operation: Option<OperationKind>,
    },

    /// Network authentication failed.
    #[error("Authentication failed. Please check your credentials.")]
    AuthenticationFailed {
        target: String,
        os_error: Option<u32>,
        operation: Option<OperationKind>,
    },

    // -------------------------------------------------------------------------
    // Archive
    // -------------------------------------------------------------------------
    /// Archive data is corrupted or malformed.
    #[error("The archive is corrupted or unreadable.")]
    Corrupted {
        path: PathBuf,
        entry: Option<String>,
        os_error: Option<u32>,
    },

    /// Archive requires a password that was not provided or was incorrect.
    #[error("A password is required to open this archive.")]
    PasswordRequired {
        path: PathBuf,
        entry: Option<String>,
        os_error: Option<u32>,
    },

    /// Archive contains an unsafe path (for example, path traversal).
    #[error("The archive contains an unsafe file path.")]
    UnsafePath {
        path: PathBuf,
        entry: Option<String>,
        os_error: Option<u32>,
    },

    // -------------------------------------------------------------------------
    // Application
    // -------------------------------------------------------------------------
    /// Application configuration is invalid or could not be loaded.
    #[error("A configuration error occurred.")]
    ConfigurationError { detail: String },

    /// Unexpected internal error.
    #[error("An unexpected internal error occurred.")]
    InternalError { detail: String },
}

/// Error type stored in [`crate::operation::ItemOutcome`].
///
/// `OperationError` is defined as a type alias for [`Error`] rather than a
/// separate narrower enum. Per-item failures during batch file and archive
/// operations can originate from filesystem, operation, network, or archive
/// layers; reusing [`Error`] avoids duplicating variants and lossy mapping
/// logic while preserving the same user-safe `Display` and diagnostic `Debug`
/// guarantees across every outcome.
pub type OperationError = Error;

#[cfg(test)]
mod tests {
    use super::*;

    fn all_error_variants() -> Vec<Error> {
        let sample_path = PathBuf::from(r"C:\Users\Alice\Secret\report.docx");
        let sample_archive = PathBuf::from(r"D:\Backups\archive.zip");
        vec![
            Error::NotFound {
                path: sample_path.clone(),
                os_error: Some(2),
                operation: Some(OperationKind::Copy),
            },
            Error::AccessDenied {
                path: sample_path.clone(),
                os_error: Some(5),
                operation: Some(OperationKind::Delete),
            },
            Error::FileLocked {
                path: sample_path.clone(),
                os_error: Some(32),
                operation: Some(OperationKind::Move),
            },
            Error::InvalidPath {
                path: sample_path.clone(),
                os_error: Some(123),
                operation: Some(OperationKind::Rename),
            },
            Error::DiskFull {
                path: sample_path.clone(),
                os_error: Some(112),
                operation: Some(OperationKind::Copy),
            },
            Error::CopyFailed {
                path: sample_path.clone(),
                os_error: Some(5),
                operation: OperationKind::Copy,
            },
            Error::MoveFailed {
                path: sample_path.clone(),
                os_error: Some(5),
                operation: OperationKind::Move,
            },
            Error::RenameFailed {
                path: sample_path.clone(),
                os_error: Some(5),
                operation: OperationKind::Rename,
            },
            Error::DeleteFailed {
                path: sample_path.clone(),
                os_error: Some(5),
                operation: OperationKind::Delete,
            },
            Error::Cancelled {
                operation: Some(OperationKind::Copy),
                path: Some(sample_path.clone()),
            },
            Error::Disconnected {
                target: r"\\server\share".to_string(),
                os_error: Some(64),
                operation: Some(OperationKind::Copy),
            },
            Error::Timeout {
                target: r"\\server\share".to_string(),
                os_error: Some(121),
                operation: Some(OperationKind::Copy),
            },
            Error::AuthenticationFailed {
                target: r"\\server\share".to_string(),
                os_error: Some(1326),
                operation: Some(OperationKind::Copy),
            },
            Error::Corrupted {
                path: sample_archive.clone(),
                entry: Some("inner/file.txt".to_string()),
                os_error: Some(13),
            },
            Error::PasswordRequired {
                path: sample_archive.clone(),
                entry: Some("inner/file.txt".to_string()),
                os_error: None,
            },
            Error::UnsafePath {
                path: sample_archive,
                entry: Some("../../evil.exe".to_string()),
                os_error: None,
            },
            Error::ConfigurationError {
                detail: r"invalid key in C:\Users\Alice\config.toml".to_string(),
            },
            Error::InternalError {
                detail: "unexpected state 0x80070005".to_string(),
            },
        ]
    }

    #[test]
    fn display_is_user_safe_for_every_variant() {
        let forbidden_substrings = [
            r"C:\",
            r"D:\",
            r"\\server",
            "Alice",
            "report.docx",
            "archive.zip",
            "evil.exe",
            "0x8007",
            "1326",
            "112",
            "123",
            "ERROR_",
        ];

        for err in all_error_variants() {
            let display = err.to_string();
            assert!(
                !display.trim().is_empty(),
                "Display should not be empty for {err:?}"
            );
            for forbidden in forbidden_substrings {
                assert!(
                    !display.contains(forbidden),
                    "Display leaked '{forbidden}' in '{display}' for {err:?}"
                );
            }
        }
    }

    #[test]
    fn debug_contains_diagnostic_details() {
        let err = Error::AccessDenied {
            path: PathBuf::from(r"C:\Restricted\secret.txt"),
            os_error: Some(5),
            operation: Some(OperationKind::Delete),
        };
        let dbg = format!("{err:?}");
        assert!(dbg.contains("secret.txt"));
        assert!(dbg.contains("Some(5)"));
        assert!(dbg.contains("Delete"));

        let copy_err = Error::CopyFailed {
            path: PathBuf::from(r"D:\Data\large.bin"),
            os_error: Some(112),
            operation: OperationKind::Copy,
        };
        let copy_dbg = format!("{copy_err:?}");
        assert!(copy_dbg.contains("large.bin"));
        assert!(copy_dbg.contains("112"));
        assert!(copy_dbg.contains("Copy"));

        let net_err = Error::AuthenticationFailed {
            target: r"\\nas\vault".to_string(),
            os_error: Some(1326),
            operation: Some(OperationKind::Move),
        };
        let net_dbg = format!("{net_err:?}");
        assert!(net_dbg.contains("vault"));
        assert!(net_dbg.contains("1326"));
        assert!(net_dbg.contains("Move"));
    }
}
