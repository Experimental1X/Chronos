//! Resolution, claiming, borderless `WM_NCHITTEST` chrome subclassing,
//! positioning, and keyboard hooks for native Win32 HWNDs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

use windows_core::Interface;
use windows_subset::Graphics::RectInt32;
use winui3::Microsoft::UI::Input::{InputNonClientPointerSource, NonClientRegionKind};
use winui3::Microsoft::UI::WindowId as WinUiWindowId;
use winui3::Microsoft::UI::Windowing::{AppWindow, OverlappedPresenter};

use crate::window::backdrop::{BackdropKind, apply_liquid_glass_frame};
use crate::window::chrome::{
    CHRONOS_METRICS, HitTestInput, TopBarDragLayout, compute_top_bar_drag_rects,
    hit_test_window_with_layout,
};

/// `GW_OWNER`.
const GW_OWNER: u32 = 4;
/// `GWLP_WNDPROC`.
const GWLP_WNDPROC: i32 = -4;
/// `GWL_STYLE`.
const GWL_STYLE: i32 = -16;
/// `GWL_EXSTYLE`.
const GWL_EXSTYLE: i32 = -20;
/// `WS_CLIPCHILDREN`.
const WS_CLIPCHILDREN: isize = 0x0200_0000;
/// `WS_CLIPSIBLINGS`.
const WS_CLIPSIBLINGS: isize = 0x0400_0000;
/// `SWP_NOSIZE`.
const SWP_NOSIZE: u32 = 0x0001;
/// `SWP_NOMOVE`.
const SWP_NOMOVE: u32 = 0x0002;
/// `SWP_NOZORDER`.
const SWP_NOZORDER: u32 = 0x0004;
/// `SWP_NOACTIVATE`.
const SWP_NOACTIVATE: u32 = 0x0010;
/// `SWP_FRAMECHANGED`.
const SWP_FRAMECHANGED: u32 = 0x0020;
/// `SWP_SHOWWINDOW`.
const SWP_SHOWWINDOW: u32 = 0x0040;
/// `SW_HIDE`.
const SW_HIDE: i32 = 0;
/// `SW_MAXIMIZE`.
const SW_MAXIMIZE: i32 = 3;
/// `SW_SHOW`.
const SW_SHOW: i32 = 5;
/// `SW_MINIMIZE`.
const SW_MINIMIZE: i32 = 6;
/// `SW_RESTORE`.
const SW_RESTORE: i32 = 9;
/// `RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN`.
const RDW_REFRESH_CHILD: u32 = 0x0181;
/// `HWND_TOP`.
const HWND_TOP: *mut core::ffi::c_void = core::ptr::null_mut();
/// `HWND_BOTTOM`.
const HWND_BOTTOM: *mut core::ffi::c_void = 1usize as *mut core::ffi::c_void;

const WM_SIZE: u32 = 0x0005;
const WM_CLOSE: u32 = 0x0010;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const SIZE_MINIMIZED: usize = 1;
const HTTRANSPARENT: isize = -1;
const SPI_GETWORKAREA: u32 = 0x0030;
const SM_CXSIZEFRAME: i32 = 32;
const SM_CYSIZEFRAME: i32 = 33;
const SM_CXPADDEDBORDER: i32 = 92;

const WH_KEYBOARD: i32 = 2;
const VK_TAB: u32 = 0x09;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const VK_F5: u32 = 0x74;
const VK_OEM_COMMA: u32 = 0xBC;

const MIN_WINDOW_WIDTH_DIPS: f64 = 720.0;
const MIN_WINDOW_HEIGHT_DIPS: f64 = 480.0;

static CLAIMED_WINDOWS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

/// Global browser shortcuts shared across WinUI controls and CEF viewports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutAction {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    FocusAddress,
    Reload,
    NewPrivateWindow,
    OpenSettings,
    ToggleSplitView,
    ToggleReaderMode,
    AddBookmark,
    SuggestUp,
    SuggestDown,
    DismissOverlay,
}

/// Maps keystroke modifiers + Win32 virtual-key code into a browser shortcut.
pub fn classify_shortcut(ctrl: bool, shift: bool, alt: bool, vk: u32) -> Option<ShortcutAction> {
    if vk == VK_F5 && !ctrl && !shift && !alt {
        return Some(ShortcutAction::Reload);
    }
    if !ctrl || alt {
        return None;
    }
    match vk {
        0x54 if !shift => Some(ShortcutAction::NewTab), // 'T'
        0x57 if !shift => Some(ShortcutAction::CloseTab), // 'W'
        0x44 if !shift => Some(ShortcutAction::AddBookmark), // 'D'
        0x4C if !shift => Some(ShortcutAction::FocusAddress), // 'L'
        0x52 if !shift => Some(ShortcutAction::Reload), // 'R'
        0x52 if shift => Some(ShortcutAction::ToggleReaderMode), // Ctrl+Shift+R
        0x4E if shift => Some(ShortcutAction::NewPrivateWindow), // Ctrl+Shift+N
        0x53 if shift => Some(ShortcutAction::ToggleSplitView), // Ctrl+Shift+S
        VK_OEM_COMMA if !shift => Some(ShortcutAction::OpenSettings), // Ctrl+,
        VK_TAB if shift => Some(ShortcutAction::PrevTab),
        VK_TAB => Some(ShortcutAction::NextTab),
        _ => None,
    }
}

#[repr(C)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[repr(C)]
struct NcCalcSizeParams {
    rgrc: [WinRect; 3],
    lppos: *mut core::ffi::c_void,
}

#[repr(C)]
struct MinMaxInfo {
    pt_reserved: WinPoint,
    pt_max_size: WinPoint,
    pt_max_position: WinPoint,
    pt_min_track_size: WinPoint,
    pt_max_track_size: WinPoint,
}

/// A native window handle.
///
/// The type is deliberately opaque: it is a raw `HWND` that is only ever
/// passed back to Win32, DWM, and CEF child parenting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeWindow {
    handle: *mut core::ffi::c_void,
}

// SAFETY: an HWND is a kernel object owned by the OS; Win32 child placement
// and DWM calls pass thread-safe handle references across the UI / CEF boundary.
unsafe impl Send for NativeWindow {}
unsafe impl Sync for NativeWindow {}

impl NativeWindow {
    /// Wraps a raw handle.
    ///
    /// # Safety
    ///
    /// `handle` must be a valid window handle, or null.
    pub const unsafe fn from_raw(handle: *mut core::ffi::c_void) -> Self {
        Self { handle }
    }

    /// The raw handle.
    pub const fn as_raw(&self) -> *mut core::ffi::c_void {
        self.handle
    }

    /// Integer representation for thread/cross-subsystem lookups.
    pub fn as_isize(&self) -> isize {
        self.handle as isize
    }

