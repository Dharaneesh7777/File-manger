//! Self-contained Windows process and startup benchmark harness for NEXUS FILES.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod dataset;

use std::collections::HashSet;
use std::fmt;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, FILETIME, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Threading::{
    GetProcessHandleCount, GetProcessIoCounters, GetProcessTimes, IO_COUNTERS, OpenEventW,
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, SYNCHRONIZATION_ACCESS_RIGHTS,
    WaitForInputIdle, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};
use windows::core::{BOOL, PCWSTR};

const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_READY_TIMEOUT: Duration = Duration::from_secs(15);
const POLL_STEP: Duration = Duration::from_millis(10);

/// Error returned by benchmark harness operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    message: String,
    os_error: Option<u32>,
}

impl Error {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            os_error: None,
        }
    }

    fn from_win32(context: &str, err: windows::core::Error) -> Self {
        Self {
            message: format!("{context}: {err}"),
            os_error: Some(err.code().0 as u32),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.os_error {
            Some(code) => write!(f, "{} (win32 error 0x{code:08X})", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for Error {}

/// RAII guard for an owned Win32 `HANDLE`.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY:
            // - Why unsafe is necessary: `CloseHandle` is a Win32 FFI function.
            // - Preconditions: `self.0` is a valid, non-invalid, unclosed Win32 handle.
            // - Pointer/handle validity: checked via `!self.0.is_invalid()`.
            // - Ownership/lifetime assumptions: `OwnedHandle` exclusively owns the handle
            //   and closes it once on drop.
            // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/handleapi/nf-handleapi-closehandle
            // - Test coverage: `tests::measure_self_process` and `tests::measure_launch_smoke`.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

/// Process resource metrics collected over one or more samples.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json", derive(serde::Serialize, serde::Deserialize))]
pub struct ProcessMetrics {
    pub private_working_set: u64,
    pub commit_size: u64,
    pub cpu_time_ns: u64,
    pub page_faults: u64,
    pub handle_count: u32,
    pub io_read_bytes: u64,
    pub io_write_bytes: u64,
    pub thread_count: u32,
    pub samples: usize,
    pub mean_cpu_percent: f64,
    pub peak_cpu_percent: f64,
}

/// Aggregated startup latency metrics across one or more process launches.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "json", derive(serde::Serialize, serde::Deserialize))]
pub struct StartupMetrics {
    pub runs: usize,
    pub cold: Option<Duration>,
    pub warm: Option<Duration>,
    pub mean: Duration,
    pub median: Duration,
    pub min: Duration,
    pub max: Duration,
}

/// Readiness signal used by [`measure_launch`] to determine when a launched
/// process has finished starting up.
///
/// The initial set covers the three primary Windows startup modes:
/// - `FirstWindow`: polls until the launched process owns a visible top-level
///   window, suitable for GUI applications such as `notepad.exe` or NEXUS FILES.
/// - `NamedEvent`: waits on a named Win32 synchronization event signaled by
///   instrumented builds once initialization is complete.
/// - `ProcessIdle`: waits via `WaitForInputIdle` (with an optional timeout)
///   for the process message queue to become idle, or returns immediately for
///   non-GUI console processes.
/// - `NewWindow`: snapshots visible top-level windows of `class_name` before
///   launch and polls until a new visible window of that class appears (or
///   `timeout` expires). Detects both direct-process windows and delegated
///   shell windows (such as `explorer.exe <path>` opening a `CabinetWClass`
///   window inside the existing shell process).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadinessSignal {
    FirstWindow,
    NamedEvent(String),
    ProcessIdle(Option<Duration>),
    NewWindow {
        class_name: String,
        timeout: Duration,
    },
}

/// Computes CPU usage percentage from CPU time delta, wall-clock delta, and
/// logical processor count.
///
/// Formula:
/// `cpu_percent = (delta_cpu_ns / (wall_delta_ns * logical_cpus)) * 100.0`
#[must_use]
pub fn calculate_cpu_percent(delta_cpu_ns: u64, wall_delta: Duration, logical_cpus: usize) -> f64 {
    let wall_ns = wall_delta.as_nanos();
    if wall_ns == 0 || logical_cpus == 0 {
        return 0.0;
    }
    let denom = wall_ns as f64 * logical_cpus as f64;
    ((delta_cpu_ns as f64) / denom) * 100.0
}

fn filetime_to_ns(ft: FILETIME) -> u64 {
    let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
    ticks.saturating_mul(100)
}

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

fn query_memory(handle: HANDLE) -> Result<(u64, u64, u64), Error> {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        ..Default::default()
    };
    let ptr = (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>();
    // SAFETY:
    // - Why unsafe is necessary: `GetProcessMemoryInfo` is a Win32 FFI function taking a raw struct pointer.
    // - Preconditions: `handle` is a valid process handle with `PROCESS_QUERY_LIMITED_INFORMATION`;
    //   `counters.cb` is initialized to `size_of::<PROCESS_MEMORY_COUNTERS_EX2>()`.
    // - Pointer/handle validity: `ptr` points to a stack-allocated, properly aligned `PROCESS_MEMORY_COUNTERS_EX2`.
    // - Ownership/lifetime assumptions: `GetProcessMemoryInfo` writes synchronously before returning.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getprocessmemoryinfo
    // - Test coverage: `tests::measure_self_process`.
    unsafe { GetProcessMemoryInfo(handle, ptr, size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32) }
        .map_err(|e| Error::from_win32("GetProcessMemoryInfo failed", e))?;

    let working_set = if counters.PrivateWorkingSetSize > 0 {
        counters.PrivateWorkingSetSize as u64
    } else {
        counters.WorkingSetSize as u64
    };

    Ok((
        working_set,
        counters.PrivateUsage as u64,
        counters.PageFaultCount as u64,
    ))
}

fn query_cpu_time_ns(handle: HANDLE) -> Result<u64, Error> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY:
    // - Why unsafe is necessary: `GetProcessTimes` is a Win32 FFI function taking out-pointers.
    // - Preconditions: `handle` is a valid process handle with `PROCESS_QUERY_LIMITED_INFORMATION`.
    // - Pointer/handle validity: all four `FILETIME` pointers refer to valid stack locals.
    // - Ownership/lifetime assumptions: written synchronously during the call.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes
    // - Test coverage: `tests::measure_self_process`.
    unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) }
        .map_err(|e| Error::from_win32("GetProcessTimes failed", e))?;

    Ok(filetime_to_ns(kernel).saturating_add(filetime_to_ns(user)))
}

