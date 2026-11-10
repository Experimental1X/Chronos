//! The embedded browser engine.
//!
//! Safari 27 WinClone does not use WebView2. The engine is a vendored
//! Ungoogled Chromium build ("Vanadium") that renders into a native surface
//! which is then hosted inside the WinUI visual tree.
//!
//! | Module | Responsibility |
//! |--------|----------------|
//! | [`bindings`] | The C ABI surface of the native surface wrapper |
//! | [`process`] | Launching and supervising the renderer processes |
//! | [`viewport`] | Hosting the native surface inside the visual tree |

pub mod bindings;
pub mod process;
pub mod viewport;

pub use bindings::NativeSurface;
pub use viewport::{ViewportState, placeholder_view};
