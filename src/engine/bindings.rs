//! The C ABI surface of the native Chromium wrapper.
//!
//! The vendored engine exposes a small, stable C ABI. Everything the shell
//! needs is declared here so that the Rust side never links against Chromium
//! headers directly.
//!
//! The `engine-chromium` cargo feature selects the real implementation. With
//! the feature disabled the same symbols are provided as inert stubs, which
//! keeps the tree buildable without the vendored engine present.

use std::ffi::c_char;

/// A handle to a native surface owned by the engine.
pub type SurfaceHandle = *mut core::ffi::c_void;

/// Result codes returned by the native surface API.
pub mod status {
    /// The call succeeded.
    pub const OK: i32 = 0;
    /// The handle was not valid.
    pub const INVALID_HANDLE: i32 = -1;
    /// The requested URL could not be parsed.
    pub const INVALID_URL: i32 = -2;
    /// The engine is not running.
    pub const ENGINE_UNAVAILABLE: i32 = -3;
}

/// Creates a native surface for the given renderer process.
///
/// # Safety
///
/// `user_data_dir` must be a valid, NUL-terminated C string that stays alive
/// for the duration of the call.
#[cfg(feature = "engine-chromium")]
pub unsafe fn surface_create(
    renderer_process_id: u32,
    width: i32,
    height: i32,
    user_data_dir: *const c_char,
) -> SurfaceHandle {
    unsafe {
        vanadium_surface_create(renderer_process_id, width, height, user_data_dir)
    }
}

/// Destroys a native surface.
///
/// # Safety
///
/// `surface` must have been produced by [`surface_create`] and must not be
/// used afterwards.
#[cfg(feature = "engine-chromium")]
pub unsafe fn surface_destroy(surface: SurfaceHandle) {
    unsafe { vanadium_surface_destroy(surface) }
}

/// Navigates a surface to `url`.
///
/// # Safety
///
/// `surface` must be a live handle and `url` a valid NUL-terminated C string.
#[cfg(feature = "engine-chromium")]
pub unsafe fn surface_navigate(surface: SurfaceHandle, url: *const c_char) -> i32 {
    unsafe { vanadium_surface_navigate(surface, url) }
}

/// Resizes the native surface.
///
/// # Safety
///
/// `surface` must be a live handle.
#[cfg(feature = "engine-chromium")]
pub unsafe fn surface_set_bounds(surface: SurfaceHandle, x: i32, y: i32, width: i32, height: i32) {
    unsafe { vanadium_surface_set_bounds(surface, x, y, width, height) }
}

/// Returns the child window that hosts the rendered content.
///
/// The shell reparents this window into the WinUI hierarchy, which is what
/// keeps the Chromium compositor and the WinUI compositor in lockstep.
///
/// # Safety
///
/// `surface` must be a live handle.
#[cfg(feature = "engine-chromium")]
pub unsafe fn surface_child_window(surface: SurfaceHandle) -> SurfaceHandle {
    unsafe { vanadium_surface_child_hwnd(surface) }
}

#[cfg(feature = "engine-chromium")]
#[link(name = "vanadium_surface")]
unsafe extern "C" {
    fn vanadium_surface_create(
        renderer_process_id: u32,
        width: i32,
        height: i32,
        user_data_dir: *const c_char,
    ) -> SurfaceHandle;

    fn vanadium_surface_destroy(surface: SurfaceHandle);

    fn vanadium_surface_navigate(surface: SurfaceHandle, url: *const c_char) -> i32;

    fn vanadium_surface_set_bounds(
        surface: SurfaceHandle,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    );

    fn vanadium_surface_child_hwnd(surface: SurfaceHandle) -> SurfaceHandle;
}

/// Stub implementation used when the vendored engine is not linked.
///
/// The stubs mirror the real ABI so that call sites are identical in both
/// configurations; they simply report that no engine is available.
#[cfg(not(feature = "engine-chromium"))]
pub mod stub {
    use super::{SurfaceHandle, status};

    /// See the real implementation in the `engine-chromium` configuration.
    pub unsafe fn surface_create(
        _renderer_process_id: u32,
        _width: i32,
        _height: i32,
        _user_data_dir: *const std::ffi::c_char,
    ) -> SurfaceHandle {
        std::ptr::null_mut()
    }

    /// See the real implementation in the `engine-chromium` configuration.
    pub unsafe fn surface_destroy(_surface: SurfaceHandle) {}

    /// See the real implementation in the `engine-chromium` configuration.
    pub unsafe fn surface_navigate(_surface: SurfaceHandle, _url: *const std::ffi::c_char) -> i32 {
        status::ENGINE_UNAVAILABLE
    }

    /// See the real implementation in the `engine-chromium` configuration.
    pub unsafe fn surface_set_bounds(
        _surface: SurfaceHandle,
        _x: i32,
        _y: i32,
        _width: i32,
        _height: i32,
    ) {
    }

    /// See the real implementation in the `engine-chromium` configuration.
    pub unsafe fn surface_child_window(_surface: SurfaceHandle) -> SurfaceHandle {
        std::ptr::null_mut()
    }
}

/// A thin, safe wrapper around a native surface handle.
///
/// The wrapper owns the handle and destroys it on drop, which keeps the
/// lifetime rules of the C ABI in one place.
pub struct NativeSurface {
    handle: SurfaceHandle,
}

impl NativeSurface {
    /// Creates a surface owned by the engine.
    pub fn new(renderer_process_id: u32, width: i32, height: i32, user_data_dir: &str) -> Self {
        let mut path = user_data_dir.to_string();
        path.push('\0');

        #[cfg(feature = "engine-chromium")]
        let handle = unsafe {
            bindings::surface_create(renderer_process_id, width, height, path.as_ptr() as *const c_char)
        };

        #[cfg(not(feature = "engine-chromium"))]
        let handle = unsafe {
            bindings::stub::surface_create(
                renderer_process_id,
                width,
                height,
                path.as_ptr() as *const c_char,
            )
        };

        Self { handle }
    }

    /// The raw handle, or null when no engine is attached.
    pub fn handle(&self) -> SurfaceHandle {
        self.handle
    }

    /// Whether a live engine surface is attached.
    pub fn is_attached(&self) -> bool {
        !self.handle.is_null()
    }

    /// Navigates the surface.
    pub fn navigate(&self, url: &str) -> i32 {
        let mut url = url.to_string();
        url.push('\0');

        #[cfg(feature = "engine-chromium")]
        {
            unsafe { bindings::surface_navigate(self.handle, url.as_ptr() as *const c_char) }
        }

        #[cfg(not(feature = "engine-chromium"))]
        {
            unsafe { bindings::stub::surface_navigate(self.handle, url.as_ptr() as *const c_char) }
        }
    }
}

impl Drop for NativeSurface {
    fn drop(&mut self) {
        if self.handle.is_null() {
            return;
        }

        #[cfg(feature = "engine-chromium")]
        unsafe {
            bindings::surface_destroy(self.handle);
        }

        #[cfg(not(feature = "engine-chromium"))]
        unsafe {
            bindings::stub::surface_destroy(self.handle);
        }
    }
}