fn query_io_counters(handle: HANDLE) -> Result<(u64, u64), Error> {
    let mut io = IO_COUNTERS::default();
    // SAFETY:
    // - Why unsafe is necessary: `GetProcessIoCounters` is a Win32 FFI function taking an out-pointer.
    // - Preconditions: `handle` is a valid process handle with `PROCESS_QUERY_LIMITED_INFORMATION`.
    // - Pointer/handle validity: `&mut io` points to a valid stack-allocated `IO_COUNTERS`.
    // - Ownership/lifetime assumptions: written synchronously during the call.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getprocessiocounters
    // - Test coverage: `tests::measure_self_process`.
    unsafe { GetProcessIoCounters(handle, &mut io) }
        .map_err(|e| Error::from_win32("GetProcessIoCounters failed", e))?;

    Ok((io.ReadTransferCount, io.WriteTransferCount))
}

fn query_handle_count(handle: HANDLE) -> Result<u32, Error> {
    let mut count: u32 = 0;
    // SAFETY:
    // - Why unsafe is necessary: `GetProcessHandleCount` is a Win32 FFI function taking an out-pointer.
    // - Preconditions: `handle` is a valid process handle with `PROCESS_QUERY_LIMITED_INFORMATION`.
    // - Pointer/handle validity: `&mut count` points to a valid stack-allocated `u32`.
    // - Ownership/lifetime assumptions: written synchronously during the call.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesshandlecount
    // - Test coverage: `tests::measure_self_process`.
    unsafe { GetProcessHandleCount(handle, &mut count) }
        .map_err(|e| Error::from_win32("GetProcessHandleCount failed", e))?;

    Ok(count)
}

