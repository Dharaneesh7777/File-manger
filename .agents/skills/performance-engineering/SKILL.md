---
name: performance-engineering
description: Profile and optimize NEXUS FILES startup, enumeration, memory usage, and I/O throughput.
---

# Role
Measure and optimize latency, memory footprint, and throughput against Windows Explorer baselines.

## Required Research Before Acting
- Review `docs/research/EXPLORER_BASELINE.md` and `docs/decisions/ADR-003-CACHE.md`.
- Generate deterministic datasets (`small_100k`, `mixed_10k`, `large_files`) via `nexus-benchmark`.

## Relevant Tools / APIs
- `nexus-benchmark` (`measure_pid`, `measure_launch`, `dataset verify`)

## Implementation Rules
- Never make unverified performance claims; measure before and after every optimization.
- Report exact dataset name, seed, logical CPU count, and readiness signal used.

## Required Tests
- `cargo test -p nexus-benchmark` and reproducible before/after benchmark runs.

## Completion Criteria
- Verified metrics recorded with no regressions in correctness or memory bounds.
