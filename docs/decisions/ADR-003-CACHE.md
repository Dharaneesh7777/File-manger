# ADR-003: Metadata Cache Architecture

- **Status:** Pending P4
- **Date:** 2026-12-20

## Context

NEXUS FILES will maintain an in-memory metadata cache (`nexus-cache`) to provide instant directory switching, sorting, and filtering without unbounded memory growth. Key design areas to evaluate in P4:

- Memory-aware bounded cache sizing (entry byte budget and OS memory pressure signals)
- Eviction policy (LRU / W-TinyLFU / generational)
- Invalidation via `ReadDirectoryChangesW` / USN journal notifications
- Cache key normalization for case-insensitive NTFS vs case-sensitive directories

## Decision

*Pending P4 design and benchmarks.*

## Consequences

*Pending P4 design and benchmarks.*

## Alternatives Considered

*Pending P4 design and benchmarks.*
