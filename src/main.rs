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
    // CEF re-invokes the executable for renderer, GPU, and network utility
    // processes; handle those subprocesses before WinUI or app state starts.
    if let Some(exit_code) = engine::cef_runtime::execute_subprocess_if_needed() {
        std::process::exit(exit_code);
    }

    let options = app::Options::from_env();

    // Process-wide setup that has to happen before the WinUI thread starts:
    // DPI awareness, the vault location, and the engine handshake.
    platform::runtime::prepare(&options)?;

    // Initialize CEF with multi-threaded message loop and proprietary codec
    // support before handing the main thread to WinUI.
    let cef_runtime = engine::CefRuntime::initialize(&options)?;
    let cef = cef_runtime.controller();

    // `App::run_component` owns the WinAppSDK bootstrap, the
    // `Microsoft.UI.Xaml.Application` subclass and the WinUI message loop.
    // It returns when every window has closed.
    let result = app::run(options, cef);
    cef_runtime.shutdown();
    result
}
