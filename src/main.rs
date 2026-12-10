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
    let cef_runtime = engine::CefRuntime::initialize(
        &options,
        Arc::clone(&services.blocker),
        Arc::clone(&services.ledger),
    )?;
    let cef = cef_runtime.controller();
    let result = app::run(options, cef, services);

    cef_runtime.shutdown();
    result
}
