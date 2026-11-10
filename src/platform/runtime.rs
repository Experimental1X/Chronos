//! Process-wide setup that has to happen before the WinUI thread starts.

use crate::app::Options;
use crate::error::AppResult;

/// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(value: isize) -> i32;
}

/// Prepares the process for the WinUI message loop.
///
/// The WinAppSDK bootstrap, the COM apartment and the UI thread are owned by
/// `windows-reactor`; this function only handles the state that has to be in
/// place *before* that happens.
pub fn prepare(_options: &Options) -> AppResult<()> {
    set_dpi_awareness();
    Ok(())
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