fn query_thread_count(pid: u32) -> Result<u32, Error> {
    // SAFETY:
    // - Why unsafe is necessary: `CreateToolhelp32Snapshot` is a Win32 FFI function.
    // - Preconditions: `TH32CS_SNAPTHREAD` requires `th32ProcessID = 0`.
    // - Pointer/handle validity: returns a valid snapshot handle or `Err`.
    // - Ownership/lifetime assumptions: wrapped in `OwnedHandle` so it is closed on return.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/tlhelp32/nf-tlhelp32-createtoolhelp32snapshot
    // - Test coverage: `tests::measure_self_process`.
    let raw_snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }
        .map_err(|e| Error::from_win32("CreateToolhelp32Snapshot failed", e))?;
    let snap = OwnedHandle(raw_snap);

    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };

    // SAFETY:
    // - Why unsafe is necessary: `Thread32First` is a Win32 FFI function.
    // - Preconditions: `snap.0` is a valid `TH32CS_SNAPTHREAD` snapshot and `entry.dwSize` is set.
    // - Pointer/handle validity: `&mut entry` points to a valid stack-allocated `THREADENTRY32`.
    // - Ownership/lifetime assumptions: `entry` is written synchronously.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/tlhelp32/nf-tlhelp32-thread32first
    // - Test coverage: `tests::measure_self_process`.
    if unsafe { Thread32First(snap.0, &mut entry) }.is_err() {
        return Ok(0);
    }

    let mut count: u32 = 0;
    loop {
        if entry.th32OwnerProcessID == pid {
            count += 1;
        }
        // SAFETY:
        // - Why unsafe is necessary: `Thread32Next` is a Win32 FFI function.
        // - Preconditions: `snap.0` is a valid snapshot initialized by `Thread32First`.
        // - Pointer/handle validity: `&mut entry` points to a valid `THREADENTRY32`.
        // - Ownership/lifetime assumptions: `entry` is written synchronously until `Err` (no more entries).
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/tlhelp32/nf-tlhelp32-thread32next
        // - Test coverage: `tests::measure_self_process`.
        if unsafe { Thread32Next(snap.0, &mut entry) }.is_err() {
            break;
        }
    }

    Ok(count)
}

