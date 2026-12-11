//! The embedded browser engine.
//!
//! Chronos Navi embeds prebuilt Chromium Embedded Framework (CEF) binaries with
//! proprietary media codecs and Ungoogled Chromium privacy hardening flags,
//! hosting Chromium viewports inside the WinUI 3 visual tree.
#![allow(dead_code)]

pub mod bindings;
pub mod cef_runtime;
pub mod process;
pub mod viewport;

#[allow(unused_imports)]
pub use bindings::NativeSurface;
#[allow(unused_imports)]
pub use cef_runtime::{
    CefController, CefRuntime, ChildBounds, DownloadControl, DownloadRecord, EngineEvent, WindowId,
};
#[allow(unused_imports)]
pub use viewport::{ViewportState, placeholder_view};
