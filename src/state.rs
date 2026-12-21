//! Shared application configuration, settings state, disk persistence, and
//! service locator shared across browser windows and the Navi Settings window.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::privacy::{PrivacyBlocker, PrivacyLedger};
use crate::tabs::{TabBarMode, ToolbarConfig};
use crate::vault::VaultManager;

/// Default start page pseudo-URL token handled cleanly by [`crate::app::resolve_target`].
pub const START_PAGE_TOKEN: &str = "chronos://start";

/// Filename of the persisted JSON preferences inside `%LOCALAPPDATA%\Chronos Navi\UserData`.
pub const SETTINGS_FILENAME: &str = "settings.json";
pub const HISTORY_FILENAME: &str = "history.json";

/// Search engine options matching macOS 27 Safari's General & Search Settings panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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

    /// Resolves whether this preference renders bright frosted Light Mode right now.
    pub fn is_light(self) -> bool {
        match self {
            Self::Light => true,
            Self::Dark => false,
            Self::System => crate::window::host::system_prefers_light_theme(),
        }
    }

    /// Web `prefers-color-scheme` value propagated to CEF pages.
    pub fn web_color_scheme(self) -> &'static str {
        if self.is_light() { "light" } else { "dark" }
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HistoryRetention {
    AfterOneDay,
    AfterOneWeek,
    AfterTwoWeeks,
    AfterOneMonth,
    #[default]
    AfterOneYear,
    Manually,
}

impl HistoryRetention {
    pub const ALL: [Self; 6] = [
        Self::AfterOneDay,
        Self::AfterOneWeek,
        Self::AfterTwoWeeks,
        Self::AfterOneMonth,
        Self::AfterOneYear,
        Self::Manually,
    ];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::AfterOneDay => "After one day",
            Self::AfterOneWeek => "After one week",
            Self::AfterTwoWeeks => "After two weeks",
            Self::AfterOneMonth => "After one month",
            Self::AfterOneYear => "After one year",
            Self::Manually => "Manually",
        }
    }

    pub const fn to_index(self) -> usize {
        match self {
            Self::AfterOneDay => 0,
            Self::AfterOneWeek => 1,
            Self::AfterTwoWeeks => 2,
            Self::AfterOneMonth => 3,
            Self::AfterOneYear => 4,
            Self::Manually => 5,
        }
    }

    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::AfterOneDay,
            1 => Self::AfterOneWeek,
            2 => Self::AfterTwoWeeks,
            3 => Self::AfterOneMonth,
            4 => Self::AfterOneYear,
            _ => Self::Manually,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DownloadListRetention {
    #[default]
    AfterOneDay,
    WhenQuits,
    UponSuccessfulDownload,
    Manually,
}

impl DownloadListRetention {
    pub const ALL: [Self; 4] = [
        Self::AfterOneDay,
        Self::WhenQuits,
        Self::UponSuccessfulDownload,
        Self::Manually,
    ];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::AfterOneDay => "After one day",
            Self::WhenQuits => "When Chronos Navi quits",
            Self::UponSuccessfulDownload => "Upon successful download",
            Self::Manually => "Manually",
        }
    }

    pub const fn to_index(self) -> usize {
        match self {
            Self::AfterOneDay => 0,
            Self::WhenQuits => 1,
            Self::UponSuccessfulDownload => 2,
            Self::Manually => 3,
        }
    }

    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::AfterOneDay,
            1 => Self::WhenQuits,
            2 => Self::UponSuccessfulDownload,
            _ => Self::Manually,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FingerprintingProtectionMode {
    PrivateBrowsing,
    #[default]
    AllBrowsing,
    Off,
}

impl FingerprintingProtectionMode {
    pub const ALL: [Self; 3] = [Self::PrivateBrowsing, Self::AllBrowsing, Self::Off];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::PrivateBrowsing => "In Private Browsing",
            Self::AllBrowsing => "In All Browsing",
            Self::Off => "Off",
        }
    }

    pub const fn to_index(self) -> usize {
        match self {
            Self::PrivateBrowsing => 0,
            Self::AllBrowsing => 1,
            Self::Off => 2,
        }
    }

    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::PrivateBrowsing,
            1 => Self::AllBrowsing,
            _ => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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

/// Media auto-play policy in the Safari Websites Settings pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AutoPlayPolicy {
    AllowAll,
    #[default]
    StopMediaWithSound,
    NeverAutoPlay,
}

impl AutoPlayPolicy {
    pub const ALL: [Self; 3] = [
        Self::AllowAll,
        Self::StopMediaWithSound,
        Self::NeverAutoPlay,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::AllowAll => "Allow All Auto-Play",
            Self::StopMediaWithSound => "Stop Media with Sound",
            Self::NeverAutoPlay => "Never Auto-Play",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(1)
    }
}

/// Pop-up window policy in the Safari Websites Settings pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PopupPolicy {
    #[default]
    BlockAndNotify,
    Block,
    Allow,
}

impl PopupPolicy {
    pub const ALL: [Self; 3] = [Self::BlockAndNotify, Self::Block, Self::Allow];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::BlockAndNotify => "Block and Notify",
            Self::Block => "Block",
            Self::Allow => "Allow",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(0)
    }
}

/// Default page zoom preset in the Safari Websites Settings pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PageZoomLevel {
    Zoom75,
    Zoom85,
    #[default]
    Zoom100,
    Zoom115,
    Zoom125,
    Zoom150,
    Zoom175,
    Zoom200,
}

impl PageZoomLevel {
    pub const ALL: [Self; 8] = [
        Self::Zoom75,
        Self::Zoom85,
        Self::Zoom100,
        Self::Zoom115,
        Self::Zoom125,
        Self::Zoom150,
        Self::Zoom175,
        Self::Zoom200,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Zoom75 => "75%",
            Self::Zoom85 => "85%",
            Self::Zoom100 => "100%",
            Self::Zoom115 => "115%",
            Self::Zoom125 => "125%",
            Self::Zoom150 => "150%",
            Self::Zoom175 => "175%",
            Self::Zoom200 => "200%",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(2)
    }
}