    /// Whether this handle refers to a non-null window.
    pub fn is_valid(&self) -> bool {
        !self.handle.is_null()
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(
        callback: Option<unsafe extern "system" fn(*mut core::ffi::c_void, isize) -> i32>,
        parameter: isize,
    ) -> i32;
    fn EnumChildWindows(
        parent: *mut core::ffi::c_void,
        callback: Option<unsafe extern "system" fn(*mut core::ffi::c_void, isize) -> i32>,
        parameter: isize,
    ) -> i32;
    fn GetWindowThreadProcessId(window: *mut core::ffi::c_void, process_id: *mut u32) -> u32;
    fn IsWindow(window: *mut core::ffi::c_void) -> i32;
    fn IsWindowVisible(window: *mut core::ffi::c_void) -> i32;
    fn IsZoomed(window: *mut core::ffi::c_void) -> i32;
    fn GetWindow(window: *mut core::ffi::c_void, cmd: u32) -> *mut core::ffi::c_void;
    fn GetParent(window: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn GetClassNameW(window: *mut core::ffi::c_void, class_name: *mut u16, max_count: i32) -> i32;
    fn GetWindowTextW(window: *mut core::ffi::c_void, text: *mut u16, max_count: i32) -> i32;
    fn SetWindowTextW(window: *mut core::ffi::c_void, text: *const u16) -> i32;
    fn GetClientRect(window: *mut core::ffi::c_void, rect: *mut WinRect) -> i32;
    fn ScreenToClient(window: *mut core::ffi::c_void, point: *mut WinPoint) -> i32;
    fn ClientToScreen(window: *mut core::ffi::c_void, point: *mut WinPoint) -> i32;
    fn GetDpiForWindow(window: *mut core::ffi::c_void) -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetWindowLongPtrW(window: *mut core::ffi::c_void, index: i32) -> isize;
    fn SetWindowLongPtrW(window: *mut core::ffi::c_void, index: i32, new_long: isize) -> isize;
    fn CallWindowProcW(
        prev_wnd_func: isize,
        hwnd: *mut core::ffi::c_void,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize;
    fn PostMessageW(hwnd: *mut core::ffi::c_void, msg: u32, w_param: usize, l_param: isize) -> i32;
    fn SystemParametersInfoW(
        ui_action: u32,
        ui_param: u32,
        pv_param: *mut core::ffi::c_void,
        f_win_ini: u32,
    ) -> i32;
    fn SetWindowPos(
        window: *mut core::ffi::c_void,
        insert_after: *mut core::ffi::c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn ShowWindowAsync(window: *mut core::ffi::c_void, cmd: i32) -> i32;
    fn DestroyWindow(window: *mut core::ffi::c_void) -> i32;
    fn RedrawWindow(
        window: *mut core::ffi::c_void,
        rect_update: *const WinRect,
        hrgn_update: *mut core::ffi::c_void,
        flags: u32,
    ) -> i32;
    fn SetWindowsHookExW(
        id_hook: i32,
        lpfn: Option<unsafe extern "system" fn(i32, usize, isize) -> isize>,
        hmod: *mut core::ffi::c_void,
        dw_thread_id: u32,
    ) -> *mut core::ffi::c_void;
    fn CallNextHookEx(
        hhk: *mut core::ffi::c_void,
        n_code: i32,
        w_param: usize,
        l_param: isize,
    ) -> isize;
    fn GetKeyState(n_virt_key: i32) -> i16;
    fn GetActiveWindow() -> *mut core::ffi::c_void;
    fn GetDC(window: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn ReleaseDC(window: *mut core::ffi::c_void, hdc: *mut core::ffi::c_void) -> i32;
    fn PrintWindow(
        window: *mut core::ffi::c_void,
        hdc_blt: *mut core::ffi::c_void,
        flags: u32,
    ) -> i32;
}

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(hwnd_new_owner: *mut core::ffi::c_void) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn CloseClipboard() -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut core::ffi::c_void;
    fn GlobalLock(mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn GlobalUnlock(mem: *mut core::ffi::c_void) -> i32;
    fn GlobalFree(mem: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
}

/// Reads the Win32 class name of `window` into a UTF-8 `String`.
fn window_class_name(window: *mut core::ffi::c_void) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `buf` is valid writable memory of `buf.len()` UTF-16 code units.
    let len = unsafe { GetClassNameW(window, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

/// Reads the current window caption text into a `String`.
fn window_title_text(window: *mut core::ffi::c_void) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: `buf` is valid writable UTF-16 buffer of `buf.len()` code units.
    let len = unsafe { GetWindowTextW(window, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

/// Adds `bits` to `window`'s Win32 style flags if not already set.
fn ensure_style_bits(window: *mut core::ffi::c_void, bits: isize) {
    // SAFETY: reading and updating GWL_STYLE on a live window handle.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_STYLE);
        if (style & bits) != bits {
            SetWindowLongPtrW(window, GWL_STYLE, style | bits);
        }
    }
}

/// Candidate windows collected during `EnumWindows`.
struct SearchState<'a> {
    target_pid: u32,
    fallback: *mut core::ffi::c_void,
    preferred: *mut core::ffi::c_void,
    claimed: &'a [isize],
    required_title: Option<&'a str>,
    excluded_titles: &'a [&'a str],
}

/// Enumerates visible, non-Chrome, top-level WinUI windows belonging to this process.
///
/// # Safety
///
/// `parameter` must be a valid pointer to [`SearchState`].
unsafe extern "system" fn enumerate_callback(
    window: *mut core::ffi::c_void,
    parameter: isize,
) -> i32 {
    // SAFETY: caller guarantees `parameter` points at a live `SearchState`.
    let state = unsafe { &mut *(parameter as *mut SearchState<'_>) };
    let mut pid: u32 = 0;

    // SAFETY: `GetWindowThreadProcessId` accepts a valid HWND from `EnumWindows`.
    unsafe {
        GetWindowThreadProcessId(window, &mut pid);
    }

    if pid != state.target_pid {
        return 1;
    }

    if state.claimed.contains(&(window as isize)) {
        return 1;
    }

    let unowned = unsafe { GetWindow(window, GW_OWNER) }.is_null();
    if !unowned || unsafe { IsWindowVisible(window) } == 0 {
        return 1;
    }

    let mut rect = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let has_area = unsafe { GetClientRect(window, &mut rect) } != 0
        && (rect.right - rect.left) > 0
        && (rect.bottom - rect.top) > 0;
    if !has_area {
        return 1;
    }

    let class_name = window_class_name(window);
    if class_name.starts_with("Chrome_") {
        return 1;
    }

    let title = window_title_text(window);
    if let Some(required) = state.required_title
        && !title.contains(required)
    {
        return 1;
    }
    if state
        .excluded_titles
        .iter()
        .any(|needle| !needle.is_empty() && title.contains(needle))
    {
        return 1;
    }

    if class_name == "WinUIDesktopWin32WindowClass" {
        state.preferred = window;
        return 0;
    }

    if state.fallback.is_null() {
        state.fallback = window;
    }

    1
}

/// State threaded through `EnumChildWindows` when adjusting sibling WinUI bridge HWNDs.
struct SiblingAdjustState<'a> {
    parent: *mut core::ffi::c_void,
    active_cefs: &'a [*mut core::ffi::c_void],
    send_to_bottom: bool,
}

/// Ensures direct non-CEF child windows (such as WinUI's `DesktopChildSiteBridge`)
/// clip siblings and optionally stay below active CEF child HWNDs.
///
/// # Safety
///
/// `parameter` must point to a live [`SiblingAdjustState`].
unsafe extern "system" fn adjust_sibling_callback(
    window: *mut core::ffi::c_void,
    parameter: isize,
) -> i32 {
    // SAFETY: caller guarantees `parameter` points at a valid `SiblingAdjustState`.
    let state = unsafe { &*(parameter as *const SiblingAdjustState<'_>) };
    if state.active_cefs.contains(&window) {
        return 1;
    }

    if unsafe { GetParent(window) } != state.parent {
        return 1;
    }

    let class_name = window_class_name(window);
    if class_name.starts_with("Chrome_") || class_name.starts_with("Intermediate D3D") {
        return 1;
    }

    ensure_style_bits(window, WS_CLIPSIBLINGS);
    if state.send_to_bottom {
        // SAFETY: `window` is a direct sibling child HWND of `state.parent`.
        unsafe {
            SetWindowPos(
                window,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    1
}

/// Finds the first visible WinUI top-level window without mutating claim state.
pub fn resolve_current_window() -> Option<NativeWindow> {
    find_matching_window(&[], None, &[])
}

/// Claims an unclaimed top-level WinUI window for a `BrowserShell` instance.
pub fn claim_next_window(excluded_titles: &[&str]) -> Option<NativeWindow> {
    let mut claimed = CLAIMED_WINDOWS.lock().ok()?;
    claimed.retain(|&raw| unsafe { IsWindow(raw as *mut core::ffi::c_void) } != 0);
    let win = find_matching_window(&claimed, None, excluded_titles)?;
    claimed.push(win.as_isize());
    drop(claimed);
    prepare_host_window(win, None, false);
    Some(win)
}

/// Claims an unclaimed top-level WinUI window whose caption contains `required_title`.
pub fn claim_matching_window(required_title: &str) -> Option<NativeWindow> {
    let mut claimed = CLAIMED_WINDOWS.lock().ok()?;
    claimed.retain(|&raw| unsafe { IsWindow(raw as *mut core::ffi::c_void) } != 0);
    let win = find_matching_window(&claimed, Some(required_title), &[])?;
    claimed.push(win.as_isize());
    drop(claimed);
    prepare_host_window(win, None, false);
    Some(win)
}

/// Releases a previously claimed top-level HWND when a window closes.
pub fn release_window(window: NativeWindow) {
    uninstall_borderless_chrome(window);
    uninstall_window_shortcut_hook(window);
    if let Ok(mut claimed) = CLAIMED_WINDOWS.lock() {
        claimed.retain(|&raw| raw != window.as_isize());
    }
}

fn find_matching_window(
    claimed: &[isize],
    required_title: Option<&str>,
    excluded_titles: &[&str],
) -> Option<NativeWindow> {
    let mut state = SearchState {
        target_pid: std::process::id(),
        fallback: std::ptr::null_mut(),
        preferred: std::ptr::null_mut(),
        claimed,
        required_title,
        excluded_titles,
    };

    // SAFETY: `enumerate_callback` is synchronous with `state` on the stack.
    unsafe {
        EnumWindows(Some(enumerate_callback), (&raw mut state) as isize);
    }

    let chosen = if !state.preferred.is_null() {
        state.preferred
    } else {
        state.fallback
    };

    if chosen.is_null() {
        None
    } else {
        // SAFETY: `chosen` is a live visible top-level HWND for this process.
        Some(unsafe { NativeWindow::from_raw(chosen) })
    }
}

/// Copies UTF-8 text to the Windows clipboard as `CF_UNICODETEXT`.
pub fn copy_text_to_clipboard(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len().saturating_mul(std::mem::size_of::<u16>());
    // SAFETY: standard Win32 clipboard ownership sequence with null checks.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if mem.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        let dst = GlobalLock(mem) as *mut u16;
        if dst.is_null() {
            let _ = GlobalFree(mem);
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        let _ = GlobalUnlock(mem);
        let ok = !SetClipboardData(CF_UNICODETEXT, mem).is_null();
        if !ok {
            let _ = GlobalFree(mem);
        }
        let _ = CloseClipboard();
        ok
    }
}

/// Sets the Win32 caption title of a top-level window.
pub fn set_window_title(window: NativeWindow, title: &str) {
    if !window.is_valid() {
        return;
    }
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `window` is checked non-null and `wide` is NUL-terminated UTF-16.
    unsafe {
        SetWindowTextW(window.as_raw(), wide.as_ptr());
    }
}

/// Minimizes a top-level window.
pub fn minimize_window(window: NativeWindow) {
    if !window.is_valid() {
        return;
    }
    // SAFETY: `window` is validated non-null.
    unsafe {
        ShowWindowAsync(window.as_raw(), SW_MINIMIZE);
    }
}

/// Returns whether a top-level window is currently maximized.
pub fn is_window_maximized(window: NativeWindow) -> bool {
    if !window.is_valid() {
        return false;
    }
    // SAFETY: `IsZoomed` safely inspects a valid HWND.
    unsafe { IsZoomed(window.as_raw()) != 0 }
}

/// Toggles between maximized and restored states, returning the new maximized state.
pub fn toggle_maximize_window(window: NativeWindow) -> bool {
    if !window.is_valid() {
        return false;
    }
    let currently_max = is_window_maximized(window);
    let cmd = if currently_max {
        SW_RESTORE
    } else {
        SW_MAXIMIZE
    };
    // SAFETY: `window` is validated non-null.
    unsafe {
        ShowWindowAsync(window.as_raw(), cmd);
    }
    !currently_max
}

/// Requests that Windows close a top-level window cleanly via `WM_CLOSE`.
pub fn close_window(window: NativeWindow) {
    if !window.is_valid() {
        return;
    }
    // SAFETY: posting `WM_CLOSE` to a valid HWND initiates standard teardown.
    unsafe {
        PostMessageW(window.as_raw(), WM_CLOSE, 0, 0);
    }
}

/// Registers native WinUI 3 `NonClientRegionKind::Caption` drag rectangles in
/// physical pixels on `InputNonClientPointerSource` so dragging the top bar
/// uses the OS compositor's non-client hit-testing and releases cleanly on
/// mouse-up with zero XAML pointer-capture interference.
pub fn apply_non_client_caption_rects(window: NativeWindow, layout: &TopBarDragLayout) {
    if !window.is_valid() {
        return;
    }
    let Some((px_w, _px_h)) = client_rect_pixels(window) else {
        return;
    };
    if px_w <= 0 {
        return;
    }
    let scale = window_scale_factor(window).max(1.0);
    let client_width_dips = f64::from(px_w) / scale;
    let is_maximized = is_window_maximized(window);
    let dip_rects =
        compute_top_bar_drag_rects(layout, client_width_dips, is_maximized, &CHRONOS_METRICS);
    let physical_rects: Vec<RectInt32> = dip_rects
        .into_iter()
        .filter_map(|r| {
            let x = (r.x * scale).round() as i32;
            let y = (r.y * scale).round() as i32;
            let width = (r.width * scale).round() as i32;
            let height = (r.height * scale).round() as i32;
            (width > 0 && height > 0).then_some(RectInt32 {
                X: x,
                Y: y,
                Width: width,
                Height: height,
            })
        })
        .collect();

    let key = window.as_isize();
    let rect_tuples: Vec<(i32, i32, i32, i32)> = physical_rects
        .iter()
        .map(|r| (r.X, r.Y, r.Width, r.Height))
        .collect();
    let unchanged = LAST_CAPTION_RECTS.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.get(&key).is_some_and(|prev| prev == &rect_tuples) {
            true
        } else {
            map.insert(key, rect_tuples);
            false
        }
    });
    if unchanged {
        return;
    }

    let window_id = WinUiWindowId {
        Value: window.as_isize() as usize as u64,
    };
    if let Ok(source) = InputNonClientPointerSource::GetForWindowId(window_id) {
        if physical_rects.is_empty() {
            let _ = source.ClearRegionRects(NonClientRegionKind::Caption);
        } else {
            let _ = source.SetRegionRects(NonClientRegionKind::Caption, &physical_rects);
        }
    }
}

/// Centers `window` inside the primary monitor's physical work area (excluding
/// the Windows taskbar) and clamps its size so all edges and caption buttons
/// fit cleanly on screen without double-scaling DPI.
pub fn center_and_fit_window_to_work_area(window: NativeWindow) {
    if !window.is_valid() {
        return;
    }
    let mut work = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `work` is valid writable stack memory for `SPI_GETWORKAREA`.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            (&raw mut work) as *mut core::ffi::c_void,
            0,
        )
    };
    if ok == 0 {
        return;
    }
    let work_w = (work.right - work.left).max(640);
    let work_h = (work.bottom - work.top).max(480);
    let scale = window_scale_factor(window).max(1.0);

    let max_w = ((f64::from(work_w) * 0.85).round() as i32)
        .min(work_w - 40)
        .max(480);
    let max_h = ((f64::from(work_h) * 0.85).round() as i32)
        .min(work_h - 40)
        .max(360);
    let win_w = ((1280.0 * scale).round() as i32).min(max_w);
    let win_h = ((820.0 * scale).round() as i32).min(max_h);
    let x = work.left + (work_w - win_w) / 2;
    let y = work.top + (work_h - win_h) / 2;

    // SAFETY: single physical-pixel `SetWindowPos` on a live top-level HWND.
    unsafe {
        SetWindowPos(
            window.as_raw(),
            std::ptr::null_mut(),
            x,
            y,
            win_w,
            win_h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Resizes a top-level window using logical DIP dimensions scaled for its DPI.
pub fn resize_top_level_window(window: NativeWindow, logical_w: f64, logical_h: f64) {
    if !window.is_valid() {
        return;
    }
    let scale = window_scale_factor(window);
    let px_w = (logical_w * scale).round() as i32;
    let px_h = (logical_h * scale).round() as i32;
    // SAFETY: `SetWindowPos` updates window size without moving or activating.
    unsafe {
        SetWindowPos(
            window.as_raw(),
            std::ptr::null_mut(),
            0,
            0,
            px_w.max(320),
            px_h.max(240),
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Returns whether `window` is still a valid, visible window with non-zero area.
pub fn is_window_usable(window: NativeWindow) -> bool {
    if !window.is_valid() {
        return false;
    }
    // SAFETY: checking basic handle validity/visibility on Win32 HWND.
    let alive = unsafe { IsWindow(window.as_raw()) } != 0;
    let visible = unsafe { IsWindowVisible(window.as_raw()) } != 0;
    if !alive || !visible {
        return false;
    }
    client_rect_pixels(window).is_some_and(|(w, h)| w > 0 && h > 0)
}

/// Returns the client area `(width, height)` of `window` in physical pixels.
pub fn client_rect_pixels(window: NativeWindow) -> Option<(i32, i32)> {
    if !window.is_valid() {
        return None;
    }
    let mut rect = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `rect` is valid writable stack memory.
    if unsafe { GetClientRect(window.as_raw(), &mut rect) } == 0 {
        return None;
    }
    Some((rect.right - rect.left, rect.bottom - rect.top))
}

/// Returns the Win32 DPI scale factor (`dpi / 96.0`) for `window`.
pub fn window_scale_factor(window: NativeWindow) -> f64 {
    if !window.is_valid() {
        return 1.0;
    }
    // SAFETY: `GetDpiForWindow` safely returns 0 on invalid handles.
    let dpi = unsafe { GetDpiForWindow(window.as_raw()) };
    if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 }
}

/// Applies `WS_CLIPCHILDREN | WS_CLIPSIBLINGS` to `parent` and configures
/// WinUI's child bridge HWNDs so they do not occlude visible CEF viewports.
pub fn prepare_host_window_multi(
    parent: NativeWindow,
    active_cefs: &[NativeWindow],
    send_bridges_to_bottom: bool,
) {
    if !parent.is_valid() {
        return;
    }
    ensure_style_bits(parent.as_raw(), WS_CLIPCHILDREN | WS_CLIPSIBLINGS);

    let cef_ptrs: Vec<*mut core::ffi::c_void> =
        active_cefs.iter().map(NativeWindow::as_raw).collect();
    let state = SiblingAdjustState {
        parent: parent.as_raw(),
        active_cefs: &cef_ptrs,
        send_to_bottom: send_bridges_to_bottom,
    };
    // SAFETY: `adjust_sibling_callback` is synchronous with `state` alive on stack.
    unsafe {
        EnumChildWindows(
            parent.as_raw(),
            Some(adjust_sibling_callback),
            (&raw const state) as isize,
        );
    }
}

/// Single-viewport convenience wrapper around [`prepare_host_window_multi`].
pub fn prepare_host_window(
    parent: NativeWindow,
    cef_child: Option<NativeWindow>,
    send_bridges_to_bottom: bool,
) {
    let slice: Vec<NativeWindow> = cef_child.into_iter().collect();
    prepare_host_window_multi(parent, &slice, send_bridges_to_bottom);
}

/// Repositions, resizes, and updates Z-order/visibility for a CEF child `HWND`.
pub fn set_child_bounds(
    window: NativeWindow,
    parent: NativeWindow,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    visible: bool,
    active_cefs: &[NativeWindow],
) {
    if !window.is_valid() {
        return;
    }
    ensure_style_bits(window.as_raw(), WS_CLIPSIBLINGS | WS_CLIPCHILDREN);
    prepare_host_window_multi(parent, active_cefs, visible);

    const SWP_NOCOPYBITS: u32 = 0x0100;
    let flags = if visible {
        SWP_NOACTIVATE | SWP_NOCOPYBITS | SWP_SHOWWINDOW
    } else {
        SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS
    };
    let insert_after = if visible {
        HWND_TOP
    } else {
        std::ptr::null_mut()
    };

    // SAFETY: `window` is a live child HWND; `HWND_TOP` + `SWP_SHOWWINDOW` ensures
    // WinUI's `DesktopChildSiteBridge` does not occlude the Chromium surface.
    unsafe {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
        }
        SetWindowPos(
            window.as_raw(),
            insert_after,
            x,
            y,
            width.max(1),
            height.max(1),
            flags,
        );
        if visible {
            let _ = ShowWindow(window.as_raw(), SW_SHOW);
            RedrawWindow(
                window.as_raw(),
                std::ptr::null(),
                std::ptr::null_mut(),
                RDW_REFRESH_CHILD,
            );
        } else {
            let _ = ShowWindow(window.as_raw(), SW_HIDE);
        }
    }
}

/// Raises a visible child `HWND` above WinUI sibling bridges without stealing focus,
/// or hides it while a tab is in the background or an overlay popover is open.
pub fn set_child_visible(window: NativeWindow, visible: bool) {
    if !window.is_valid() {
        return;
    }
    // SAFETY: `window` is a live child HWND.
    unsafe {
        if visible {
            ShowWindowAsync(window.as_raw(), SW_SHOW);
            SetWindowPos(
                window.as_raw(),
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        } else {
            ShowWindowAsync(window.as_raw(), SW_HIDE);
        }
    }
}

/// Destroys a single child CEF HWND without sending `WM_CLOSE` to its parent.
pub fn destroy_child_window(child: NativeWindow) {
    if !child.is_valid() {
        return;
    }
    // SAFETY: `IsWindow` validates the handle before tearing down only this child HWND.
    unsafe {
        if IsWindow(child.as_raw()) != 0 {
            DestroyWindow(child.as_raw());
        }
    }
}

struct BorderlessSubclass {
    prev_proc: isize,
    layout: TopBarDragLayout,
    bridge_hwnds: Vec<isize>,
}

struct BridgeSubclass {
    prev_proc: isize,
    parent_hwnd: isize,
}

thread_local! {
    static LAST_CAPTION_RECTS: RefCell<HashMap<isize, Vec<(i32, i32, i32, i32)>>> =
        RefCell::new(HashMap::new());
    static BORDERLESS_SUBCLASSES: RefCell<HashMap<isize, BorderlessSubclass>> =
        RefCell::new(HashMap::new());
    static BRIDGE_SUBCLASSES: RefCell<HashMap<isize, BridgeSubclass>> =
        RefCell::new(HashMap::new());
}

struct BridgeCollect {
    found: Vec<*mut core::ffi::c_void>,
}

unsafe extern "system" fn collect_winui_descendants_callback(
    window: *mut core::ffi::c_void,
    parameter: isize,
) -> i32 {
    // SAFETY: `parameter` points to a live `BridgeCollect` on the caller's stack.
    let state = unsafe { &mut *(parameter as *mut BridgeCollect) };
    let class_name = window_class_name(window);
    if class_name.starts_with("Chrome_") || class_name.starts_with("Intermediate D3D") {
        return 1;
    }
    if class_name.contains("DesktopChildSiteBridge")
        || class_name.contains("InputSite")
        || class_name.contains("ContentWindowSiteBridge")
        || class_name.contains("DesktopWindowContentBridge")
    {
        state.found.push(window);
    }
    1
}

fn subclass_winui_descendants(parent: NativeWindow) -> Vec<isize> {
    let mut collect = BridgeCollect { found: Vec::new() };
    // SAFETY: synchronous descendant enumeration with `collect` live on stack.
    unsafe {
        EnumChildWindows(
            parent.as_raw(),
            Some(collect_winui_descendants_callback),
            (&raw mut collect) as isize,
        );
    }

    let parent_key = parent.as_isize();
    let bridge_proc = bridge_nchittest_wndproc as *const () as usize as isize;
    let mut attached = Vec::new();
    for child in collect.found {
        let bk = child as isize;
        let already = BRIDGE_SUBCLASSES.with(|cell| cell.borrow().contains_key(&bk));
        if already {
            continue;
        }
        // SAFETY: subclassing WinUI's bridge/InputSite descendant HWND on UI thread.
        let prev = unsafe { SetWindowLongPtrW(child, GWLP_WNDPROC, bridge_proc) };
        if prev != 0 {
            BRIDGE_SUBCLASSES.with(|cell| {
                cell.borrow_mut().insert(
                    bk,
                    BridgeSubclass {
                        prev_proc: prev,
                        parent_hwnd: parent_key,
                    },
                );
            });
            attached.push(bk);
        }
    }
    attached
}

/// Installs borderless custom title bar framing (`WM_NCCALCSIZE`, `WM_NCHITTEST`,
/// `WM_GETMINMAXINFO`), Windows 11 rounded corners, and DWM Liquid Glass sheet
/// extension on `window`.
pub fn install_borderless_chrome(window: NativeWindow, top_bar_height_dips: f64) {
    if !window.is_valid() {
        return;
    }

    let key = window.as_isize();
    let already_installed = BORDERLESS_SUBCLASSES.with(|cell| cell.borrow().contains_key(&key));
    if already_installed {
        update_borderless_chrome_height(window, top_bar_height_dips);
        return;
    }

    let bridge_hwnds = subclass_winui_descendants(window);
    let layout = TopBarDragLayout {
        top_bar_height: top_bar_height_dips,
        ..TopBarDragLayout::default()
    };

    let main_proc = borderless_wndproc as *const () as usize as isize;
    // SAFETY: subclassing the top-level WinUI HWND on its owning UI thread.
    let prev_proc = unsafe { SetWindowLongPtrW(window.as_raw(), GWLP_WNDPROC, main_proc) };
    if prev_proc != 0 {
        BORDERLESS_SUBCLASSES.with(|cell| {
            cell.borrow_mut().insert(
                key,
                BorderlessSubclass {
                    prev_proc,
                    layout,
                    bridge_hwnds,
                },
            );
        });
    }

    let _ = apply_liquid_glass_frame(window, BackdropKind::Acrylic);
    center_and_fit_window_to_work_area(window);
    apply_non_client_caption_rects(window, &layout);
}

/// Updates the live top-bar drag layout used by `WM_NCHITTEST` and subclasses
/// any newly created WinUI `InputSite` / bridge descendant HWNDs.
pub fn update_borderless_chrome_layout(window: NativeWindow, layout: TopBarDragLayout) {
    if !window.is_valid() {
        return;
    }
    let newly_attached = subclass_winui_descendants(window);
    BORDERLESS_SUBCLASSES.with(|cell| {
        if let Some(entry) = cell.borrow_mut().get_mut(&window.as_isize()) {
            entry.layout = layout;
            entry.bridge_hwnds.extend(newly_attached);
        }
    });
    apply_non_client_caption_rects(window, &layout);
}

/// Updates the top bar DIP height used by the borderless `WM_NCHITTEST` subclass.
#[allow(dead_code)]
pub fn update_borderless_chrome_height(window: NativeWindow, top_bar_height_dips: f64) {
    if !window.is_valid() {
        return;
    }
    let newly_attached = subclass_winui_descendants(window);
    let updated_layout = BORDERLESS_SUBCLASSES.with(|cell| {
        if let Some(entry) = cell.borrow_mut().get_mut(&window.as_isize()) {
            entry.layout.top_bar_height = top_bar_height_dips;
            entry.bridge_hwnds.extend(newly_attached);
            Some(entry.layout)
        } else {
            None
        }
    });
    if let Some(layout) = updated_layout {
        apply_non_client_caption_rects(window, &layout);
    }
}

/// Restores original Win32 window procedures when a borderless window closes.
pub fn uninstall_borderless_chrome(window: NativeWindow) {
    if !window.is_valid() {
        return;
    }
    let key = window.as_isize();
    let removed = BORDERLESS_SUBCLASSES.with(|cell| cell.borrow_mut().remove(&key));
    if let Some(entry) = removed {
        for bridge_hwnd in entry.bridge_hwnds {
            if bridge_hwnd != 0 {
                let bridge_removed =
                    BRIDGE_SUBCLASSES.with(|cell| cell.borrow_mut().remove(&bridge_hwnd));
                if let Some(b) = bridge_removed {
                    let b_raw = bridge_hwnd as *mut core::ffi::c_void;
                    // SAFETY: restoring previous WNDPROC while HWND is still valid.
                    if unsafe { IsWindow(b_raw) } != 0 {
                        unsafe {
                            SetWindowLongPtrW(b_raw, GWLP_WNDPROC, b.prev_proc);
                        }
                    }
                }
            }
        }
        // SAFETY: restoring previous WNDPROC while HWND is still valid.
        if unsafe { IsWindow(window.as_raw()) } != 0 {
            unsafe {
                SetWindowLongPtrW(window.as_raw(), GWLP_WNDPROC, entry.prev_proc);
            }
        }
    }
}

fn evaluate_nchittest_for_parent(
    parent_hwnd: *mut core::ffi::c_void,
    l_param: isize,
    layout: &TopBarDragLayout,
) -> crate::window::chrome::HitTestRegion {
    let screen_x = (l_param as i32) as i16 as i32;
    let screen_y = ((l_param >> 16) as i32) as i16 as i32;
    let mut pt = WinPoint {
        x: screen_x,
        y: screen_y,
    };
    let mut rect = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `parent_hwnd` is the active window receiving `WM_NCHITTEST`.
    let (ok_pt, ok_rect, is_max) = unsafe {
        (
            ScreenToClient(parent_hwnd, &raw mut pt) != 0,
            GetClientRect(parent_hwnd, &raw mut rect) != 0,
            IsZoomed(parent_hwnd) != 0,
        )
    };
    if !ok_pt || !ok_rect {
        return crate::window::chrome::HitTestRegion::Client;
    }

    // SAFETY: `parent_hwnd` is valid during window message dispatch.
    let scale = window_scale_factor(unsafe { NativeWindow::from_raw(parent_hwnd) }).max(1.0);
    let input = HitTestInput {
        x: f64::from(pt.x) / scale,
        y: f64::from(pt.y) / scale,
        client_width: f64::from(rect.right - rect.left) / scale,
        client_height: f64::from(rect.bottom - rect.top) / scale,
        top_bar_height: layout.top_bar_height,
        is_maximized: is_max,
    };
    hit_test_window_with_layout(input, &CHRONOS_METRICS, layout)
}

unsafe extern "system" fn borderless_wndproc(
    hwnd: *mut core::ffi::c_void,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    let key = hwnd as isize;
    let entry =
        BORDERLESS_SUBCLASSES.with(|cell| cell.borrow().get(&key).map(|e| (e.prev_proc, e.layout)));
    let Some((prev_proc, layout)) = entry else {
        return 0;
    };

    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_MOUSEACTIVATE: u32 = 0x0021;
    const MA_ACTIVATE: isize = 1;

    match msg {
        WM_ERASEBKGND => {
            return 1;
        }
        WM_CLOSE => {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn PostQuitMessage(exit_code: i32);
            }
            mark_shutting_down();
            spawn_forced_exit_watchdog(1500);
            destroy_all_secondary_windows();
            // SAFETY: posting WM_QUIT breaks the WinUI message loop cleanly.
            unsafe {
                PostQuitMessage(0);
            }
        }
        WM_MOUSEACTIVATE => {
            return MA_ACTIVATE;
        }
        WM_NCCALCSIZE if w_param != 0 => {
            // SAFETY: when `w_param != 0`, `l_param` points to `NCCALCSIZE_PARAMS`.
            if unsafe { IsZoomed(hwnd) } != 0 {
                let params = unsafe { &mut *(l_param as *mut NcCalcSizeParams) };
                let pad = unsafe { GetSystemMetrics(SM_CXPADDEDBORDER) };
                let inset_x = unsafe { GetSystemMetrics(SM_CXSIZEFRAME) } + pad;
                let inset_y = unsafe { GetSystemMetrics(SM_CYSIZEFRAME) } + pad;
                params.rgrc[0].left += inset_x;
                params.rgrc[0].top += inset_y;
                params.rgrc[0].right -= inset_x;
                params.rgrc[0].bottom -= inset_y;
            }
            return 0;
        }
        WM_NCHITTEST => {
            let region = evaluate_nchittest_for_parent(hwnd, l_param, &layout);
            if region.is_non_client_passthrough() {
                return region.to_win32_ht();
            }
        }
        WM_GETMINMAXINFO => {
            // SAFETY: `l_param` points to a valid `MINMAXINFO` struct for this message.
            let mmi = unsafe { &mut *(l_param as *mut MinMaxInfo) };
            let scale = window_scale_factor(unsafe { NativeWindow::from_raw(hwnd) }).max(1.0);
            mmi.pt_min_track_size.x = (MIN_WINDOW_WIDTH_DIPS * scale).round() as i32;
            mmi.pt_min_track_size.y = (MIN_WINDOW_HEIGHT_DIPS * scale).round() as i32;
            return 0;
        }
        WM_NCDESTROY => {
            BORDERLESS_SUBCLASSES.with(|cell| {
                cell.borrow_mut().remove(&key);
            });
            // SAFETY: restore original WNDPROC before final destruction.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, prev_proc);
            }
        }
        _ => {}
    }

    // SAFETY: forwarding unhandled messages to the original WinUI WNDPROC.
    let result = unsafe { CallWindowProcW(prev_proc, hwnd, msg, w_param, l_param) };
    if msg == WM_SIZE && w_param != SIZE_MINIMIZED {
        // SAFETY: `hwnd` is the live top-level window receiving `WM_SIZE`.
        apply_non_client_caption_rects(unsafe { NativeWindow::from_raw(hwnd) }, &layout);
    }
    result
}

unsafe extern "system" fn bridge_nchittest_wndproc(
    hwnd: *mut core::ffi::c_void,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    let key = hwnd as isize;
    let entry = BRIDGE_SUBCLASSES.with(|cell| {
        cell.borrow()
            .get(&key)
            .map(|e| (e.prev_proc, e.parent_hwnd))
    });
    let Some((prev_proc, parent_key)) = entry else {
        return 0;
    };

    if msg == WM_NCHITTEST {
        let layout = BORDERLESS_SUBCLASSES.with(|cell| {
            cell.borrow()
                .get(&parent_key)
                .map(|e| e.layout)
                .unwrap_or_default()
        });
        let parent_raw = parent_key as *mut core::ffi::c_void;
        let region = evaluate_nchittest_for_parent(parent_raw, l_param, &layout);
        if region.is_non_client_passthrough() {
            return HTTRANSPARENT;
        }
    } else if msg == WM_NCDESTROY {
        BRIDGE_SUBCLASSES.with(|cell| {
            cell.borrow_mut().remove(&key);
        });
        // SAFETY: restoring original bridge WNDPROC before final teardown.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, prev_proc);
        }
    }

    // SAFETY: forwarding all other messages to WinUI's bridge WNDPROC.
    unsafe { CallWindowProcW(prev_proc, hwnd, msg, w_param, l_param) }
}

struct HookThreadState {
    hook: *mut core::ffi::c_void,
    handlers: HashMap<isize, Box<dyn Fn(ShortcutAction)>>,
}

thread_local! {
    static HOOK_STATE: RefCell<HookThreadState> = RefCell::new(HookThreadState {
        hook: std::ptr::null_mut(),
        handlers: HashMap::new(),
    });
}

/// Installs a UI-thread `WH_KEYBOARD` hook scoped to `window` so browser
/// shortcuts (`Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`, `Ctrl+L`, etc.) still fire when
/// WinUI controls such as the address `TextBox` have keyboard focus.
pub fn install_window_shortcut_hook(window: NativeWindow, handler: Box<dyn Fn(ShortcutAction)>) {
    if !window.is_valid() {
        return;
    }
    HOOK_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.handlers.insert(window.as_isize(), handler);
        if state.hook.is_null() {
            // SAFETY: thread-local WH_KEYBOARD hook on the calling WinUI thread.
            let tid = unsafe { GetCurrentThreadId() };
            let hook = unsafe {
                SetWindowsHookExW(
                    WH_KEYBOARD,
                    Some(keyboard_hook_proc),
                    std::ptr::null_mut(),
                    tid,
                )
            };
            state.hook = hook;
        }
    });
}

/// Unregisters the UI-thread shortcut callback for `window`.
pub fn uninstall_window_shortcut_hook(window: NativeWindow) {
    HOOK_STATE.with(|cell| {
        cell.borrow_mut().handlers.remove(&window.as_isize());
    });
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, w_param: usize, l_param: isize) -> isize {
    let mut handled = false;
    let hook_handle = HOOK_STATE.with(|cell| {
        let state = cell.borrow();
        if code >= 0 {
            let flags = l_param as u32;
            let key_down = (flags & 0x8000_0000) == 0;
            let initial_press = (flags & 0x4000_0000) == 0;
            if key_down && initial_press {
                // SAFETY: reading keyboard modifier and foreground/active handle.
                let (ctrl, shift, alt, active) = unsafe {
                    (
                        GetKeyState(VK_CONTROL) < 0,
                        GetKeyState(VK_SHIFT) < 0,
                        GetKeyState(VK_MENU) < 0,
                        GetActiveWindow() as isize,
                    )
                };
                let vk = w_param as u32;
                if let Some(action) = classify_shortcut(ctrl, shift, alt, vk)
                    && let Some(cb) = state.handlers.get(&active)
                {
                    cb(action);
                    handled = true;
                } else if !ctrl
                    && !shift
                    && !alt
                    && (vk == 0x26 || vk == 0x28 || vk == 0x1B)
                    && let Some(cb) = state.handlers.get(&active)
                {
                    cb(match vk {
                        0x26 => ShortcutAction::SuggestUp,
                        0x28 => ShortcutAction::SuggestDown,
                        _ => ShortcutAction::DismissOverlay,
                    });
                }
            }
        }
        state.hook
    });

    if handled {
        return 1;
    }
    // SAFETY: chaining unhandled messages to next hook in Windows chain.
    unsafe { CallNextHookEx(hook_handle, code, w_param, l_param) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_handle_is_not_valid() {
        // SAFETY: null is explicitly allowed by `from_raw`.
        let window = unsafe { NativeWindow::from_raw(std::ptr::null_mut()) };
        assert!(!window.is_valid());
    }

    #[test]
    fn resolving_never_panics() {
        let _ = resolve_current_window();
    }

    #[test]
    fn shortcut_classification_matches_chronos_bindings() {
        assert_eq!(
            classify_shortcut(true, false, false, 0x54),
            Some(ShortcutAction::NewTab)
        );
        assert_eq!(
            classify_shortcut(true, false, false, 0x57),
            Some(ShortcutAction::CloseTab)
        );
        assert_eq!(
            classify_shortcut(true, false, false, 0x4C),
            Some(ShortcutAction::FocusAddress)
        );
        assert_eq!(
            classify_shortcut(true, true, false, 0x4E),
            Some(ShortcutAction::NewPrivateWindow)
        );
        assert_eq!(
            classify_shortcut(true, false, false, VK_TAB),
            Some(ShortcutAction::NextTab)
        );
        assert_eq!(
            classify_shortcut(true, true, false, VK_TAB),
            Some(ShortcutAction::PrevTab)
        );
        assert_eq!(
            classify_shortcut(true, false, false, VK_OEM_COMMA),
            Some(ShortcutAction::OpenSettings)
        );
        assert_eq!(classify_shortcut(false, false, false, 0x54), None);
    }
}

/// Saves a Windows `.url` Internet Shortcut file into `dir` for quick desktop/file sharing.
pub fn save_url_shortcut(
    dir: &std::path::Path,
    title: &str,
    url: &str,
) -> Result<std::path::PathBuf, String> {
    if url.trim().is_empty() {
        return Err("No active page URL to save.".to_owned());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("failed to create directory: {e}"))?;
    let slug: String = title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .chars()
        .take(48)
        .collect();
    let filename = if slug.is_empty() {
        "Chronos-Navi-Link.url".to_owned()
    } else {
        format!("{slug}.url")
    };
    let path = dir.join(filename);
    let body = format!("[InternetShortcut]\r\nURL={}\r\n", url.trim());
    std::fs::write(&path, body).map_err(|e| format!("failed to write shortcut: {e}"))?;
    Ok(path)
}

/// Triggers the Windows native share / handoff flow for `url` (copies to clipboard and
/// launches Windows shell share / mailto fallback).
pub fn trigger_windows_share(url: &str, title: &str) -> String {
    let clean_url = url.trim();
    if clean_url.is_empty() {
        return "No active URL to share.".to_owned();
    }
    let _ = copy_text_to_clipboard(clean_url);
    let encoded_subject = title.replace(' ', "%20");
    let encoded_body = clean_url.replace(' ', "%20");
    let mailto = format!("mailto:?subject={encoded_subject}&body={encoded_body}");
    let launched = std::process::Command::new("cmd")
        .args(["/C", "start", "", &mailto])
        .spawn()
        .is_ok();
    if launched {
        "Link copied & Windows Share mail handler launched.".to_owned()
    } else {
        "Link copied to Windows clipboard for sharing.".to_owned()
    }
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(hdc: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn CreateCompatibleBitmap(
        hdc: *mut core::ffi::c_void,
        cx: i32,
        cy: i32,
    ) -> *mut core::ffi::c_void;
    fn SelectObject(
        hdc: *mut core::ffi::c_void,
        obj: *mut core::ffi::c_void,
    ) -> *mut core::ffi::c_void;
    fn SetStretchBltMode(hdc: *mut core::ffi::c_void, mode: i32) -> i32;
    fn SetBrushOrgEx(hdc: *mut core::ffi::c_void, x: i32, y: i32, pt: *mut WinPoint) -> i32;
    fn StretchBlt(
        hdc_dest: *mut core::ffi::c_void,
        x_dest: i32,
        y_dest: i32,
        w_dest: i32,
        h_dest: i32,
        hdc_src: *mut core::ffi::c_void,
        x_src: i32,
        y_src: i32,
        w_src: i32,
        h_src: i32,
        rop: u32,
    ) -> i32;
    fn GetDIBits(
        hdc: *mut core::ffi::c_void,
        hbm: *mut core::ffi::c_void,
        start: u32,
        c_lines: u32,
        lpv_bits: *mut core::ffi::c_void,
        lpbmi: *mut BitmapInfoHeader,
        usage: u32,
    ) -> i32;
    fn DeleteObject(ho: *mut core::ffi::c_void) -> i32;
    fn DeleteDC(hdc: *mut core::ffi::c_void) -> i32;
}

/// Captures a live visual thumbnail snapshot of a child `HWND` (such as a CEF
/// viewport) using `PrintWindow(PW_RENDERFULLCONTENT)` and `HALFTONE` scaling,
/// writing a standard 32-bit Windows BMP file to `out_path`.
pub fn capture_window_thumbnail_bmp(
    window: NativeWindow,
    out_path: &std::path::Path,
    thumb_w: u32,
    thumb_h: u32,
) -> bool {
    const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;
    const HALFTONE: i32 = 4;
    const SRCCOPY: u32 = 0x00CC_0020;
    const DIB_RGB_COLORS: u32 = 0;

    if !window.is_valid() || thumb_w == 0 || thumb_h == 0 {
        return false;
    }
    let hwnd = window.as_raw();
    unsafe {
        if IsWindow(hwnd) == 0 || IsWindowVisible(hwnd) == 0 {
            return false;
        }
        let mut rect = WinRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetClientRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let src_w = rect.right - rect.left;
        let src_h = rect.bottom - rect.top;
        if src_w < 32 || src_h < 32 {
            return false;
        }

        let screen_dc = GetDC(core::ptr::null_mut());
        if screen_dc.is_null() {
            return false;
        }

        let src_dc = CreateCompatibleDC(screen_dc);
        let src_bmp = CreateCompatibleBitmap(screen_dc, src_w, src_h);
        if src_dc.is_null() || src_bmp.is_null() {
            if !src_bmp.is_null() {
                DeleteObject(src_bmp);
            }
            if !src_dc.is_null() {
                DeleteDC(src_dc);
            }
            ReleaseDC(core::ptr::null_mut(), screen_dc);
            return false;
        }
        let old_src = SelectObject(src_dc, src_bmp);

        let mut captured = PrintWindow(hwnd, src_dc, PW_RENDERFULLCONTENT) != 0;
        if !captured {
            captured = PrintWindow(hwnd, src_dc, 0) != 0;
        }
        if !captured {
            SelectObject(src_dc, old_src);
            DeleteObject(src_bmp);
            DeleteDC(src_dc);
            ReleaseDC(core::ptr::null_mut(), screen_dc);
            return false;
        }

        // Aspect-preserving top-aligned cover crop so website headers stay framed.
        let target_aspect = thumb_w as f64 / thumb_h as f64;
        let src_aspect = src_w as f64 / src_h as f64;
        let (crop_x, crop_y, crop_w, crop_h) = if src_aspect > target_aspect {
            let scaled = (src_h as f64 * target_aspect).round();
            let cw = scaled.clamp(1.0, src_w as f64) as i32;
            ((src_w - cw) / 2, 0, cw, src_h)
        } else {
            let scaled = (src_w as f64 / target_aspect).round();
            let ch = scaled.clamp(1.0, src_h as f64) as i32;
            (0, 0, src_w, ch)
        };

        let dst_dc = CreateCompatibleDC(screen_dc);
        let dst_bmp = CreateCompatibleBitmap(screen_dc, thumb_w as i32, thumb_h as i32);
        if dst_dc.is_null() || dst_bmp.is_null() {
            if !dst_bmp.is_null() {
                DeleteObject(dst_bmp);
            }
            if !dst_dc.is_null() {
                DeleteDC(dst_dc);
            }
            SelectObject(src_dc, old_src);
            DeleteObject(src_bmp);
            DeleteDC(src_dc);
            ReleaseDC(core::ptr::null_mut(), screen_dc);
            return false;
        }
        let old_dst = SelectObject(dst_dc, dst_bmp);
        SetStretchBltMode(dst_dc, HALFTONE);
        SetBrushOrgEx(dst_dc, 0, 0, core::ptr::null_mut());
        let stretched = StretchBlt(
            dst_dc,
            0,
            0,
            thumb_w as i32,
            thumb_h as i32,
            src_dc,
            crop_x,
            crop_y,
            crop_w,
            crop_h,
            SRCCOPY,
        ) != 0;

        let pixel_bytes = (thumb_w as usize) * (thumb_h as usize) * 4;
        let mut pixels = vec![0u8; pixel_bytes];
        let mut bih = BitmapInfoHeader {
            bi_size: 40,
            bi_width: thumb_w as i32,
            bi_height: thumb_h as i32,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: pixel_bytes as u32,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut got_bits = if stretched {
            GetDIBits(
                dst_dc,
                dst_bmp,
                0,
                thumb_h,
                pixels.as_mut_ptr().cast(),
                &mut bih,
                DIB_RGB_COLORS,
            ) != 0
        } else {
            false
        };

        // GPU-accelerated surfaces (e.g., YouTube video layers) can yield a solid black
        // frame from PrintWindow; fall back to screen-DC StretchBlt of the live DWM output.
        let looks_blank = !got_bits
            || pixels
                .chunks_exact(4)
                .step_by(37)
                .all(|px| px[0] < 12 && px[1] < 12 && px[2] < 12);
        if looks_blank {
            let mut origin = WinPoint { x: 0, y: 0 };
            if ClientToScreen(hwnd, &mut origin) != 0 {
                let screen_ok = StretchBlt(
                    dst_dc,
                    0,
                    0,
                    thumb_w as i32,
                    thumb_h as i32,
                    screen_dc,
                    origin.x + crop_x,
                    origin.y + crop_y,
                    crop_w,
                    crop_h,
                    SRCCOPY,
                ) != 0;
                if screen_ok {
                    got_bits = GetDIBits(
                        dst_dc,
                        dst_bmp,
                        0,
                        thumb_h,
                        pixels.as_mut_ptr().cast(),
                        &mut bih,
                        DIB_RGB_COLORS,
                    ) != 0;
                }
            }
        }

        SelectObject(dst_dc, old_dst);
        DeleteObject(dst_bmp);
        DeleteDC(dst_dc);
        SelectObject(src_dc, old_src);
        DeleteObject(src_bmp);
        DeleteDC(src_dc);
        ReleaseDC(core::ptr::null_mut(), screen_dc);

        if !got_bits {
            return false;
        }

        // GDI PrintWindow/StretchBlt may leave alpha bytes zeroed; force opaque
        // alpha so WinUI 3 WIC renders the thumbnail cleanly.
        for px in pixels.chunks_exact_mut(4) {
            px[3] = 0xFF;
        }

        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        let file_size = 54u32.saturating_add(pixel_bytes as u32);
        let mut bmp = Vec::with_capacity(file_size as usize);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&file_size.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(thumb_w as i32).to_le_bytes());
        bmp.extend_from_slice(&(thumb_h as i32).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
        bmp.extend_from_slice(&0i32.to_le_bytes());
        bmp.extend_from_slice(&0i32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&pixels);

        std::fs::write(out_path, &bmp).is_ok()
    }
}

#[link(name = "winhttp")]
unsafe extern "system" {
    fn WinHttpOpen(
        psz_agent: *const u16,
        dw_access_type: u32,
        psz_proxy: *const u16,
        psz_proxy_bypass: *const u16,
        dw_flags: u32,
    ) -> *mut core::ffi::c_void;
    fn WinHttpSetTimeouts(
        h_internet: *mut core::ffi::c_void,
        n_resolve_timeout: i32,
        n_connect_timeout: i32,
        n_send_timeout: i32,
        n_receive_timeout: i32,
    ) -> i32;
    fn WinHttpConnect(
        h_session: *mut core::ffi::c_void,
        pswz_server_name: *const u16,
        n_server_port: u16,
        dw_reserved: u32,
    ) -> *mut core::ffi::c_void;
    fn WinHttpOpenRequest(
        h_connect: *mut core::ffi::c_void,
        pwsz_verb: *const u16,
        pwsz_object_name: *const u16,
        pwsz_version: *const u16,
        pwsz_referrer: *const u16,
        ppwsz_accept_types: *const *const u16,
        dw_flags: u32,
    ) -> *mut core::ffi::c_void;
    fn WinHttpSendRequest(
        h_request: *mut core::ffi::c_void,
        lpsz_headers: *const u16,
        dw_headers_length: u32,
        lp_optional: *mut core::ffi::c_void,
        dw_optional_length: u32,
        dw_total_length: u32,
        dw_context: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(
        h_request: *mut core::ffi::c_void,
        lp_reserved: *mut core::ffi::c_void,
    ) -> i32;
    fn WinHttpQueryDataAvailable(
        h_request: *mut core::ffi::c_void,
        lpdw_number_of_bytes_available: *mut u32,
    ) -> i32;
    fn WinHttpReadData(
        h_request: *mut core::ffi::c_void,
        lp_buffer: *mut core::ffi::c_void,
        dw_number_of_bytes_to_read: u32,
        lpdw_number_of_bytes_read: *mut u32,
    ) -> i32;
    fn WinHttpCloseHandle(h_internet: *mut core::ffi::c_void) -> i32;
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Performs a lightweight HTTPS/HTTP GET request via Windows `winhttp.dll`,
/// returning up to `max_bytes` of response body bytes.
pub fn http_get_bytes(url: &str, timeout_ms: i32, max_bytes: usize) -> Option<Vec<u8>> {
    const WINHTTP_ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
    const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;

    let (is_https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return None;
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => (
            h,
            p.parse::<u16>().unwrap_or(if is_https { 443 } else { 80 }),
        ),
        _ => (authority, if is_https { 443 } else { 80 }),
    };
    if host.is_empty() {
        return None;
    }

    let agent = to_wide_null("ChronosNavi/1.0");
    let host_w = to_wide_null(host);
    let verb_w = to_wide_null("GET");
    let path_w = to_wide_null(path);

    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            core::ptr::null(),
            core::ptr::null(),
            0,
        );
        if session.is_null() {
            return None;
        }
        WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);

        let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return None;
        }

        let flags = if is_https { WINHTTP_FLAG_SECURE } else { 0 };
        let request = WinHttpOpenRequest(
            connect,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            core::ptr::null(),
            flags,
        );
        if request.is_null() {
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return None;
        }

        let sent = WinHttpSendRequest(
            request,
            core::ptr::null(),
            0,
            core::ptr::null_mut(),
            0,
            0,
            0,
        ) != 0
            && WinHttpReceiveResponse(request, core::ptr::null_mut()) != 0;

        let mut out = Vec::new();
        if sent {
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(request, &mut avail) == 0 || avail == 0 {
                    break;
                }
                let remaining = max_bytes.saturating_sub(out.len());
                if remaining == 0 {
                    break;
                }
                let to_read = (avail as usize).min(remaining).min(16384);
                let mut buf = vec![0u8; to_read];
                let mut read: u32 = 0;
                if WinHttpReadData(request, buf.as_mut_ptr().cast(), to_read as u32, &mut read) == 0
                    || read == 0
                {
                    break;
                }
                out.extend_from_slice(&buf[..read as usize]);
            }
        }

        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);

        if out.is_empty() { None } else { Some(out) }
    }
}

/// Opens Windows File Explorer with `file_path` highlighted/selected.
pub fn reveal_in_file_explorer(file_path: &str) {
    let trimmed = file_path.trim();
    if trimmed.is_empty() {
        return;
    }
    let arg = format!("/select,{trimmed}");
    let _ = std::process::Command::new("explorer").arg(arg).spawn();
}

/// Returns `true` when Windows is currently set to Light mode for apps
/// (`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme == 1`).
pub fn system_prefers_light_theme() -> bool {
    #[cfg(not(windows))]
    {
        false
    }
    #[cfg(windows)]
    {
        const HKEY_CURRENT_USER: isize = -0x7FFF_FFFF_isize; // 0x80000001
        const RRF_RT_REG_DWORD: u32 = 0x0000_0010;

        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn RegGetValueW(
                hkey: isize,
                subkey: *const u16,
                value: *const u16,
                flags: u32,
                ty: *mut u32,
                data: *mut core::ffi::c_void,
                data_len: *mut u32,
            ) -> i32;
        }

        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let val_name: Vec<u16> = "AppsUseLightTheme"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut dword: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        // SAFETY: valid NUL-terminated UTF-16 strings and properly sized output buffer.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                val_name.as_ptr(),
                RRF_RT_REG_DWORD,
                core::ptr::null_mut(),
                (&mut dword as *mut u32).cast(),
                &mut size,
            )
        };
        status == 0 && dword != 0
    }
}

/// Switches a top-level Win32 window's DWM titlebar between dark and light chrome
/// using `DWMWA_USE_IMMERSIVE_DARK_MODE` (attribute 20).
pub fn set_window_dark_titlebar(window: NativeWindow, dark: bool) {
    #[cfg(not(windows))]
    {
        let _ = (window, dark);
    }
    #[cfg(windows)]
    {
        if !window.is_valid() {
            return;
        }
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: *mut core::ffi::c_void,
                attr: u32,
                val: *const core::ffi::c_void,
                size: u32,
            ) -> i32;
        }
        let val: i32 = i32::from(dark);
        // SAFETY: valid HWND and 4-byte BOOL attribute payload.
        unsafe {
            let _ = DwmSetWindowAttribute(
                window.as_raw(),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&val as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

/// Finds an already-open top-level window belonging to this process whose title
/// contains `required_title`, restores it if minimized, and brings it to front.
/// Updates DWM immersive dark titlebar for any top-level window in this
/// process whose title contains `required_title`.
pub fn set_titlebar_dark_by_title(required_title: &str, dark: bool) {
    #[cfg(target_os = "windows")]
    {
        if let Some(win) = find_window_by_title(required_title) {
            set_window_dark_titlebar(win, dark);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (required_title, dark);
    }
}

#[cfg(target_os = "windows")]
pub fn find_window_by_title(required_title: &str) -> Option<NativeWindow> {
    use std::ffi::c_void;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(
            lp_enum_func: unsafe extern "system" fn(*mut c_void, isize) -> i32,
            l_param: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, lpdw_process_id: *mut u32) -> u32;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    }

    struct Search<'a> {
        pid: u32,
        needle: &'a str,
        found: Option<NativeWindow>,
    }

    unsafe extern "system" fn enum_proc(hwnd: *mut c_void, l_param: isize) -> i32 {
        let state = unsafe { &mut *(l_param as *mut Search<'_>) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != state.pid || unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title.contains(state.needle) {
                state.found = Some(NativeWindow { handle: hwnd });
                return 0;
            }
        }
        1
    }

    let mut state = Search {
        pid: std::process::id(),
        needle: required_title,
        found: None,
    };
    unsafe {
        EnumWindows(enum_proc, (&mut state as *mut Search<'_>) as isize);
    }
    state.found
}

pub fn focus_window_by_title(required_title: &str) -> bool {
    #[cfg(not(windows))]
    {
        let _ = required_title;
        false
    }
    #[cfg(windows)]
    {
        const SW_RESTORE: i32 = 9;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn IsIconic(hwnd: *mut core::ffi::c_void) -> i32;
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
            fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
            fn BringWindowToTop(hwnd: *mut core::ffi::c_void) -> i32;
        }

        struct FindCtx<'a> {
            pid: u32,
            needle: &'a str,
            found: *mut core::ffi::c_void,
        }

        unsafe extern "system" fn enum_proc(hwnd: *mut core::ffi::c_void, lparam: isize) -> i32 {
            // SAFETY: lparam points to FindCtx on caller's stack for duration of EnumWindows.
            let ctx = unsafe { &mut *(lparam as *mut FindCtx<'_>) };
            let mut win_pid: u32 = 0;
            unsafe {
                GetWindowThreadProcessId(hwnd, &mut win_pid);
            }
            if win_pid != ctx.pid {
                return 1;
            }
            if unsafe { IsWindowVisible(hwnd) } == 0 {
                return 1;
            }
            let mut buf = [0u16; 256];
            let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
            if len > 0 {
                let title = String::from_utf16_lossy(&buf[..len as usize]);
                if title.contains(ctx.needle) {
                    ctx.found = hwnd;
                    return 0;
                }
            }
            1
        }

        let mut ctx = FindCtx {
            pid: std::process::id(),
            needle: required_title,
            found: core::ptr::null_mut(),
        };
        unsafe {
            EnumWindows(Some(enum_proc), (&mut ctx as *mut FindCtx<'_>) as isize);
        }
        if ctx.found.is_null() {
            return false;
        }
        unsafe {
            if IsIconic(ctx.found) != 0 {
                ShowWindow(ctx.found, SW_RESTORE);
            }
            let _ = BringWindowToTop(ctx.found);
            let _ = SetForegroundWindow(ctx.found);
        }
        true
    }
}

#[cfg(not(target_os = "windows"))]
pub fn find_window_by_title(_required_title: &str) -> Option<NativeWindow> {
    None
}

/// Converts a client-area pixel point inside `window` to desktop screen coordinates.
pub fn client_to_screen_point(window: NativeWindow, x: i32, y: i32) -> Option<(i32, i32)> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, x, y);
        None
    }
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return None;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ClientToScreen(hwnd: *mut core::ffi::c_void, pt: *mut WinPoint) -> i32;
        }
        let mut pt = WinPoint { x, y };
        // SAFETY: valid HWND and writable WinPoint on stack.
        let ok = unsafe { ClientToScreen(window.as_raw(), &mut pt) };
        if ok != 0 { Some((pt.x, pt.y)) } else { None }
    }
}

/// Configures a secondary WinUI 3 window as a clean owned borderless `AppWindow`
/// using `OverlappedPresenter` (`SetBorderAndTitleBar(false, false)`), zero
/// `WS_EX_LAYERED` or `WS_POPUP` style mutation, so DirectComposition swapchain
/// stride stays exact with zero 45-degree shear above CEF child HWNDs.
#[allow(clippy::too_many_arguments)]
pub fn configure_floating_popup_window(
    popup: NativeWindow,
    owner: Option<NativeWindow>,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    no_activate: bool,
    dark: bool,
) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (popup, owner, x, y, width, height, no_activate, dark);
    }
    #[cfg(target_os = "windows")]
    {
        if !popup.is_valid() {
            return;
        }
        const GWLP_HWNDPARENT: i32 = -8;
        const GWL_EXSTYLE: i32 = -20;
        const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
        const WS_EX_APPWINDOW: isize = 0x0004_0000;
        const WS_EX_LAYERED: isize = 0x0008_0000;
        const WS_EX_NOACTIVATE: isize = 0x0800_0000;
        const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWCP_ROUND: u32 = 2;
        const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
        const SW_HIDE: i32 = 0;

        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: *mut core::ffi::c_void,
                attribute: u32,
                pv_attribute: *const core::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
        }

        let hwnd = popup.as_raw();
        let final_w = width.max(120);
        let final_h = height.max(60);

        // Hide immediately before changing presenter/DWM/size so DWM never warps
        // or renders an intermediate frame with a curved shear or white border.
        // SAFETY: valid top-level WinUI 3 HWND owned by this process.
        unsafe {
            let disable_transitions: u32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&disable_transitions as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            ShowWindow(hwnd, SW_HIDE);
        }

        let window_id = WinUiWindowId {
            Value: popup.as_isize() as usize as u64,
        };
        let app_window = AppWindow::GetFromWindowId(window_id).ok();
        if let Some(ref aw) = app_window {
            let _ = aw.SetIsShownInSwitchers(false);
            if let Ok(presenter) = aw.Presenter()
                && let Ok(overlapped) = presenter.cast::<OverlappedPresenter>()
            {
                let _ = overlapped.SetBorderAndTitleBar(false, false);
                let _ = overlapped.SetIsResizable(false);
                let _ = overlapped.SetIsAlwaysOnTop(false);
                let _ = overlapped.SetIsMinimizable(false);
                let _ = overlapped.SetIsMaximizable(false);
            }
        }

        // SAFETY: valid top-level WinUI 3 HWND owned by this process.
        unsafe {
            if let Some(owner_win) = owner
                && owner_win.is_valid()
                && owner_win != popup
            {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, owner_win.as_isize());
            }

            const WS_BORDER: isize = 0x0080_0000;
            const WS_THICKFRAME: isize = 0x0004_0000;
            const WS_CAPTION: isize = 0x00C0_0000;
            const WS_DLGFRAME: isize = 0x0040_0000;
            const SWP_FRAMECHANGED: u32 = 0x0020;

            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let stripped_style = style & !(WS_BORDER | WS_THICKFRAME | WS_CAPTION | WS_DLGFRAME);
            if stripped_style != style {
                SetWindowLongPtrW(hwnd, GWL_STYLE, stripped_style);
            }

            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let mut next_ex = (ex & !(WS_EX_APPWINDOW | WS_EX_LAYERED)) | WS_EX_TOOLWINDOW;
            if no_activate {
                next_ex |= WS_EX_NOACTIVATE;
            } else {
                next_ex &= !WS_EX_NOACTIVATE;
            }
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
            SetWindowPos(
                hwnd,
                core::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );

            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let border_none = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border_none as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            // Ensure HWND_NOTOPMOST so strict Win32 ownership (GWLP_HWNDPARENT)
            // locks Z-order directly above main_hwnd and NEVER above other apps.
            let hwnd_notopmost = (-2isize) as *mut core::ffi::c_void;
            SetWindowPos(
                hwnd,
                hwnd_notopmost,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
            set_window_dark_titlebar(popup, dark);
            if no_activate {
                install_noactivate_subclass(hwnd);
            }
        }

        if let Some(ref aw) = app_window {
            let _ = aw.MoveAndResize(RectInt32 {
                X: x,
                Y: y,
                Width: final_w,
                Height: final_h,
            });
        }
    }
}

/// Reveals a floating popup window after WinUI has painted one clean frame at
/// its final physical size.
pub fn show_floating_popup_window(popup: NativeWindow, no_activate: bool) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (popup, no_activate);
    }
    #[cfg(target_os = "windows")]
    {
        if !popup.is_valid() {
            return;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SendMessageW(
                hwnd: *mut core::ffi::c_void,
                msg: u32,
                wparam: usize,
                lparam: isize,
            ) -> isize;
            fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
        }
        let hwnd = popup.as_raw();
        // SAFETY: valid top-level WinUI 3 HWND owned by this process.
        unsafe {
            if no_activate {
                ShowWindow(hwnd, 4); // SW_SHOWNOACTIVATE
                // Notify WinUI's DesktopAcrylicBackdrop that the surface is active
                // (WM_ACTIVATE = WA_ACTIVE) without stealing OS foreground focus.
                let _ = SendMessageW(hwnd, 0x0006, 1, 0);
            } else {
                ShowWindow(hwnd, 5); // SW_SHOW
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

/// Retained as a no-op because `WS_EX_LAYERED` + `LWA_ALPHA` conflicts with
/// WinUI 3 DirectComposition Acrylic popups; motion is animated via position.
pub fn set_floating_popup_alpha(popup: NativeWindow, alpha: u8) {
    let _ = (popup, alpha);
}

/// Moves a floating popup HWND to `(x, y)` without resizing or changing focus.
pub fn move_floating_popup_pos(popup: NativeWindow, x: i32, y: i32) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (popup, x, y);
    }
    #[cfg(target_os = "windows")]
    {
        if !popup.is_valid() {
            return;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetWindowPos(
                hwnd: *mut core::ffi::c_void,
                hwnd_insert_after: *mut core::ffi::c_void,
                x: i32,
                y: i32,
                cx: i32,
                cy: i32,
                flags: u32,
            ) -> i32;
        }
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOZORDER: u32 = 0x0004;
        const SWP_NOACTIVATE: u32 = 0x0010;
        // SAFETY: valid top-level WinUI 3 popup HWND owned by this process.
        unsafe {
            let _ = SetWindowPos(
                popup.as_raw(),
                core::ptr::null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// Hides a floating popup window prior to repositioning/resizing so DWM never
/// displays an intermediate resized swapchain frame.
pub fn hide_floating_popup_window(popup: NativeWindow) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = popup;
    }
    #[cfg(target_os = "windows")]
    {
        if !popup.is_valid() {
            return;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
        }
        // SAFETY: valid top-level WinUI 3 HWND owned by this process.
        unsafe {
            ShowWindow(popup.as_raw(), 0); // SW_HIDE
        }
    }
}

/// Moves a floating popup window off-screen at its exact target `(width, height)`
/// and shows it with `SW_SHOWNOACTIVATE` so WinUI 3's XAML compositor lays out
/// and commits populated content to DirectComposition BEFORE the window glides
/// into the visible viewport (eliminating the empty frosted/dark slab flash).
pub fn move_floating_popup_offscreen(popup: NativeWindow, width: i32, height: i32) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (popup, width, height);
    }
    #[cfg(target_os = "windows")]
    {
        if !popup.is_valid() {
            return;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
        }
        let hwnd = popup.as_raw();
        let final_w = width.max(120);
        let final_h = height.max(60);
        let window_id = WinUiWindowId {
            Value: popup.as_isize() as usize as u64,
        };
        if let Ok(aw) = AppWindow::GetFromWindowId(window_id) {
            let _ = aw.MoveAndResize(RectInt32 {
                X: -32000,
                Y: -32000,
                Width: final_w,
                Height: final_h,
            });
        }
        // SAFETY: valid top-level WinUI 3 HWND owned by this process.
        unsafe {
            ShowWindow(hwnd, 4); // SW_SHOWNOACTIVATE
        }
    }
}

/// Repositions and resizes an already-configured floating popup window via `AppWindow`
/// while hidden so DWM never shears or warps the popup.
pub fn reposition_floating_popup_window(
    popup: NativeWindow,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    no_activate: bool,
) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (popup, x, y, width, height, no_activate);
    }
    #[cfg(target_os = "windows")]
    {
        let _ = no_activate;
        if !popup.is_valid() {
            return;
        }
        hide_floating_popup_window(popup);
        set_floating_popup_no_activate(popup, no_activate);
        let final_w = width.max(120);
        let final_h = height.max(60);
        let window_id = WinUiWindowId {
            Value: popup.as_isize() as usize as u64,
        };
        if let Ok(aw) = AppWindow::GetFromWindowId(window_id) {
            let _ = aw.MoveAndResize(RectInt32 {
                X: x,
                Y: y,
                Width: final_w,
                Height: final_h,
            });
        }
    }
}

