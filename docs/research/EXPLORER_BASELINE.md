# Windows Explorer Baseline (R4)

> Status: Methodology seed — pending R4 measurement runs.

## Methodology (preliminary)

### Defining "Cold Startup" for `explorer.exe` vs NEXUS FILES

On Windows 11, launching `explorer.exe` from an already-signed-in desktop session does **not** normally create a new standalone Explorer process; instead, it asks the existing shell `explorer.exe` instance to open a new window and exits the launcher process. Therefore, R4 must explicitly define and separate:

1. **New-window latency (warm shell)**: Time from invoking `explorer.exe <path>` while the shell is already running until a new visible Explorer window for `<path>` appears (`FirstWindow` / UI Automation window-opened event).
2. **Cold process startup**: Time from launching a fresh file-manager process (for Explorer: either after terminating the non-shell Explorer instance or measuring first window after a clean session/restart; for NEXUS FILES: cold process launch after cache/standby flush) until `FirstWindow` or `NamedEvent` readiness.

P14 (NEXUS FILES vs Explorer comparison) **must** use the exact same readiness definition for both applications so the comparison is apples-to-apples.

### Dataset Coverage & Size Distribution (R4 & P14)

R4 must measure **both** enumeration datasets so neither traversal pattern is missed:

1. **`small_100k`** (100,000 files, 1–4 KB, single flat directory): isolates raw enumeration and UI virtualization throughput without directory-open/close traversal overhead.
2. **`mixed_10k`** (10,000 files across 100 directories × 100 files each): isolates directory-traversal cost (`open dir → read → close × 100`) and mixed I/O. File sizes follow a deterministic 90/10 split from `SplitMix64`: **90% small (`0..=65_536` bytes, 0 B–64 KB)** and **10% large (`65_537..=10_485_760` bytes, 64 KB–10 MB)**.

## Known issues for R4

1. **`notepad.exe` App Execution Alias stub behavior**:
   - During D4 verification on Windows 11 (`10.0.26300.10251`), `nexus-benchmark --launch notepad.exe` with `ReadinessSignal::ProcessIdle` (`WaitForInputIdle`) timed out because `notepad.exe` is an App Execution Alias stub that spawns the packaged WinUI 3 `Notepad.exe` process.
   - `ReadinessSignal::FirstWindow` handles stub/packaged launches via `child.try_wait()` fallback, but R4 must verify whether `explorer.exe` exhibits similar hand-off behavior and specify the readiness signal explicitly.
2. **CPU percentage formula verification**:
   - Verified in `nexus-benchmark` via `tests::cpu_formula_matches_single_threaded_busy_loop`: a single-threaded busy loop reports system-wide CPU percentage near `100.0 / logical_processors` rather than `100%` per-core.
   - Live side-by-side comparison against Task Manager's Processes tab remains a manual visual check for R4 in an interactive desktop session.