/// Per-capability default permission policy (Camera, Microphone, Location).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SitePermissionPolicy {
    #[default]
    Ask,
    Deny,
    Allow,
}

impl SitePermissionPolicy {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Deny, Self::Allow];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::Deny => "Deny",
            Self::Allow => "Allow",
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
/// Local custom JS/CSS extension or EasyList filter entry discovered in `Extensions/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtensionEntry {
    pub filename: String,
    pub enabled: bool,
}

impl Default for ExtensionEntry {
    fn default() -> Self {
        Self {
            filename: String::new(),
            enabled: true,
        }
    }
}

/// Isolated local browser profile with its own storage directory and accent color.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileRecord {
    pub id: String,
    pub name: String,
    pub accent_rgb: (u8, u8, u8),
}

impl Default for ProfileRecord {
    fn default() -> Self {
        Self {
            id: "personal".to_owned(),
            name: "Personal".to_owned(),
            accent_rgb: (0x0A, 0x84, 0xFF),
        }
    }
}

/// Background check interval for macOS 27.3 "Notify Me" local page-change watchers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NotifyInterval {
    Every15Min,
    #[default]
    Hourly,
    Every6Hours,
    Daily,
}

impl NotifyInterval {
    pub const ALL: [Self; 4] = [
        Self::Every15Min,
        Self::Hourly,
        Self::Every6Hours,
        Self::Daily,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Every15Min => "Every 15 minutes",
            Self::Hourly => "Every hour",
            Self::Every6Hours => "Every 6 hours",
            Self::Daily => "Once a day",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&e| e == self).unwrap_or(1)
    }
}

/// A webpage tracked by macOS 27.3 "Notify Me" for local change alerts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NotifyWatcher {
    pub url: String,
    pub enabled: bool,
}

impl Default for NotifyWatcher {
    fn default() -> Self {
        Self {
            url: String::new(),
            enabled: true,
        }
    }
}

/// Top-level tabs of the macOS 27 Golden Gate Navi Settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsPane {
    #[default]
    General,
    Tabs,
    AutoFill,
    Passwords,
    Search,
    Security,
    Privacy,
    Websites,
    Profiles,
    Extensions,
    Advanced,
}

impl SettingsPane {
    pub const ALL: [Self; 11] = [
        Self::General,
        Self::Tabs,
        Self::AutoFill,
        Self::Passwords,
        Self::Search,
        Self::Security,
        Self::Privacy,
        Self::Websites,
        Self::Profiles,
        Self::Extensions,
        Self::Advanced,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Tabs => "Tabs",
            Self::AutoFill => "AutoFill",
            Self::Passwords => "Passwords",
            Self::Search => "Search",
            Self::Security => "Security",
            Self::Privacy => "Privacy",
            Self::Websites => "Websites",
            Self::Profiles => "Profiles",
            Self::Extensions => "Extensions",
            Self::Advanced => "Advanced",
        }
    }
}

/// Local DNS-over-HTTPS (DoH) provider replacing iCloud Private Relay DNS routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DohProvider {
    #[default]
    Cloudflare,
    Quad9,
    Mullvad,
    Custom,
}

impl DohProvider {
    pub const ALL: [Self; 4] = [Self::Cloudflare, Self::Quad9, Self::Mullvad, Self::Custom];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Cloudflare => "Cloudflare (1.1.1.1)",
            Self::Quad9 => "Quad9 (9.9.9.9)",
            Self::Mullvad => "Mullvad DNS",
            Self::Custom => "Custom DoH URL",
        }
    }

    pub fn template_url(self, custom: &str) -> Option<String> {
        match self {
            Self::Cloudflare => Some("https://cloudflare-dns.com/dns-query".to_owned()),
            Self::Quad9 => Some("https://dns.quad9.net/dns-query".to_owned()),
            Self::Mullvad => Some("https://dns.mullvad.net/dns-query".to_owned()),
            Self::Custom => {
                let trimmed = custom.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_owned())
                }
            }
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&p| p == self).unwrap_or(0)
    }
}

/// Target language for optional local / custom endpoint page translation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TranslationLanguage {
    #[default]
    English,
    Spanish,
    French,
    German,
    Japanese,
    Hindi,
    Chinese,
    Portuguese,
}

impl TranslationLanguage {
    pub const ALL: [Self; 8] = [
        Self::English,
        Self::Spanish,
        Self::French,
        Self::German,
        Self::Japanese,
        Self::Hindi,
        Self::Chinese,
        Self::Portuguese,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::English => "English (en)",
            Self::Spanish => "Spanish (es)",
            Self::French => "French (fr)",
            Self::German => "German (de)",
            Self::Japanese => "Japanese (ja)",
            Self::Hindi => "Hindi (hi)",
            Self::Chinese => "Chinese (zh)",
            Self::Portuguese => "Portuguese (pt)",
        }
    }

    pub fn iso_code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Spanish => "es",
            Self::French => "fr",
            Self::German => "de",
            Self::Japanese => "ja",
            Self::Hindi => "hi",
            Self::Chinese => "zh",
            Self::Portuguese => "pt",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }

    pub fn to_index(self) -> usize {
        Self::ALL.iter().position(|&l| l == self).unwrap_or(0)
    }
}

/// Shared persisted/mutable browser preferences across all windows.
/// Destination folder for a saved Safari-style bookmark or Reading List entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BookmarkFolder {
    #[default]
    Favorites,
    Bookmarks,
    ReadingList,
}

impl BookmarkFolder {
    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Bookmarks,
            2 => Self::ReadingList,
            _ => Self::Favorites,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Favorites => 0,
            Self::Bookmarks => 1,
            Self::ReadingList => 2,
        }
    }
}

