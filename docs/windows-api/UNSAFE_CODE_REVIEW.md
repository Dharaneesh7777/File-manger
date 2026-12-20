# Unsafe Code Review Policy

All `unsafe` code in NEXUS FILES is forbidden unless justified and documented
with a `// SAFETY:` comment adjacent to the `unsafe` block/item (enforced in CI
by `scripts/check-unsafe.ps1`), and every crate root must contain
`#![deny(unsafe_op_in_unsafe_fn)]`.

## Six-Point `// SAFETY:` Checklist

Every `unsafe` block or item must document all six points:

1. **Why `unsafe` is necessary:** What safe Rust or `windows` crate alternative was considered and why it cannot be used.
2. **Preconditions:** What invariants must hold before entering the `unsafe` block.
3. **Pointer and handle validity:** Where every raw pointer or `HANDLE` came from, alignment/nullability guarantees, and its valid lifetime.
4. **Ownership and lifetime assumptions:** Who owns and closes the `HANDLE`, drops the COM interface, or frees the buffer.
5. **Microsoft Learn documentation reference:** Exact Microsoft Learn URL and the specific Win32 function, struct, or flag.
6. **Test coverage:** The exact unit or integration test that exercises this `unsafe` path.

## Worked Example (`OpenProcess` in `crates/nexus-benchmark/src/lib.rs`)

```rust
fn open_process_query(pid: u32) -> Result<OwnedHandle, Error> {
    // SAFETY:
    // - Why unsafe is necessary: `OpenProcess` is a Win32 FFI function.
    // - Preconditions: `pid` is a valid Windows process identifier.
    // - Pointer/handle validity: returns a new handle or an `Err` on failure.
    // - Ownership/lifetime assumptions: caller takes ownership via `OwnedHandle`.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-openprocess
    // - Test coverage: `tests::measure_self_process`.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| Error::from_win32("OpenProcess failed", e))?;
    Ok(OwnedHandle(handle))
}
```

## Reviewer Checklist

Before approving any PR containing `unsafe` code, the reviewer must verify:

- [ ] Crate root contains `#![deny(unsafe_op_in_unsafe_fn)]`.
- [ ] `scripts/check-unsafe.ps1` passes with 0 violations.
- [ ] All six checklist points are present in the `// SAFETY:` comment.
- [ ] The Win32 function signature, flags, and struct layout match the linked Microsoft Learn page.
- [ ] Owned handles/COM pointers are wrapped in RAII types (`OwnedHandle`, `windows` smart pointers) so early returns cannot leak resources.
- [ ] The named test in point 6 exists and passes under `cargo test --workspace`.
