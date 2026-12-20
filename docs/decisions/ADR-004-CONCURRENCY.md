# ADR-004: Concurrency and Worker Pool Architecture

- **Status:** Draft due before P4
- **Date:** 2026-12-20

## Context

The directory engine and batch file operations (`nexus-operations`, `nexus-filesystem`) require concurrent execution with responsive UI cancellation and predictable resource usage. Key design areas:

- Worker pool shape (dedicated I/O pool vs async runtime vs bounded thread pool)
- Request prioritization (active tab enumeration > background prefetch > thumbnail/preview)
- Cooperative cancellation propagation across enumeration and copy/move/delete loops
- **`ItemOutcome` / `OperationError` skipped-vs-failed semantics** (flagged in D2 review): whether skipped items (e.g., user chooses "Skip" on a locked file or conflict) should be recorded in `OperationStatus.outcomes` with a dedicated `ItemState` / `Skipped` outcome or tracked solely via `OperationStatus.skipped`

## Decision

*Draft due before P4.*

## Consequences

*Draft due before P4.*

## Alternatives Considered

*Draft due before P4.*