/// Persisted bookmark or Reading List item displayed in the sidebar and Start Page Favorites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub folder: BookmarkFolder,
}

/// Normalizes a bookmark URL for deduplication (trimmed, lowercase scheme/host, no trailing `/`).
pub fn normalize_bookmark_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.eq_ignore_ascii_case(START_PAGE_TOKEN) {
        return START_PAGE_TOKEN.to_owned();
    }
    let without_slash = trimmed.trim_end_matches('/');
    if let Some((scheme, rest)) = without_slash.split_once("://") {
        let mut parts = rest.splitn(2, '/');
        let host = parts.next().unwrap_or("").to_ascii_lowercase();
        let path = parts.next().unwrap_or("");
        if path.is_empty() {
            format!("{}://{host}", scheme.to_ascii_lowercase())
        } else {
            format!("{}://{host}/{path}", scheme.to_ascii_lowercase())
        }
    } else {
        without_slash.to_ascii_lowercase()
    }
}

/// Removes duplicate bookmarks by normalized URL (keeping the first occurrence)
/// and strips redundant `chronos://start` entries since Start Page is pinned.
pub fn deduplicate_bookmarks(bookmarks: &mut Vec<BookmarkEntry>) {
    let mut seen = std::collections::HashSet::new();
    bookmarks.retain(|b| {
        let norm = normalize_bookmark_url(&b.url);
        if norm.is_empty() || norm == START_PAGE_TOKEN {
            return false;
        }
        seen.insert(norm)
    });
}

/// Persisted browsing history entry stored in `%LOCALAPPDATA%\Chronos Navi\UserData\history.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub timestamp: u64,
    #[serde(default)]
    pub favicon_url: String,
}

pub fn default_bookmarks() -> Vec<BookmarkEntry> {
    vec![
        BookmarkEntry {
            title: "YouTube".to_owned(),
            url: "https://www.youtube.com".to_owned(),
            folder: BookmarkFolder::Favorites,
        },
        BookmarkEntry {
            title: "DuckDuckGo".to_owned(),
            url: "https://duckduckgo.com".to_owned(),
            folder: BookmarkFolder::Favorites,
        },
        BookmarkEntry {
            title: "GitHub".to_owned(),
            url: "https://github.com".to_owned(),
            folder: BookmarkFolder::Favorites,
        },
        BookmarkEntry {
            title: "Wikipedia".to_owned(),
            url: "https://en.wikipedia.org".to_owned(),
            folder: BookmarkFolder::Favorites,
        },
        BookmarkEntry {
            title: "Apple".to_owned(),
            url: "https://www.apple.com".to_owned(),
            folder: BookmarkFolder::Favorites,
        },
    ]
}

/// Policy for "Organize Tabs" in Safari Tabs settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OrganizeTabsMode {
    #[default]
    Off,
    ShowRelatedTabs,
    GroupByWebsite,
}

impl OrganizeTabsMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::ShowRelatedTabs, Self::GroupByWebsite];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::ShowRelatedTabs => "Show Related Tabs",
            Self::GroupByWebsite => "Group by Website",
        }
    }

    pub fn to_index(self) -> usize {
        match self {
            Self::Off => 0,
            Self::ShowRelatedTabs => 1,
            Self::GroupByWebsite => 2,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::ShowRelatedTabs,
            2 => Self::GroupByWebsite,
            _ => Self::Off,
        }
    }
}

/// Per-website permission or behavior override stored in `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteRuleEntry {
    pub host: String,
    pub category: String,
    pub policy: String,
}

/// Saved local contact entry for AutoFill ("Using information from contacts").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutofillContactEntry {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserConfigData {
    pub tab_bar_mode: TabBarMode,
    /// Golden Gate Liquid Glass transparency (`0.0` = Clear, `0.50` = Medium, `1.0` = Tinted).
    #[serde(alias = "liquid_glass_tint")]
    pub glass_tint: f64,
    pub theme: ThemePreference,
    pub show_color_in_compact_tab_bar: bool,
    pub always_show_website_titles: bool,
    pub search_engine: SearchEngine,
    pub include_search_suggestions: bool,
    pub preload_top_hit: bool,
    pub quick_website_search: bool,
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
    pub blocker_enabled: bool,
    pub https_only_enabled: bool,
    pub prevent_cross_site_tracking: bool,
    pub block_all_cookies: bool,
    pub auto_play: AutoPlayPolicy,
    pub popups: PopupPolicy,
    pub page_zoom: PageZoomLevel,
    pub camera_permission: SitePermissionPolicy,
    pub microphone_permission: SitePermissionPolicy,
    pub location_permission: SitePermissionPolicy,
    pub toolbar: ToolbarConfig,
    #[serde(default)]
    pub toolbar_vault_migrated: bool,
    pub show_favorites_on_start: bool,
    pub show_suggestions_on_start: bool,
    pub show_privacy_on_start: bool,
    pub show_reading_list_on_start: bool,
    pub show_recently_closed_on_start: bool,
    pub show_start_page_background: bool,
    pub start_page_background: String,
    pub show_full_url: bool,
    pub min_font_size: MinimumFontSize,
    pub extensions: Vec<ExtensionEntry>,
    pub profiles: Vec<ProfileRecord>,
    pub active_profile_id: String,
    pub notifications_permission: SitePermissionPolicy,
    pub quiet_notification_requests: bool,
    pub notify_me_interval: NotifyInterval,
    pub notify_me_watchers: Vec<NotifyWatcher>,
    pub doh_enabled: bool,
    pub doh_provider: DohProvider,
    pub custom_doh_url: String,
    pub strict_anti_fingerprinting: bool,
    pub custom_proxy_url: String,
    pub translation_endpoint: String,
    pub translation_target_lang: TranslationLanguage,
    pub tab_sync_folder: String,
    pub hide_my_email_base: String,
    pub developer_mode: bool,
    pub reduce_transparency: bool,
    pub tint_window_chrome: bool,
    pub history_retention: HistoryRetention,
    pub start_page_favorites_folder: BookmarkFolder,
    pub download_list_retention: DownloadListRetention,
    pub open_safe_downloads: bool,
    pub organize_tabs_automatically: bool,
    pub ctrl_number_switches_tabs: bool,
    pub activate_new_tabs: bool,
    pub private_search_engine: SearchEngine,
    pub show_start_page_suggestions: bool,
    pub warn_fraudulent_sites: bool,
    pub enable_javascript: bool,
    pub hide_ip_from_trackers: bool,
    pub tab_highlights_all_items: bool,
    pub fingerprinting_protection: FingerprintingProtectionMode,
    pub reduce_motion: bool,
    pub bookmarks: Vec<BookmarkEntry>,
    #[serde(default = "default_true")]
    pub autofill_contacts: bool,
    #[serde(default = "default_true")]
    pub autofill_other_forms: bool,
    #[serde(default = "default_true")]
    pub autofill_suggest_strong_passwords: bool,
    #[serde(default = "default_true")]
    pub include_navi_suggestions: bool,
    #[serde(default = "default_true")]
    pub privacy_preserving_ad_measurement: bool,
    #[serde(default)]
    pub organize_tabs_mode: OrganizeTabsMode,
    #[serde(default)]
    pub screen_sharing_permission: SitePermissionPolicy,
    #[serde(default)]
    pub per_site_overrides: Vec<SiteRuleEntry>,
    #[serde(default)]
    pub saved_contacts: Vec<AutofillContactEntry>,
    #[serde(default)]
    pub saved_other_forms: Vec<(String, String)>,
    #[serde(skip)]
    pub version: u64,
}

