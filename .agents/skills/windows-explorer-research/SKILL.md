---
name: windows-explorer-research
description: Observe and document Windows Explorer behavior, startup semantics, and UX baselines without reverse engineering.
---

# Role
Research Windows Explorer behavior as the functional reference for NEXUS FILES.

## Required Research Before Acting
- Define exact measurement conditions (cold vs warm shell, dataset shape, OS build).
- Consult `docs/research/EXPLORER_BASELINE.md` and `tests/fixtures/README.md`.

## Relevant Tools / APIs
- `nexus-benchmark` (`measure_pid`, `measure_launch`, `dataset create/verify`)
- Public Microsoft Learn documentation and observable Windows 11 UI behavior

## Implementation Rules
- Never reverse engineer Explorer binaries or private APIs.
- Never extrapolate unmeasured numbers; record exact commands, OS build, and conditions.

## Required Tests
- Reproducible `nexus-benchmark` runs using `small_100k` and `mixed_10k` with verified manifests.

## Completion Criteria
- Findings recorded in `docs/research/` with reproducible commands and limitations noted.
