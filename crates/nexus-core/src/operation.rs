//! Operation status and per-item outcome types for NEXUS FILES.

use std::path::PathBuf;

use crate::error::OperationError;

/// Kind of file or archive operation tracked by [`OperationStatus`].
///
/// The initial set covers the core mutating filesystem operations (`Copy`,
/// `Move`, `Rename`, `Delete`, `CreateFolder`) together with archive
/// operations (`Extract`, `Compress`), because these are the user-initiated
/// actions that can span multiple items, report byte progress, support
/// cancellation, and produce per-item outcomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationKind {
    Copy,
    Move,
    Rename,
    Delete,
    CreateFolder,
    Extract,
    Compress,
}

/// Outcome for a single item within a batch or file operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemOutcome {
    pub path: PathBuf,
    pub result: Result<(), OperationError>,
    pub bytes_transferred: Option<u64>,
}

/// Aggregated status and per-item outcomes for an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationStatus {
    pub operation: OperationKind,
    pub total: usize,
    pub completed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub cancelled: bool,
    pub outcomes: Vec<ItemOutcome>,
}

impl OperationStatus {
    /// Creates a new [`OperationStatus`] for the given operation kind and total item count.
    #[must_use]
    pub fn new(operation: OperationKind, total: usize) -> Self {
        Self {
            operation,
            total,
            completed: 0,
            failed: 0,
            skipped: 0,
            cancelled: false,
            outcomes: Vec::new(),
        }
    }

    /// Records a single item outcome and updates `completed` or `failed` counts.
    pub fn record_outcome(&mut self, outcome: ItemOutcome) {
        if outcome.result.is_ok() {
            self.completed += 1;
        } else {
            self.failed += 1;
        }
        self.outcomes.push(outcome);
    }

    /// Increments the skipped item count.
    pub fn record_skipped(&mut self) {
        self.skipped += 1;
    }

    /// Marks the operation as cancelled.
    pub fn mark_cancelled(&mut self) {
        self.cancelled = true;
    }

    /// Counts failed items directly from `outcomes`.
    #[must_use]
    pub fn failure_count(&self) -> usize {
        self.outcomes.iter().filter(|o| o.result.is_err()).count()
    }

    /// Counts succeeded items directly from `outcomes`.
    #[must_use]
    pub fn success_count(&self) -> usize {
        self.outcomes.iter().filter(|o| o.result.is_ok()).count()
    }

    /// Returns the total number of bytes transferred across all recorded outcomes.
    #[must_use]
    pub fn total_bytes_transferred(&self) -> u64 {
        self.outcomes
            .iter()
            .filter_map(|o| o.bytes_transferred)
            .sum()
    }

    /// Returns `true` if all items have been accounted for or the operation was cancelled.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.cancelled || (self.completed + self.failed + self.skipped >= self.total)
    }

    /// Returns `true` if the operation was not cancelled and recorded zero failures.
    #[must_use]
    pub fn is_success(&self) -> bool {
        !self.cancelled && self.failed == 0 && self.failure_count() == 0
    }

    /// Iterates over all failed item outcomes.
    pub fn failed_outcomes(&self) -> impl Iterator<Item = &ItemOutcome> {
        self.outcomes.iter().filter(|o| o.result.is_err())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    #[test]
    fn operation_status_aggregation_counts_successes_failures_and_bytes() {
        let mut status = OperationStatus::new(OperationKind::Copy, 4);
        assert!(!status.is_complete());
        assert!(status.is_success());

        status.record_outcome(ItemOutcome {
            path: PathBuf::from(r"C:\src\a.txt"),
            result: Ok(()),
            bytes_transferred: Some(1024),
        });
        status.record_outcome(ItemOutcome {
            path: PathBuf::from(r"C:\src\b.txt"),
            result: Err(Error::AccessDenied {
                path: PathBuf::from(r"C:\src\b.txt"),
                os_error: Some(5),
                operation: Some(OperationKind::Copy),
            }),
            bytes_transferred: None,
        });
        status.record_outcome(ItemOutcome {
            path: PathBuf::from(r"C:\src\c.txt"),
            result: Ok(()),
            bytes_transferred: Some(2048),
        });
        status.record_skipped();

        assert_eq!(status.completed, 2);
        assert_eq!(status.failed, 1);
        assert_eq!(status.skipped, 1);
        assert_eq!(status.success_count(), 2);
        assert_eq!(status.failure_count(), 1);
        assert_eq!(status.total_bytes_transferred(), 3072);
        assert!(status.is_complete());
        assert!(!status.is_success());
        assert_eq!(status.failed_outcomes().count(), 1);
    }

    #[test]
    fn operation_status_cancellation_marks_incomplete_success_false() {
        let mut status = OperationStatus::new(OperationKind::Delete, 3);
        status.record_outcome(ItemOutcome {
            path: PathBuf::from(r"C:\tmp\one.tmp"),
            result: Ok(()),
            bytes_transferred: None,
        });
        status.mark_cancelled();

        assert!(status.cancelled);
        assert!(status.is_complete());
        assert!(!status.is_success());
    }
}