/// Configures the standalone Navi Settings window with DWM transitions disabled
/// (preventing open/close warp glitches), matching dark/light titlebar, and
/// clamped to the current monitor work area so the footer is never clipped.
pub fn configure_settings_window(window: NativeWindow, dark: bool) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, dark);
    }
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;
        const MONITOR_DEFAULTTONEAREST: u32 = 2;

        #[repr(C)]
        struct MonitorInfo {
            cb_size: u32,
            rc_monitor: WinRect,
            rc_work: WinRect,
            dw_flags: u32,
        }

        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: *mut core::ffi::c_void,
                attribute: u32,
                pv_attribute: *const core::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MonitorFromWindow(
                hwnd: *mut core::ffi::c_void,
                flags: u32,
            ) -> *mut core::ffi::c_void;
            fn GetMonitorInfoW(hmonitor: *mut core::ffi::c_void, lpmi: *mut MonitorInfo) -> i32;
            fn GetWindowRect(hwnd: *mut core::ffi::c_void, rect: *mut WinRect) -> i32;
        }

        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWCP_ROUND: u32 = 2;
        const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
        let window_id = WinUiWindowId {
            Value: window.as_isize() as usize as u64,
        };
        let app_window = AppWindow::GetFromWindowId(window_id).ok();
        if let Some(ref aw) = app_window
            && let Ok(presenter) = aw.Presenter()
            && let Ok(overlapped) = presenter.cast::<OverlappedPresenter>()
        {
            let _ = overlapped.SetBorderAndTitleBar(false, false);
        }

        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
        }
        const SW_HIDE: i32 = 0;
        const SW_SHOW: i32 = 5;

        let hwnd = window.as_raw();
        let scale = window_scale_factor(window).max(1.0);
        // SAFETY: valid top-level HWND owned by this process.
        unsafe {
            let disable_transitions: u32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&disable_transitions as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            ShowWindow(hwnd, SW_HIDE);
            const WS_BORDER: isize = 0x0080_0000;
            const WS_THICKFRAME: isize = 0x0004_0000;
            const WS_CAPTION: isize = 0x00C0_0000;
            const WS_DLGFRAME: isize = 0x0040_0000;
            const WS_SYSMENU: isize = 0x0008_0000;
            const SWP_FRAMECHANGED: u32 = 0x0020;

            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let stripped =
                style & !(WS_BORDER | WS_THICKFRAME | WS_CAPTION | WS_DLGFRAME | WS_SYSMENU);
            if stripped != style {
                SetWindowLongPtrW(hwnd, GWL_STYLE, stripped);
                SetWindowPos(
                    hwnd,
                    core::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }

            let disable_transitions: u32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&disable_transitions as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let border_none = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&border_none as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = apply_liquid_glass_frame(window, BackdropKind::Acrylic);
            set_window_dark_titlebar(window, dark);

            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MonitorInfo {
                cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                rc_monitor: WinRect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                rc_work: WinRect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                },
                dw_flags: 0,
            };
            let mut wr = WinRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if !hmon.is_null()
                && GetMonitorInfoW(hmon, &mut mi) != 0
                && GetWindowRect(hwnd, &mut wr) != 0
            {
                let work_w = (mi.rc_work.right - mi.rc_work.left).max(400);
                let work_h = (mi.rc_work.bottom - mi.rc_work.top).max(360);
                let desired_w = (940.0 * scale).round() as i32;
                let desired_h = (560.0 * scale).round() as i32;
                let target_w = desired_w.min(work_w - 48).max(480);
                let target_h = desired_h.min(work_h - 48).max(400);
                let center_x = mi.rc_work.left + ((work_w - target_w) / 2).max(16);
                let center_y = mi.rc_work.top + ((work_h - target_h) / 2).max(16);
                if let Some(ref aw) = app_window {
                    let _ = aw.MoveAndResize(RectInt32 {
                        X: center_x,
                        Y: center_y,
                        Width: target_w,
                        Height: target_h,
                    });
                }
                if let Ok(source) = InputNonClientPointerSource::GetForWindowId(window_id) {
                    let header_h = (76.0 * scale).round() as i32;
                    let caption_rect = RectInt32 {
                        X: 0,
                        Y: 0,
                        Width: target_w,
                        Height: header_h,
                    };
                    let _ = source.SetRegionRects(NonClientRegionKind::Caption, &[caption_rect]);

                    let close_w = (36.0 * scale).round() as i32;
                    let close_h = (32.0 * scale).round() as i32;
                    let pad_r = (10.0 * scale).round() as i32;
                    let close_x = (target_w - pad_r - close_w).max(0);
                    let close_y = (24.0 * scale).round() as i32;

                    let pad_l = (12.0 * scale).round() as i32;
                    let col0_w = (close_x - pad_l).max(1);
                    let tabs_w = ((876.0 * scale).round() as i32).min(col0_w);
                    let tabs_x = pad_l + ((col0_w - tabs_w) / 2).max(0);
                    let tabs_y = (14.0 * scale).round() as i32;
                    let tabs_h = (52.0 * scale).round() as i32;

                    let passthrough = [
                        RectInt32 {
                            X: tabs_x,
                            Y: tabs_y,
                            Width: tabs_w,
                            Height: tabs_h,
                        },
                        RectInt32 {
                            X: close_x,
                            Y: close_y,
                            Width: close_w,
                            Height: close_h,
                        },
                    ];
                    let _ = source.SetRegionRects(NonClientRegionKind::Passthrough, &passthrough);
                }
            }
            install_settings_live_drag_subclass(hwnd);
            let _ = SW_SHOW;
        }
    }
}

