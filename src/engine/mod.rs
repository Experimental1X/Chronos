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
//!
//! The surface API is complete, but it is not wired into the shell until the
//! vendored engine lands in phase 2. This is a binary crate, so the
//! unreachable `pub` items of a private module would otherwise be reported
//! as dead code on every build.
#![allow(dead_code)]

pub mod bindings;
pub mod process;
pub mod viewport;

#[allow(unused_imports)]
pub use bindings::NativeSurface;
#[allow(unused_imports)]
pub use viewport::{ViewportState, placeholder_view};
