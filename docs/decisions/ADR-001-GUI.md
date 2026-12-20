# ADR-001: GUI Framework Selection

- **Status:** Pending P1
- **Date:** 2026-12-20

## Context

NEXUS FILES requires a native-feeling, accessible, high-DPI-aware Windows 11 UI layer (`nexus-ui`). During P1, three candidate UI stacks will be prototyped and evaluated:

1. **Direct Win32 / WinUI / Direct2D**
2. **GPUI**
3. **Slint**

Evaluation criteria (from v2.2 P1):
- UI Automation (UIA) tree completeness
- Narrator screen-reader compatibility
- IME (Input Method Editor) composition support
- Per-Monitor V2 High-DPI scaling
- Keyboard navigation and focus management
- Windows High-Contrast theme support
- Rendering latency and frame pacing (100K-item virtualized list)
- Memory footprint
- Dependency footprint and build-time impact
- Maintenance risk and ecosystem maturity

## Decision

*Pending P1 prototype evaluation.*

## Consequences

*Pending P1 prototype evaluation.*

## Alternatives Considered

*Pending P1 prototype evaluation.*
