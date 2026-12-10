//! Native surface handle wrapper and non-CEF fallback stubs.
//!
//! When the `engine-chromium` feature is enabled (the default), the live CEF
//! runtime in [`crate::engine::cef_runtime`] drives rendering and navigation.
//! When disabled (`--no-default-features`), inert stubs keep the module graph
//! compilable for headless UI/vault tests.

use std::ffi::c_char;
use std::sync::Arc;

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

/// Inert stubs used when building without the CEF engine feature.
pub mod stub {
    use super::{SurfaceHandle, status};

    /// Creates a null surface handle.
    ///
    /// # Safety
    ///
    /// `user_data_dir` must be a valid, NUL-terminated C string.
    pub unsafe fn surface_create(
        _renderer_process_id: u32,
        _width: i32,
        _height: i32,
        _user_data_dir: *const std::ffi::c_char,
    ) -> SurfaceHandle {
        std::ptr::null_mut()
    }

    /// No-op surface destructor.
    ///
    /// # Safety
    ///
    /// `surface` must have been produced by [`surface_create`].
    pub unsafe fn surface_destroy(_surface: SurfaceHandle) {}

    /// Reports [`status::ENGINE_UNAVAILABLE`].
    ///
    /// # Safety
    ///
    /// `surface` and `url` follow the C ABI contract.
    pub unsafe fn surface_navigate(_surface: SurfaceHandle, _url: *const std::ffi::c_char) -> i32 {
        status::ENGINE_UNAVAILABLE
    }
}

/// A cloneable handle to a native surface.
#[derive(Clone)]
pub struct NativeSurface {
    inner: Arc<SurfaceInner>,
}

/// Owns the native handle and destroys it on drop.
struct SurfaceInner {
    handle: SurfaceHandle,
}

impl Drop for SurfaceInner {
    fn drop(&mut self) {
        if self.handle.is_null() {
            return;
        }
        unsafe {
            self::stub::surface_destroy(self.handle);
        }
    }
}

impl NativeSurface {
    /// Creates a placeholder surface handle.
    pub fn new(renderer_process_id: u32, width: i32, height: i32, user_data_dir: &str) -> Self {
        let mut path = user_data_dir.to_string();
        path.push('\0');

        let handle = unsafe {
            self::stub::surface_create(
                renderer_process_id,
                width,
                height,
                path.as_ptr() as *const c_char,
            )
        };

        Self {
            inner: Arc::new(SurfaceInner { handle }),
        }
    }

    /// The raw handle, or null when no engine is attached.
    pub fn handle(&self) -> SurfaceHandle {
        self.inner.handle
    }

    /// Whether a live engine surface is attached.
    pub fn is_attached(&self) -> bool {
        !self.inner.handle.is_null()
    }

    /// Navigates the surface.
    pub fn navigate(&self, url: &str) -> i32 {
        let mut url = url.to_string();
        url.push('\0');
        unsafe { self::stub::surface_navigate(self.inner.handle, url.as_ptr() as *const c_char) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_surface_without_an_engine_is_not_attached() {
        let surface = NativeSurface::new(0, 800, 600, "profile");
        assert!(!surface.is_attached());
        assert!(surface.handle().is_null());
    }

    #[test]
    fn cloning_a_surface_shares_one_ownership() {
        let surface = NativeSurface::new(0, 800, 600, "profile");
        let handle = surface.handle();
        let clone = surface.clone();

        assert_eq!(clone.handle(), handle);

        drop(surface);
        assert_eq!(clone.handle(), handle);
    }
}
