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
    let result = app::run(options, cef, services);

    // Ensure hidden secondary windows are destroyed and attach a 2-second
    // exit watchdog so no zombie `chronos-navi.exe` process can ever linger.
    window::host::destroy_all_secondary_windows();
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(2));
        std::process::exit(0);
    });
    cef_runtime.shutdown();
    if result.is_ok() {
        std::process::exit(0);
    }
    result
}
