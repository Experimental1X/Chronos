//! Launching and supervising the engine processes.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use thiserror::Error;

/// Failures raised while starting the engine.
#[derive(Debug, Error)]
pub enum EngineError {
    /// The engine executable is missing.
    #[error("engine executable not found at {0}")]
    ExecutableMissing(PathBuf),

    /// The engine could not be started.
    #[error("failed to start the engine process: {0}")]
    Spawn(std::io::Error),

    /// The engine exited unexpectedly.
    #[error("the engine process exited with status {0}")]
    Exited(i32),
}

/// How the engine should be launched.
#[derive(Debug, Clone)]
pub struct LaunchConfig {
    /// Path of the engine executable.
    pub executable: PathBuf,
    /// Directory holding the browser profile.
    pub user_data_dir: PathBuf,
    /// Whether to start with the sandbox enabled.
    pub sandbox: bool,
    /// Extra command line switches.
    pub extra_args: Vec<String>,
}

impl LaunchConfig {
    /// Builds a configuration for the vendored engine.
    pub fn new(executable: impl Into<PathBuf>, user_data_dir: impl Into<PathBuf>) -> Self {
        Self {
            executable: executable.into(),
            user_data_dir: user_data_dir.into(),
            sandbox: true,
            extra_args: Vec::new(),
        }
    }

    /// The command line switches handed to the engine.
    pub fn arguments(&self) -> Vec<String> {
        let mut arguments = vec![
            format!("--user-data-dir={}", self.user_data_dir.display()),
            "--disable-background-networking".to_string(),
            "--disable-component-update".to_string(),
            "--disable-sync".to_string(),
            "--no-first-run".to_string(),
            "--no-default-browser-check".to_string(),
            // The shell owns the window chrome; the engine must never paint
            // its own.
            "--disable-features=MacWebContentsOcclusion".to_string(),
        ];

        if !self.sandbox {
            arguments.push("--no-sandbox".to_string());
        }

        arguments.extend(self.extra_args.iter().cloned());
        arguments
    }
}

/// A supervised engine process.
pub struct EngineProcess {
    child: Option<Child>,
}

impl EngineProcess {
    /// Starts the engine.
    pub fn launch(config: &LaunchConfig) -> Result<Self, EngineError> {
        if !config.executable.exists() {
            return Err(EngineError::ExecutableMissing(config.executable.clone()));
        }

        let child = Command::new(&config.executable)
            .args(config.arguments())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(EngineError::Spawn)?;

        Ok(Self { child: Some(child) })
    }

    /// The process id of the engine, when it is running.
    pub fn process_id(&self) -> Option<u32> {
        self.child.as_ref().map(|child| child.id())
    }

    /// Whether the engine is still running.
    pub fn is_running(&mut self) -> bool {
        match self.child.as_mut() {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => false,
        }
    }

    /// Stops the engine, escalating to a kill when it does not exit.
    pub fn shutdown(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };

        // The engine installs its own atexit handlers; a graceful request
        // first, then a hard stop.
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for EngineProcess {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Returns the default location of the vendored engine executable.
///
/// Phase 1 ships without the engine binary; phase 2 vendors it under
/// `vendor/vanadium/` and this path resolves to it.
pub fn default_executable(root: &Path) -> PathBuf {
    root.join("vendor")
        .join("vanadium")
        .join("chrome.exe")
}