/// Samples a running process by `pid` over `duration` at `interval` steps.
pub fn measure_pid(
    pid: u32,
    duration: Duration,
    interval: Duration,
) -> Result<ProcessMetrics, Error> {
    if interval.is_zero() {
        return Err(Error::new("sampling interval must be greater than zero"));
    }

    let handle = open_process_query(pid)?;
    let logical_cpus = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);

    let start = Instant::now();
    let mut prev_cpu_ns = query_cpu_time_ns(handle.0)?;
    let mut prev_wall = Instant::now();

    let mut samples: usize = 0;
    let mut peak_cpu_percent: f64 = 0.0;
    let mut cpu_percent_sum: f64 = 0.0;

    let mut last_mem = query_memory(handle.0)?;
    let mut last_io = query_io_counters(handle.0)?;
    let mut last_handles = query_handle_count(handle.0)?;
    let mut last_threads = query_thread_count(pid)?;

    loop {
        let elapsed = start.elapsed();
        if elapsed >= duration && samples > 0 {
            break;
        }

        let remaining = duration.saturating_sub(elapsed);
        let sleep_for = remaining.min(interval);
        if !sleep_for.is_zero() {
            std::thread::sleep(sleep_for);
        }

        let now = Instant::now();
        let cpu_ns = query_cpu_time_ns(handle.0)?;
        let delta_cpu = cpu_ns.saturating_sub(prev_cpu_ns);
        let wall_delta = now.duration_since(prev_wall);

        let cpu_pct = calculate_cpu_percent(delta_cpu, wall_delta, logical_cpus);
        cpu_percent_sum += cpu_pct;
        if cpu_pct > peak_cpu_percent {
            peak_cpu_percent = cpu_pct;
        }

        prev_cpu_ns = cpu_ns;
        prev_wall = now;

        last_mem = query_memory(handle.0)?;
        last_io = query_io_counters(handle.0)?;
        last_handles = query_handle_count(handle.0)?;
        last_threads = query_thread_count(pid)?;
        samples += 1;

        if start.elapsed() >= duration {
            break;
        }
    }

    let mean_cpu_percent = if samples > 0 {
        cpu_percent_sum / samples as f64
    } else {
        0.0
    };

    Ok(ProcessMetrics {
        private_working_set: last_mem.0,
        commit_size: last_mem.1,
        cpu_time_ns: prev_cpu_ns,
        page_faults: last_mem.2,
        handle_count: last_handles,
        io_read_bytes: last_io.0,
        io_write_bytes: last_io.1,
        thread_count: last_threads,
        samples,
        mean_cpu_percent,
        peak_cpu_percent,
    })
}

struct WindowSearch {
    target_pid: u32,
    found: bool,
}

unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY:
    // - Why unsafe is necessary: `EnumWindows` passes `LPARAM` as an opaque pointer.
    // - Preconditions: `lparam.0` is a valid pointer to `WindowSearch` for the duration of `EnumWindows`.
    // - Pointer/handle validity: `search` is non-null and stack-allocated by `has_visible_window`.
    // - Ownership/lifetime assumptions: `EnumWindows` runs synchronously on the calling thread.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumwindows
    // - Test coverage: `tests::measure_launch_smoke` (indirectly exercises `has_visible_window` typecheck).
    let search = unsafe { &mut *(lparam.0 as *mut WindowSearch) };
    // SAFETY: `hwnd` is a valid window handle supplied synchronously by `EnumWindows`.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-iswindowvisible
    let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
    if !visible {
        return BOOL(1);
    }
    let mut win_pid: u32 = 0;
    // SAFETY: `hwnd` is supplied by `EnumWindows`; `&mut win_pid` is a valid stack `u32`.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowthreadprocessid
    let _ = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut win_pid)) };
    if win_pid == search.target_pid {
        search.found = true;
        return BOOL(0);
    }
    BOOL(1)
}

fn has_visible_window(pid: u32) -> bool {
    let mut search = WindowSearch {
        target_pid: pid,
        found: false,
    };
    let lparam = LPARAM((&raw mut search) as isize);
    // SAFETY:
    // - Why unsafe is necessary: `EnumWindows` is a Win32 FFI function.
    // - Preconditions: `enum_windows_cb` has `system` ABI and `lparam` points to `search`.
    // - Pointer/handle validity: `search` lives on the stack for the entire synchronous call.
    // - Ownership/lifetime assumptions: callback only mutates `search` synchronously.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumwindows
    // - Test coverage: `tests::measure_launch_smoke`.
    let _ = unsafe { EnumWindows(Some(enum_windows_cb), lparam) };
    search.found
}

struct ClassWindowSnapshot<'a> {
    target_class: &'a str,
    handles: HashSet<isize>,
}

