//! System backdrop material.
//!
//! WinUI 3 exposes the backdrop through `WindowVisuals::backdrop`, which is
//! what the shell uses. This module mirrors that choice onto the native
//! window so that the material survives window regeneration and so that the
//! same policy can be applied to secondary windows.

use windows_reactor::WindowBackdrop;

use crate::window::host::NativeWindow;

/// `DWMWA_SYSTEMBACKDROP_TYPE`.
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;

/// Backdrop materials, mirroring `DWMSBT_*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropKind {
    /// No backdrop; the window is opaque.
    None,
    /// Mica, the desktop material.
    Mica,
    /// Mica Alt, the tabbed variant used by browsers with tabs.
    MicaAlt,
    /// Acrylic, the tinted, blurred material.
    Acrylic,
}

impl BackdropKind {
    /// The corresponding WinUI backdrop.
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

impl Default for BackdropKind {
    fn default() -> Self {
        BackdropKind::MicaAlt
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
