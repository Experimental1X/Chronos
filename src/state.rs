//! Shared application configuration, settings state, and service locator
//! shared across browser windows and the standalone Safari-style Settings window.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::privacy::{PrivacyBlocker, PrivacyLedger};
use crate::tabs::{TabBarMode, ToolbarConfig};
use crate::vault::VaultManager;

/// Default start page pseudo-URL token handled cleanly by [`crate::app::resolve_target`].
pub const START_PAGE_TOKEN: &str = "chronos://start";

/// Search engine options matching Safari's General Preferences pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Google,
    Startpage,
    Kagi,
}

impl SearchEngine {
    pub const ALL: [Self; 4] = [Self::DuckDuckGo, Self::Google, Self::Startpage, Self::Kagi];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::DuckDuckGo => "DuckDuckGo (Private)",
            Self::Google => "Google",
            Self::Startpage => "Startpage",
            Self::Kagi => "Kagi",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(0)
    }

    pub fn search_url(self, encoded_query: &str) -> String {
        match self {
            Self::DuckDuckGo => format!("https://duckduckgo.com/?q={encoded_query}"),
            Self::Google => format!("https://www.google.com/search?q={encoded_query}"),
            Self::Startpage => format!("https://www.startpage.com/do/search?q={encoded_query}"),
            Self::Kagi => format!("https://kagi.com/search?q={encoded_query}"),
        }
    }
}

/// Top-level tabs of the macOS Tahoe Safari Settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsPane {
    #[default]
    General,
    Appearance,
    Tabs,
    AutoFill,
    Privacy,
    Advanced,
}

impl SettingsPane {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Appearance,
        Self::Tabs,
        Self::AutoFill,
        Self::Privacy,
        Self::Advanced,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Tabs => "Tabs",
            Self::AutoFill => "AutoFill & Passwords",
            Self::Privacy => "Privacy",
            Self::Advanced => "Advanced",
        }
    }
}

/// Shared persisted/mutable browser preferences across all windows.
#[derive(Debug, Clone)]
pub struct BrowserConfigData {
    pub tab_bar_mode: TabBarMode,
    /// Golden Gate Liquid Glass transparency (`0.0` = Clear, `0.75` = Default, `1.0` = Tinted).
    pub glass_tint: f64,
    pub search_engine: SearchEngine,
    pub home_url: String,
    pub toolbar: ToolbarConfig,
    pub show_favorites_on_start: bool,
    pub show_privacy_on_start: bool,
    pub show_full_url: bool,
    pub developer_mode: bool,
    pub version: u64,
}

impl Default for BrowserConfigData {
    fn default() -> Self {
        Self {
            tab_bar_mode: TabBarMode::Compact,
            glass_tint: 0.75,
            search_engine: SearchEngine::DuckDuckGo,
            home_url: START_PAGE_TOKEN.to_owned(),
            toolbar: ToolbarConfig::default(),
            show_favorites_on_start: true,
            show_privacy_on_start: true,
            show_full_url: false,
            developer_mode: true,
            version: 1,
        }
    }
}

/// Cross-window command triggered from the Settings window (such as DevTools).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossWindowCommand {
    OpenDevTools,
    ReloadAllStartPages,
}

/// Bundle of shared, thread-safe services passed into browser windows and the
/// standalone Settings window.
#[derive(Clone)]
pub struct AppServices {
    pub config: Arc<Mutex<BrowserConfigData>>,
    pub blocker: Arc<PrivacyBlocker>,
    pub ledger: Arc<PrivacyLedger>,
    pub vault: VaultManager,
    pub pending_command: Arc<Mutex<Option<CrossWindowCommand>>>,
    pub user_data_dir: PathBuf,
    pub settings_window_open: Arc<std::sync::atomic::AtomicBool>,
}

impl std::fmt::Debug for AppServices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppServices")
            .field("user_data_dir", &self.user_data_dir)
            .finish_non_exhaustive()
    }
}

impl AppServices {
    pub fn new(user_data_dir: PathBuf) -> Self {
        let custom_rules = user_data_dir.join("filters.txt");
        let blocker = Arc::new(PrivacyBlocker::load_with_user_file(&custom_rules));
        let ledger = Arc::new(PrivacyLedger::default());
        let vault = VaultManager::new(&user_data_dir);
        Self {
            config: Arc::new(Mutex::new(BrowserConfigData::default())),
            blocker,
            ledger,
            vault,
            pending_command: Arc::new(Mutex::new(None)),
            user_data_dir,
            settings_window_open: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub fn snapshot_config(&self) -> BrowserConfigData {
        self.config.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn update_config<F: FnOnce(&mut BrowserConfigData)>(&self, edit: F) -> BrowserConfigData {
        if let Ok(mut guard) = self.config.lock() {
            edit(&mut guard);
            guard.version = guard.version.wrapping_add(1);
            return guard.clone();
        }
        BrowserConfigData::default()
    }

    pub fn push_command(&self, cmd: CrossWindowCommand) {
        if let Ok(mut guard) = self.pending_command.lock() {
            *guard = Some(cmd);
        }
    }

    pub fn take_command(&self) -> Option<CrossWindowCommand> {
        self.pending_command.lock().ok().and_then(|mut g| g.take())
    }
}

/// Resolves the persistent user data root: `%LOCALAPPDATA%\Chronos Navi\UserData`.
pub fn default_user_data_dir() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA")
        && !local_app_data.trim().is_empty()
    {
        return PathBuf::from(local_app_data)
            .join("Chronos Navi")
            .join("UserData");
    }
    std::env::temp_dir().join("Chronos Navi").join("UserData")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_config_bumps_version_on_update() {
        let dir = std::env::temp_dir().join("chronos_navi_services_test");
        let svc = AppServices::new(dir);
        let v1 = svc.snapshot_config().version;
        let updated = svc.update_config(|cfg| {
            cfg.tab_bar_mode = TabBarMode::Compact;
            cfg.search_engine = SearchEngine::Kagi;
        });
        assert!(updated.version > v1);
        assert_eq!(updated.tab_bar_mode, TabBarMode::Compact);
        assert_eq!(updated.search_engine, SearchEngine::Kagi);
    }

    #[test]
    fn default_user_data_dir_ends_with_chronos_navi_userdata() {
        let dir = default_user_data_dir();
        let text = dir.to_string_lossy();
        assert!(
            text.ends_with("Chronos Navi\\UserData") || text.ends_with("Chronos Navi/UserData")
        );
    }
}
