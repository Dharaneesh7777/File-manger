//! Shared core types for NEXUS FILES.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod error;
pub mod operation;

pub use error::{Error, OperationError};
pub use operation::{ItemOutcome, OperationKind, OperationStatus};
