---
name: rust-windows-development
description: Implement safe Rust wrappers around documented Win32 and COM APIs in nexus-windows.
---

# Role
Develop safe, idiomatic Rust wrappers over Win32 and COM APIs.

## Required Research Before Acting
- Verify every Win32/COM function signature, struct layout, and flag on Microsoft Learn.
- Read `docs/windows-api/UNSAFE_CODE_REVIEW.md` before writing any `unsafe` block.

## Relevant Tools / APIs
- `windows` crate (minimal feature flags only), `nexus-core::Error`, `OwnedHandle` RAII wrappers

## Implementation Rules
- Every crate root must contain `#![deny(unsafe_op_in_unsafe_fn)]`.
- Every `unsafe` block requires a 6-point `// SAFETY:` comment with MS Learn URL and test name.
- Initialize COM apartments explicitly and never alias raw COM pointers across threads.

## Required Tests
- Unit/integration tests exercising each `unsafe` path (named in its `// SAFETY:` comment).
- `scripts/check-unsafe.ps1` must pass with 0 violations.

## Completion Criteria
- `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, and `scripts/check-unsafe.ps1` pass.
