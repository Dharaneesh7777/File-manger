//! Win32 + Direct2D/DirectWrite + UIA GUI prototype for NEXUS FILES (P1 Step 2).

#![deny(unsafe_op_in_unsafe_fn)]

mod list_model;

use std::cell::RefCell;
use std::mem::size_of;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use list_model::{
    ITEM_COUNT, NavAction, ensure_visible, find_type_ahead, item_name, move_selection,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_FACTORY_OPTIONS, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1CreateFactory, ID2D1Factory,
    ID2D1HwndRenderTarget,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, EndPaint,
    GetSysColor, InvalidateRect, PAINTSTRUCT,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    HCF_HIGHCONTRASTON, HIGHCONTRASTW, IRawElementProviderSimple, IRawElementProviderSimple_Impl,
    ProviderOptions, ProviderOptions_ServerSideProvider, UIA_ControlTypePropertyId,
    UIA_HasKeyboardFocusPropertyId, UIA_IsEnabledPropertyId, UIA_IsKeyboardFocusablePropertyId,
    UIA_ListControlTypeId, UIA_NamePropertyId, UIA_PROPERTY_ID, UiaHostProviderFromHwnd,
    UiaReturnRawElementProvider,
};
use windows::Win32::UI::Controls::SetScrollInfo;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_CONTROL, VK_DOWN, VK_END, VK_HOME, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateMenu, CreateWindowExW,
    DefWindowProcW, DispatchMessageW, ES_AUTOHSCROLL, GWLP_USERDATA, GetClientRect, GetMessageW,
    GetWindowLongPtrW, HMENU, IDC_ARROW, LoadCursorW, MF_POPUP, MF_STRING, MSG, MoveWindow,
    OBJID_CLIENT, PostQuitMessage, RegisterClassW, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP,
    SB_THUMBTRACK, SCROLLINFO, SIF_ALL, SM_CXVSCROLL, SPI_GETHIGHCONTRAST, SW_SHOW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage, WM_CHAR,
    WM_COMMAND, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_GETOBJECT, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_MOUSEWHEEL, WM_PAINT, WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_VSCROLL, WNDCLASSW,
    WS_BORDER, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{BSTR, PCWSTR, Result as WinResult, implement, w};

const WINDOW_CLASS: PCWSTR = w!("NexusWin32ProtoClass");
const CMD_OPEN: usize = 1001;
const CMD_PROPERTIES: usize = 1002;
const BASE_ROW_HEIGHT: f32 = 24.0;
const BASE_STATUS_HEIGHT: f32 = 28.0;
const BASE_EDIT_HEIGHT: f32 = 28.0;

#[derive(Clone, Copy)]
struct ThemeColors {
    bg: D2D1_COLOR_F,
    fg: D2D1_COLOR_F,
    sel_bg: D2D1_COLOR_F,
    sel_fg: D2D1_COLOR_F,
    status_bg: D2D1_COLOR_F,
}

fn colorref_to_d2d(c: COLORREF) -> D2D1_COLOR_F {
    let r = (c.0 & 0xFF) as f32 / 255.0;
    let g = ((c.0 >> 8) & 0xFF) as f32 / 255.0;
    let b = ((c.0 >> 16) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r, g, b, a: 1.0 }
}

