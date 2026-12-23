#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod engine;
mod error;
mod platform;
mod privacy;
mod state;
mod tabs;
mod ui;
mod vault;
mod window;

use std::sync::Arc;

use crate::error::AppResult;

fn main() -> AppResult<()> {
    platform::runtime::register_bundled_fonts();

    // Subprocess path must execute before initializing WinUI / STA runtime.
    if let Some(exit_code) = engine::cef_runtime::execute_subprocess_if_needed() {
        std::process::exit(exit_code);
    }

    let options = app::Options::from_env();
    platform::runtime::prepare(&options)?;

    let services = state::AppServices::new(options.data_dir.clone());
    let Some(cef_runtime) = engine::CefRuntime::initialize(
        &options,
        Arc::clone(&services.blocker),
        Arc::clone(&services.ledger),
    )?
    else {
        std::process::exit(0);
    };
    let cef = cef_runtime.controller();
    window::host::install_startup_cloak_hook();
    let result = app::run(options, cef, services);

    // Ensure hidden secondary windows and CEF browsers are torn down and arm
    // the raw OS TerminateProcess watchdog so zero zombie processes can linger.
    window::host::mark_shutting_down();
    window::host::spawn_forced_exit_watchdog(1500);
    window::host::destroy_all_secondary_windows();
    cef_runtime.controller().close_all_browsers();
    cef_runtime.shutdown();
    if result.is_ok() {
        std::process::exit(0);
    }
    result
}