fn log_host_anim_debug(msg: &str) {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let dir = std::path::PathBuf::from(local_app)
            .join("Chronos Navi")
            .join("UserData");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("anim_debug.log");
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            use std::io::Write;
            let _ = writeln!(file, "{msg}");
        }
    }
}

/// Samples the average `(r, g, b)` color of the top 4 pixel rows of a 24-bit
/// or 32-bit BMP thumbnail so the top toolbar can softly tint to match the page.
pub fn sample_bmp_top_edge_rgb(path: &std::path::Path) -> Option<(u8, u8, u8)> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 54 || &bytes[0..2] != b"BM" {
        return None;
    }
    let data_offset = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
    let width = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
    let raw_height = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]);
    let bpp = u16::from_le_bytes([bytes[28], bytes[29]]) as usize;
    if width <= 0 || raw_height == 0 || (bpp != 24 && bpp != 32) {
        return None;
    }
    let abs_height = raw_height.unsigned_abs() as usize;
    let w = width as usize;
    let bytes_per_px = bpp / 8;
    let row_stride = (w * bytes_per_px + 3) & !3;
    let rows_to_sample = abs_height.min(4);
    let step_x = (w / 48).max(1);
    let mut sum_r: u64 = 0;
    let mut sum_g: u64 = 0;
    let mut sum_b: u64 = 0;
    let mut count: u64 = 0;
    for row_idx in 0..rows_to_sample {
        let bmp_row = if raw_height > 0 {
            abs_height - 1 - row_idx
        } else {
            row_idx
        };
        let row_start = data_offset.checked_add(bmp_row.checked_mul(row_stride)?)?;
        let mut x = 0;
        while x < w {
            let px = row_start.checked_add(x * bytes_per_px)?;
            if px + 2 >= bytes.len() {
                break;
            }
            sum_b += u64::from(bytes[px]);
            sum_g += u64::from(bytes[px + 1]);
            sum_r += u64::from(bytes[px + 2]);
            count += 1;
            x += step_x;
        }
    }
    if count == 0 {
        return None;
    }
    Some((
        (sum_r / count) as u8,
        (sum_g / count) as u8,
        (sum_b / count) as u8,
    ))
}

