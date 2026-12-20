# NEXUS FILES Architecture

## Workspace Layout

### Current Crates (P0)

| Crate | Path | Role |
| --- | --- | --- |
| `nexus-app` | `crates/nexus-app` | Application binary entry point |
| `nexus-core` | `crates/nexus-core` | Shared error taxonomy, `OperationStatus`, `ItemOutcome`, `OperationKind` |
| `nexus-windows` | `crates/nexus-windows` | Safe wrappers around documented Win32/COM APIs |
| `nexus-benchmark` | `crates/nexus-benchmark` | Self-contained Win32 process/startup profiler and deterministic dataset generator |
| `nexus-fixtures` | `tests/fixtures` | Test-only (`publish = false`) Windows filesystem fixture generator and verifier |

### Planned Crates (Not Yet Created)

- `nexus-ui` — UI layer (framework selected in `ADR-001-GUI.md` during P1)
- `nexus-filesystem` — Directory enumeration, metadata, path normalization, reparse handling
- `nexus-operations` — Copy, move, rename, delete, conflict resolution, progress reporting
- `nexus-cache` — Bounded memory-aware metadata cache and change watcher invalidation
- `nexus-search` — Fast filename and content search
- `nexus-archive` — Archive browsing and safe extraction
- `nexus-preview` — Async file previews and thumbnails
- `nexus-network` — SMB/UNC and network share handling
- `nexus-settings` — User configuration and persistence

## Crate Dependency Direction

```text
nexus-app
  ├── nexus-ui            (planned)
  ├── nexus-filesystem    (planned)
  ├── nexus-operations    (planned)
  ├── nexus-cache         (planned)
  ├── nexus-search        (planned)
  ├── nexus-archive       (planned)
  ├── nexus-preview       (planned)
  ├── nexus-network       (planned)
  ├── nexus-settings      (planned)
  ├── nexus-windows
  └── nexus-core

nexus-benchmark ──▶ nexus-core, windows
nexus-windows   ──▶ windows (and nexus-core when needed)
nexus-core      ──▶ (no internal workspace dependencies)
nexus-fixtures  ──▶ (test-only; std only)
```

### Invariants

1. `nexus-core` has **zero** internal workspace dependencies and **zero** `unsafe` code.
2. All `unsafe` Win32/COM calls live in `nexus-windows` (or `nexus-benchmark` for measurement-only Win32 calls) and must satisfy `docs/windows-api/UNSAFE_CODE_REVIEW.md`.
3. Every crate root enforces `#![deny(unsafe_op_in_unsafe_fn)]`.
