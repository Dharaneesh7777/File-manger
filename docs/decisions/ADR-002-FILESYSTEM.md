# ADR-002: Windows Filesystem Engine Design

- **Status:** Pending P3
- **Date:** 2026-12-20

## Context

NEXUS FILES needs a high-throughput, Windows-native filesystem engine (`nexus-filesystem`) that handles NTFS/ReFS/SMB edge cases safely and outperforms Windows Explorer on large directory enumerations. Key design areas to evaluate in P3:

- Directory enumeration APIs (`FindFirstFileExW` with `FindExInfoBasic` / `FIND_FIRST_EX_LARGE_FETCH` vs `NtQueryDirectoryFile` / `GetFileInformationByHandleEx`)
- Metadata retrieval and batching
- Extended-length paths (`\\?\`), `MAX_PATH` (259/260/261), and `\\?\UNC\` network paths
- Reparse points (symlinks, directory junctions, OneDrive cloud placeholders) and safe traversal without blind recursion
- Reserved DOS device names and trailing dots/spaces handling

## Decision

*Pending P3 design and benchmarks.*

## Consequences

*Pending P3 design and benchmarks.*

## Alternatives Considered

*Pending P3 design and benchmarks.*