/// Disables DWM open/close transitions (`DWMWA_TRANSITIONS_FORCEDISABLED = 1`)
/// on `window` so secondary windows never warp or shear on open/close.
/// Moves Win32 keyboard focus back to the main WinUI 3 host window (and its
/// XAML island child if present), releasing focus from any embedded CEF child HWND.
pub fn focus_winui_host(window: NativeWindow) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetFocus(hwnd: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
            fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
        }
        // SAFETY: valid top-level WinUI 3 HWND owned by this process.
        unsafe {
            let _ = SetForegroundWindow(window.as_raw());
            let _ = SetFocus(window.as_raw());
        }
    }
}

pub fn disable_window_transitions(window: NativeWindow) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        const DWMWA_TRANSITIONS_FORCEDISABLED: u32 = 3;
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: *mut core::ffi::c_void,
                attribute: u32,
                pv_attribute: *const core::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }
        let disable_transitions: u32 = 1;
        // SAFETY: valid top-level HWND and 4-byte BOOL attribute payload.
        unsafe {
            let _ = DwmSetWindowAttribute(
                window.as_raw(),
                DWMWA_TRANSITIONS_FORCEDISABLED,
                (&disable_transitions as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

/// Immediately applies `DWMWA_TRANSITIONS_FORCEDISABLED` and dark/light titlebar
/// to the Settings window by title (safe to call on frame 1 before any open warp).
pub fn configure_settings_window_by_title(required_title: &str, dark: bool) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (required_title, dark);
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(win) = find_window_by_title(required_title) {
            disable_window_transitions(win);
            set_window_dark_titlebar(win, dark);
        }
    }
}

#[cfg(target_os = "windows")]
thread_local! {
    static POPUP_BORDERLESS_PROCS: RefCell<HashMap<isize, isize>> = RefCell::new(HashMap::new());
}

#[cfg(target_os = "windows")]
unsafe fn sync_popup_bridge_children(parent: *mut core::ffi::c_void, width: i32, height: i32) {
    struct PopupChildBounds {
        parent: *mut core::ffi::c_void,
        width: i32,
        height: i32,
    }
    unsafe extern "system" fn resize_child(hwnd: *mut core::ffi::c_void, l_param: isize) -> i32 {
        let info = unsafe { &*(l_param as *const PopupChildBounds) };
        if unsafe { GetParent(hwnd) } == info.parent {
            unsafe {
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    info.width.max(1),
                    info.height.max(1),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        1
    }
    let info = PopupChildBounds {
        parent,
        width,
        height,
    };
    unsafe {
        EnumChildWindows(parent, Some(resize_child), (&raw const info) as isize);
    }
}

#[cfg(target_os = "windows")]
unsafe fn install_popup_borderless_subclass(hwnd: *mut core::ffi::c_void) {
    let key = hwnd as isize;
    let already = POPUP_BORDERLESS_PROCS.with(|cell| cell.borrow().contains_key(&key));
    if already {
        return;
    }
    let prev = unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_WNDPROC,
            popup_borderless_wndproc as *const () as usize as isize,
        )
    };
    if prev != 0 {
        POPUP_BORDERLESS_PROCS.with(|cell| {
            cell.borrow_mut().insert(key, prev);
        });
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn popup_borderless_wndproc(
    hwnd: *mut core::ffi::c_void,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    let key = hwnd as isize;
    let prev = POPUP_BORDERLESS_PROCS.with(|cell| cell.borrow().get(&key).copied());
    let Some(prev_proc) = prev else {
        return 0;
    };
    if msg == WM_NCCALCSIZE && w_param != 0 {
        return 0;
    }
    if msg == WM_NCDESTROY {
        POPUP_BORDERLESS_PROCS.with(|cell| {
            cell.borrow_mut().remove(&key);
        });
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, prev_proc);
        }
    }
    let res = unsafe { CallWindowProcW(prev_proc, hwnd, msg, w_param, l_param) };
    if msg == WM_SIZE && w_param != SIZE_MINIMIZED {
        let mut rect = WinRect {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetClientRect(hwnd, &mut rect) } != 0 {
            let cw = (rect.right - rect.left).max(1);
            let ch = (rect.bottom - rect.top).max(1);
            unsafe {
                sync_popup_bridge_children(hwnd, cw, ch);
            }
        }
    }
    res
}

/// Returns `true` when `window` (or a direct child island of `window`) is the
/// active foreground window.
pub fn is_window_foreground(window: NativeWindow) -> bool {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        false
    }
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return false;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetForegroundWindow() -> *mut core::ffi::c_void;
        }
        // SAFETY: GetForegroundWindow and GetParent are safe read-only queries.
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null() {
                return false;
            }
            let target = window.as_raw();
            fg == target || GetParent(fg) == target
        }
    }
}

