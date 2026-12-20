# ADR-001: GUI Framework Selection

**Status:** Pending P1 evaluation
**Date:** 2026-12-20
**Deciders:** NEXUS FILES maintainers

## Context

NEXUS FILES needs a native-feeling Windows 11 file manager UI. Three frameworks are under evaluation: Win32 (with Direct2D/DirectWrite where appropriate), GPUI, and Slint. The selection is evidence-based: three minimal prototypes are built, measured, and evaluated against the criteria below. The framework that passes all mandatory criteria and scores best on the differentiators is selected.

## Mandatory criteria (fail any = framework is out)

| # | Criterion | How it is tested |
|---|-----------|------------------|
| M1 | UI Automation exposure | Inspect.exe or Accessibility Insights enumerates the prototype's UIA tree; the 10K list appears as an accessible list control with items. |
| M2 | Keyboard-only operation | Full keyboard navigation of the 10K list: arrow keys, Home/End, Page Up/Down, type-ahead. No mouse required. |
| M3 | High-contrast theme | Prototype respects Windows high-contrast settings (Settings → Accessibility → Contrast themes). |
| M4 | High-DPI rendering | Correct rendering at 100%, 150%, 200% scaling, and on a multi-monitor setup with different DPI per monitor. |

## Differentiators (scored among frameworks that pass all mandatory criteria)

| # | Criterion | How it is tested | Win32 | GPUI | Slint |
|---|-----------|------------------|-------|------|-------|
| D1 | Narrator quality | Narrator announces list items, selection changes, and focus changes with useful information. | Pending interactive Narrator test | TBD | TBD |
| D2 | IME support | Japanese or Chinese IME text input works in a text field. | Pending interactive IME test | TBD | TBD |
| D3 | Rendering performance | 10K-item virtualized list: frame time during scroll (mean and p95), measured with the prototype's own instrumentation or WPR. | Not measured (interactive scroll needed; `last_paint_us` instrumented) | TBD | TBD |
| D4 | Idle RAM | Private working set after 5 min idle, measured with nexus-benchmark harness. | 9.19 MiB (9,637,888 B; 10s idle sample, commit 14.72 MiB, 8 threads, 231 handles) | TBD | TBD |
| D5 | Peak RAM | Peak private working set during scroll of the 10K list, measured with nexus-benchmark harness. | Not measured (interactive 60s scroll pending) | TBD | TBD |
| D6 | Startup time | Warm startup to first window, N=10, mean and median, measured with nexus-benchmark harness. | Mean 39.44 ms, Median 34.70 ms, Warm mean (runs 2–10) 34.57 ms | TBD | TBD |
| D7 | Dependency footprint | Transitive crate count, clean compile time, binary size (release build). | 23 crates, 32.38 s release compile, 151.5 KiB (155,136 B) | TBD | TBD |
| D8 | Maintenance risk | Active Windows development, open Windows-specific bugs, release cadence, maintainer count. | Low (first-party Microsoft `windows` crate + OS Win32/Direct2D) | TBD | TBD |

## Prototype scope (identical for all three)

Each prototype is a single binary crate. It contains:
- One window with a title bar.
- A virtualized list of 10,000 items (synthetic; the framework does not load files).
- Keyboard navigation: arrow keys, Home/End, Page Up/Down, type-ahead to first matching item.
- One menu or toolbar with two items ("Open" and "Properties"; no action required, just render and respond to keyboard shortcut).
- Correct rendering at 100%, 150%, 200% DPI.
- No other features. No file I/O. No networking. No persistence.

Each prototype is a separate workspace crate: crates/nexus-ui-proto-win32, crates/nexus-ui-proto-slint, crates/nexus-ui-proto-gpui. After P1, the losers are deleted and the winner's code becomes the seed for crates/nexus-ui.

## Measurements

All process metrics (D4, D5, D6) are measured with the existing nexus-benchmark harness (measure_pid, measure_launch, ReadinessSignal::NewWindow). D3 (rendering) is measured with the prototype's own instrumentation or Windows Performance Recorder — document the method. D1 (Narrator) is tested manually with Windows Narrator enabled. D2 (IME) is tested manually with the Windows Japanese or Chinese IME. D7 is measured with `cargo tree`, `cargo build --release` timing, and the size of the release binary. D8 is researched from the framework's repository and issue tracker.

## Decision

TBD — filled in after the evaluation.

## Consequences

TBD — filled in after the evaluation.

## Alternatives considered

TBD — filled in after the evaluation.

## Evaluation log

Append a dated entry per prototype after each is measured. Format:

### Win32 — 2026-12-20
- M1: Pending interactive `Inspect.exe` capture (`WM_GETOBJECT` + `IRawElementProviderSimple` wired; `Inspect.exe` found at `C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\arm64\inspect.exe`, interactive capture pending)
- M2: Implemented (`WM_KEYDOWN` / `WM_CHAR` + unit-tested `list_model`; interactive test pending)
- M3: Implemented (`SystemParametersInfoW(SPI_GETHIGHCONTRAST)` + `WM_SETTINGCHANGE` + `GetSysColor`; interactive toggle pending)
- M4: Implemented (`DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` + `WM_DPICHANGED`; multi-monitor not tested)
- D1–D8:
  - D1: Pending interactive Narrator test
  - D2: Pending interactive IME test
  - D3: Not measured (interactive scroll needed; `last_paint_us` instrumented)
  - D4: `9.19 MiB` (`9,637,888` B) private working set, `14.72 MiB` (`15,433,728` B) commit, `8` threads, `231` handles (10s idle sample via `nexus-benchmark --pid`)
  - D5: Not measured (interactive 60s scroll pending)
  - D6: `N=10` startup: mean `39.44 ms`, median `34.70 ms`, min `33.84 ms`, max `83.24 ms`, warm mean (runs 2–10) `34.57 ms`
  - D7: `23` unique crates (`cargo tree -p nexus-ui-proto-win32`), `32.38 s` clean release compile, `151.5 KiB` (`155,136` B) binary
  - D8: Low risk (Microsoft `windows` 0.101.0 + native Win32/Direct2D/DirectWrite)
- Commit: pending (`P1: Win32 GUI prototype`)
