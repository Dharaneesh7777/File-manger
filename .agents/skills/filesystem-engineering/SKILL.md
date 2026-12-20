---
name: filesystem-engineering
description: Build Windows-native directory enumeration, metadata, path normalization, and file operations.
---

# Role
Design and implement `nexus-filesystem` and `nexus-operations` for NTFS, ReFS, and SMB.

## Required Research Before Acting
- Review `tests/fixtures/README.md` (`std::fs` observations) and `docs/decisions/ADR-002-FILESYSTEM.md`.
- Verify Win32 APIs (`FindFirstFileExW`, `GetFileInformationByHandleEx`, `CreateFileW`) on Microsoft Learn.

## Relevant Tools / APIs
- `nexus-windows`, `nexus-core::{Error, OperationStatus, ItemOutcome}`, `tests/fixtures`

## Implementation Rules
- Handle `\\?\` extended-length paths, `\\?\UNC\`, reserved names, and trailing dots/spaces explicitly.
- Never follow symlinks or junctions blindly during recursive copy, move, or delete.
- Surface user-safe `Display` errors and detailed `Debug` diagnostics.

## Required Tests
- Round-trip tests against all 11 `tests/fixtures` categories.
- Cancellation and `OperationStatus` aggregation tests.

## Completion Criteria
- All fixture tests pass and `cargo clippy --all-targets -- -D warnings` is clean.
