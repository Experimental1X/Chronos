//! Process-wide setup that has to happen before the WinUI thread starts.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

use crate::app::Options;
use crate::error::AppResult;

/// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

/// `FR_PRIVATE`: font is private to this process and removed automatically on exit.
const FR_PRIVATE: u32 = 0x10;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn AddFontResourceExW(name: *const u16, fl: u32, res: *mut core::ffi::c_void) -> i32;
}

/// Prepares the process for the WinUI message loop.
///
/// The WinAppSDK bootstrap, the COM apartment and the UI thread are owned by
/// `windows-reactor`; this function only handles the state that has to be in
/// place *before* that happens.
pub fn prepare(_options: &Options) -> AppResult<()> {
    set_dpi_awareness();
    register_bundled_fonts();
    Ok(())
}

/// Registers bundled fonts (such as `Assets/Fonts/SF-Pro.ttf`) privately for
/// the current process so both WinUI and CEF subprocesses can resolve `"SF Pro"`.
pub fn register_bundled_fonts() {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("Assets").join("Fonts").join("SF-Pro.ttf"));
        candidates.push(dir.join("assets").join("fonts").join("SF-Pro.ttf"));
    }
    candidates.push(PathBuf::from("Assets/Fonts/SF-Pro.ttf"));
    candidates.push(PathBuf::from("assets/fonts/SF-Pro.ttf"));

    for path in candidates {
        if path.is_file() {
            let wide: Vec<u16> = OsStr::new(path.as_os_str())
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            // SAFETY: `wide` is a valid NUL-terminated UTF-16 path and `FR_PRIVATE`
            // requires `res` to be null.
            let added =
                unsafe { AddFontResourceExW(wide.as_ptr(), FR_PRIVATE, core::ptr::null_mut()) };
            if added > 0 {
                break;
            }
        }
    }
}

/// Opts the process into per-monitor DPI v2 awareness.
///
/// Safe to call more than once: Windows ignores the second call, which keeps
/// the function idempotent for tests and for the hot-reload path.
pub fn set_dpi_awareness() {
    // SAFETY: `SetProcessDpiAwarenessContext` is a plain Win32 call with no
    // preconditions beyond a valid context value.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}