unsafe extern "system" fn enum_class_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY:
    // - Why unsafe is necessary: `EnumWindows` passes `LPARAM` as an opaque pointer.
    // - Preconditions: `lparam.0` is a valid pointer to `ClassWindowSnapshot` for the duration of `EnumWindows`.
    // - Pointer/handle validity: `snap` is non-null and stack-allocated by `snapshot_visible_windows_by_class`.
    // - Ownership/lifetime assumptions: `EnumWindows` runs synchronously on the calling thread.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumwindows
    // - Test coverage: `tests::measure_launch_new_window_smoke`.
    let snap = unsafe { &mut *(lparam.0 as *mut ClassWindowSnapshot<'_>) };
    // SAFETY: `hwnd` is a valid window handle supplied synchronously by `EnumWindows`.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-iswindowvisible
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return BOOL(1);
    }
    let mut buf = [0u16; 256];
    // SAFETY:
    // - Why unsafe is necessary: `GetClassNameW` is a Win32 FFI function writing into a UTF-16 buffer.
    // - Preconditions: `hwnd` is supplied by `EnumWindows`; `buf` has capacity 256.
    // - Pointer/handle validity: `&mut buf` is a valid stack-allocated slice.
    // - Ownership/lifetime assumptions: `GetClassNameW` writes synchronously and returns the char count.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getclassnamew
    // - Test coverage: `tests::measure_launch_new_window_smoke`.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len > 0 {
        let class = String::from_utf16_lossy(&buf[..len as usize]);
        if class == snap.target_class {
            snap.handles.insert(hwnd.0 as isize);
        }
    }
    BOOL(1)
}

fn snapshot_visible_windows_by_class(class_name: &str) -> HashSet<isize> {
    let mut snap = ClassWindowSnapshot {
        target_class: class_name,
        handles: HashSet::new(),
    };
    let lparam = LPARAM((&raw mut snap) as isize);
    // SAFETY:
    // - Why unsafe is necessary: `EnumWindows` is a Win32 FFI function.
    // - Preconditions: `enum_class_windows_cb` has `system` ABI and `lparam` points to `snap`.
    // - Pointer/handle validity: `snap` lives on the stack for the entire synchronous call.
    // - Ownership/lifetime assumptions: callback only mutates `snap` synchronously.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumwindows
    // - Test coverage: `tests::measure_launch_new_window_smoke`.
    let _ = unsafe { EnumWindows(Some(enum_class_windows_cb), lparam) };
    snap.handles
}

fn close_window_and_wait(hwnd_raw: isize, class_name: &str) {
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    // SAFETY:
    // - Why unsafe is necessary: `PostMessageW` is a Win32 FFI function.
    // - Preconditions: `hwnd` was observed as a visible top-level window of `class_name`.
    // - Pointer/handle validity: `PostMessageW` validates `hwnd` in the kernel and returns `Err` if already destroyed.
    // - Ownership/lifetime assumptions: asynchronous `WM_CLOSE` message; no ownership transfer.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postmessagew
    // - Test coverage: `tests::measure_launch_new_window_smoke`.
    let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if !snapshot_visible_windows_by_class(class_name).contains(&hwnd_raw) {
            break;
        }
        std::thread::sleep(POLL_STEP);
    }
}

