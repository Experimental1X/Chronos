//! Launching and supervising the engine processes and Chromium flags.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use thiserror::Error;

/// Ungoogled Chromium privacy switches (without leading `--`).
///
/// Used both by [`LaunchConfig`] for subprocess spawning and by CEF's
/// `on_before_command_line_processing` hook so privacy hardening lives in one
/// place.
pub const PRIVACY_SWITCHES: &[(&str, Option<&str>)] = &[
    ("disable-background-networking", None),
    ("disable-component-update", None),
    ("disable-domain-reliability", None),
    ("disable-sync", None),
    ("disable-breakpad", None),
    ("disable-client-side-phishing-detection", None),
    ("disable-speech-api", None),
    ("no-first-run", None),
    ("no-default-browser-check", None),
    ("no-pings", None),
    (
        "disable-features",
        Some(
            "AutofillServerCommunication,CertificateTransparencyComponentUpdater,InterestFeedContentSuggestions,OptimizationHints,MediaRouter,MacWebContentsOcclusion",
        ),
    ),
];

/// Hardware-accelerated rendering and 4K/8K media decode switches.
pub const MEDIA_AND_GPU_SWITCHES: &[(&str, Option<&str>)] = &[
    ("enable-gpu-rasterization", None),
    ("ignore-gpu-blocklist", None),
    (
        "enable-features",
        Some("PlatformHEVCDecoderSupport,MediaFoundationD3D11VideoCapture"),
    ),
];

/// Returns all hardened privacy and hardware-acceleration switches as
/// `(name, optional_value)` pairs suitable for `CefCommandLine`.
pub fn engine_switches() -> impl Iterator<Item = (&'static str, Option<&'static str>)> {
    PRIVACY_SWITCHES
        .iter()
        .chain(MEDIA_AND_GPU_SWITCHES.iter())
        .copied()
}

/// Formats a switch pair into a `--name` or `--name=value` CLI argument.
pub fn format_cli_switch(name: &str, value: Option<&str>) -> String {
    match value {
        Some(val) => format!("--{name}={val}"),
        None => format!("--{name}"),
    }
}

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
        let mut arguments = vec![format!("--user-data-dir={}", self.user_data_dir.display())];

        for (name, value) in engine_switches() {
            arguments.push(format_cli_switch(name, value));
        }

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
pub fn default_executable(root: &Path) -> PathBuf {
    root.join("vendor").join("vanadium").join("chrome.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_config_includes_hardened_privacy_flags() {
        let config = LaunchConfig::new("chronos-navi.exe", "profile");
        let args = config.arguments();
        assert!(args.contains(&"--disable-background-networking".to_string()));
        assert!(args.contains(&"--disable-sync".to_string()));
        assert!(args.contains(&"--disable-domain-reliability".to_string()));
        assert!(args.contains(&"--enable-gpu-rasterization".to_string()));
    }
}
