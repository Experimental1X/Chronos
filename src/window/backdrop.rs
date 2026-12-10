//! System backdrop material and DWM Liquid Glass frame extension.
//!
//! WinUI 3 exposes the backdrop through `WindowVisuals::backdrop`, which is
//! what the shell uses. This module mirrors that choice onto the native
//! window, enables Windows 11 rounded corners (`DWMWCP_ROUND`), and extends
//! the DWM glass frame into the client area so borderless windows preserve
//! native drop shadows and MicaAlt / Acrylic translucency.

use windows_reactor::WindowBackdrop;

use crate::window::host::NativeWindow;

/// `DWMWA_WINDOW_CORNER_PREFERENCE`.
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
/// `DWMWCP_ROUND`.
const DWMWCP_ROUND: u32 = 2;
/// `DWMWA_SYSTEMBACKDROP_TYPE`.
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;

/// Win32 `MARGINS` structure for `DwmExtendFrameIntoClientArea`.
#[repr(C)]
struct DwmMargins {
    cx_left_width: i32,
    cx_right_width: i32,
    cy_top_height: i32,
    cy_bottom_height: i32,
}

/// Backdrop materials, mirroring `DWMSBT_*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropKind {
    /// No backdrop; the window is opaque.
    None,
    /// Mica, the desktop material.
    Mica,
    /// Mica Alt, the tabbed variant used by browsers with tabs.
    MicaAlt,
    /// Acrylic, the tinted, blurred Liquid Glass material.
    #[default]
    Acrylic,
}

impl BackdropKind {
    /// The corresponding WinUI backdrop.
    #[allow(dead_code)]
    pub fn to_winui(self) -> WindowBackdrop {
        match self {
            BackdropKind::None => WindowBackdrop::None,
            BackdropKind::Mica => WindowBackdrop::Mica,
            BackdropKind::MicaAlt => WindowBackdrop::MicaAlt,
            BackdropKind::Acrylic => WindowBackdrop::Acrylic,
        }
    }

    /// The `DWMSBT_*` value for this material.
    pub fn native_value(self) -> u32 {
        match self {
            BackdropKind::None => 1,    // DWMSBT_NONE
            BackdropKind::Mica => 2,    // DWMSBT_MAIN
            BackdropKind::MicaAlt => 4, // DWMSBT_TAB
            BackdropKind::Acrylic => 3, // DWMSBT_TRANSIENT
        }
    }
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(
        window: *mut core::ffi::c_void,
        attribute: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
    fn DwmExtendFrameIntoClientArea(
        window: *mut core::ffi::c_void,
        margins: *const DwmMargins,
    ) -> i32;
}

/// Applies `kind` to a native window.
///
/// Returns `true` when DWM accepted the attribute. Failures are not fatal:
/// the WinUI backdrop has already been applied, so the shell keeps working
/// with a slightly different material.
pub fn apply_backdrop(window: NativeWindow, kind: BackdropKind) -> bool {
    if !window.is_valid() {
        return false;
    }

    let value = kind.native_value();
    let size = std::mem::size_of::<u32>() as u32;

    // SAFETY: `window` is a live handle and `value` is a live `u32` that
    // outlives the call.
    let result = unsafe {
        DwmSetWindowAttribute(
            window.as_raw(),
            DWMWA_SYSTEMBACKDROP_TYPE,
            (&raw const value) as *const core::ffi::c_void,
            size,
        )
    };

    result == 0
}

/// Configures a borderless window with Windows 11 rounded corners, full-frame
/// DWM glass margins (`-1` on all edges), and the requested backdrop material.
pub fn apply_liquid_glass_frame(window: NativeWindow, kind: BackdropKind) -> bool {
    if !window.is_valid() {
        return false;
    }

    let corner = DWMWCP_ROUND;
    let size = std::mem::size_of::<u32>() as u32;
    let margins = DwmMargins {
        cx_left_width: -1,
        cx_right_width: -1,
        cy_top_height: -1,
        cy_bottom_height: -1,
    };

    // SAFETY: `window` is validated non-null and both `corner` and `margins`
    // remain live on the stack for the duration of the synchronous DWM calls.
    unsafe {
        let _ = DwmSetWindowAttribute(
            window.as_raw(),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner) as *const core::ffi::c_void,
            size,
        );
        let _ = DwmExtendFrameIntoClientArea(window.as_raw(), &raw const margins);
    }

    apply_backdrop(window, kind)
}