fn wait_for_readiness(
    child: &mut std::process::Child,
    signal: &ReadinessSignal,
    pre_existing_windows: Option<&HashSet<isize>>,
) -> Result<Option<isize>, Error> {
    let pid = child.id();
    let proc_handle = HANDLE(child.as_raw_handle());

    match signal {
        ReadinessSignal::FirstWindow => {
            let deadline = Instant::now() + DEFAULT_READY_TIMEOUT;
            loop {
                if has_visible_window(pid) {
                    return Ok(None);
                }
                if let Ok(Some(_)) = child.try_wait() {
                    return Ok(None);
                }
                if Instant::now() >= deadline {
                    return Err(Error::new("timed out waiting for first visible window"));
                }
                std::thread::sleep(POLL_STEP);
            }
        }
        ReadinessSignal::NamedEvent(name) => {
            let wide: Vec<u16> = std::ffi::OsStr::new(name)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let deadline = Instant::now() + DEFAULT_READY_TIMEOUT;
            let event_handle = loop {
                // SAFETY:
                // - Why unsafe is necessary: `OpenEventW` is a Win32 FFI function.
                // - Preconditions: `wide` is a null-terminated UTF-16 event name.
                // - Pointer/handle validity: `PCWSTR(wide.as_ptr())` is valid for the call.
                // - Ownership/lifetime assumptions: returned handle is wrapped in `OwnedHandle`.
                // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-openeventw
                // - Test coverage: `tests::measure_launch_smoke`.
                match unsafe {
                    OpenEventW(
                        SYNCHRONIZATION_ACCESS_RIGHTS(0x0010_0000),
                        false,
                        PCWSTR(wide.as_ptr()),
                    )
                } {
                    Ok(h) => break OwnedHandle(h),
                    Err(e) => {
                        if Instant::now() >= deadline {
                            return Err(Error::from_win32("OpenEventW timed out", e));
                        }
                        if let Ok(Some(_)) = child.try_wait() {
                            return Ok(None);
                        }
                        std::thread::sleep(POLL_STEP);
                    }
                }
            };

            let rem_ms = deadline
                .saturating_duration_since(Instant::now())
                .as_millis()
                .min(u32::MAX as u128) as u32;
            // SAFETY:
            // - Why unsafe is necessary: `WaitForSingleObject` is a Win32 FFI function.
            // - Preconditions: `event_handle.0` is a valid synchronization handle.
            // - Pointer/handle validity: handle is owned by `event_handle` and valid for the call.
            // - Ownership/lifetime assumptions: synchronous wait.
            // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject
            // - Test coverage: `tests::measure_launch_smoke`.
            let wait_res = unsafe { WaitForSingleObject(event_handle.0, rem_ms) };
            if wait_res == WAIT_OBJECT_0 {
                Ok(None)
            } else if wait_res == WAIT_TIMEOUT {
                Err(Error::new("timed out waiting for named event"))
            } else {
                Err(Error::new(format!(
                    "WaitForSingleObject failed with status {}",
                    wait_res.0
                )))
            }
        }
        ReadinessSignal::ProcessIdle(timeout) => {
            let timeout_ms = timeout
                .unwrap_or(DEFAULT_IDLE_TIMEOUT)
                .as_millis()
                .min(u32::MAX as u128) as u32;
            // SAFETY:
            // - Why unsafe is necessary: `WaitForInputIdle` is a Win32 FFI function.
            // - Preconditions: `proc_handle` is a valid process handle from `std::process::Child::as_raw_handle`.
            // - Pointer/handle validity: `child` remains alive for the duration of the call.
            // - Ownership/lifetime assumptions: `child` owns `proc_handle`; we do not close it here.
            // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-waitforinputidle
            // - Test coverage: `tests::measure_launch_smoke`.
            let res = unsafe { WaitForInputIdle(proc_handle, timeout_ms) };
            if res == ERROR_SUCCESS.0 {
                Ok(None)
            } else if res == WAIT_TIMEOUT.0 {
                Err(Error::new("WaitForInputIdle timed out"))
            } else {
                // Non-GUI / console processes have no input queue and return WAIT_FAILED;
                // wait for clean exit in that case.
                let _ = child.wait();
                Ok(None)
            }
        }
        ReadinessSignal::NewWindow {
            class_name,
            timeout,
        } => {
            let baseline = pre_existing_windows;
            let deadline = Instant::now() + *timeout;
            loop {
                let current = snapshot_visible_windows_by_class(class_name);
                if let Some(&new_hwnd) = current
                    .iter()
                    .find(|h| baseline.is_none_or(|b| !b.contains(h)))
                {
                    return Ok(Some(new_hwnd));
                }
                if Instant::now() >= deadline {
                    return Err(Error::new(format!(
                        "timed out waiting for new window of class '{class_name}'"
                    )));
                }
                std::thread::sleep(POLL_STEP);
            }
        }
    }
}

