# Windows Explorer Baseline (R4)

> Status: R4 executed on 2026-12-20. Idle resource metrics captured via `nexus-benchmark`; GUI-driven startup, directory-listing, and file-copy timings are marked `not measured` where headless GUI automation is unavailable.

## Machine

- **OS:** Microsoft Windows 11 Home Single Language `10.0.26300` Build `26300` (`26H2`)
- **CPU:** AMD Ryzen 5 5500H with Radeon Graphics (4 physical cores, 8 logical processors)
- **RAM:** 7.36 GiB visible
- **Storage:** Micron MTFDKCD512QFM-1BD1AABLA (NVMe SSD), 190.21 GiB free on `D:`
- **Compiler:** `rustc 1.100.0 (0ef1bc386 2026-11-09)` (`x86_64-pc-windows-msvc`)
- **Harness commit:** `97b3d95`

## Methodology

### 1. Explorer Startup Definition

- **Selected Definition — Definition C (New-Window Latency) for warm shell, paired with Definition B (Clean Session / Post-Shell-Restart) for cold startup:**
  - Definition A (`CreateProcess("explorer.exe")` to first window owned by the new PID) is rejected because on Windows 11, launching `explorer.exe` while the desktop shell is running delegates to the existing shell `explorer.exe` process (PID `2404` in this session) and exits the launcher process.
  - Definition C measures `explorer.exe <path>` from launch to the appearance of the new `CabinetWClass` window (warm-shell latency).
  - Definition B measures cold shell startup from a clean boot or after restarting `explorer.exe` and waiting 5 seconds.
  - P14 (NEXUS FILES vs Explorer comparison) **must** use the matching definition for both applications.

### 2. Readiness Signals

- **Startup:** `FirstWindow` (or UI Automation `WindowOpened` for a new `CabinetWClass` window in the shell process). `ProcessIdle` (`WaitForInputIdle`) is not used because `explorer.exe` delegates to the existing shell process.
- **Process resource sampling:** `measure_pid` against the running `explorer.exe` PID.

### 3. Datasets

- **`small_100k`** (100,000 files, 1–4 KB, single flat directory): isolates raw enumeration and UI virtualization throughput without directory-open/close traversal overhead.
- **`mixed_10k`** (10,000 files across 100 directories × 100 files each): isolates directory-traversal cost (`open dir → read → close × 100`) and mixed I/O. File sizes follow a deterministic 90/10 split from `SplitMix64`: **90% small (`0..=65_536` bytes, 0 B–64 KB)** and **10% large (`65_537..=10_485_760` bytes, 64 KB–10 MB)**.

### 4. Sampling Intervals

- **Idle resource usage:** Target 60-second window at 1 Hz after 5 minutes of idle. (The `nexus-benchmark --pid` CLI currently samples at 250 ms intervals; see Limitations.)
- **Peak memory during file operations:** 100 ms sampling interval.
- **Startup:** Averaged over `N = 10` runs (cold and warm variants).

## Results

### Idle Resource Usage (`explorer.exe`, PID `2404`)

Command:
```text
cargo run -q -p nexus-benchmark --bin nexus-benchmark -- --pid 2404 --duration 60
```

| Metric | Value | Unit | Notes |
| --- | --- | --- | --- |
| Private Working Set | `36,118,528` (`34.45 MiB`) | bytes | `PROCESS_MEMORY_COUNTERS_EX2::PrivateWorkingSetSize` |
| Commit Size | `201,101,312` (`191.79 MiB`) | bytes | `PROCESS_MEMORY_COUNTERS_EX2::PrivateUsage` |
| Cumulative CPU Time | `22,562,500,000` (`22.56 s`) | ns | Kernel + User time since process start |
| Mean CPU % (60s) | `0.0031` | % | System-wide (8 logical CPUs), 218 samples |
| Peak CPU % (60s) | `0.6677` | % | System-wide (8 logical CPUs), 218 samples |
| Page Faults | `204,470` | count | Cumulative page faults |
| Handle Count | `4,063` | handles | `GetProcessHandleCount` |
| Thread Count | `80` | threads | Toolhelp snapshot (`TH32CS_SNAPTHREAD`) |
| Cumulative I/O Read | `11,900,979` (`11.35 MiB`) | bytes | `IO_COUNTERS::ReadTransferCount` |
| Cumulative I/O Write | `941,152` (`0.90 MiB`) | bytes | `IO_COUNTERS::WriteTransferCount` |

### Startup, Directory Listing, and File Operations

| Benchmark | Result | Method / Reason |
| --- | --- | --- |
| Cold startup (`N = 10`) | `not measured` | Restarting/killing the live desktop shell `explorer.exe` disrupts the active session, and `nexus-benchmark` does not yet track new `CabinetWClass` windows inside an existing shell PID. |
| Warm startup (`N = 10`) | `not measured` | `explorer.exe <path>` delegates to existing PID `2404` and exits the launcher stub; requires UI Automation `WindowOpened` / `CabinetWClass` tracking. |
| `small_100k` directory listing | `not measured` | GUI timing not instrumentable with current tooling (requires interactive UI Automation / visual progress-bar observation on Explorer's `CabinetWClass` window). |
| `mixed_10k` directory listing | `not measured` | GUI timing not instrumentable with current tooling (requires interactive UI Automation / visual progress-bar observation). |
| Small-file copy (10K × 1–4 KB) | `not measured` | Requires driving Explorer's GUI copy dialog (`IFileOperation` / shell drag-drop) in an interactive desktop session. |
| Large-file copy (5 × 2 GB) | `not measured` | Requires driving Explorer's GUI copy dialog in an interactive desktop session. |

## Limitations

1. **Non-interactive CLI session for Explorer GUI measurements:** Explorer's startup delegation to PID `2404`, directory-listing progress bar disappearance, and shell copy dialogs cannot be driven and observed headlessly by `nexus-benchmark` alone without UI Automation.
2. **Idle pre-wait and sampling cadence:** The 60-second idle sample was collected during an active desktop session without a 5-minute pre-idle wait, and `nexus-benchmark --pid` used its built-in 250 ms polling interval (218 samples in 60s) rather than 1 Hz.

## Known issues for R4

1. **`notepad.exe` App Execution Alias stub behavior**:
   - During D4 verification on Windows 11 (`10.0.26300.10251`), `nexus-benchmark --launch notepad.exe` with `ReadinessSignal::ProcessIdle` (`WaitForInputIdle`) timed out because `notepad.exe` is an App Execution Alias stub that spawns the packaged WinUI 3 `Notepad.exe` process.
   - `ReadinessSignal::FirstWindow` handles stub/packaged launches via `child.try_wait()` fallback; `explorer.exe` exhibits analogous delegation to the existing shell process.
2. **CPU percentage formula verification**:
   - Verified in `nexus-benchmark` via `tests::cpu_formula_matches_single_threaded_busy_loop`: a single-threaded busy loop reports system-wide CPU percentage near `100.0 / logical_processors` rather than `100%` per-core.
   - Live side-by-side comparison against Task Manager's Processes tab remains a manual visual check in an interactive desktop session.