fn query_theme_colors() -> ThemeColors {
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY:
    // - Why unsafe is necessary: `SystemParametersInfoW` is a Win32 FFI function.
    // - Preconditions: `hc.cbSize` is initialized to `size_of::<HIGHCONTRASTW>()`.
    // - Pointer/handle validity: `&raw mut hc` points to valid stack memory.
    // - Ownership/lifetime assumptions: synchronous query.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-systemparametersinfow
    // - Test coverage: manual high-contrast toggle test (M3).
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&raw mut hc).cast()),
            Default::default(),
        )
    }
    .is_ok();
    let high_contrast = ok && ((hc.dwFlags & HCF_HIGHCONTRASTON) != Default::default());

    if high_contrast {
        // SAFETY:
        // - Why unsafe is necessary: `GetSysColor` is a Win32 FFI function.
        // - Preconditions: standard `COLOR_*` constants.
        // - Pointer/handle validity: no pointers.
        // - Ownership/lifetime assumptions: returns value by copy.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getsyscolor
        // - Test coverage: manual high-contrast toggle test (M3).
        let (bg, fg, sel_bg, sel_fg) = unsafe {
            (
                colorref_to_d2d(COLORREF(GetSysColor(COLOR_WINDOW))),
                colorref_to_d2d(COLORREF(GetSysColor(COLOR_WINDOWTEXT))),
                colorref_to_d2d(COLORREF(GetSysColor(COLOR_HIGHLIGHT))),
                colorref_to_d2d(COLORREF(GetSysColor(COLOR_HIGHLIGHTTEXT))),
            )
        };
        ThemeColors {
            bg,
            fg,
            sel_bg,
            sel_fg,
            status_bg: bg,
        }
    } else {
        ThemeColors {
            bg: D2D1_COLOR_F {
                r: 0.98,
                g: 0.98,
                b: 0.99,
                a: 1.0,
            },
            fg: D2D1_COLOR_F {
                r: 0.10,
                g: 0.11,
                b: 0.13,
                a: 1.0,
            },
            sel_bg: D2D1_COLOR_F {
                r: 0.00,
                g: 0.47,
                b: 0.84,
                a: 1.0,
            },
            sel_fg: D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            status_bg: D2D1_COLOR_F {
                r: 0.93,
                g: 0.94,
                b: 0.96,
                a: 1.0,
            },
        }
    }
}

#[implement(IRawElementProviderSimple)]
struct ListUiaProvider {
    hwnd_raw: isize,
}

impl IRawElementProviderSimple_Impl for ListUiaProvider_Impl {
    fn ProviderOptions(&self) -> WinResult<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(
        &self,
        _pattern_id: windows::Win32::UI::Accessibility::UIA_PATTERN_ID,
    ) -> WinResult<windows_core::IUnknown> {
        Err(windows_core::Error::empty())
    }

    fn GetPropertyValue(&self, property_id: UIA_PROPERTY_ID) -> WinResult<VARIANT> {
        if property_id == UIA_ControlTypePropertyId {
            Ok(VARIANT::from(UIA_ListControlTypeId.0))
        } else if property_id == UIA_NamePropertyId {
            Ok(VARIANT::from(BSTR::from(
                "Virtualized Item List (10,000 items)",
            )))
        } else if property_id == UIA_IsEnabledPropertyId
            || property_id == UIA_IsKeyboardFocusablePropertyId
            || property_id == UIA_HasKeyboardFocusPropertyId
        {
            Ok(VARIANT::from(true))
        } else {
            Ok(VARIANT::default())
        }
    }

    fn HostRawElementProvider(&self) -> WinResult<IRawElementProviderSimple> {
        let hwnd = HWND(self.hwnd_raw as *mut core::ffi::c_void);
        // SAFETY:
        // - Why unsafe is necessary: `UiaHostProviderFromHwnd` is a Win32 UIA FFI function.
        // - Preconditions: `hwnd` is a valid top-level window handle.
        // - Pointer/handle validity: `hwnd` remains valid while the window is alive.
        // - Ownership/lifetime assumptions: returns a COM-refcounted `IRawElementProviderSimple`.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcoreapi/nf-uiautomationcoreapi-uiahostproviderfromhwnd
        // - Test coverage: manual Inspect.exe verification (M1).
        unsafe { UiaHostProviderFromHwnd(hwnd) }
    }
}

struct AppState {
    hwnd: HWND,
    edit_hwnd: HWND,
    dpi: u32,
    selected: usize,
    scroll_top: usize,
    status_line: String,
    theme: ThemeColors,
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    render_target: Option<ID2D1HwndRenderTarget>,
    text_format: Option<IDWriteTextFormat>,
    last_paint_us: u128,
    paint_samples_us: Vec<u128>,
}

impl AppState {
    fn scale(&self) -> f32 {
        self.dpi as f32 / 96.0
    }

    fn row_height(&self) -> f32 {
        BASE_ROW_HEIGHT * self.scale()
    }

    fn status_height(&self) -> f32 {
        BASE_STATUS_HEIGHT * self.scale()
    }

    fn edit_height(&self) -> f32 {
        BASE_EDIT_HEIGHT * self.scale()
    }

