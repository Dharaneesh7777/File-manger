---
name: benchmark-engineering
description: Maintain the self-contained Windows benchmark harness and deterministic dataset generator.
---

# Role
Develop and maintain `nexus-benchmark` measurement APIs and deterministic dataset generation.

## Required Research Before Acting
- Verify Win32 process/disk APIs (`GetProcessMemoryInfo`, `GetProcessTimes`, `GetDiskFreeSpaceExW`, etc.) on Microsoft Learn.
- Check `docs/research/EXPLORER_BASELINE.md` for readiness signal definitions.

## Relevant Tools / APIs
- `nexus-benchmark`, `nexus-core::Error::DiskFull`, `windows` crate (minimal features only)

## Implementation Rules
- Do not use WMI, performance counters, or external profiling tools.
- Keep `serde`/`serde_json` gated behind the `json` feature.
- Preserve PRNG (`SplitMix64`) determinism and manifest verification invariants.

## Required Tests
- `cpu_percentage_formula_synthetic`, `cpu_formula_matches_single_threaded_busy_loop`, `measure_self_process`, and `dataset` determinism/conflict tests.

## Completion Criteria
- Both default and `--no-default-features` builds pass; all tests and `check-unsafe.ps1` pass.
