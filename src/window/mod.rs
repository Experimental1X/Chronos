//! Native window handling.
//!
//! `windows-reactor` deliberately hides the HWND: it is a declarative
//! framework, and handing out raw window handles would break its model. The
//! shell still needs the handle for three things that WinUI cannot express:
//!
//! * applying the system backdrop through DWM on builds where the WinUI
//!   backdrop controller is unavailable,
//! * hosting the engine's child window,
//! * hit-testing the custom caption.
//!
//! This module resolves the handle by enumerating the top level windows that
//! belong to the current process.

pub mod backdrop;
pub mod chrome;
pub mod host;

#[allow(unused_imports)]
pub use backdrop::{BackdropKind, apply_backdrop};
#[allow(unused_imports)]
pub use host::{
    NativeWindow, ShortcutAction, claim_next_window, classify_shortcut, release_window,
    resolve_current_window,
};
