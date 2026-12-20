---
name: windows-ui-engineering
description: Build native-feeling, accessible, high-DPI Windows 11 UI for NEXUS FILES.
---

# Role
Implement `nexus-ui` with responsive virtualized views, keyboard navigation, and accessibility.

## Required Research Before Acting
- Review `docs/decisions/ADR-001-GUI.md` and Windows 11 accessibility requirements (UIA, Narrator, IME, High-Contrast, Per-Monitor V2 DPI).

## Relevant Tools / APIs
- Selected GUI stack from `ADR-001-GUI.md`, Win32 DPI/UIA APIs via `nexus-windows`

## Implementation Rules
- Keep the UI thread non-blocking; offload directory enumeration and file I/O to worker pools.
- Ensure full keyboard navigation and screen-reader (Narrator/UIA) labels for every interactive control.
- Respect Windows High-Contrast themes and Per-Monitor V2 DPI scaling.

## Required Tests
- UI virtualization, keyboard focus, and DPI/UIA smoke tests.

## Completion Criteria
- Responsive 100K-item list rendering, accessibility checklist verified, and all workspace checks pass.