/// Returns `true` when the primary mouse button is pressed and the cursor is
/// outside `popup` and outside the top `top_bar_px` strip of `owner`.
pub fn is_click_outside_popup_and_topbar(
    popup: NativeWindow,
    owner: NativeWindow,
    top_bar_px: i32,
) -> bool {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (popup, owner, top_bar_px);
        false
    }
    #[cfg(target_os = "windows")]
    {
        const VK_LBUTTON: i32 = 0x01;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetAsyncKeyState(vkey: i32) -> i16;
            fn GetCursorPos(pt: *mut WinPoint) -> i32;
            fn GetWindowRect(hwnd: *mut core::ffi::c_void, rect: *mut WinRect) -> i32;
        }
        // SAFETY: standard Win32 input and window geometry queries.
        unsafe {
            if GetAsyncKeyState(VK_LBUTTON) >= 0 {
                return false;
            }
            let mut pt = WinPoint { x: 0, y: 0 };
            if GetCursorPos(&mut pt) == 0 {
                return false;
            }
            if popup.is_valid() {
                let mut pr = WinRect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                if GetWindowRect(popup.as_raw(), &mut pr) != 0
                    && pt.x >= pr.left
                    && pt.x <= pr.right
                    && pt.y >= pr.top
                    && pt.y <= pr.bottom
                {
                    return false;
                }
            }
            if owner.is_valid() {
                let mut or = WinRect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                if GetWindowRect(owner.as_raw(), &mut or) != 0 {
                    let top_bar_bottom = client_to_screen_point(owner, 0, top_bar_px)
                        .map(|(_, sy)| sy + 8)
                        .unwrap_or(or.top + top_bar_px + 12);
                    if pt.x >= or.left
                        && pt.x <= or.right
                        && pt.y >= or.top
                        && pt.y <= top_bar_bottom
                    {
                        return false;
                    }
                }
            }
            true
        }
    }
}