    fn layout_edit_control(&self) {
        if self.edit_hwnd.is_invalid() {
            return;
        }
        let mut rc = RECT::default();
        // SAFETY: `self.hwnd` is valid; `&mut rc` is a valid stack `RECT`.
        // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getclientrect
        let _ = unsafe { GetClientRect(self.hwnd, &mut rc) };
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);
        let edit_h = self.edit_height().round() as i32;
        let y = (h - edit_h).max(0);
        // SAFETY: `self.edit_hwnd` is a valid child `EDIT` window handle.
        // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-movewindow
        let _ = unsafe { MoveWindow(self.edit_hwnd, 0, y, w, edit_h, true) };
    }

    fn visible_rows(&self) -> usize {
        let mut rc = RECT::default();
        // SAFETY:
        // - Why unsafe is necessary: `GetClientRect` is a Win32 FFI function.
        // - Preconditions: `self.hwnd` is a valid window handle.
        // - Pointer/handle validity: `&mut rc` is a valid stack `RECT`.
        // - Ownership/lifetime assumptions: synchronous write.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getclientrect
        // - Test coverage: interactive window layout (M2/M4).
        let _ = unsafe { GetClientRect(self.hwnd, &mut rc) };
        let list_h =
            ((rc.bottom - rc.top) as f32 - self.status_height() - self.edit_height()).max(1.0);
        (list_h / self.row_height()).floor().max(1.0) as usize
    }

    fn recreate_text_format(&mut self) {
        let font_size = 14.0 * self.scale();
        // SAFETY:
        // - Why unsafe is necessary: `IDWriteFactory::CreateTextFormat` is a COM FFI call.
        // - Preconditions: `self.dwrite_factory` is valid and `font_size > 0.0`.
        // - Pointer/handle validity: COM interface managed by `windows` smart wrapper.
        // - Ownership/lifetime assumptions: returned `IDWriteTextFormat` is refcounted.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwritefactory-createtextformat
        // - Test coverage: interactive rendering (D3/M4).
        let fmt = unsafe {
            self.dwrite_factory.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font_size,
                w!("en-us"),
            )
        };
        if let Ok(f) = fmt {
            self.text_format = Some(f);
        }
    }

    fn ensure_render_target(&mut self) -> WinResult<()> {
        if self.render_target.is_some() {
            return Ok(());
        }
        let mut rc = RECT::default();
        // SAFETY:
        // - Why unsafe is necessary: `GetClientRect` is a Win32 FFI function.
        // - Preconditions: `self.hwnd` is valid.
        // - Pointer/handle validity: `&mut rc` is a valid stack `RECT`.
        // - Ownership/lifetime assumptions: synchronous write.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getclientrect
        // - Test coverage: interactive rendering (D3).
        unsafe { GetClientRect(self.hwnd, &mut rc) }?;
        let size = windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
            width: (rc.right - rc.left).max(1) as u32,
            height: (rc.bottom - rc.top).max(1) as u32,
        };
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES::default();
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: self.hwnd,
            pixelSize: size,
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        // SAFETY:
        // - Why unsafe is necessary: `CreateHwndRenderTarget` is a Direct2D COM FFI call.
        // - Preconditions: `self.hwnd` is valid and `size` is non-zero.
        // - Pointer/handle validity: `rt_props` and `hwnd_props` are valid stack structs.
        // - Ownership/lifetime assumptions: returned `ID2D1HwndRenderTarget` is COM-refcounted.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-id2d1factory-createhwndrendertarget
        // - Test coverage: interactive rendering (D3).
        let rt = unsafe {
            self.d2d_factory
                .CreateHwndRenderTarget(&rt_props, &hwnd_props)
        }?;
        // SAFETY:
        // - Why unsafe is necessary: `SetDpi` is a Direct2D COM FFI call.
        // - Preconditions: `rt` is a valid render target.
        // - Pointer/handle validity: managed by `ID2D1HwndRenderTarget`.
        // - Ownership/lifetime assumptions: value-only parameters.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-id2d1rendertarget-setdpi
        // - Test coverage: DPI scaling (M4).
        unsafe { rt.SetDpi(96.0, 96.0) };
        self.render_target = Some(rt);
        Ok(())
    }

    fn sync_scrollbar(&self) {
        let vis = self.visible_rows();
        let si = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_ALL,
            nMin: 0,
            nMax: (ITEM_COUNT as i32) - 1,
            nPage: vis as u32,
            nPos: self.scroll_top as i32,
            nTrackPos: 0,
        };
        // SAFETY:
        // - Why unsafe is necessary: `SetScrollInfo` is a Win32 FFI function.
        // - Preconditions: `self.hwnd` is a valid `WS_VSCROLL` window; `si.cbSize` is set.
        // - Pointer/handle validity: `&si` points to a valid stack `SCROLLINFO`.
        // - Ownership/lifetime assumptions: synchronous read by Win32.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setscrollinfo
        // - Test coverage: interactive scrolling (M2/D3).
        unsafe {
            SetScrollInfo(
                self.hwnd,
                windows::Win32::UI::WindowsAndMessaging::SB_VERT,
                &si,
                true,
            )
        };
    }

    fn invalidate(&self) {
        // SAFETY:
        // - Why unsafe is necessary: `InvalidateRect` is a Win32 FFI function.
        // - Preconditions: `self.hwnd` is valid.
        // - Pointer/handle validity: `None` invalidates entire client area.
        // - Ownership/lifetime assumptions: synchronous call.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-invalidaterect
        // - Test coverage: interactive rendering.
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    fn paint(&mut self) {
        let t0 = Instant::now();
        if self.ensure_render_target().is_err() {
            return;
        }
        let Some(rt) = self.render_target.clone() else {
            return;
        };
        let Some(fmt) = self.text_format.clone() else {
            return;
        };

        let mut rc = RECT::default();
        // SAFETY: `self.hwnd` is valid and `&mut rc` is a valid stack `RECT`.
        // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getclientrect
        let _ = unsafe { GetClientRect(self.hwnd, &mut rc) };
        let width = (rc.right - rc.left).max(1) as f32;
        let list_bottom = ((rc.bottom - rc.top) as f32 - self.edit_height()).max(1.0);
        let row_h = self.row_height();
        let status_h = self.status_height();
        let vis = self.visible_rows();
        let end_idx = (self.scroll_top + vis + 1).min(ITEM_COUNT);

        // SAFETY:
        // - Why unsafe is necessary: Direct2D drawing (`BeginDraw`, `Clear`, `FillRectangle`, `DrawTextW`, `EndDraw`)
        //   uses COM FFI calls.
        // - Preconditions: `rt` and `fmt` are valid Direct2D/DirectWrite interfaces created on this thread.
        // - Pointer/handle validity: text slices are UTF-16 locals valid for the duration of `DrawTextW`.
        // - Ownership/lifetime assumptions: brushes are COM-refcounted and dropped before `paint` returns.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-id2d1rendertarget-begindraw
        // - Test coverage: interactive rendering (D3).
        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&self.theme.bg));

            if let (Ok(fg_brush), Ok(sel_bg_brush), Ok(sel_fg_brush), Ok(status_brush)) = (
                rt.CreateSolidColorBrush(&self.theme.fg, None),
                rt.CreateSolidColorBrush(&self.theme.sel_bg, None),
                rt.CreateSolidColorBrush(&self.theme.sel_fg, None),
                rt.CreateSolidColorBrush(&self.theme.status_bg, None),
            ) {
                let status_rect = D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: width,
                    bottom: status_h,
                };
                rt.FillRectangle(&status_rect, &status_brush);
                let status_utf16: Vec<u16> = self.status_line.encode_utf16().collect();
                let status_text_rect = D2D_RECT_F {
                    left: 8.0 * self.scale(),
                    top: 4.0 * self.scale(),
                    right: width - 8.0 * self.scale(),
                    bottom: status_h,
                };
                rt.DrawText(
                    &status_utf16,
                    &fmt,
                    &status_text_rect,
                    &fg_brush,
                    windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                );

                for idx in self.scroll_top..end_idx {
                    let y = status_h + ((idx - self.scroll_top) as f32) * row_h;
                    if y >= list_bottom {
                        break;
                    }
                    let row_rect = D2D_RECT_F {
                        left: 0.0,
                        top: y,
                        right: width,
                        bottom: y + row_h,
                    };
                    let text_rect = D2D_RECT_F {
                        left: 10.0 * self.scale(),
                        top: y + 2.0 * self.scale(),
                        right: width - 10.0 * self.scale(),
                        bottom: y + row_h,
                    };
                    let label: Vec<u16> = item_name(idx).encode_utf16().collect();
                    if idx == self.selected {
                        rt.FillRectangle(&row_rect, &sel_bg_brush);
                        rt.DrawText(
                            &label,
                            &fmt,
                            &text_rect,
                            &sel_fg_brush,
                            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                        );
                    } else {
                        rt.DrawText(
                            &label,
                            &fmt,
                            &text_rect,
                            &fg_brush,
                            windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                }
            }

            if rt.EndDraw(None, None).is_err() {
                self.render_target = None;
            }
        }
        let elapsed_us = t0.elapsed().as_micros();
        self.last_paint_us = elapsed_us;
        self.paint_samples_us.push(elapsed_us);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        // SAFETY:
        // - Why unsafe is necessary: `CREATESTRUCTW` pointer and `SetWindowLongPtrW` are Win32 FFI.
        // - Preconditions: `lparam` points to `CREATESTRUCTW` during `WM_CREATE`.
        // - Pointer/handle validity: `lpCreateParams` is the `Rc<RefCell<AppState>>` raw pointer passed to `CreateWindowExW`.
        // - Ownership/lifetime assumptions: window holds the raw `Rc` pointer until `WM_DESTROY`.
        // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowlongptrw
        // - Test coverage: window lifecycle.
        unsafe {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        }
        return LRESULT(0);
    }

    // SAFETY: `GWLP_USERDATA` holds either 0 or the `Rc<RefCell<AppState>>` pointer set in `WM_CREATE`.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowlongptrw
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<AppState>;
    if ptr.is_null() {
        // SAFETY: `DefWindowProcW` is the standard Win32 default window procedure.
        // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-defwindowprocw
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: `ptr` remains valid until `WM_DESTROY` reclaims it via `Rc::from_raw`.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-destroy
    let state_rc = unsafe { &*ptr };

    match msg {
        WM_GETOBJECT => {
            if lparam.0 as u32 == OBJID_CLIENT.0 as u32 {
                let provider: IRawElementProviderSimple = ListUiaProvider {
                    hwnd_raw: hwnd.0 as isize,
                }
                .into();
                // SAFETY:
                // - Why unsafe is necessary: `UiaReturnRawElementProvider` is a Win32 UIA FFI function.
                // - Preconditions: `hwnd` is valid; `provider` implements `IRawElementProviderSimple`.
                // - Pointer/handle validity: `provider` is a valid COM interface.
                // - Ownership/lifetime assumptions: `UiaReturnRawElementProvider` marshals ownership to UIA.
                // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcoreapi/nf-uiautomationcoreapi-uiareturnrawelementprovider
                // - Test coverage: Inspect.exe M1 check.
                return unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &provider) };
            }
            // SAFETY: default handling for non-client `WM_GETOBJECT`.
            // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-defwindowprocw
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_SIZE => {
            let st = state_rc.borrow();
            let width = (lparam.0 & 0xFFFF) as u32;
            let height = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if let Some(rt) = st.render_target.as_ref() {
                let size = windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
                    width: width.max(1),
                    height: height.max(1),
                };
                // SAFETY: `rt` is a valid `ID2D1HwndRenderTarget` and `&size` is valid.
                // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-id2d1hwndrendertarget-resize
                let _ = unsafe { rt.Resize(&size) };
            }
            st.layout_edit_control();
            st.sync_scrollbar();
            st.invalidate();
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            // SAFETY: `SetFocus` returns keyboard focus to the list window when clicked.
            // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setfocus
            let _ = unsafe { SetFocus(Some(hwnd)) };
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            let suggested = lparam.0 as *const RECT;
            {
                let mut st = state_rc.borrow_mut();
                st.dpi = new_dpi.max(96);
                st.recreate_text_format();
                st.layout_edit_control();
                st.sync_scrollbar();
            }
            if !suggested.is_null() {
                // SAFETY:
                // - Why unsafe is necessary: `SetWindowPos` is a Win32 FFI function and `suggested` is a `WM_DPICHANGED` `RECT`.
                // - Preconditions: `lparam` points to the system-suggested `RECT` during `WM_DPICHANGED`.
                // - Pointer/handle validity: checked non-null.
                // - Ownership/lifetime assumptions: synchronous read.
                // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/hidpi/wm-dpichanged
                unsafe {
                    let r = &*suggested;
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                            | windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
                    );
                }
            }
            state_rc.borrow().invalidate();
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            let mut st = state_rc.borrow_mut();
            st.theme = query_theme_colors();
            st.invalidate();
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd_id = wparam.0 & 0xFFFF;
            let mut st = state_rc.borrow_mut();
            if cmd_id == CMD_OPEN {
                st.status_line = format!("Action: Open ({})", item_name(st.selected));
            } else if cmd_id == CMD_PROPERTIES {
                st.status_line = format!("Action: Properties ({})", item_name(st.selected));
            }
            st.invalidate();
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let vk = wparam.0 as u16;
            // SAFETY: `GetKeyState` is a Win32 FFI function taking a virtual-key code.
            // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getkeystate
            let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            // SAFETY: `GetKeyState` is a Win32 FFI function taking a virtual-key code.
            // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getkeystate
            let alt = unsafe { GetKeyState(VK_MENU.0 as i32) } < 0;

            if ctrl && vk == b'O' as u16 {
                let mut st = state_rc.borrow_mut();
                st.status_line = format!("Shortcut Ctrl+O: Open ({})", item_name(st.selected));
                st.invalidate();
                return LRESULT(0);
            }
            if alt && vk == VK_RETURN.0 {
                let mut st = state_rc.borrow_mut();
                st.status_line = format!(
                    "Shortcut Alt+Enter: Properties ({})",
                    item_name(st.selected)
                );
                st.invalidate();
                return LRESULT(0);
            }

            let mut st = state_rc.borrow_mut();
            let vis = st.visible_rows();
            let action = match vk {
                v if v == VK_UP.0 => Some(NavAction::Up),
                v if v == VK_DOWN.0 => Some(NavAction::Down),
                v if v == VK_HOME.0 => Some(NavAction::Home),
                v if v == VK_END.0 => Some(NavAction::End),
                v if v == VK_PRIOR.0 => Some(NavAction::PageUp { page_rows: vis }),
                v if v == VK_NEXT.0 => Some(NavAction::PageDown { page_rows: vis }),
                _ => None,
            };
            if let Some(act) = action {
                st.selected = move_selection(st.selected, ITEM_COUNT, act);
                st.scroll_top = ensure_visible(st.selected, st.scroll_top, vis);
                st.status_line = format!(
                    "Selected: {} (last paint: {} us, DPI: {})",
                    item_name(st.selected),
                    st.last_paint_us,
                    st.dpi
                );
                st.sync_scrollbar();
                st.invalidate();
                return LRESULT(0);
            }
            // SAFETY: default handling for unhandled keys.
            // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-defwindowprocw
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32)
                && !ch.is_control()
                && let Some(idx) = find_type_ahead(ITEM_COUNT, ch)
            {
                let mut st = state_rc.borrow_mut();
                let vis = st.visible_rows();
                st.selected = idx;
                st.scroll_top = ensure_visible(st.selected, st.scroll_top, vis);
                st.status_line = format!("Type-ahead '{ch}': {}", item_name(st.selected));
                st.sync_scrollbar();
                st.invalidate();
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_VSCROLL => {
            let req = (wparam.0 & 0xFFFF) as u32;
            let mut st = state_rc.borrow_mut();
            let vis = st.visible_rows();
            let max_top = ITEM_COUNT.saturating_sub(vis);
            let new_top = match req as i32 {
                x if x == SB_LINEUP.0 => st.scroll_top.saturating_sub(1),
                x if x == SB_LINEDOWN.0 => (st.scroll_top + 1).min(max_top),
                x if x == SB_PAGEUP.0 => st.scroll_top.saturating_sub(vis.max(1)),
                x if x == SB_PAGEDOWN.0 => (st.scroll_top + vis.max(1)).min(max_top),
                x if x == SB_THUMBTRACK.0 => ((wparam.0 >> 16) & 0xFFFF).min(max_top),
                _ => st.scroll_top,
            };
            st.scroll_top = new_top;
            st.sync_scrollbar();
            st.invalidate();
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            let mut st = state_rc.borrow_mut();
            let vis = st.visible_rows();
            let max_top = ITEM_COUNT.saturating_sub(vis);
            if delta > 0 {
                st.scroll_top = st.scroll_top.saturating_sub(3);
            } else if delta < 0 {
                st.scroll_top = (st.scroll_top + 3).min(max_top);
            }
            st.sync_scrollbar();
            st.invalidate();
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY:
            // - Why unsafe is necessary: `BeginPaint` / `EndPaint` are Win32 FFI functions.
            // - Preconditions: `hwnd` is valid inside `WM_PAINT`.
            // - Pointer/handle validity: `&mut ps` is a valid stack `PAINTSTRUCT`.
            // - Ownership/lifetime assumptions: paired `BeginPaint`/`EndPaint` on the same `hwnd`.
            // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-beginpaint
            // - Test coverage: interactive rendering (D3).
            unsafe {
                let _ = BeginPaint(hwnd, &mut ps);
            }
            state_rc.borrow_mut().paint();
            // SAFETY: paired `EndPaint` for `BeginPaint` above.
            // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-endpaint
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY:
            // - Why unsafe is necessary: reclaims the raw `Rc` stored in `GWLP_USERDATA` and calls `PostQuitMessage`.
            // - Preconditions: `ptr` was created via `Rc::into_raw` in `main`.
            // - Pointer/handle validity: zeroing `GWLP_USERDATA` prevents double-free.
            // - Ownership/lifetime assumptions: drops the final `Rc` on window destruction.
            // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-postquitmessage
            // - Test coverage: clean process exit.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Rc::from_raw(ptr));
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => {
            // SAFETY: standard Win32 default message processing.
            // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-defwindowprocw
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn create_app_menu() -> WinResult<HMENU> {
    // SAFETY:
    // - Why unsafe is necessary: `CreateMenu` and `AppendMenuW` are Win32 FFI functions.
    // - Preconditions: valid menu handles and null-terminated UTF-16 labels.
    // - Pointer/handle validity: `HMENU`s are attached to the window by `CreateWindowExW`.
    // - Ownership/lifetime assumptions: Windows owns and destroys the menu when the window is destroyed.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createmenu
    // - Test coverage: interactive menu check.
    unsafe {
        let menubar = CreateMenu()?;
        let file_menu = CreateMenu()?;
        AppendMenuW(file_menu, MF_STRING, CMD_OPEN, w!("&Open\tCtrl+O"))?;
        AppendMenuW(
            file_menu,
            MF_STRING,
            CMD_PROPERTIES,
            w!("&Properties\tAlt+Enter"),
        )?;
        AppendMenuW(menubar, MF_POPUP, file_menu.0 as usize, w!("&File"))?;
        Ok(menubar)
    }
}

fn parse_paint_log_arg() -> Option<PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|w| w[0] == "--paint-log")
        .map(|w| PathBuf::from(&w[1]))
}

fn write_paint_log(path: &std::path::Path, samples: &[u128]) {
    if samples.is_empty() {
        return;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let count = sorted.len();
    let sum: u128 = sorted.iter().sum();
    let mean_us = sum as f64 / count as f64;
    let p95_idx = ((count - 1) * 95) / 100;
    let p95_us = sorted[p95_idx];
    let max_us = sorted[count - 1];
    let body = format!(
        "samples={count}\nmean_us={mean_us:.2}\np95_us={p95_us}\nmax_us={max_us}\nraw_us={samples:?}\n"
    );
    let _ = std::fs::write(path, body);
}

fn main() -> WinResult<()> {
    let paint_log_path = parse_paint_log_arg();
    // SAFETY:
    // - Why unsafe is necessary: `CoInitializeEx` and `SetProcessDpiAwarenessContext` are Win32/COM FFI calls.
    // - Preconditions: called once on the UI thread before creating windows or COM objects.
    // - Pointer/handle validity: no raw pointers.
    // - Ownership/lifetime assumptions: paired with `CoUninitialize` at the end of `main`.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setprocessdpiawarenesscontext
    // - Test coverage: DPI scaling (M4) and COM initialization.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    // SAFETY: `D2D1CreateFactory` creates a single-threaded Direct2D factory.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/d2d1/nf-d2d1-d2d1createfactory
    let d2d_factory: ID2D1Factory = unsafe {
        D2D1CreateFactory(
            D2D1_FACTORY_TYPE_SINGLE_THREADED,
            Some(&D2D1_FACTORY_OPTIONS::default()),
        )?
    };
    // SAFETY: `DWriteCreateFactory` creates a shared DirectWrite factory.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-dwritecreatefactory
    let dwrite_factory: IDWriteFactory =
        unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };

    // SAFETY: `GetModuleHandleW(None)` returns the current executable's `HINSTANCE`.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/libloaderapi/nf-libloaderapi-getmodulehandlew
    let hinstance = unsafe { GetModuleHandleW(None)? };

    // SAFETY: `LoadCursorW` loads the standard system arrow cursor.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-loadcursorw
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };

    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance.into(),
        hCursor: cursor,
        lpszClassName: WINDOW_CLASS,
        ..Default::default()
    };
    // SAFETY: `RegisterClassW` registers `NexusWin32ProtoClass` for this process.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerclassw
    let _ = unsafe { RegisterClassW(&wc) };

    let state = Rc::new(RefCell::new(AppState {
        hwnd: HWND::default(),
        edit_hwnd: HWND::default(),
        dpi: 96,
        selected: 0,
        scroll_top: 0,
        status_line: "Ready — 10,000 virtualized items (Ctrl+O: Open, Alt+Enter: Properties)"
            .to_string(),
        theme: query_theme_colors(),
        d2d_factory,
        dwrite_factory,
        render_target: None,
        text_format: None,
        last_paint_us: 0,
        paint_samples_us: Vec::new(),
    }));

    let menu = create_app_menu()?;
    let raw_state = Rc::into_raw(Rc::clone(&state));
    // SAFETY:
    // - Why unsafe is necessary: `CreateWindowExW` is a Win32 FFI function.
    // - Preconditions: `WINDOW_CLASS` is registered; `raw_state` is a valid `Rc::into_raw` pointer.
    // - Pointer/handle validity: `WM_CREATE` stores `raw_state` in `GWLP_USERDATA`; `WM_DESTROY` drops it.
    // - Ownership/lifetime assumptions: `hwnd` is owned by the thread's message loop until `WM_DESTROY`.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-createwindowexw
    // - Test coverage: startup measurement (D6).
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            WINDOW_CLASS,
            w!("NEXUS FILES — Win32 prototype"),
            WS_OVERLAPPEDWINDOW | WS_VSCROLL,
            100,
            100,
            800 + windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(SM_CXVSCROLL),
            600,
            None,
            Some(menu),
            Some(hinstance.into()),
            Some(raw_state.cast()),
        )?
    };

    // SAFETY: `CreateWindowExW` creates the child `EDIT` control for IME testing (D2).
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/controls/edit-controls
    let edit_hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            800,
            BASE_EDIT_HEIGHT as i32,
            Some(hwnd),
            None,
            Some(hinstance.into()),
            None,
        )?
    };

    {
        let mut st = state.borrow_mut();
        st.hwnd = hwnd;
        st.edit_hwnd = edit_hwnd;
        // SAFETY: `GetDpiForWindow` returns the DPI for a valid `HWND`.
        // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getdpiforwindow
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        st.dpi = dpi.max(96);
        st.recreate_text_format();
        st.layout_edit_control();
        st.sync_scrollbar();
    }

    // SAFETY: `ShowWindow` displays the newly created window.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-showwindow
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };

    let mut msg = MSG::default();
    // SAFETY: `GetMessageW`, `TranslateMessage`, and `DispatchMessageW` pump the UI thread's message queue.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmessagew
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        // SAFETY: standard Win32 message translation and dispatch for `msg`.
        // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-dispatchmessagew
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    if let Some(path) = paint_log_path {
        write_paint_log(&path, &state.borrow().paint_samples_us);
    }

    // SAFETY: balances `CoInitializeEx` at the start of `main`.
    // Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-couninitialize
    unsafe { CoUninitialize() };
    Ok(())
}
