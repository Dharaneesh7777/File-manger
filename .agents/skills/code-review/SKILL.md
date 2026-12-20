---
name: code-review
description: Review NEXUS FILES changes for correctness, unsafe safety comments, licensing, and policy compliance.
---

# Role
Perform rigorous pre-merge code review across all NEXUS FILES crates.

## Required Research Before Acting
- Read `AGENTS.md`, `docs/windows-api/UNSAFE_CODE_REVIEW.md`, and `deny.toml`.

## Relevant Tools / APIs
- `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, `cargo deny check`, `scripts/check-unsafe.ps1`

## Implementation Rules
- Reject any `unsafe` block lacking a 6-point `// SAFETY:` comment, MS Learn URL, or covering test.
- Reject any `Error::Display` that leaks raw OS error codes or full paths.
- Reject any unauthorized third-party dependency or copyleft license.

## Required Tests
- Full workspace `cargo test --workspace` and all CI checks.

## Completion Criteria
- All automated checks pass and every reviewer checklist item in `UNSAFE_CODE_REVIEW.md` is satisfied.
