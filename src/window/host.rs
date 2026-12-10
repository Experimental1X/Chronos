//! Resolution and positioning of native Win32 window handles.

/// `GW_OWNER`.
const GW_OWNER: u32 = 4;
/// `SWP_NOZORDER`.
const SWP_NOZORDER: u32 = 0x0004;
/// `SWP_NOACTIVATE`.
const SWP_NOACTIVATE: u32 = 0x0010;
/// `SW_HIDE`.
const SW_HIDE: i32 = 0;
/// `SW_SHOW`.
const SW_SHOW: i32 = 5;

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
    fn GetWindowThreadProcessId(window: *mut core::ffi::c_void, process_id: *mut u32) -> u32;
    fn IsWindowVisible(window: *mut core::ffi::c_void) -> i32;
    fn GetWindow(window: *mut core::ffi::c_void, cmd: u32) -> *mut core::ffi::c_void;
    fn GetClientRect(window: *mut core::ffi::c_void, rect: *mut WinRect) -> i32;
    fn SetWindowPos(
        window: *mut core::ffi::c_void,
        insert_after: *mut core::ffi::c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn ShowWindow(window: *mut core::ffi::c_void, cmd_show: i32) -> i32;
}

/// State threaded through the `EnumWindows` callback.
struct SearchState {
    target_pid: u32,
    visible_only: bool,
    found: *mut core::ffi::c_void,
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

    let visible = unsafe { IsWindowVisible(window) } != 0;
    let mut rect = WinRect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let has_area = unsafe { GetClientRect(window, &mut rect) } != 0
        && (rect.right - rect.left) > 0
        && (rect.bottom - rect.top) > 0;

    if (visible && has_area) || !state.visible_only {
        state.found = window;
        return 0;
    }

    1
}

/// Finds the application's top level window.
///
/// The search prefers a visible, unowned window with non-zero client area so
/// hidden CEF helper windows are skipped.
pub fn resolve_current_window() -> Option<NativeWindow> {
    let target_pid = std::process::id();

    for visible_only in [true, false] {
        let mut state = SearchState {
            target_pid,
            visible_only,
            found: std::ptr::null_mut(),
        };

        // SAFETY: the callback is a valid `WNDENUMPROC` and `state` outlives
        // the call because `EnumWindows` is synchronous.
        unsafe {
            EnumWindows(Some(enumerate_callback), (&raw mut state) as isize);
        }

        if !state.found.is_null() {
            // SAFETY: `state.found` is a live window handle.
            return Some(unsafe { NativeWindow::from_raw(state.found) });
        }
    }

    None
}

/// Repositions and resizes a child `HWND` inside its parent client area.
pub fn set_child_bounds(window: NativeWindow, x: i32, y: i32, width: i32, height: i32) {
    if !window.is_valid() {
        return;
    }
    unsafe {
        SetWindowPos(
            window.as_raw(),
            std::ptr::null_mut(),
            x,
            y,
            width.max(1),
            height.max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Shows or hides a child `HWND`.
pub fn set_child_visible(window: NativeWindow, visible: bool) {
    if !window.is_valid() {
        return;
    }
    unsafe {
        ShowWindow(window.as_raw(), if visible { SW_SHOW } else { SW_HIDE });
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