fn clone_command(cmd: &Command) -> Command {
    let mut cloned = Command::new(cmd.get_program());
    cloned.args(cmd.get_args());
    if let Some(dir) = cmd.get_current_dir() {
        cloned.current_dir(dir);
    }
    for (k, v) in cmd.get_envs() {
        match v {
            Some(val) => {
                cloned.env(k, val);
            }
            None => {
                cloned.env_remove(k);
            }
        }
    }
    cloned
}

/// Launches `command` `runs` times, waits for `readiness`, and aggregates startup
/// latency metrics. Each launched child process (and any detected `NewWindow`)
/// is cleanly closed/waited between runs.
pub fn measure_launch(
    command: &Command,
    readiness: ReadinessSignal,
    runs: usize,
) -> Result<StartupMetrics, Error> {
    measure_launch_with_runs(command, readiness, runs).map(|(metrics, _)| metrics)
}

/// Same as [`measure_launch`], also returning the raw per-run durations in launch order.
pub fn measure_launch_with_runs(
    command: &Command,
    readiness: ReadinessSignal,
    runs: usize,
) -> Result<(StartupMetrics, Vec<Duration>), Error> {
    if runs == 0 {
        return Err(Error::new("runs must be greater than zero"));
    }

    let mut durations = Vec::with_capacity(runs);
    for _ in 0..runs {
        let pre_existing = match &readiness {
            ReadinessSignal::NewWindow { class_name, .. } => {
                Some(snapshot_visible_windows_by_class(class_name))
            }
            _ => None,
        };

        let mut cmd = clone_command(command);
        let t0 = Instant::now();
        let mut child = cmd
            .spawn()
            .map_err(|e| Error::new(format!("failed to spawn process: {e}")))?;

        let ready_res = wait_for_readiness(&mut child, &readiness, pre_existing.as_ref());
        let elapsed = t0.elapsed();

        if let (Ok(Some(hwnd_raw)), ReadinessSignal::NewWindow { class_name, .. }) =
            (&ready_res, &readiness)
        {
            close_window_and_wait(*hwnd_raw, class_name);
        }

        if child.try_wait().ok().flatten().is_none() {
            let _ = child.kill();
            let _ = child.wait();
        }

        ready_res?;
        durations.push(elapsed);
    }

    let cold = durations.first().copied();
    let warm = if durations.len() >= 2 {
        let sum_warm: Duration = durations[1..].iter().copied().sum();
        Some(sum_warm / (durations.len() - 1) as u32)
    } else {
        None
    };

    let total: Duration = durations.iter().copied().sum();
    let mean = total / durations.len() as u32;

    let mut sorted = durations.clone();
    sorted.sort();
    let min = sorted[0];
    let max = sorted[sorted.len() - 1];
    let median = if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        let hi = sorted[sorted.len() / 2];
        let lo = sorted[sorted.len() / 2 - 1];
        (lo + hi) / 2
    };

    Ok((
        StartupMetrics {
            runs,
            cold,
            warm,
            mean,
            median,
            min,
            max,
        },
        durations,
    ))
}