impl Default for BrowserConfigData {
    fn default() -> Self {
        Self {
            tab_bar_mode: TabBarMode::Compact,
            glass_tint: 0.50,
            theme: ThemePreference::System,
            show_color_in_compact_tab_bar: true,
            always_show_website_titles: true,
            search_engine: SearchEngine::DuckDuckGo,
            include_search_suggestions: true,
            preload_top_hit: true,
            quick_website_search: true,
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
            blocker_enabled: true,
            https_only_enabled: true,
            prevent_cross_site_tracking: true,
            block_all_cookies: false,
            auto_play: AutoPlayPolicy::StopMediaWithSound,
            popups: PopupPolicy::BlockAndNotify,
            page_zoom: PageZoomLevel::Zoom100,
            camera_permission: SitePermissionPolicy::Ask,
            microphone_permission: SitePermissionPolicy::Ask,
            location_permission: SitePermissionPolicy::Ask,
            toolbar: ToolbarConfig::default(),
            toolbar_vault_migrated: true,
            show_favorites_on_start: true,
            show_suggestions_on_start: false,
            show_privacy_on_start: true,
            show_reading_list_on_start: false,
            show_recently_closed_on_start: true,
            show_start_page_background: true,
            start_page_background: String::new(),
            show_full_url: false,
            min_font_size: MinimumFontSize::Off,
            extensions: Vec::new(),
            profiles: default_profiles(),
            active_profile_id: "personal".to_owned(),
            notifications_permission: SitePermissionPolicy::Ask,
            quiet_notification_requests: true,
            notify_me_interval: NotifyInterval::Hourly,
            notify_me_watchers: Vec::new(),
            doh_enabled: true,
            doh_provider: DohProvider::Cloudflare,
            custom_doh_url: String::new(),
            strict_anti_fingerprinting: true,
            custom_proxy_url: String::new(),
            translation_endpoint: "http://127.0.0.1:5000".to_owned(),
            translation_target_lang: TranslationLanguage::English,
            tab_sync_folder: default_tab_sync_dir(),
            hide_my_email_base: String::new(),
            developer_mode: true,
            reduce_transparency: false,
            tint_window_chrome: true,
            history_retention: HistoryRetention::AfterOneYear,
            start_page_favorites_folder: BookmarkFolder::Favorites,
            download_list_retention: DownloadListRetention::AfterOneDay,
            open_safe_downloads: false,
            organize_tabs_automatically: false,
            ctrl_number_switches_tabs: true,
            activate_new_tabs: true,
            private_search_engine: SearchEngine::DuckDuckGo,
            show_start_page_suggestions: true,
            warn_fraudulent_sites: true,
            enable_javascript: true,
            hide_ip_from_trackers: true,
            tab_highlights_all_items: false,
            fingerprinting_protection: FingerprintingProtectionMode::AllBrowsing,
            reduce_motion: false,
            bookmarks: default_bookmarks(),
            autofill_contacts: true,
            autofill_other_forms: true,
            autofill_suggest_strong_passwords: true,
            include_navi_suggestions: true,
            privacy_preserving_ad_measurement: true,
            organize_tabs_mode: OrganizeTabsMode::Off,
            screen_sharing_permission: SitePermissionPolicy::Ask,
            per_site_overrides: Vec::new(),
            saved_contacts: Vec::new(),
            saved_other_forms: Vec::new(),
            version: 1,
        }
    }
}

impl BrowserConfigData {
    /// Returns the path to `settings.json` inside `user_data_dir`.
    pub fn settings_path(user_data_dir: &Path) -> PathBuf {
        user_data_dir.join(SETTINGS_FILENAME)
    }

    /// Loads persisted settings from `settings.json`, falling back to defaults if absent or invalid.
    pub fn load_from_dir(user_data_dir: &Path) -> Self {
        let path = Self::settings_path(user_data_dir);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut cfg: Self = serde_json::from_str(&raw).unwrap_or_default();
        deduplicate_bookmarks(&mut cfg.bookmarks);
        if !cfg.toolbar_vault_migrated {
            cfg.toolbar.show_vault = true;
            cfg.toolbar_vault_migrated = true;
            cfg.save_to_dir(user_data_dir);
        }
        cfg.glass_tint = cfg.glass_tint.clamp(0.0, 1.0);
        cfg.version = 1;
        cfg
    }

