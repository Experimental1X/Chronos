//! Resolution, claiming, positioning, and keyboard hooks for native Win32 HWNDs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Mutex;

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

const WH_KEYBOARD: i32 = 2;
const VK_TAB: u32 = 0x09;
const VK_SHIFT: i32 = 0x10;
const VK_CONTROL: i32 = 0x11;
const VK_MENU: i32 = 0x12;
const VK_F5: u32 = 0x74;
const VK_OEM_COMMA: u32 = 0xBC;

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
}

/// Maps keystroke modifiers + Win32 virtual-key code into a browser shortcut.
pub fn classify_shortcut(
    ctrl: bool,
    shift: bool,
    alt: bool,
    vk: u32,
) -> Option<ShortcutAction> {
    if vk == VK_F5 && !ctrl && !shift && !alt {
        return Some(ShortcutAction::Reload);
    }
    if !ctrl || alt {
        return None;
    }
    match vk {
        0x54 if !shift => Some(ShortcutAction::NewTab), // 'T'
        0x57 if !shift => Some(ShortcutAction::CloseTab), // 'W'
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
    fn GetWindow(window: *mut core::ffi::c_void, cmd: u32) -> *mut core::ffi::c_void;
    fn GetParent(window: *mut core::ffi::c_void) -> *mut core::ffi::c_void;
    fn GetClassNameW(window: *mut core::ffi::c_void, class_name: *mut u16, max_count: i32) -> i32;
    fn GetWindowTextW(window: *mut core::ffi::c_void, text: *mut u16, max_count: i32) -> i32;
    fn SetWindowTextW(window: *mut core::ffi::c_void, text: *const u16) -> i32;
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
    fn ShowWindowAsync(window: *mut core::ffi::c_void, cmd: i32) -> i32;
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
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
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
pub fn install_window_shortcut_hook(
    window: NativeWindow,
    handler: Box<dyn Fn(ShortcutAction)>,
) {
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

unsafe extern "system" fn keyboard_hook_proc(
    code: i32,
    w_param: usize,
    l_param: isize,
) -> isize {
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
                if let Some(action) = classify_shortcut(ctrl, shift, alt, w_param as u32)
                    && let Some(cb) = state.handlers.get(&active)
                {
                    cb(action);
                    handled = true;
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
    fn shortcut_classification_matches_safari_bindings() {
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
