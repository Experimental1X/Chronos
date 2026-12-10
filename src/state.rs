//! Shared application configuration, settings state, and service locator
//! shared across browser windows and the standalone Navi Settings window.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::privacy::{PrivacyBlocker, PrivacyLedger};
use crate::tabs::{TabBarMode, ToolbarConfig};
use crate::vault::VaultManager;

/// Default start page pseudo-URL token handled cleanly by [`crate::app::resolve_target`].
pub const START_PAGE_TOKEN: &str = "chronos://start";

/// Search engine options matching macOS 27 Safari's General Settings pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchEngine {
    Google,
    #[default]
    DuckDuckGo,
    Bing,
    BraveSearch,
    Ecosia,
}

impl SearchEngine {
    pub const ALL: [Self; 5] = [
        Self::Google,
        Self::DuckDuckGo,
        Self::Bing,
        Self::BraveSearch,
        Self::Ecosia,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Bing => "Bing",
            Self::BraveSearch => "Brave Search",
            Self::Ecosia => "Ecosia",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(1)
    }

    pub fn search_url(self, encoded_query: &str) -> String {
        match self {
            Self::Google => format!("https://www.google.com/search?q={encoded_query}"),
            Self::DuckDuckGo => format!("https://duckduckgo.com/?q={encoded_query}"),
            Self::Bing => format!("https://www.bing.com/search?q={encoded_query}"),
            Self::BraveSearch => format!("https://search.brave.com/search?q={encoded_query}"),
            Self::Ecosia => format!("https://www.ecosia.org/search?q={encoded_query}"),
        }
    }
}

/// Startup behavior for "Chronos Navi opens with".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StartupBehavior {
    #[default]
    NewWindow,
    LastSession,
}

impl StartupBehavior {
    pub const ALL: [Self; 2] = [Self::NewWindow, Self::LastSession];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::NewWindow => "A new window",
            Self::LastSession => "All windows from last session",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(0)
    }
}

/// Destination opened for new windows or new tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewPageBehavior {
    #[default]
    StartPage,
    EmptyPage,
    SamePage,
}

impl NewPageBehavior {
    pub const ALL: [Self; 3] = [Self::StartPage, Self::EmptyPage, Self::SamePage];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::StartPage => "Start Page",
            Self::EmptyPage => "Empty Page",
            Self::SamePage => "Same Page",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(0)
    }
}

/// Appearance theme preference applied to WinUI 3 windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }

    pub fn to_window_theme(self) -> windows_reactor::WindowTheme {
        match self {
            Self::System => windows_reactor::WindowTheme::System,
            Self::Light => windows_reactor::WindowTheme::Light,
            Self::Dark => windows_reactor::WindowTheme::Dark,
        }
    }
}

/// Policy for "Open pages in tabs instead of windows".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabOpenBehavior {
    #[default]
    Automatically,
    Always,
    Never,
}

impl TabOpenBehavior {
    pub const ALL: [Self; 3] = [Self::Automatically, Self::Always, Self::Never];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Automatically => "Automatically",
            Self::Always => "Always",
            Self::Never => "Never",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(0)
    }
}

/// Schedule for "Automatically close tabs".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AutoCloseTabs {
    #[default]
    Manually,
    AfterOneDay,
    AfterOneWeek,
    AfterOneMonth,
}

impl AutoCloseTabs {
    pub const ALL: [Self; 4] = [
        Self::Manually,
        Self::AfterOneDay,
        Self::AfterOneWeek,
        Self::AfterOneMonth,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Manually => "Manually",
            Self::AfterOneDay => "After one day",
            Self::AfterOneWeek => "After one week",
            Self::AfterOneMonth => "After one month",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(0)
    }
}

/// Accessibility floor for "Never use font sizes smaller than".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MinimumFontSize {
    #[default]
    Off,
    Px9,
    Px10,
    Px11,
    Px12,
    Px14,
    Px16,
}

impl MinimumFontSize {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::Px9,
        Self::Px10,
        Self::Px11,
        Self::Px12,
        Self::Px14,
        Self::Px16,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Px9 => "9 pt",
            Self::Px10 => "10 pt",
            Self::Px11 => "11 pt",
            Self::Px12 => "12 pt",
            Self::Px14 => "14 pt",
            Self::Px16 => "16 pt",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(0)
    }
}

/// Top-level tabs of the macOS 27 Golden Gate Navi Settings window.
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
    pub theme: ThemePreference,
    pub show_color_in_compact_tab_bar: bool,
    pub always_show_website_titles: bool,
    pub search_engine: SearchEngine,
    pub startup_behavior: StartupBehavior,
    pub new_window_opens_with: NewPageBehavior,
    pub new_tab_opens_with: NewPageBehavior,
    pub home_url: String,
    pub download_dir: String,
    pub ask_for_each_download: bool,
    pub tab_open_behavior: TabOpenBehavior,
    pub ctrl_click_opens_new_tab: bool,
    pub auto_close_tabs: AutoCloseTabs,
    pub autofill_enabled: bool,
    pub prevent_cross_site_tracking: bool,
    pub block_all_cookies: bool,
    pub toolbar: ToolbarConfig,
    pub show_favorites_on_start: bool,
    pub show_privacy_on_start: bool,
    pub show_full_url: bool,
    pub min_font_size: MinimumFontSize,
    pub developer_mode: bool,
    pub version: u64,
}

impl Default for BrowserConfigData {
    fn default() -> Self {
        Self {
            tab_bar_mode: TabBarMode::Compact,
            glass_tint: 0.75,
            theme: ThemePreference::System,
            show_color_in_compact_tab_bar: true,
            always_show_website_titles: true,
            search_engine: SearchEngine::DuckDuckGo,
            startup_behavior: StartupBehavior::NewWindow,
            new_window_opens_with: NewPageBehavior::StartPage,
            new_tab_opens_with: NewPageBehavior::StartPage,
            home_url: START_PAGE_TOKEN.to_owned(),
            download_dir: default_downloads_dir(),
            ask_for_each_download: false,
            tab_open_behavior: TabOpenBehavior::Automatically,
            ctrl_click_opens_new_tab: true,
            auto_close_tabs: AutoCloseTabs::Manually,
            autofill_enabled: true,
            prevent_cross_site_tracking: true,
            block_all_cookies: false,
            toolbar: ToolbarConfig::default(),
            show_favorites_on_start: true,
            show_privacy_on_start: true,
            show_full_url: false,
            min_font_size: MinimumFontSize::Off,
            developer_mode: true,
            version: 1,
        }
    }
}

/// Cross-window command triggered from the Navi Settings window (such as DevTools).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossWindowCommand {
    OpenDevTools,
    ReloadAllStartPages,
}

/// Bundle of shared, thread-safe services passed into browser windows and the
/// standalone Navi Settings window.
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

/// Resolves the default user Downloads folder (`%USERPROFILE%\Downloads`).
pub fn default_downloads_dir() -> String {
    if let Ok(profile) = std::env::var("USERPROFILE")
        && !profile.trim().is_empty()
    {
        return PathBuf::from(profile)
            .join("Downloads")
            .to_string_lossy()
            .into_owned();
    }
    "Downloads".to_owned()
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
            cfg.search_engine = SearchEngine::BraveSearch;
        });
        assert!(updated.version > v1);
        assert_eq!(updated.tab_bar_mode, TabBarMode::Compact);
        assert_eq!(updated.search_engine, SearchEngine::BraveSearch);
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
