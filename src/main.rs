//! Safari 27 WinClone — application entry point.
//!
//! The binary is a GUI subsystem application: on release builds no console
//! window is created, and all diagnostics travel through the in-app error
//! surface instead of stdout.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod engine;
mod error;
mod platform;
mod ui;
mod vault;
mod window;

use crate::error::AppResult;

fn main() -> AppResult<()> {
    let options = app::Options::from_env();

    // Process-wide setup that has to happen before the WinUI thread starts:
    // DPI awareness, the vault location, and the engine handshake.
    platform::runtime::prepare(&options)?;

    // `App::run_component` owns the WinAppSDK bootstrap, the
    // `Microsoft.UI.Xaml.Application` subclass and the WinUI message loop.
    // It returns when every window has closed.
    app::run(options)
}
