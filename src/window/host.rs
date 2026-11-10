//! Resolution of the application's native window handle.

/// A native window handle.
///
/// The type is deliberately opaque: it is a raw `HWND` that is only ever
/// passed back to Win32 and DWM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeWindow {
    handle: *mut core::ffi::c_void,
}

// SAFETY: an HWND is a kernel object owned by the thread that created it,
// and the shell only uses it from the UI thread.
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
unsafe extern "system" fn enumerate_callback(window: *mut core::ffi::c_void, parameter: isize) -> i32 {
    // SAFETY: the caller guarantees `parameter` points at a `SearchState`.
    let state = unsafe { &mut *(parameter as *mut SearchState) };

    let mut process_id: u32 = 0;
    // SAFETY: `window` is a live handle supplied by the OS.
    unsafe { GetWindowThreadProcessId(window, &mut process_id) };

    if process_id != state.target_pid {
        return 1;
    }

    // SAFETY: `window` is a live handle supplied by the OS.
    let visible = unsafe { IsWindowVisible(window) } != 0;

    if visible || !state.visible_only {
        state.found = window;
        return 0;
    }

    1
}

/// Finds the application's top level window.
///
/// The search prefers a visible window; when none is visible yet the first
/// window owned by the process is returned so that callers can still reach
/// the handle during startup.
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
            EnumWindows(
                Some(enumerate_callback),
                (&raw mut state) as isize,
            );
        }

        if !state.found.is_null() {
            // SAFETY: `state.found` is a live window handle.
            return Some(unsafe { NativeWindow::from_raw(state.found) });
        }
    }

    None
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
