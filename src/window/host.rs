//! Resolution and positioning of native Win32 window handles.

/// `GW_OWNER`.
const GW_OWNER: u32 = 4;
/// `GWL_STYLE`.
const GWL_STYLE: i32 = -16;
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
/// `SWP_SHOWWINDOW`.
const SWP_SHOWWINDOW: u32 = 0x0040;
/// `SW_HIDE`.
const SW_HIDE: i32 = 0;
/// `SW_SHOW`.
const SW_SHOW: i32 = 5;
/// `RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN`.
const RDW_REFRESH_CHILD: u32 = 0x0181;
/// `HWND_TOP`.
const HWND_TOP: *mut core::ffi::c_void = core::ptr::null_mut();
/// `HWND_BOTTOM`.
const HWND_BOTTOM: *mut core::ffi::c_void = 1usize as *mut core::ffi::c_void;

#[repr(C)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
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
// and DWM calls thread-safe handle references across the UI / CEF boundary.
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

    /// Whether this handle refers to a window.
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
    fn GetWindow(window: *mut core::ffi::c_void, cmd: u32) -> *mut core::ffi::c_void;
    fn GetParent(window: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn GetClassNameW(window: *mut core::ffi::c_void, class_name: *mut u16, max_count: i32) -> i32;
    fn GetClientRect(window: *mut core::ffi::c_void, rect: *mut WinRect) -> i32;
    fn GetDpiForWindow(window: *mut core::ffi::c_void) -> u32;
    fn GetWindowLongPtrW(window: *mut core::ffi::c_void, index: i32) -> isize;
    fn SetWindowLongPtrW(window: *mut core::ffi::c_void, index: i32, new_long: isize) -> isize;
    fn SetWindowPos(
        window: *mut core::ffi::c_void,
        insert_after: *mut core::ffi::c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn ShowWindowAsync(window: *mut core::ffi::c_void, cmd_show: i32) -> i32;
    fn RedrawWindow(
        window: *mut core::ffi::c_void,
        rect_update: *const WinRect,
        hrgn_update: *mut core::ffi::c_void,
        flags: u32,
    ) -> i32;
}

/// Reads the Win32 class name of `window`.
fn window_class_name(window: *mut core::ffi::c_void) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: `buf` is valid writable storage for 128 UTF-16 code units.
    let len = unsafe { GetClassNameW(window, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

/// Ensures `window` has `style_bits` set in `GWL_STYLE`.
fn ensure_style_bits(window: *mut core::ffi::c_void, style_bits: isize) {
    // SAFETY: caller passes a live `HWND`.
    let current = unsafe { GetWindowLongPtrW(window, GWL_STYLE) };
    if (current & style_bits) != style_bits {
        // SAFETY: setting clipping style bits is safe on owned UI/container windows.
        unsafe { SetWindowLongPtrW(window, GWL_STYLE, current | style_bits) };
    }
}

/// State threaded through the `EnumWindows` callback.
struct SearchState {
    target_pid: u32,
    fallback: *mut core::ffi::c_void,
    preferred: *mut core::ffi::c_void,
}

/// The `EnumWindows` trampoline.
///
/// # Safety
///
/// `parameter` must point to a live [`SearchState`].
unsafe extern "system" fn enumerate_callback(
    window: *mut core::ffi::c_void,
    parameter: isize,
) -> i32 {
    // SAFETY: the caller guarantees `parameter` points at a `SearchState`.
    let state = unsafe { &mut *(parameter as *mut SearchState) };

    let mut process_id: u32 = 0;
    // SAFETY: `window` is a live handle supplied by the OS.
    unsafe { GetWindowThreadProcessId(window, &mut process_id) };

    if process_id != state.target_pid {
        return 1;
    }

    // Ignore owned helper/popup windows when resolving the main shell window.
    let unowned = unsafe { GetWindow(window, GW_OWNER) }.is_null();
    if !unowned {
        return 1;
    }

    if unsafe { IsWindowVisible(window) } == 0 {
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
struct SiblingAdjustState {
    parent: *mut core::ffi::c_void,
    cef_child: *mut core::ffi::c_void,
    send_to_bottom: bool,
}

/// Ensures direct non-CEF child windows (such as WinUI's `DesktopChildSiteBridge`)
/// clip siblings and optionally stay below `cef_child`.
///
/// # Safety
///
/// `parameter` must point to a live [`SiblingAdjustState`].
unsafe extern "system" fn adjust_sibling_callback(
    window: *mut core::ffi::c_void,
    parameter: isize,
) -> i32 {
    // SAFETY: caller guarantees `parameter` points at a valid `SiblingAdjustState`.
    let state = unsafe { &*(parameter as *const SiblingAdjustState) };
    if window == state.cef_child {
        return 1;
    }

    // Only touch direct children of `state.parent`, skipping Chromium's own nested HWNDs.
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

/// Finds the application's visible WinUI top-level window.
///
/// Skips invisible helper windows and Chromium `Chrome_*` HWNDs so only the
/// active shell window is ever cached.
pub fn resolve_current_window() -> Option<NativeWindow> {
    let mut state = SearchState {
        target_pid: std::process::id(),
        fallback: std::ptr::null_mut(),
        preferred: std::ptr::null_mut(),
    };

    // SAFETY: `enumerate_callback` is a valid `WNDENUMPROC` and `state`
    // outlives the synchronous `EnumWindows` call.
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
        let win = unsafe { NativeWindow::from_raw(chosen) };
        prepare_host_window(win, None, false);
        Some(win)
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
/// WinUI's child bridge HWNDs so they do not occlude `cef_child`.
pub fn prepare_host_window(
    parent: NativeWindow,
    cef_child: Option<NativeWindow>,
    send_bridges_to_bottom: bool,
) {
    if !parent.is_valid() {
        return;
    }
    ensure_style_bits(parent.as_raw(), WS_CLIPCHILDREN | WS_CLIPSIBLINGS);

    let state = SiblingAdjustState {
        parent: parent.as_raw(),
        cef_child: cef_child.map_or(std::ptr::null_mut(), |w| w.as_raw()),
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

/// Repositions, resizes, and updates Z-order/visibility for the CEF child `HWND`.
pub fn set_child_bounds(
    window: NativeWindow,
    parent: NativeWindow,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    visible: bool,
) {
    if !window.is_valid() {
        return;
    }
    ensure_style_bits(window.as_raw(), WS_CLIPSIBLINGS | WS_CLIPCHILDREN);
    prepare_host_window(parent, Some(window), visible);

    let flags = if visible {
        SWP_NOACTIVATE | SWP_SHOWWINDOW
    } else {
        SWP_NOZORDER | SWP_NOACTIVATE
    };
    let insert_after = if visible {
        HWND_TOP
    } else {
        std::ptr::null_mut()
    };

    // SAFETY: `window` is a live child HWND; `HWND_TOP` + `SWP_SHOWWINDOW` ensures
    // WinUI's `DesktopChildSiteBridge` does not occlude the Chromium surface.
    unsafe {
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
            RedrawWindow(
                window.as_raw(),
                std::ptr::null(),
                std::ptr::null_mut(),
                RDW_REFRESH_CHILD,
            );
        } else {
            ShowWindowAsync(window.as_raw(), SW_HIDE);
        }
    }
}

/// Raises a visible child `HWND` above WinUI sibling bridges without stealing focus,
/// or hides it while an overlay is open.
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
        // The test process has no top level window, so this returns `None`;
        // the point is that the enumeration is well behaved.
        let _ = resolve_current_window();
    }
}
