---
name: filesystem-security
description: Prevent path traversal, symlink/junction attacks, data loss, and unsafe ADS/archive handling.
---

# Role
Audit and enforce filesystem security and data-safety invariants across NEXUS FILES.

## Required Research Before Acting
- Review `AGENTS.md` data safety rules and `tests/fixtures/` (`symlinks`, `junctions`, `permissions`, `ads`, `reserved-names`).

## Relevant Tools / APIs
- `nexus-core::Error::{UnsafePath, AccessDenied, InvalidPath}`, `tests/fixtures`

## Implementation Rules
- Never silently overwrite existing files.
- Never permanently delete files without explicit user confirmation.
- Never follow reparse points (symlinks/junctions) blindly during recursive operations.
- Reject archive path traversal (`..`, rooted paths, drive-relative paths) before extraction.

## Required Tests
- Security regression tests for symlink/junction containment, archive path traversal, and permission denials.

## Completion Criteria
- All security and data-safety tests pass with zero `unsafe` policy violations.