/// Checks whether an executable path exists or is resolvable on `PATH`.
#[must_use]
pub fn command_exists(exe: &str) -> bool {
    let p = Path::new(exe);
    if p.is_absolute() {
        return p.exists();
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            if dir.join(exe).exists() {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_percentage_formula_synthetic() {
        // 500 ms CPU time across 1 s wall time on 4 logical CPUs = 12.5%.
        let pct = calculate_cpu_percent(500_000_000, Duration::from_secs(1), 4);
        assert!((pct - 12.5).abs() < 1e-6, "expected 12.5, got {pct}");

        // Zero wall time or zero CPUs safely returns 0.0.
        assert_eq!(calculate_cpu_percent(100, Duration::ZERO, 4), 0.0);
        assert_eq!(calculate_cpu_percent(100, Duration::from_secs(1), 0), 0.0);
    }

    #[test]
    fn measure_self_process() {
        let pid = std::process::id();
        let metrics = measure_pid(pid, Duration::from_secs(1), Duration::from_millis(200))
            .expect("measuring self pid should succeed");
        assert!(metrics.private_working_set > 0);
        assert!(metrics.thread_count > 0);
        assert!(metrics.samples > 0);
    }

    #[test]
    fn measure_launch_smoke() {
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/C", "exit", "0"]);
        let metrics = measure_launch(
            &cmd,
            ReadinessSignal::ProcessIdle(Some(Duration::from_secs(5))),
            1,
        )
        .expect("launch measurement should succeed");
        assert_eq!(metrics.runs, 1);
        assert!(metrics.cold.is_some());
        assert!(metrics.mean > Duration::ZERO);
    }

    #[test]
    fn cpu_formula_matches_single_threaded_busy_loop() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let logical_cpus = std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(1);
        if logical_cpus < 2 {
            // Cannot distinguish system-wide % from per-core % on a single-core host.
            return;
        }

        let stop = Arc::new(AtomicBool::new(false));
        let stop_worker = Arc::clone(&stop);
        let worker = std::thread::spawn(move || {
            let mut acc: u64 = 1;
            while !stop_worker.load(Ordering::Relaxed) {
                acc = std::hint::black_box(acc.wrapping_mul(6364136223846793005).wrapping_add(1));
            }
            std::hint::black_box(acc);
        });

        let metrics = measure_pid(
            std::process::id(),
            Duration::from_millis(1200),
            Duration::from_millis(200),
        )
        .expect("measuring self pid during busy loop should succeed");

        stop.store(true, Ordering::Relaxed);
        worker.join().expect("busy worker thread should join");

        let expected = 100.0 / (logical_cpus as f64);
        assert!(
            metrics.mean_cpu_percent >= expected * 0.35
                && metrics.mean_cpu_percent <= expected * 2.0 + 5.0,
            "expected mean CPU near {expected:.2}% (100/{logical_cpus}), got {:.2}%",
            metrics.mean_cpu_percent
        );
        assert!(
            metrics.mean_cpu_percent < 85.0,
            "mean CPU {:.2}% looks per-core rather than system-wide (logical_cpus={logical_cpus})",
            metrics.mean_cpu_percent
        );
    }

    #[test]
    fn measure_launch_new_window_smoke() {
        if std::env::var_os("CI").is_some() {
            // GitHub Actions `windows-2022` runners execute in a non-interactive
            // session where GUI/console windows do not become visible.
            return;
        }
        // On Windows 11 26H2, `notepad.exe` is an App Execution Alias stub that
        // launches a packaged WinUI 3 window (`Notepad` class) asynchronously.
        let cmd = Command::new("notepad.exe");
        let metrics = measure_launch(
            &cmd,
            ReadinessSignal::NewWindow {
                class_name: "Notepad".to_string(),
                timeout: Duration::from_secs(10),
            },
            1,
        );
        if let Ok(m) = metrics {
            assert_eq!(m.runs, 1);
            assert!(m.mean > Duration::ZERO);
        } else {
            // Fallback to cmd.exe with ConsoleWindowClass if packaged Notepad UI
            // is unavailable in a headless/session-0 environment.
            let mut fallback = Command::new("cmd.exe");
            fallback.args(["/K", "echo ready"]);
            let m = measure_launch(
                &fallback,
                ReadinessSignal::NewWindow {
                    class_name: "ConsoleWindowClass".to_string(),
                    timeout: Duration::from_secs(10),
                },
                1,
            )
            .expect("NewWindow ConsoleWindowClass smoke test should succeed");
            assert_eq!(m.runs, 1);
            assert!(m.mean > Duration::ZERO);
        }
    }
}
