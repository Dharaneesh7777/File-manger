# AGENTS.md — NEXUS FILES

## 1. Project Identity

- **Project:** NEXUS FILES
- **Platform:** Windows 11 (x64, MSVC toolchain, Rust stable)
- **Purpose:** High-performance, memory-safe native Windows 11 file manager written in Rust.
- **Functional Reference:** Windows Explorer (behavior, keyboard shortcuts, accessibility, shell integration).

## 2. Mandatory Rules

1. **No reverse engineering** of Windows Explorer or proprietary binaries. Use only documented Windows APIs (Microsoft Learn) and observable behavior.
2. **No copying RustyFiles** or any other third-party file manager.
3. **No unverified performance claims.** Every performance number must come from `nexus-benchmark` with reproducible inputs and recorded conditions.
4. **Unsafe code policy:**
   - Every crate root must include `#![deny(unsafe_op_in_unsafe_fn)]`.
   - Every `unsafe` block/item must have a `// SAFETY:` comment covering all six points in `docs/windows-api/UNSAFE_CODE_REVIEW.md`, including a Microsoft Learn URL and a test name.
   - Do not guess Win32 signatures; verify against Microsoft Learn or stop and report.
5. **COM ownership rules:**
   - Initialize COM apartment state explicitly (`COINIT_APARTMENTTHREADED` or `COINIT_MULTITHREADED`) and document apartment requirements.
   - Manage COM interface lifetimes via `windows` smart wrappers (`IUnknown` reference counting) and never alias raw COM pointers across threads without marshaling.
6. **Data safety rules:**
   - Never silently overwrite existing files.
   - Never permanently delete files without explicit user confirmation.
   - Never follow symlinks or junctions blindly during recursive operations (copy, delete, size calculation).

## 3. Skills

Specialized role instructions live in `.agents/skills/<name>/SKILL.md`:

- `windows-explorer-research` — `.agents/skills/windows-explorer-research/SKILL.md`
- `rust-windows-development` — `.agents/skills/rust-windows-development/SKILL.md`
- `filesystem-engineering` — `.agents/skills/filesystem-engineering/SKILL.md`
- `windows-ui-engineering` — `.agents/skills/windows-ui-engineering/SKILL.md`
- `performance-engineering` — `.agents/skills/performance-engineering/SKILL.md`
- `filesystem-security` — `.agents/skills/filesystem-security/SKILL.md`
- `benchmark-engineering` — `.agents/skills/benchmark-engineering/SKILL.md`
- `code-review` — `.agents/skills/code-review/SKILL.md`

## 4. AI Execution Workflow

All non-trivial tasks follow the v2.2 eight-stage workflow:

`Inspect` → `Research` → `Plan` → `Implement` → `Test` → `Benchmark` → `Review` → `Approve`

## 5. Concurrency & File Ownership

- **Two agents must never modify the same files simultaneously.** Partition work by crate or module before parallelizing.

## 6. Required Response Format

Every implementation agent report must include:

1. **Files changed** (paths and purpose)
2. **Tests run** (exact commands and full pass/fail output)
3. **Not tested** (explicitly list anything not exercised)
4. **API signatures verified** (exact Win32 signatures + Microsoft Learn URLs)
5. **Open questions** (or `"none"`)

## 7. Unsafe Code Review

See [docs/windows-api/UNSAFE_CODE_REVIEW.md](docs/windows-api/UNSAFE_CODE_REVIEW.md) for the mandatory six-point checklist and worked example.

## 8. Current Phase & Commit

- **Current Phase:** P0 — Foundation & Infrastructure (Deliverable 6: CI & policy files)
- **Last Committed Baseline:** `d2d41a1` (`P0: deterministic dataset generator`)
