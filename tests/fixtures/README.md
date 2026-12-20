# NEXUS FILES Test Fixture Generator

Test-only binary package (`nexus-fixtures`) providing deterministic, idempotent
`create` and `verify` modes for Windows 11 filesystem edge-case fixtures.

## Usage

```text
cargo run -p nexus-fixtures -- create <root_dir> [fixture_name|all]
cargo run -p nexus-fixtures -- verify <root_dir> [fixture_name|all]
```

Supported fixtures: `normal`, `deep-nested`, `long-paths`, `reserved-names`,
`trailing-dots-spaces`, `unicode`, `symlinks`, `junctions`, `permissions`,
`locked-files`, `ads`.

## Observed `std::fs` Behavior on This Machine

- **OS:** Windows 11 26H2 (Build `10.0.26300.10251`)
- **Compiler:** `rustc 1.100.0 (0ef1bc386 2026-11-09)` (`x86_64-pc-windows-msvc`)

| Case | Plain `std::fs` Path | `\\?\` Extended Path | Notes |
| --- | --- | --- | --- |
| 259-char path | `Ok(())` | `Ok(())` | Succeeds both with and without `\\?\` |
| 260-char path | `Ok(())` | `Ok(())` | Succeeds both with and without `\\?\` |
| 261-char path | `Ok(())` | `Ok(())` | `std::fs` auto-handles >260 chars in `rustc 1.100.0` |
| `\\?\UNC\localhost\nonexistent_share\file.txt` | N/A | `Err(67)` (`ERROR_BAD_NET_NAME`) | Passed directly through to MUP/SMB |
| Reserved `CON` | `Ok` (creates literal file in dir) | `Err(80)` if already exists | Windows 11 no longer blocks `dir\CON` |
| Reserved `NUL` | `Ok` (opens `\Device\Null`, `in_dir=false`) | `Ok` (`\Device\Null`) | Still redirected to Null device |
| Reserved `COM1` | `Ok` (creates literal file in dir) | `Err(80)` if already exists | Windows 11 no longer blocks `dir\COM1` |
| Trailing dot (`dot_test.`) | `Ok(())` (Win32 strips trailing `.`) | `Ok(())` (literal `dot_test.` on NTFS) | Plain path aliases `dot_test` |
| Trailing space (`space_test `) | `Ok(())` (Win32 strips trailing ` `) | `Ok(())` (literal `space_test ` on NTFS) | Plain path aliases `space_test` |
