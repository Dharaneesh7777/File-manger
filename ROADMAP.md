# NEXUS FILES Roadmap (v2.2)

## Release Ladder

| Version | Milestone | Target Scope |
| --- | --- | --- |
| **v0.1** | Foundation | Workspace, CI, benchmark harness, fixtures, datasets, Explorer baseline (R4) |
| **v0.2** | UI Spike | GUI prototype evaluation (ADR-001) and minimal shell window |
| **v0.3** | Core Browsing | Fast directory enumeration, navigation, sorting, virtualization |
| **v0.4** | File Operations | Copy, move, rename, delete (Recycle Bin), conflict & progress UI |
| **v0.5** | **Daily-Usable Milestone** | Multi-tab browsing, dual-pane, quick search, keyboard shortcuts, settings, stable daily driver |
| **v0.6** | Caching & Watchers | Memory-aware metadata cache, `ReadDirectoryChangesW` live updates |
| **v0.7** | Archives & Preview | Native archive browsing/extraction and non-blocking preview pane |
| **v0.8** | Network & Cloud | SMB/UNC browsing, OneDrive/cloud placeholder handling |
| **v0.9** | Polish & Accessibility | Full UIA/Narrator/IME/High-Contrast audit, crash-free soak tests |
| **v1.0** | Production Release | Signed installer, P14 benchmark parity/win report vs Explorer, release hardening |

## Four-Stage Timeline

1. **Stage 1 — Foundation (`R0–R4`, `P0–P2`)**: Research, infrastructure, CI, benchmark harness, Explorer baseline, GUI selection.
2. **Stage 2 — Daily-Usable (`P3–P7`, `v0.5`)**: Filesystem engine, metadata cache, core file operations, tabs/panes, settings.
3. **Stage 3 — Advanced (`P8–P12`, `v0.6–v0.8`)**: Search, archives, previews, network/UNC, shell integration.
4. **Stage 4 — Production (`P13–P15`, `v0.9–v1.0`)**: Accessibility/security hardening, full P14 vs Explorer benchmark, v1.0 release.

## Phase Responsibilities

### Research Phases (`R0–R4`)

- **R0**: Project charter, rules, and scope definition.
- **R1**: Windows 11 filesystem behavior analysis (`std::fs` vs Win32).
- **R2**: Windows UI & accessibility (UIA, Narrator, DPI, IME) requirements.
- **R3**: Security & data-safety threat model (reparse points, ADS, path traversal).
- **R4**: Windows Explorer baseline measurements (`EXPLORER_BASELINE.md`).

### Implementation Phases (`P0–P15`)

- **P0 (In Progress — Foundation Infrastructure)**:
  - **D1**: Workspace skeleton — Done (`587954c`)
  - **D2**: Error taxonomy & `OperationStatus` in `nexus-core` — Done (`7e85777`)
  - **D3**: Test fixture generator (`tests/fixtures`) — Done (`0bd9188`)
  - **D4**: Benchmark harness MVP (`nexus-benchmark`) — Done (`64fe30a`)
  - **D4 Follow-up**: Remove unused `nexus-app` deps, CPU busy-loop test, R4 methodology seed — Done (`fd48364`)
  - **D5**: Deterministic dataset generator (`small_100k`, `mixed_10k`, `large_files`) — Done (`d2d41a1`)
  - **D6**: CI workflow, `deny.toml`, `AGENTS.md`, unsafe checklist, ADR stubs, ROADMAP/ARCHITECTURE, AI skills — Done (this commit)
- **P1**: GUI framework prototypes (Win32, GPUI, Slint) & `ADR-001-GUI.md`.
- **P2**: `nexus-windows` Win32/COM safety wrappers & windowing shell.
- **P3**: `nexus-filesystem` enumeration & metadata engine (`ADR-002-FILESYSTEM.md`).
- **P4**: `nexus-cache` & concurrency pool (`ADR-003-CACHE.md`, `ADR-004-CONCURRENCY.md`).
- **P5**: `nexus-ui` virtualized file list, navigation, sorting, filtering.
- **P6**: `nexus-operations` copy/move/rename/delete & `OperationStatus` UI.
- **P7**: `nexus-settings`, tabs, dual-pane, keyboard shortcuts (**v0.5 daily-usable**).
- **P8**: `nexus-search` fast incremental & content search.
- **P9**: `nexus-archive` archive browsing & safe extraction.
- **P10**: `nexus-preview` async preview & thumbnail pipeline.
- **P11**: `nexus-network` SMB/UNC & cloud placeholder support.
- **P12**: Windows Shell context menu, drag-and-drop, Recycle Bin integration.
- **P13**: Accessibility (UIA/Narrator/IME/High-Contrast) & security audit.
- **P14**: Head-to-head benchmark suite vs Windows Explorer on R4 datasets.
- **P15**: Release engineering, packaging, signing, and **v1.0**.