    /// Persists the entire configuration to `settings.json`.
    pub fn save_to_dir(&self, user_data_dir: &Path) {
        if let Err(err) = std::fs::create_dir_all(user_data_dir) {
            eprintln!("Chronos Navi: failed to create settings dir: {err}");
            return;
        }
        let path = Self::settings_path(user_data_dir);
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(err) = std::fs::write(&path, json) {
                    eprintln!("Chronos Navi: failed to write {}: {err}", path.display());
                }
            }
            Err(err) => {
                eprintln!("Chronos Navi: failed to serialize settings: {err}");
            }
        }
    }
}

/// Cross-window command triggered from the Navi Settings window (such as DevTools).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossWindowCommand {
    OpenDevTools,
    ReloadAllStartPages,
    ExportTabsSession,
    ImportTabsSession,
}

/// Visibility and active pane state shared with the persistent Navi Settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsWindowControl {
    pub visible: bool,
    pub pane: SettingsPane,
    pub version: u64,
}

impl Default for SettingsWindowControl {
    fn default() -> Self {
        Self {
            visible: false,
            pane: SettingsPane::General,
            version: 0,
        }
    }
}

/// Bundle of shared, thread-safe services passed into browser windows and the
/// standalone Navi Settings window.
#[derive(Clone)]
pub struct AppServices {
    pub config: Arc<Mutex<BrowserConfigData>>,
    pub history: Arc<Mutex<Vec<HistoryEntry>>>,
    pub blocker: Arc<PrivacyBlocker>,
    pub ledger: Arc<PrivacyLedger>,
    pub vault: VaultManager,
    pub pending_command: Arc<Mutex<Option<CrossWindowCommand>>>,
    pub user_data_dir: PathBuf,
    pub settings_window_open: Arc<std::sync::atomic::AtomicBool>,
    pub settings_control: Arc<Mutex<SettingsWindowControl>>,
    pub active_tab_url: Arc<Mutex<String>>,
    pub open_site_hosts: Arc<Mutex<Vec<String>>>,
    pub main_window_hwnd: Arc<std::sync::atomic::AtomicIsize>,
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
        let loaded_cfg = BrowserConfigData::load_from_dir(&user_data_dir);
        let loaded_history = load_history_from_dir(&user_data_dir);
        let custom_rules = user_data_dir.join("filters.txt");
        let blocker = Arc::new(PrivacyBlocker::load_with_user_file(&custom_rules));
        let ledger = Arc::new(PrivacyLedger::default());
        ledger.set_blocker_enabled(loaded_cfg.blocker_enabled);
        ledger.set_https_only_enabled(loaded_cfg.https_only_enabled);
        crate::platform::security::warm_windows_hello_availability();
        let vault = VaultManager::new(&user_data_dir);
        Self {
            config: Arc::new(Mutex::new(loaded_cfg)),
            history: Arc::new(Mutex::new(loaded_history)),
            blocker,
            ledger,
            vault,
            pending_command: Arc::new(Mutex::new(None)),
            user_data_dir,
            settings_window_open: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            settings_control: Arc::new(Mutex::new(SettingsWindowControl::default())),
            active_tab_url: Arc::new(Mutex::new(START_PAGE_TOKEN.to_owned())),
            open_site_hosts: Arc::new(Mutex::new(Vec::new())),
            main_window_hwnd: Arc::new(std::sync::atomic::AtomicIsize::new(0)),
        }
    }

    pub fn snapshot_config(&self) -> BrowserConfigData {
        self.config.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn add_bookmark(&self, title: String, url: String, folder: BookmarkFolder) {
        let clean_url = url.trim().to_owned();
        let norm = normalize_bookmark_url(&clean_url);
        if norm.is_empty() || norm == START_PAGE_TOKEN {
            return;
        }
        let clean_title = if title.trim().is_empty() {
            clean_url.clone()
        } else {
            title.trim().to_owned()
        };
        let _ = self.update_config(|cfg| {
            deduplicate_bookmarks(&mut cfg.bookmarks);
            if let Some(existing) = cfg
                .bookmarks
                .iter_mut()
                .find(|b| normalize_bookmark_url(&b.url) == norm)
            {
                existing.title = clean_title;
                existing.folder = folder;
            } else {
                cfg.bookmarks.push(BookmarkEntry {
                    title: clean_title,
                    url: clean_url,
                    folder,
                });
            }
        });
    }

    pub fn remove_bookmark(&self, url: &str) {
        let norm = normalize_bookmark_url(url);
        if norm.is_empty() {
            return;
        }
        let _ = self.update_config(|cfg| {
            cfg.bookmarks
                .retain(|b| normalize_bookmark_url(&b.url) != norm);
        });
    }

    pub fn snapshot_history(&self) -> Vec<HistoryEntry> {
        self.history.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn record_history(&self, title: &str, url: &str) -> Vec<HistoryEntry> {
        let trimmed = url.trim();
        if trimmed.is_empty()
            || trimmed == START_PAGE_TOKEN
            || trimmed.starts_with("data:")
            || trimmed.starts_with("about:")
            || trimmed.starts_with("chrome:")
            || trimmed.starts_with("chronos-action:")
        {
            return self.snapshot_history();
        }
        let host = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .and_then(|r| r.split(['/', '?', '#']).next())
            .unwrap_or("")
            .trim_start_matches("www.")
            .to_ascii_lowercase();
        let clean_title = if title.trim().is_empty() {
            if host.is_empty() {
                trimmed.to_owned()
            } else {
                host.clone()
            }
        } else {
            title.trim().to_owned()
        };
        let favicon_url = if host.contains('.') {
            format!("https://www.google.com/s2/favicons?domain={host}&sz=128")
        } else {
            String::new()
        };
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if let Ok(mut guard) = self.history.lock() {
            if let Some(pos) = guard.iter().position(|e| e.url == trimmed) {
                guard.remove(pos);
            }
            guard.insert(
                0,
                HistoryEntry {
                    url: trimmed.to_owned(),
                    title: clean_title,
                    timestamp,
                    favicon_url,
                },
            );
            if guard.len() > 500 {
                guard.truncate(500);
            }
            let snap = guard.clone();
            drop(guard);
            save_history_to_dir(&snap, &self.user_data_dir);
            return snap;
        }
        Vec::new()
    }

    pub fn update_config<F: FnOnce(&mut BrowserConfigData)>(&self, edit: F) -> BrowserConfigData {
        if let Ok(mut guard) = self.config.lock() {
            edit(&mut guard);
            guard.version = guard.version.wrapping_add(1);
            let snapshot = guard.clone();
            drop(guard);
            snapshot.save_to_dir(&self.user_data_dir);
            return snapshot;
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

    pub fn set_active_tab_url(&self, url: &str) {
        if let Ok(mut guard) = self.active_tab_url.lock() {
            *guard = url.to_owned();
        }
    }

    pub fn active_tab_url(&self) -> String {
        self.active_tab_url
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| START_PAGE_TOKEN.to_owned())
    }

    pub fn set_open_site_hosts(&self, hosts: Vec<String>) {
        if let Ok(mut guard) = self.open_site_hosts.lock() {
            *guard = hosts;
        }
    }

    pub fn set_main_window_hwnd(&self, hwnd: isize) {
        self.main_window_hwnd
            .store(hwnd, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn main_window_hwnd(&self) -> isize {
        self.main_window_hwnd
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn open_site_hosts(&self) -> Vec<String> {
        self.open_site_hosts
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Prunes history entries older than the active `HistoryRetention` cutoff.
    pub fn prune_history(&self) -> usize {
        let retention = self.snapshot_config().history_retention;
        let max_age_secs: u64 = match retention {
            HistoryRetention::AfterOneDay => 86_400,
            HistoryRetention::AfterOneWeek => 7 * 86_400,
            HistoryRetention::AfterTwoWeeks => 14 * 86_400,
            HistoryRetention::AfterOneMonth => 30 * 86_400,
            HistoryRetention::AfterOneYear => 365 * 86_400,
            HistoryRetention::Manually => return 0,
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let cutoff = now.saturating_sub(max_age_secs);
        if let Ok(mut guard) = self.history.lock() {
            let before = guard.len();
            guard.retain(|e| e.timestamp == 0 || e.timestamp >= cutoff);
            let removed = before.saturating_sub(guard.len());
            if removed > 0 {
                let snap = guard.clone();
                drop(guard);
                save_history_to_dir(&snap, &self.user_data_dir);
            }
            return removed;
        }
        0
    }

    /// Returns stored website domains (host + entry count) from local history & open tabs.
    pub fn website_data_domains(&self) -> Vec<(String, usize)> {
        let mut counts: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for entry in self.snapshot_history() {
            let host = entry
                .url
                .strip_prefix("https://")
                .or_else(|| entry.url.strip_prefix("http://"))
                .and_then(|r| r.split(['/', '?', '#']).next())
                .unwrap_or("")
                .trim_start_matches("www.")
                .to_ascii_lowercase();
            if !host.is_empty() && host.contains('.') {
                *counts.entry(host).or_insert(0) += 1;
            }
        }
        for host in self.open_site_hosts() {
            let clean = host.trim_start_matches("www.").to_ascii_lowercase();
            if !clean.is_empty() && clean.contains('.') {
                counts.entry(clean).or_insert(1);
            }
        }
        counts.into_iter().collect()
    }

    /// Removes stored history & per-site overrides for a specific domain.
    pub fn remove_website_data_for_host(&self, host: &str) {
        let needle = host.trim_start_matches("www.").to_ascii_lowercase();
        if needle.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.history.lock() {
            guard.retain(|e| {
                let h = e
                    .url
                    .strip_prefix("https://")
                    .or_else(|| e.url.strip_prefix("http://"))
                    .and_then(|r| r.split(['/', '?', '#']).next())
                    .unwrap_or("")
                    .trim_start_matches("www.")
                    .to_ascii_lowercase();
                h != needle
            });
            let snap = guard.clone();
            drop(guard);
            save_history_to_dir(&snap, &self.user_data_dir);
        }
        let _ = self.update_config(|cfg| {
            cfg.per_site_overrides
                .retain(|r| r.host.trim_start_matches("www.").to_ascii_lowercase() != needle);
        });
    }

    /// Clears all local history, tracker stats, and per-site stored data.
    pub fn clear_all_website_data(&self) {
        if let Ok(mut guard) = self.history.lock() {
            guard.clear();
            drop(guard);
            save_history_to_dir(&[], &self.user_data_dir);
        }
        self.ledger.clear_stats();
        let _ = self.update_config(|cfg| {
            cfg.per_site_overrides.clear();
        });
    }
}

fn load_history_from_dir(user_data_dir: &Path) -> Vec<HistoryEntry> {
    let path = user_data_dir.join(HISTORY_FILENAME);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_history_to_dir(entries: &[HistoryEntry], user_data_dir: &Path) {
    if std::fs::create_dir_all(user_data_dir).is_err() {
        return;
    }
    let path = user_data_dir.join(HISTORY_FILENAME);
    if let Ok(json) = serde_json::to_string_pretty(entries) {
        let _ = std::fs::write(&path, json);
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

/// Returns the built-in default isolated local profiles.
pub fn default_profiles() -> Vec<ProfileRecord> {
    vec![
        ProfileRecord {
            id: "personal".to_owned(),
            name: "Personal".to_owned(),
            accent_rgb: (0x0A, 0x84, 0xFF),
        },
        ProfileRecord {
            id: "work".to_owned(),
            name: "Work".to_owned(),
            accent_rgb: (0x30, 0xD1, 0x58),
        },
        ProfileRecord {
            id: "school".to_owned(),
            name: "School".to_owned(),
            accent_rgb: (0xAF, 0x52, 0xDE),
        },
    ]
}

/// Rich metadata for a discovered Chrome/CEF extension or local user script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredExtension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: String,
    pub path: PathBuf,
    pub icon_path: Option<PathBuf>,
}

fn resolve_manifest_locale_message(
    dir: &Path,
    raw_name: &str,
    default_locale: Option<&str>,
) -> Option<String> {
    let key = raw_name
        .strip_prefix("__MSG_")
        .and_then(|s| s.strip_suffix("__"))?
        .trim();
    if key.is_empty() {
        return None;
    }
    let locales_dir = dir.join("_locales");
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(loc) = default_locale
        && !loc.trim().is_empty()
    {
        let clean = loc.trim();
        candidates.push(locales_dir.join(clean).join("messages.json"));
        candidates.push(
            locales_dir
                .join(clean.replace('-', "_"))
                .join("messages.json"),
        );
    }
    candidates.push(locales_dir.join("en").join("messages.json"));
    candidates.push(locales_dir.join("en_US").join("messages.json"));
    if let Ok(entries) = std::fs::read_dir(&locales_dir) {
        for entry in entries.filter_map(Result::ok) {
            let p = entry.path().join("messages.json");
            if p.is_file() && !candidates.contains(&p) {
                candidates.push(p);
            }
        }
    }
    let key_lower = key.to_ascii_lowercase();
    for msg_path in candidates {
        let Ok(raw) = std::fs::read_to_string(&msg_path) else {
            continue;
        };
        let stripped = raw.trim_start_matches('\u{FEFF}');
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str(stripped) else {
            continue;
        };
        for (k, v) in map {
            if k.to_ascii_lowercase() == key_lower
                && let Some(msg) = v.get("message").and_then(|m| m.as_str())
            {
                let trimmed = msg.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_owned());
                }
            }
        }
    }
    None
}

fn parse_manifest_extension(dir: &Path, id_key: String) -> Option<DiscoveredExtension> {
    let manifest_path = dir.join("manifest.json");
    let raw = std::fs::read_to_string(&manifest_path).ok()?;
    let stripped = raw.trim_start_matches('\u{FEFF}');
    let val: serde_json::Value = serde_json::from_str(stripped).ok()?;
    let default_locale = val.get("default_locale").and_then(|v| v.as_str());
    let raw_name = val
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(&id_key)
        .trim()
        .to_owned();
    let name = if raw_name.starts_with("__MSG_") {
        resolve_manifest_locale_message(dir, &raw_name, default_locale)
            .unwrap_or_else(|| id_key.clone())
    } else if raw_name.is_empty() {
        id_key.clone()
    } else {
        raw_name
    };
    let version = val
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("1.0")
        .to_owned();
    let icon_rel = val.get("icons").and_then(|icons| {
        icons
            .get("48")
            .or_else(|| icons.get("32"))
            .or_else(|| icons.get("64"))
            .or_else(|| icons.get("128"))
            .or_else(|| icons.get("16"))
            .and_then(|v| v.as_str())
    });
    let icon_path = icon_rel.map(|rel| dir.join(rel)).filter(|p| p.is_file());
    Some(DiscoveredExtension {
        id: id_key,
        name,
        version,
        kind: "Chrome Extension".to_owned(),
        path: dir.to_path_buf(),
        icon_path,
    })
}

fn scan_chromium_extensions_dir(ext_root: &Path, out: &mut Vec<DiscoveredExtension>) {
    let Ok(entries) = std::fs::read_dir(ext_root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let ext_dir = entry.path();
        if !ext_dir.is_dir() {
            continue;
        }
        let ext_id = entry.file_name().to_string_lossy().into_owned();
        if ext_dir.join("manifest.json").is_file() {
            if let Some(meta) = parse_manifest_extension(&ext_dir, ext_id) {
                out.push(meta);
            }
            continue;
        }
        // Standard Chromium layout: Extensions/<ext_id>/<version>/manifest.json
        if let Ok(versions) = std::fs::read_dir(&ext_dir) {
            let mut ver_dirs: Vec<PathBuf> = versions
                .filter_map(Result::ok)
                .map(|v| v.path())
                .filter(|p| p.is_dir() && p.join("manifest.json").is_file())
                .collect();
            ver_dirs.sort();
            if let Some(latest) = ver_dirs.pop()
                && let Some(mut meta) = parse_manifest_extension(&latest, ext_id)
            {
                meta.path = ext_dir;
                out.push(meta);
            }
        }
    }
}

/// Discovers both CEF/Chrome extensions (from `Default/Extensions` and
/// `Extensions/`) and local `.js`, `.css`, `.txt`, `.crx` user scripts.
pub fn discover_rich_extensions(user_data_dir: &Path) -> Vec<DiscoveredExtension> {
    let mut found: Vec<DiscoveredExtension> = Vec::new();
    let local_ext_dir = user_data_dir.join("Extensions");
    let _ = std::fs::create_dir_all(&local_ext_dir);

    if let Ok(entries) = std::fs::read_dir(&local_ext_dir) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let filename = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if let Some(meta) = parse_manifest_extension(&path, filename.clone()) {
                    found.push(meta);
                } else {
                    found.push(DiscoveredExtension {
                        id: filename.clone(),
                        name: filename,
                        version: "Local".to_owned(),
                        kind: "Unpacked Extension".to_owned(),
                        path,
                        icon_path: None,
                    });
                }
                continue;
            }
            let lower = filename.to_ascii_lowercase();
            let kind = if lower.ends_with(".js") {
                Some("User Script (.js)")
            } else if lower.ends_with(".css") {
                Some("User Style (.css)")
            } else if lower.ends_with(".txt") {
                Some("Filter List (.txt)")
            } else if lower.ends_with(".crx") {
                Some("Chrome Package (.crx)")
            } else {
                None
            };
            if let Some(kind) = kind {
                found.push(DiscoveredExtension {
                    id: filename.clone(),
                    name: filename,
                    version: "Local".to_owned(),
                    kind: kind.to_owned(),
                    path,
                    icon_path: None,
                });
            }
        }
    }

    // Also enumerate CEF/Chromium installed extensions under Default/Extensions
    scan_chromium_extensions_dir(
        &user_data_dir.join("Default").join("Extensions"),
        &mut found,
    );
    scan_chromium_extensions_dir(
        &user_data_dir
            .join("CefCache")
            .join("Default")
            .join("Extensions"),
        &mut found,
    );

    // Deduplicate case-insensitively by lowercase ID (stripping `.crx` when an
    // unpacked manifest folder with the same ID exists), preferring Chrome Extension
    // folders with parsed manifests over raw folders or stray `.crx` packages.
    let mut best_by_id: std::collections::HashMap<String, DiscoveredExtension> =
        std::collections::HashMap::new();
    let rank = |ext: &DiscoveredExtension| -> u8 {
        match ext.kind.as_str() {
            "Chrome Extension" => 3,
            "Unpacked Extension" => 2,
            "Chrome Package (.crx)" => 1,
            _ => 2,
        }
    };
    for ext in found {
        let lower_id = ext.id.trim().to_ascii_lowercase();
        let without_crx = lower_id.strip_suffix(".crx").unwrap_or(&lower_id);
        let prefix = without_crx.split('_').next().unwrap_or(without_crx);
        let norm_id = if prefix.len() > 32 {
            prefix[..32].to_owned()
        } else {
            prefix.to_owned()
        };
        let replace = match best_by_id.get(&norm_id) {
            None => true,
            Some(existing) => {
                let r_new = rank(&ext);
                let r_old = rank(existing);
                r_new > r_old
                    || (r_new == r_old && ext.icon_path.is_some() && existing.icon_path.is_none())
            }
        };
        if replace {
            best_by_id.insert(norm_id, ext);
        }
    }
    let mut deduped: Vec<DiscoveredExtension> = best_by_id.into_values().collect();
    deduped.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    deduped
}

/// Removes an installed extension folder or local script file from disk.
pub fn uninstall_extension_path(path: &Path) -> Result<(), String> {
    if path.is_dir() {
        std::fs::remove_dir_all(path).map_err(|e| format!("Failed to remove extension: {e}"))
    } else if path.is_file() {
        std::fs::remove_file(path).map_err(|e| format!("Failed to remove file: {e}"))
    } else {
        Ok(())
    }
}

/// Ensures `%LOCALAPPDATA%\Chronos Navi\UserData\Extensions` exists and discovers
/// local `.js`, `.css`, `.txt` scripts/filters or unpacked extension folders.
pub fn discover_extensions_in_dir(user_data_dir: &Path) -> Vec<String> {
    let ext_dir = user_data_dir.join("Extensions");
    let _ = std::fs::create_dir_all(&ext_dir);
    let Ok(entries) = std::fs::read_dir(&ext_dir) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                return Some(name);
            }
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".js") || lower.ends_with(".css") || lower.ends_with(".txt") {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    found.sort();
    found
}

/// Resolves the default local folder for JSON tab & tab-group sync exports.
pub fn default_tab_sync_dir() -> String {
    default_user_data_dir()
        .join("TabSync")
        .to_string_lossy()
        .into_owned()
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
        let _ = std::fs::remove_dir_all(&dir);
        let svc = AppServices::new(dir.clone());
        let v1 = svc.snapshot_config().version;
        let updated = svc.update_config(|cfg| {
            cfg.tab_bar_mode = TabBarMode::Compact;
            cfg.search_engine = SearchEngine::BraveSearch;
        });
        assert!(updated.version > v1);
        assert_eq!(updated.tab_bar_mode, TabBarMode::Compact);
        assert_eq!(updated.search_engine, SearchEngine::BraveSearch);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_json_persists_across_restarts() {
        let dir = std::env::temp_dir().join("chronos_navi_settings_persist_test");
        let _ = std::fs::remove_dir_all(&dir);
        {
            let svc = AppServices::new(dir.clone());
            svc.update_config(|cfg| {
                cfg.tab_bar_mode = TabBarMode::Separate;
                cfg.show_full_url = true;
                cfg.search_engine = SearchEngine::Google;
                cfg.glass_tint = 0.5;
                cfg.auto_play = AutoPlayPolicy::NeverAutoPlay;
                cfg.popups = PopupPolicy::Block;
                cfg.page_zoom = PageZoomLevel::Zoom125;
                cfg.camera_permission = SitePermissionPolicy::Deny;
                cfg.blocker_enabled = false;
            });
        }
        let reloaded = AppServices::new(dir.clone());
        let cfg = reloaded.snapshot_config();
        assert_eq!(cfg.tab_bar_mode, TabBarMode::Separate);
        assert!(cfg.show_full_url);
        assert_eq!(cfg.search_engine, SearchEngine::Google);
        assert!((cfg.glass_tint - 0.5).abs() < 1e-6);
        assert_eq!(cfg.auto_play, AutoPlayPolicy::NeverAutoPlay);
        assert_eq!(cfg.popups, PopupPolicy::Block);
        assert_eq!(cfg.page_zoom, PageZoomLevel::Zoom125);
        assert_eq!(cfg.camera_permission, SitePermissionPolicy::Deny);
        assert!(!reloaded.ledger.is_blocker_enabled());
        let _ = std::fs::remove_dir_all(&dir);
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