/// Closes a floating popup window by title if it is currently open.
pub fn close_window_by_title(required_title: &str) {
    #[cfg(target_os = "windows")]
    {
        if let Some(win) = find_window_by_title(required_title) {
            set_floating_popup_alpha(win, 0);
            hide_floating_popup_window(win);
            // SAFETY: posting WM_CLOSE to a window owned by this process.
            unsafe {
                let _ = PostMessageW(win.as_raw(), WM_CLOSE, 0, 0);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = required_title;
    }
}

#[cfg(windows)]
pub fn is_escape_key_down() -> bool {
    const VK_ESCAPE: i32 = 0x1B;
    unsafe extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    unsafe { (GetAsyncKeyState(VK_ESCAPE) as u16 & 0x8000) != 0 }
}

#[cfg(not(windows))]
pub fn is_escape_key_down() -> bool {
    false
}

#[cfg(target_os = "windows")]
thread_local! {
    static NOACTIVATE_SUBCLASSES: std::cell::RefCell<std::collections::HashMap<isize, isize>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

#[cfg(target_os = "windows")]
fn install_noactivate_subclass(hwnd: *mut core::ffi::c_void) {
    let key = hwnd as isize;
    let already = NOACTIVATE_SUBCLASSES.with(|cell| cell.borrow().contains_key(&key));
    if already {
        return;
    }
    // SAFETY: subclassing a process-owned popup HWND on the WinUI thread.
    let prev = unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_WNDPROC,
            noactivate_popup_wndproc as *const () as isize,
        )
    };
    if prev != 0 {
        NOACTIVATE_SUBCLASSES.with(|cell| {
            cell.borrow_mut().insert(key, prev);
        });
    }
}

#[cfg(target_os = "windows")]
fn remove_noactivate_subclass(hwnd: *mut core::ffi::c_void) {
    let key = hwnd as isize;
    let prev = NOACTIVATE_SUBCLASSES.with(|cell| cell.borrow_mut().remove(&key));
    if let Some(prev_proc) = prev {
        // SAFETY: restoring original popup WNDPROC when switching to an input popover.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, prev_proc);
        }
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn noactivate_popup_wndproc(
    hwnd: *mut core::ffi::c_void,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    const WM_MOUSEACTIVATE: u32 = 0x0021;
    const WM_NCACTIVATE: u32 = 0x0086;
    const MA_NOACTIVATE: isize = 3;

    let key = hwnd as isize;
    let prev_proc = NOACTIVATE_SUBCLASSES.with(|cell| cell.borrow().get(&key).copied());
    let Some(prev_proc) = prev_proc else {
        return 0;
    };

    const WM_ACTIVATE: u32 = 0x0006;
    if msg == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE;
    }
    if msg == WM_ACTIVATE && (w_param & 0xFFFF) == 0 {
        let active_wparam = (w_param & !0xFFFF) | 1;
        // SAFETY: forwarding WA_ACTIVE keeps DesktopAcrylicBackdrop live while inactive.
        return unsafe { CallWindowProcW(prev_proc, hwnd, msg, active_wparam, l_param) };
    }
    if msg == WM_NCACTIVATE {
        // SAFETY: keep non-client active state so WinUI Acrylic never falls back to solid.
        return unsafe { CallWindowProcW(prev_proc, hwnd, msg, 1, l_param) };
    }
    if msg == WM_NCDESTROY {
        NOACTIVATE_SUBCLASSES.with(|cell| {
            cell.borrow_mut().remove(&key);
        });
        // SAFETY: restoring original popup WNDPROC before final destruction.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, prev_proc);
        }
    }

    // SAFETY: forwarding all other messages to WinUI's popup WNDPROC.
    unsafe { CallWindowProcW(prev_proc, hwnd, msg, w_param, l_param) }
}

/// Restores foreground focus to `window` without altering its geometry or z-order state.
pub fn set_foreground_window(window: NativeWindow) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
        }
        // SAFETY: valid top-level browser HWND owned by this process.
        unsafe {
            let _ = SetForegroundWindow(window.as_raw());
        }
    }
}

/// Appends a millisecond-timestamped latency trace line to
/// `%LOCALAPPDATA%\Chronos Navi\UserData\perf_debug.log`.
pub fn log_perf_event(event: &str) {
    static PERF_EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let elapsed_ms = PERF_EPOCH
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis();
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("Chronos Navi").join("UserData");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("perf_debug.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(file, "[{elapsed_ms:>8}ms] {event}");
    }
}

/// Dynamically adds or strips `WS_EX_NOACTIVATE` and the non-activating
/// subclass on a reusable floating popup HWND so input popovers (`Add Bookmark`,
/// `Passwords Vault`) receive full Win32 keyboard activation while menu popovers
/// never steal focus.
pub fn set_floating_popup_no_activate(popup: NativeWindow, no_activate: bool) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (popup, no_activate);
    }
    #[cfg(target_os = "windows")]
    {
        if !popup.is_valid() {
            return;
        }
        const WS_EX_NOACTIVATE: isize = 0x0800_0000;
        const SWP_FRAMECHANGED: u32 = 0x0020;
        let hwnd = popup.as_raw();
        // SAFETY: valid top-level WinUI 3 HWND owned by this process.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next_ex = if no_activate {
                ex | WS_EX_NOACTIVATE
            } else {
                ex & !WS_EX_NOACTIVATE
            };
            if next_ex != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
                SetWindowPos(
                    hwnd,
                    core::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if no_activate {
                install_noactivate_subclass(hwnd);
            } else {
                remove_noactivate_subclass(hwnd);
            }
        }
    }
}

/// Activates an input popover (`Add Bookmark`, `Passwords Vault`) and routes
/// Win32 keyboard focus directly into its WinUI 3 XAML island child HWND.
pub fn focus_popup_xaml_island(popup: NativeWindow) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = popup;
    }
    #[cfg(target_os = "windows")]
    {
        if !popup.is_valid() {
            return;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn FindWindowExW(
                parent: *mut core::ffi::c_void,
                child_after: *mut core::ffi::c_void,
                class_name: *const u16,
                window_name: *const u16,
            ) -> *mut core::ffi::c_void;
            fn SetFocus(hwnd: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
            fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
        }
        let hwnd = popup.as_raw();
        let bridge_class: Vec<u16> = "Microsoft.UI.Content.DesktopChildSiteBridge"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: valid top-level popup HWND owned by this process.
        unsafe {
            ShowWindow(hwnd, 5); // SW_SHOW
            let _ = SetForegroundWindow(hwnd);
            let child = FindWindowExW(
                hwnd,
                core::ptr::null_mut(),
                bridge_class.as_ptr(),
                core::ptr::null(),
            );
            if !child.is_null() {
                let _ = SetFocus(child);
            } else {
                let _ = SetFocus(hwnd);
            }
        }
    }
}

/// Reveals and focuses the persistent `Navi Settings` window with DWM
/// transitions disabled so there is zero diagonal wedge glitch.
pub fn show_and_focus_settings_window(window: NativeWindow) {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        disable_window_transitions(window);
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
            fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
        }
        let hwnd = window.as_raw();
        // SAFETY: valid top-level Settings HWND owned by this process.
        unsafe {
            ShowWindow(hwnd, 5); // SW_SHOW
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// Replaces the Win32 window class background brush (`GCLP_HBRBACKGROUND`) with
/// a theme-matched solid brush (never `WHITE_BRUSH`) so collapsing the sidebar
/// or resizing CEF viewports never flashes a bright-white vertical gutter.
pub fn set_window_class_background(window: NativeWindow, is_light: bool) {
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        const GCLP_HBRBACKGROUND: i32 = -10;
        // COLORREF is 0x00BBGGRR.
        let colorref: u32 = if is_light { 0x00F4_F2F0 } else { 0x001F_1816 };
        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn CreateSolidBrush(color: u32) -> *mut core::ffi::c_void;
            fn DeleteObject(obj: *mut core::ffi::c_void) -> i32;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetClassLongPtrW(hwnd: *mut core::ffi::c_void, index: i32, new_long: isize)
            -> isize;
        }
        static LAST_CLASS_BRUSH: Mutex<isize> = Mutex::new(0);
        // SAFETY: valid top-level HWND owned by this process; previous custom
        // brush created by us is freed after replacing the class brush.
        unsafe {
            let brush = CreateSolidBrush(colorref);
            if !brush.is_null() {
                let _ = SetClassLongPtrW(window.as_raw(), GCLP_HBRBACKGROUND, brush as isize);
                if let Ok(mut prev) = LAST_CLASS_BRUSH.lock() {
                    if *prev != 0 {
                        let _ = DeleteObject(*prev as *mut core::ffi::c_void);
                    }
                    *prev = brush as isize;
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, is_light);
}

/// Applies a live Windows 11 DWM Acrylic backdrop (`SetWindowCompositionAttribute`)
/// with dynamic tint opacity driven by the 0%..=100% Liquid Glass slider.
pub fn apply_live_acrylic_backdrop(
    window: NativeWindow,
    tint: f64,
    is_light: bool,
    reduce_transparency: bool,
) {
    apply_live_acrylic_backdrop_scaled(window, tint, is_light, reduce_transparency, 1.0);
}

/// Applies live DWM Acrylic blur behind `window` (working even when inactive /
/// `WS_EX_NOACTIVATE`) with unmistakable translucency across `0%` (`0.04`),
/// `50%` (`0.45`), and `100%` (`0.88`), scaled by `opacity_scale` (`0.0..=1.0`)
/// so open/close springs smoothly fade the frosted glass surface itself.
pub fn apply_live_acrylic_backdrop_scaled(
    window: NativeWindow,
    tint: f64,
    is_light: bool,
    reduce_transparency: bool,
    opacity_scale: f64,
) {
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        #[repr(C)]
        struct DwmMargins {
            cx_left_width: i32,
            cx_right_width: i32,
            cy_top_height: i32,
            cy_bottom_height: i32,
        }
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmExtendFrameIntoClientArea(
                hwnd: *mut core::ffi::c_void,
                p_mar_inset: *const DwmMargins,
            ) -> i32;
        }
        let margins = DwmMargins {
            cx_left_width: -1,
            cx_right_width: -1,
            cy_top_height: -1,
            cy_bottom_height: -1,
        };
        // SAFETY: valid top-level HWND owned by this process.
        unsafe {
            let _ = DwmExtendFrameIntoClientArea(window.as_raw(), &margins);
        }

        #[repr(C)]
        struct AccentPolicy {
            accent_state: u32,
            accent_flags: u32,
            gradient_color: u32,
            animation_id: u32,
        }
        #[repr(C)]
        struct WindowCompositionAttribData {
            attrib: u32,
            pv_data: *mut core::ffi::c_void,
            cb_data: usize,
        }
        const WCA_ACCENT_POLICY: u32 = 19;
        const ACCENT_DISABLED: u32 = 0;
        const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

        let t = tint.clamp(0.0, 1.0);
        let scale = opacity_scale.clamp(0.0, 1.0);
        // 0% Clear -> 0.04, 50% Medium -> 0.45, 100% Tinted -> 0.88.
        let base_alpha = if reduce_transparency {
            1.0
        } else if t <= 0.5 {
            0.04 + (t / 0.5) * 0.41
        } else {
            0.45 + ((t - 0.5) / 0.5) * 0.43
        };
        let alpha_f = (base_alpha * scale).clamp(0.0, 1.0);
        let alpha = (alpha_f * 255.0).round() as u32;
        let (r, g, b): (u32, u32, u32) = if is_light {
            (0xFF, 0xFF, 0xFF)
        } else {
            (0x1C, 0x1C, 0x22)
        };
        // ABGR layout expected by AccentPolicy.gradient_color.
        let abgr = (alpha << 24) | (b << 16) | (g << 8) | r;
        let mut policy = AccentPolicy {
            accent_state: if reduce_transparency || scale <= 0.03 {
                ACCENT_DISABLED
            } else {
                ACCENT_ENABLE_ACRYLICBLURBEHIND
            },
            accent_flags: 2,
            gradient_color: abgr,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: (&raw mut policy).cast(),
            cb_data: core::mem::size_of::<AccentPolicy>(),
        };

        type SetWcaFn = unsafe extern "system" fn(
            *mut core::ffi::c_void,
            *mut WindowCompositionAttribData,
        ) -> i32;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleA(name: *const u8) -> *mut core::ffi::c_void;
            fn GetProcAddress(
                module: *mut core::ffi::c_void,
                proc_name: *const u8,
            ) -> *mut core::ffi::c_void;
        }
        // SAFETY: `user32.dll` is always loaded in GUI processes; calling
        // `SetWindowCompositionAttribute` with a valid `WindowCompositionAttribData`
        // updates the live DWM acrylic tint opacity on the HWND.
        unsafe {
            let user32 = GetModuleHandleA(b"user32.dll\0".as_ptr());
            if !user32.is_null() {
                let sym = GetProcAddress(user32, b"SetWindowCompositionAttribute\0".as_ptr());
                if !sym.is_null() {
                    let set_wca: SetWcaFn = core::mem::transmute(sym);
                    let _ = set_wca(window.as_raw(), &raw mut data);
                }
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, tint, is_light, reduce_transparency);
}

/// Sets the Win32 owner (`GWLP_HWNDPARENT`) of a secondary window (such as
/// `Navi Settings`) so it always stays above the main browser window.
pub fn set_window_owner(child: NativeWindow, owner: NativeWindow) {
    #[cfg(target_os = "windows")]
    {
        if !child.is_valid() || !owner.is_valid() || child.as_isize() == owner.as_isize() {
            return;
        }
        const GWLP_HWNDPARENT: i32 = -8;
        // SAFETY: both HWNDs are valid top-level windows owned by this process.
        unsafe {
            let _ = SetWindowLongPtrW(child.as_raw(), GWLP_HWNDPARENT, owner.as_isize());
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (child, owner);
}

/// Restores foreground + active focus to `window` (used right before hiding
/// `Navi Settings` so Windows never dumps focus to File Explorer or another app).
/// Cloaks or uncloaks a top-level WinUI 3 window via `DWMWA_CLOAK` so startup
/// layout and initial frame painting complete atomically before the user sees it.
pub fn set_window_cloaked(window: NativeWindow, cloaked: bool) {
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        const DWMWA_CLOAK: u32 = 13;
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: *mut core::ffi::c_void,
                attribute: u32,
                pv_attribute: *const core::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }
        let val: u32 = u32::from(cloaked);
        // SAFETY: `window` is a valid top-level HWND owned by this process.
        unsafe {
            let _ = DwmSetWindowAttribute(
                window.as_raw(),
                DWMWA_CLOAK,
                (&val as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, cloaked);
}

pub fn restore_focus_to_window(window: NativeWindow) {
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
            fn SetActiveWindow(hwnd: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
        }
        // SAFETY: `window` is a valid top-level HWND owned by this process.
        unsafe {
            let _ = SetForegroundWindow(window.as_raw());
            let _ = SetActiveWindow(window.as_raw());
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

/// Returns `true` when `window` is visible and not minimized (`IsIconic == 0`).
pub fn is_window_visible_on_screen(window: NativeWindow) -> bool {
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return false;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn IsIconic(hwnd: *mut core::ffi::c_void) -> i32;
        }
        // SAFETY: `window` is a valid top-level HWND.
        unsafe { IsWindowVisible(window.as_raw()) != 0 && IsIconic(window.as_raw()) == 0 }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
        false
    }
}

/// Raises a window to the top of the Z-order without stealing focus.
pub fn bring_window_to_top_no_activate(window: NativeWindow) {
    #[cfg(target_os = "windows")]
    {
        if !window.is_valid() {
            return;
        }
        const SWP_NOMOVE: u32 = 0x0002;
        const SWP_NOSIZE: u32 = 0x0001;
        const SWP_NOACTIVATE: u32 = 0x0010;
        // SAFETY: `window` is a valid HWND owned by this process.
        unsafe {
            let _ = SetWindowPos(
                window.as_raw(),
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = window;
}

static IS_SHUTTING_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Returns `true` once main-window shutdown has started.
pub fn is_shutting_down() -> bool {
    IS_SHUTTING_DOWN.load(std::sync::atomic::Ordering::SeqCst)
}

/// Marks the process as shutting down so relaunch hooks never revive closing windows.
pub fn mark_shutting_down() {
    IS_SHUTTING_DOWN.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Spawns a raw OS fallback watchdog (`TerminateProcess`) so no stuck WinUI loop,
/// hidden secondary `AppWindow`, or CEF helper can ever survive in Task Manager.
pub fn spawn_forced_exit_watchdog(delay_ms: u64) {
    static WATCHDOG_ARMED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if WATCHDOG_ARMED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        #[cfg(target_os = "windows")]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetCurrentProcess() -> *mut core::ffi::c_void;
                fn TerminateProcess(process: *mut core::ffi::c_void, exit_code: u32) -> i32;
            }
            // SAFETY: final teardown fallback after graceful shutdown timeout.
            unsafe {
                let _ = TerminateProcess(GetCurrentProcess(), 0);
            }
        }
        std::process::exit(0);
    });
}

#[cfg(target_os = "windows")]
thread_local! {
    static SETTINGS_DRAG_PROCS: RefCell<HashMap<isize, isize>> = RefCell::new(HashMap::new());
}

#[cfg(target_os = "windows")]
unsafe fn install_settings_live_drag_subclass(hwnd: *mut core::ffi::c_void) {
    let key = hwnd as isize;
    let already = SETTINGS_DRAG_PROCS.with(|cell| cell.borrow().contains_key(&key));
    if already {
        return;
    }
    let prev = unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_WNDPROC,
            settings_live_drag_wndproc as *const () as usize as isize,
        )
    };
    if prev != 0 {
        SETTINGS_DRAG_PROCS.with(|cell| {
            cell.borrow_mut().insert(key, prev);
        });
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn settings_live_drag_wndproc(
    hwnd: *mut core::ffi::c_void,
    msg: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    const WM_NCLBUTTONDOWN: u32 = 0x00A1;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_MOVE: usize = 0xF010;
    const HTCAPTION: usize = 2;
    const VK_LBUTTON: i32 = 0x01;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;

    let key = hwnd as isize;
    let prev_proc = SETTINGS_DRAG_PROCS.with(|cell| cell.borrow().get(&key).copied());
    let Some(prev_proc) = prev_proc else {
        return 0;
    };

    // Intercept both caption clicks and WinUI `InputNonClientPointerSource` SC_MOVE
    // drags and move the live frosted Acrylic HWND directly via `SetWindowPos` so
    // Windows never draws a hollow white wireframe drag outline.
    let is_caption_drag = (msg == WM_NCLBUTTONDOWN && w_param == HTCAPTION)
        || (msg == WM_SYSCOMMAND && (w_param & 0xFFF0) == SC_MOVE);
    if is_caption_drag {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetCursorPos(pt: *mut WinPoint) -> i32;
            fn GetWindowRect(hwnd: *mut core::ffi::c_void, rect: *mut WinRect) -> i32;
            fn GetAsyncKeyState(vkey: i32) -> i16;
            fn PeekMessageW(
                msg: *mut u8,
                hwnd: *mut core::ffi::c_void,
                min: u32,
                max: u32,
                remove: u32,
            ) -> i32;
            fn TranslateMessage(msg: *const u8) -> i32;
            fn DispatchMessageW(msg: *const u8) -> isize;
            fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
        }
        // SAFETY: `hwnd` is our live Navi Settings HWND on the UI thread.
        unsafe {
            let _ = SetForegroundWindow(hwnd);
            let mut start_pt = WinPoint { x: 0, y: 0 };
            let mut wr = WinRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetCursorPos(&raw mut start_pt) != 0 && GetWindowRect(hwnd, &raw mut wr) != 0 {
                let offset_x = start_pt.x - wr.left;
                let offset_y = start_pt.y - wr.top;
                let mut last_x = wr.left;
                let mut last_y = wr.top;
                let mut msg_buf = [0u8; 64];
                while (GetAsyncKeyState(VK_LBUTTON) as u16 & 0x8000) != 0 {
                    let mut cur = WinPoint { x: 0, y: 0 };
                    if GetCursorPos(&raw mut cur) != 0 {
                        let nx = cur.x - offset_x;
                        let ny = cur.y - offset_y;
                        if nx != last_x || ny != last_y {
                            let _ = SetWindowPos(
                                hwnd,
                                core::ptr::null_mut(),
                                nx,
                                ny,
                                0,
                                0,
                                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                            );
                            last_x = nx;
                            last_y = ny;
                        }
                    }
                    while PeekMessageW(msg_buf.as_mut_ptr(), core::ptr::null_mut(), 0, 0, 1) != 0 {
                        let _ = TranslateMessage(msg_buf.as_ptr());
                        let _ = DispatchMessageW(msg_buf.as_ptr());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(4));
                }
                return 0;
            }
        }
    }

    if msg == WM_NCDESTROY {
        SETTINGS_DRAG_PROCS.with(|cell| {
            cell.borrow_mut().remove(&key);
        });
        // SAFETY: restore original WNDPROC on final destruction.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, prev_proc);
        }
    }

    // SAFETY: forward all other messages to WinUI's WNDPROC.
    unsafe { CallWindowProcW(prev_proc, hwnd, msg, w_param, l_param) }
}

/// Restores (`SW_SHOW` + `SW_RESTORE`) and focuses the existing main Chronos Navi
/// window when a second `.exe` launch is intercepted by CEF Process Singleton.
/// Returns `true` if a live main window was found and focused.
pub fn restore_and_focus_main_window() -> bool {
    if is_shutting_down() {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        const SW_SHOW: i32 = 5;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
            fn SetForegroundWindow(hwnd: *mut core::ffi::c_void) -> i32;
        }
        if let Some(win) = find_window_by_title("Chronos Navi") {
            // SAFETY: `win` is checked with `IsWindow` before restoring/focusing.
            unsafe {
                if IsWindow(win.as_raw()) != 0 {
                    let _ = ShowWindow(win.as_raw(), SW_SHOW);
                    let _ = ShowWindow(win.as_raw(), SW_RESTORE);
                    let _ = SetForegroundWindow(win.as_raw());
                    return true;
                }
            }
        }
    }
    false
}

/// Explicitly destroys all hidden or visible secondary windows (`Navi Settings`,
/// floating popovers, downloads, suggestions) owned by this process so closing
/// the main browser window guarantees a clean exit with zero zombie processes.
pub fn destroy_all_secondary_windows() {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd_show: i32) -> i32;
        }
        struct DestroyCtx {
            pid: u32,
            targets: Vec<*mut core::ffi::c_void>,
        }
        unsafe extern "system" fn enum_proc(hwnd: *mut core::ffi::c_void, lparam: isize) -> i32 {
            // SAFETY: `lparam` points to `DestroyCtx` on caller's stack.
            let ctx = unsafe { &mut *(lparam as *mut DestroyCtx) };
            let mut wpid: u32 = 0;
            // SAFETY: valid HWND passed by `EnumWindows`.
            unsafe {
                GetWindowThreadProcessId(hwnd, &raw mut wpid);
            }
            if wpid != ctx.pid {
                return 1;
            }
            let mut buf = [0u16; 256];
            // SAFETY: valid HWND and stack buffer.
            let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
            if len <= 0 {
                return 1;
            }
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title == "Navi Settings"
                || title.starts_with("ChronosNaviDownloadsPopup_")
                || title.starts_with("ChronosNaviSuggestionsPopup_")
                || title.starts_with("ChronosNaviToolbarPopover-")
            {
                ctx.targets.push(hwnd);
            }
            1
        }
        let pid = std::process::id();
        let mut ctx = DestroyCtx {
            pid,
            targets: Vec::new(),
        };
        // SAFETY: `EnumWindows` invokes `enum_proc` synchronously with valid stack context.
        unsafe {
            let _ = EnumWindows(Some(enum_proc), (&raw mut ctx) as isize);
            for hwnd in ctx.targets {
                let _ = ShowWindow(hwnd, 0);
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

/// Installs a one-shot thread-local Win32 `WH_CBT` hook before `App::run_component`
/// so the very first WinUI 3 top-level window is cloaked (`DWMWA_CLOAK = 1`) inside
/// `CreateWindowExW` before DWM can composite an unstyled grey skeleton or white titlebar.
pub fn install_startup_cloak_hook() {
    #[cfg(target_os = "windows")]
    {
        use std::sync::atomic::{AtomicIsize, Ordering};

        const WH_CBT: i32 = 5;
        const HCBT_CREATEWND: i32 = 3;
        const DWMWA_CLOAK: u32 = 13;
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;

        static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);

        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetWindowsHookExW(
                id_hook: i32,
                lpfn: unsafe extern "system" fn(i32, usize, isize) -> isize,
                hmod: *mut core::ffi::c_void,
                dw_thread_id: u32,
            ) -> *mut core::ffi::c_void;
            fn CallNextHookEx(
                hhk: *mut core::ffi::c_void,
                n_code: i32,
                wparam: usize,
                lparam: isize,
            ) -> isize;
            fn UnhookWindowsHookEx(hhk: *mut core::ffi::c_void) -> i32;
            fn GetClassNameW(
                hwnd: *mut core::ffi::c_void,
                lp_class_name: *mut u16,
                n_max_count: i32,
            ) -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThreadId() -> u32;
        }
        #[link(name = "dwmapi")]
        unsafe extern "system" {
            fn DwmSetWindowAttribute(
                hwnd: *mut core::ffi::c_void,
                attribute: u32,
                pv_attribute: *const core::ffi::c_void,
                cb_attribute: u32,
            ) -> i32;
        }

        unsafe extern "system" fn cbt_startup_cloak_proc(
            code: i32,
            wparam: usize,
            lparam: isize,
        ) -> isize {
            if code == HCBT_CREATEWND {
                let hwnd = wparam as *mut core::ffi::c_void;
                let mut cls = [0u16; 64];
                // SAFETY: `hwnd` is a newly created window handle on this thread.
                let len = unsafe { GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32) };
                if len > 0 {
                    let name = String::from_utf16_lossy(&cls[..len as usize]);
                    if name == "WinUIDesktopWin32WindowClass" {
                        let one: u32 = 1;
                        // SAFETY: valid top-level WinUI 3 HWND owned by this process.
                        unsafe {
                            let _ = DwmSetWindowAttribute(
                                hwnd,
                                DWMWA_CLOAK,
                                (&one as *const u32).cast(),
                                std::mem::size_of::<u32>() as u32,
                            );
                            let _ = DwmSetWindowAttribute(
                                hwnd,
                                DWMWA_USE_IMMERSIVE_DARK_MODE,
                                (&one as *const u32).cast(),
                                std::mem::size_of::<u32>() as u32,
                            );
                        }
                        let raw_hook = HOOK_HANDLE.swap(0, Ordering::SeqCst);
                        if raw_hook != 0 {
                            // SAFETY: valid HHOOK previously returned by SetWindowsHookExW.
                            unsafe {
                                let _ = UnhookWindowsHookEx(raw_hook as *mut core::ffi::c_void);
                            }
                        }
                    }
                }
            }
            // SAFETY: forwarding to the next hook in the chain.
            unsafe { CallNextHookEx(core::ptr::null_mut(), code, wparam, lparam) }
        }

        // SAFETY: installing a thread-local CBT hook on the current UI thread.
        unsafe {
            let tid = GetCurrentThreadId();
            let hook =
                SetWindowsHookExW(WH_CBT, cbt_startup_cloak_proc, core::ptr::null_mut(), tid);
            if !hook.is_null() {
                HOOK_HANDLE.store(hook as isize, Ordering::SeqCst);
            }
        }
    }
}

/// Runs a lock-free, 120Hz hardware-composited Win32 slide animation (`SetWindowPos` only,
/// zero XAML tree rebuilds per frame) with guaranteed wall-clock completion so sidebars
/// and popovers can never freeze mid-animation.
#[allow(clippy::too_many_arguments)]
pub fn animate_window_slide(
    window: NativeWindow,
    gen_counter: std::sync::Arc<std::sync::atomic::AtomicU64>,
    my_gen: u64,
    from_x: i32,
    from_y: i32,
    to_x: i32,
    to_y: i32,
    duration_ms: u64,
    is_open: bool,
    hide_on_finish: bool,
) {
    #[cfg(target_os = "windows")]
    {
        use std::sync::atomic::Ordering;
        use std::time::{Duration, Instant};

        if !window.is_valid() {
            return;
        }
        let raw_hwnd = window.as_isize();
        std::thread::spawn(move || {
            // SAFETY: `raw_hwnd` came from a validated top-level `NativeWindow`.
            let win = unsafe { NativeWindow::from_raw(raw_hwnd as *mut core::ffi::c_void) };
            let start = Instant::now();
            let dur_secs = (duration_ms.max(16) as f64) / 1000.0;
            loop {
                if gen_counter.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                let elapsed = start.elapsed().as_secs_f64();
                let t = (elapsed / dur_secs).clamp(0.0, 1.0);
                let p = if is_open {
                    crate::ui::motion::damped_spring(elapsed, 0.86, 0.055, false).clamp(0.0, 1.02)
                } else {
                    1.0 - (1.0 - t).powi(3)
                };
                let cur_x = if t >= 1.0 {
                    to_x
                } else {
                    from_x + ((to_x - from_x) as f64 * p).round() as i32
                };
                let cur_y = if t >= 1.0 {
                    to_y
                } else {
                    from_y + ((to_y - from_y) as f64 * p).round() as i32
                };
                move_floating_popup_pos(win, cur_x, cur_y);
                if t >= 1.0 {
                    if hide_on_finish && gen_counter.load(Ordering::SeqCst) == my_gen {
                        hide_floating_popup_window(win);
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(8));
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (
        window,
        gen_counter,
        my_gen,
        from_x,
        from_y,
        to_x,
        to_y,
        duration_ms,
        is_open,
        hide_on_finish,
    );
}
