//! The root application shell for Chronos Navi.
//!
//! Each `ChronosNaviApp` component instance owns one top-level WinUI 3 browser
//! window (normal or Private Browsing), managing multi-tab CEF viewports,
//! Compact/Separate Tahoe liquid-glass chrome, Tab Groups, Split View, Sidebar,
//! Privacy Report popover, Quick Vault popover, and global shortcuts.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_reactor::{
    App, Border, Brush, ChildrenControl, Color, Component, ComponentContext, CompositionHostEvent,
    ContentControl, ElementRef, Grid, GridChildExt, GridLength, LayoutControl, TextBox, Thickness,
    View, ViewContext, WindowBackdrop, WindowSize, WindowVisuals,
};

use crate::engine::{
    CefController, ChildBounds, DownloadControl, DownloadRecord, EngineEvent, WindowId, viewport,
};
use crate::platform;
use crate::state::{
    AppServices, BookmarkFolder, CrossWindowCommand, START_PAGE_TOKEN, SearchEngine, SettingsPane,
    default_user_data_dir,
};
use crate::tabs::{
    CloseTabOutcome, GroupId, TabBarMode, TabGroupColor, TabId, TabManager, ToolbarItemId,
};
use crate::ui;
use crate::ui::floating::{
    DOWNLOADS_POPUP_TITLE_PREFIX, FloatingAnchor, FloatingDownloadItem, FloatingDownloadsAction,
    FloatingDownloadsInput, FloatingDownloadsState, FloatingDownloadsWindow, FloatingSidebarAction,
    FloatingSidebarFavoriteEntry, FloatingSidebarGroupEntry, FloatingSidebarHistoryEntry,
    FloatingSidebarInput, FloatingSidebarState, FloatingSidebarTabEntry, FloatingSidebarWindow,
    FloatingSuggestionItem, FloatingSuggestionsAction, FloatingSuggestionsInput,
    FloatingSuggestionsState, FloatingSuggestionsWindow, FloatingToolbarAction,
    FloatingToolbarContent, FloatingToolbarPopoverInput, FloatingToolbarPopoverState,
    FloatingToolbarPopoverWindow, FloatingVaultCard, FloatingVaultCred, SIDEBAR_POPUP_TITLE_PREFIX,
    SUGGESTIONS_POPUP_TITLE_PREFIX, TOOLBAR_POPOVER_TITLE_PREFIX,
};
use crate::ui::popovers::PopoverKind;
use crate::vault;
use crate::window::{self, NativeWindow, ShortcutAction};

/// Command line and environment configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// URL to open on launch. Empty means the start page.
    pub start_url: String,
    /// Directory that holds the vault database and browser profile.
    pub data_dir: PathBuf,
    /// Whether to open developer tools on the first window.
    pub dev_tools: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            start_url: String::new(),
            data_dir: default_user_data_dir(),
            dev_tools: false,
        }
    }
}

impl Options {
    /// Parses the process command line.
    pub fn from_env() -> Self {
        let mut options = Options::default();
        let mut args = std::env::args().skip(1);

        while let Some(argument) = args.next() {
            match argument.as_str() {
                "--dev-tools" => options.dev_tools = true,
                "--data-dir" => {
                    if let Some(dir) = args.next() {
                        options.data_dir = PathBuf::from(dir);
                    }
                }
                other => {
                    if let Some(dir) = other.strip_prefix("--data-dir=") {
                        options.data_dir = PathBuf::from(dir);
                    } else if !other.starts_with("--") {
                        options.start_url = other.to_string();
                    }
                }
            }
        }

        options
    }

    /// Path of the vault database inside `%LOCALAPPDATA%\Chronos Navi\UserData`.
    pub fn vault_path(&self) -> PathBuf {
        self.data_dir.join("vault.sqlite")
    }

    /// Path of the Chromium profile inside `%LOCALAPPDATA%\Chronos Navi\UserData`.
    pub fn profile_path(&self) -> PathBuf {
        self.data_dir.join("Default")
    }
}

/// Startup input passed to each [`ChronosNaviApp`] browser window.
#[derive(Clone)]
pub struct AppInput {
    pub options: Options,
    pub cef: Arc<CefController>,
    pub services: AppServices,
    pub is_private: bool,
}

impl PartialEq for AppInput {
    fn eq(&self, other: &Self) -> bool {
        self.options == other.options
            && self.is_private == other.is_private
            && Arc::ptr_eq(&self.cef, &other.cef)
    }
}

/// Target action for a Smart Search Suggestions row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuggestionTarget {
    Navigate(String),
    SwitchTab(TabId),
}

/// Commands sent from floating WinUI 3 overlay popups back to their owner window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FloatingCommand {
    DownloadPauseResume(u32),
    DownloadCancel(u32),
    DownloadReveal(String),
    DownloadClearCompleted,
    DownloadFocusLost(u64),
    ActivateSuggestion(SuggestionTarget),
    RefocusAddressBar,
    Toolbar(FloatingToolbarAction),
    Sidebar(FloatingSidebarAction),
    DismissOverlay,
}

/// Messages dispatched through [`ChronosNaviApp`].
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    AddressDraftChanged(String),
    BeginAddressEdit,
    SubmitAddress,
    NavigateActive(String),
    NewTab(Option<String>),
    DuplicateActiveTab,
    CloseTab(TabId),
    SelectTab(TabId),
    CreateGroupForActiveTab,
    ToggleGroupCollapsed(GroupId),
    CycleGroupColor(GroupId),
    ToggleSplitView,
    OpenTabInSplitView(TabId),
    SwapSplitPanes,
    ToggleReaderMode,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleDistractionZapper,
    RestoreHiddenItems,
    TranslateActivePage,
    FindOnPage,
    OpenHistoryPanel,
    OpenBookmarksPanel,
    OpenDownloadsFolder,
    AutofillPaymentCard {
        cardholder: String,
        number: String,
        exp_month: String,
        exp_year: String,
        cvc: String,
    },
    ShareNative,
    ShareCopyLink,
    ShareSaveShortcut,
    OpenAddBookmark,
    AddToReadingList,
    BookmarkTitleChanged(String),
    BookmarkFolderChanged(usize),
    BookmarkConfirm(String),
    DeleteBookmark(String),
    ToggleStartFavorites(bool),
    ToggleStartSuggestions(bool),
    ToggleStartPrivacy(bool),
    ToggleStartReadingList(bool),
    ToggleStartRecentlyClosed(bool),
    ToggleStartBackground(bool),
    SelectStartBackground(String),
    TogglePip,
    GoBack,
    GoForward,
    Reload,
    ToggleSidebar,
    TogglePopover(PopoverKind),
    TabOverviewSearchChanged(String),
    SuggestUp,
    SuggestDown,
    ActivateSuggestion(SuggestionTarget),
    SuggestionsFetched {
        seq: u64,
        items: Vec<String>,
    },
    FaviconLoaded {
        host: String,
        path: PathBuf,
    },
    DownloadPauseResume(u32),
    DownloadCancel(u32),
    DownloadReveal(String),
    DownloadClearCompleted,
    AnimTick,
    RefreshTabThumbnail(TabId),
    DismissOverlay,
    OpenSettings(SettingsPane),
    NewPrivateWindow,
    OpenDevTools,
    ToggleCompactMode,
    ToggleToolbarItem(ToolbarItemId, bool),
    ResetToolbar,
    TogglePrivacyBlocker(bool),
    ToggleHttpsOnly(bool),
    ClearPrivacyStats,
    VaultMasterPasswordDraft(String),
    VaultToggleSetupHello(bool),
    VaultSetup,
    VaultUnlockPassword,
    VaultUnlockHello,
    VaultHelloFinished(Result<crate::vault::VaultStatus, String>),
    VaultNewUserDraft(String),
    VaultNewPassDraft(String),
    VaultSaveCredential,
    VaultLock,
    AutofillCredential {
        username: String,
        password: String,
    },
    WindowMinimize,
    WindowMaximizeRestore,
    WindowClose,
    Shortcut(ShortcutAction),
    WindowResized(WindowSize),
    ViewportMetrics {
        width: f64,
        height: f64,
        scale: f64,
    },
    FloatingCommand(FloatingCommand),
    EngineEvents(Vec<EngineEvent>),
    ExternalSync,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarTransitionPhase {
    /// Frame 0: WinUI snapshot is mounted while CEF stays visible for 1 frame so it paints first.
    PendingPaint(Instant),
    /// Frame 1..N (220ms): CEF is hidden, zero SetWindowPos calls, smooth sidebar overlay slide.
    Animating,
    /// Post-220ms: CEF resizes once and shows while snapshot remains 1 frame before cleanup.
    PendingCleanup(Instant),
}

#[derive(Debug, Clone)]
enum OverviewTransitionPhase {
    /// Frame 0: hero snapshot mounted full-viewport while CEF stays visible for 1 frame.
    EnteringPendingPaint {
        started: Instant,
        snapshot_path: Option<PathBuf>,
        cleanup_snapshot: bool,
        card_index: usize,
    },
    /// 280ms hero zoom from full viewport down into the active tab's card slot.
    Entering {
        started: Instant,
        snapshot_path: Option<PathBuf>,
        cleanup_snapshot: bool,
        card_index: usize,
    },
    /// 280ms hero zoom from the clicked tab card outward to fill the viewport.
    Exiting {
        started: Instant,
        target_tab: Option<TabId>,
        snapshot_path: Option<PathBuf>,
        cleanup_snapshot: bool,
        card_index: usize,
    },
    /// Post-280ms: target tab CEF is shown while hero snapshot remains 1 frame before cleanup.
    ExitingPendingCleanup {
        started: Instant,
        snapshot_path: Option<PathBuf>,
        cleanup_snapshot: bool,
    },
}

#[derive(Debug, Clone)]
struct ViewportTransitionState {
    kind: ui::popovers::ViewportTransitionKind,
    started: Instant,
    duration_ms: u64,
    snapshot_path: Option<PathBuf>,
    cleanup_snapshot: bool,
}

fn safari_ease_out(t: f64) -> f64 {
    platform::composition::apple_cubic_bezier(t)
}

fn safari_hero_ease(t: f64) -> f64 {
    platform::composition::safari_hero_ease(t)
}

fn log_anim_debug(user_data_dir: &std::path::Path, msg: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(user_data_dir);
    let path = user_data_dir.join("anim_debug.log");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{ts}] {msg}");
    }
}

/// Root WinUI component driving one Chronos Navi browser window.
pub struct ChronosNaviApp {
    window_id: WindowId,
    options: Options,
    tabs: TabManager,
    address_draft: String,
    address_editing: bool,
    sidebar_visible: bool,
    active_popover: PopoverKind,
    tab_overview_search: String,
    thumb_seq: u64,
    downloads: Vec<DownloadRecord>,
    favicon_cache: HashMap<String, PathBuf>,
    favicon_inflight: HashSet<String>,
    history: Vec<(String, String)>,
    remote_suggestions: Vec<String>,
    suggestion_selected: Option<usize>,
    suggestion_seq: u64,
    suggestion_seq_counter: Arc<AtomicU64>,
    downloads_popup_state: Option<Arc<Mutex<FloatingDownloadsState>>>,
    suggestions_popup_state: Option<Arc<Mutex<FloatingSuggestionsState>>>,
    toolbar_popover_state: Option<Arc<Mutex<FloatingToolbarPopoverState>>>,
    sidebar_popup_state: Option<Arc<Mutex<FloatingSidebarState>>>,
    startup_cloaked: bool,
    startup_reveal_ticks: u8,
    startup_fade_anim: f64,
    startup_fade_started: Option<Instant>,
    floating_tx: Sender<FloatingCommand>,
    floating_rx: Arc<Mutex<Receiver<FloatingCommand>>>,
    sidebar_anim: f64,
    sidebar_anim_from: f64,
    sidebar_anim_started: Option<Instant>,
    sidebar_anim_start_visible: bool,
    sidebar_transition_phase: Option<SidebarTransitionPhase>,
    pending_sidebar_visible: Option<bool>,
    popover_anim: f64,
    download_bounce: f64,
    popover_anim_started: Option<Instant>,
    popover_opened_at: Instant,
    popover_window_seq: u64,
    popover_seq: Arc<AtomicU64>,
    last_dismissed_popover: Option<(PopoverKind, Instant)>,
    pending_address_focus_ticks: u8,
    overview_phase: Option<OverviewTransitionPhase>,
    load_bar_progress: f64,
    load_bar_opacity: f64,
    load_bar_fade_started: Option<Instant>,
    bookmark_title_draft: String,
    bookmark_folder_index: usize,
    viewport_transition: Option<ViewportTransitionState>,
    tab_open_anims: HashMap<TabId, Instant>,
    closing_tab_anim: Option<(TabId, Instant)>,
    nav_press_pulse: Option<(u8, Instant)>,
    last_is_light: bool,
    last_synced_blocked: u64,
    anim_last_tick: Instant,
    anim_running: bool,
    policy_notice: Option<String>,
    vault_pw_draft: String,
    vault_setup_hello: bool,
    vault_new_user_draft: String,
    vault_new_pass_draft: String,
    vault_error: Option<String>,
    share_notice: Option<String>,
    vault_hello_busy: bool,
    cef: Arc<CefController>,
    services: AppServices,
    last_config_version: u64,
    last_tab_bar_mode: TabBarMode,
    address_ref: ElementRef<TextBox>,
    viewport_ref: ElementRef<Grid>,
    native_window: Option<NativeWindow>,
    is_maximized: bool,
    window_size: WindowSize,
    viewport_size_dips: Option<(f64, f64)>,
    viewport_scale: f64,
    has_rasterization_scale: bool,
    events_rx: Arc<Mutex<Receiver<EngineEvent>>>,
    composition: Arc<Mutex<Option<platform::composition::CompositionContext>>>,
    devtools_pending: bool,
    pending_cef_resync: Option<Instant>,
    tab_chrome_tints: HashMap<TabId, (u8, u8, u8)>,
    chrome_tint_current: Option<(f64, f64, f64)>,
    chrome_tint_from: Option<(f64, f64, f64)>,
    chrome_tint_target: Option<(f64, f64, f64)>,
    chrome_tint_started: Option<Instant>,
}

static NEXT_GLOBAL_TAB_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn validate_bmp_snapshot(path: &std::path::Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    if bytes.len() <= 1024 || bytes.len() < 54 || &bytes[0..2] != b"BM" {
        return false;
    }
    let data_offset = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
    let width = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
    let height = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]).abs();
    let bpp = u16::from_le_bytes([bytes[28], bytes[29]]) as usize;
    if width <= 0 || height <= 0 || (bpp != 24 && bpp != 32) || data_offset >= bytes.len() {
        return false;
    }
    let bpp_bytes = bpp / 8;
    let stride = ((width as usize * bpp_bytes) + 3) & !3;
    if data_offset + stride * (height as usize) > bytes.len() {
        return false;
    }
    // Sample a 6x6 grid across the bitmap and reject uniform/solid blank grey captures.
    let mut first_rgb: Option<(u8, u8, u8)> = None;
    let mut varied = false;
    for gy in 1..=6usize {
        let row = ((height as usize) * gy) / 7;
        let row_off = data_offset + row * stride;
        for gx in 1..=6usize {
            let col = ((width as usize) * gx) / 7;
            let px = row_off + col * bpp_bytes;
            if px + 2 >= bytes.len() {
                continue;
            }
            let rgb = (bytes[px + 2], bytes[px + 1], bytes[px]);
            if let Some(base) = first_rgb {
                if rgb.0.abs_diff(base.0) > 8
                    || rgb.1.abs_diff(base.1) > 8
                    || rgb.2.abs_diff(base.2) > 8
                {
                    varied = true;
                    break;
                }
            } else {
                first_rgb = Some(rgb);
            }
        }
        if varied {
            break;
        }
    }
    varied
}

fn alloc_tab_id() -> TabId {
    NEXT_GLOBAL_TAB_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl ChronosNaviApp {
    fn sync_address_from_active(&mut self) {
        let show_full = self.services.snapshot_config().show_full_url;
        if let Some(tab) = self.tabs.active_tab() {
            self.address_draft = display_url_for(&tab.url, show_full, self.address_editing);
            self.services.set_active_tab_url(&tab.url);
        }
        let open_hosts: Vec<String> = self
            .tabs
            .tabs()
            .iter()
            .filter_map(|t| {
                let d = extract_clean_domain(&t.url);
                if d.is_empty() || d == "Start Page" {
                    None
                } else {
                    Some(d)
                }
            })
            .collect();
        self.services.set_open_site_hosts(open_hosts);
    }

    fn capture_tab_thumbnail(&mut self, tab_id: TabId) {
        if self.tabs.is_private_window() {
            return;
        }
        if let Some(tab) = self.tabs.tab_by_id(tab_id)
            && tab.is_loading
            && (tab.url.starts_with("http://") || tab.url.starts_with("https://"))
        {
            return;
        }
        let hwnd = self.tabs.tab_by_id(tab_id).and_then(|t| t.cef_window);
        let Some(hwnd) = hwnd else {
            return;
        };
        self.thumb_seq = self.thumb_seq.wrapping_add(1);
        let thumb_dir = self.services.user_data_dir.join("Thumbnails");
        let out_path = thumb_dir.join(format!("tab_{tab_id}_{}.bmp", self.thumb_seq));
        if window::host::capture_window_thumbnail_bmp(hwnd, &out_path, 488, 264)
            && validate_bmp_snapshot(&out_path)
        {
            if let Some(rgb) = window::host::sample_bmp_top_edge_rgb(&out_path) {
                self.tab_chrome_tints.insert(tab_id, rgb);
            }
            if let Some(old_path) = self.tabs.set_tab_thumbnail(tab_id, out_path) {
                let _ = std::fs::remove_file(old_path);
            }
        } else {
            let _ = std::fs::remove_file(&out_path);
        }
    }

    fn capture_visible_tab_thumbnails(&mut self) {
        let visible_ids = self.tabs.visible_tab_ids();
        for tid in visible_ids {
            self.capture_tab_thumbnail(tid);
        }
    }

    fn capture_missing_tab_thumbnails(&mut self) {
        let visible_ids = self.tabs.visible_tab_ids();
        for tid in visible_ids {
            let has_valid = self
                .tabs
                .tab_by_id(tid)
                .and_then(|t| t.thumbnail_path.as_ref())
                .is_some_and(|p| validate_bmp_snapshot(p));
            if !has_valid {
                self.capture_tab_thumbnail(tid);
            }
        }
    }

    fn is_animating(&self) -> bool {
        if self.startup_cloaked || self.startup_fade_started.is_some() {
            return true;
        }
        let target_sidebar = if self.sidebar_visible { 1.0 } else { 0.0 };
        (self.sidebar_anim - target_sidebar).abs() > 0.01
            || self.sidebar_transition_phase.is_some()
            || (self.active_popover != PopoverKind::None && self.popover_anim < 0.99)
            || self.overview_phase.is_some()
            || self.load_bar_fade_started.is_some()
            || self.download_bounce > 0.01
            || self.viewport_transition.is_some()
            || !self.tab_open_anims.is_empty()
            || self.closing_tab_anim.is_some()
            || self.nav_press_pulse.is_some()
            || self.pending_cef_resync.is_some()
            || self.pending_address_focus_ticks > 0
            || self.chrome_tint_started.is_some()
    }

    fn desired_chrome_tint_rgb(
        &self,
        cfg: &crate::state::BrowserConfigData,
    ) -> Option<(u8, u8, u8)> {
        if !cfg.tint_window_chrome
            || self.tabs.is_private_window()
            || self.active_popover == PopoverKind::TabOverview
        {
            return None;
        }
        let active_id = self.tabs.active_tab_id();
        let active_url = self
            .tabs
            .tab_by_id(active_id)
            .map(|t| t.url.as_str())
            .unwrap_or(START_PAGE_TOKEN);
        if active_url == START_PAGE_TOKEN {
            start_page_wallpaper_top_rgb(cfg, false)
        } else {
            self.tab_chrome_tints.get(&active_id).copied()
        }
    }

    fn refresh_chrome_tint(&mut self, context: &ComponentContext<Self>) {
        let cfg = self.services.snapshot_config();
        let next = self
            .desired_chrome_tint_rgb(&cfg)
            .map(|(r, g, b)| (f64::from(r), f64::from(g), f64::from(b)));
        if next == self.chrome_tint_target {
            return;
        }
        self.chrome_tint_from = self.chrome_tint_current;
        self.chrome_tint_target = next;
        if cfg.reduce_motion {
            self.chrome_tint_current = next;
            self.chrome_tint_started = None;
        } else {
            self.chrome_tint_started = Some(Instant::now());
            self.ensure_animation_loop(context);
        }
    }

    fn snap_chrome_tint(&mut self) {
        let cfg = self.services.snapshot_config();
        let next = self
            .desired_chrome_tint_rgb(&cfg)
            .map(|(r, g, b)| (f64::from(r), f64::from(g), f64::from(b)));
        self.chrome_tint_current = next;
        self.chrome_tint_from = next;
        self.chrome_tint_target = next;
        self.chrome_tint_started = None;
    }

    fn active_chrome_tint_rgb(
        &self,
        cfg: &crate::state::BrowserConfigData,
    ) -> Option<(u8, u8, u8)> {
        if !cfg.tint_window_chrome
            || self.tabs.is_private_window()
            || self.active_popover == PopoverKind::TabOverview
        {
            return None;
        }
        self.chrome_tint_current.map(|(r, g, b)| {
            (
                r.round().clamp(0.0, 255.0) as u8,
                g.round().clamp(0.0, 255.0) as u8,
                b.round().clamp(0.0, 255.0) as u8,
            )
        })
    }

    fn tab_width_factor(&self, id: TabId) -> f64 {
        let _ = id;
        1.0
    }

    fn current_nav_pulse(&self) -> (u8, f64) {
        if let Some((kind, started)) = self.nav_press_pulse {
            let t = (started.elapsed().as_secs_f64() / 0.14).clamp(0.0, 1.0);
            let amp = (std::f64::consts::PI * t).sin().clamp(0.0, 1.0);
            return (kind, amp);
        }
        (0, 0.0)
    }

    fn capture_transition_snapshot(&mut self, tab_id: TabId) -> Option<PathBuf> {
        let Some(hwnd) = self.tabs.tab_by_id(tab_id).and_then(|t| t.cef_window) else {
            log_anim_debug(
                &self.services.user_data_dir,
                &format!("snapshot skipped: tab {tab_id} has no attached CEF HWND"),
            );
            return None;
        };
        let dir = self.services.user_data_dir.join("Transitions");
        if let Err(err) = std::fs::create_dir_all(&dir) {
            log_anim_debug(
                &self.services.user_data_dir,
                &format!("snapshot dir error: {err}"),
            );
            return None;
        }
        self.thumb_seq = self.thumb_seq.wrapping_add(1);
        let path = dir.join(format!("trans-{}-{}.bmp", tab_id, self.thumb_seq));
        let (vw, vh) = self.viewport_size_dips.unwrap_or((1280.0, 760.0));
        let cap_w = (vw.round() as u32).clamp(480, 1280);
        let cap_h = (vh.round() as u32).clamp(320, 800);
        if window::host::capture_window_thumbnail_bmp(hwnd, &path, cap_w, cap_h) {
            if validate_bmp_snapshot(&path) {
                return Some(path);
            }
            let _ = std::fs::remove_file(&path);
            log_anim_debug(
                &self.services.user_data_dir,
                &format!("snapshot rejected (invalid or empty BMP) for tab {tab_id}"),
            );
        } else {
            log_anim_debug(
                &self.services.user_data_dir,
                &format!("capture_window_thumbnail_bmp failed for tab {tab_id}"),
            );
        }
        None
    }

    fn start_viewport_transition(
        &mut self,
        kind: ui::popovers::ViewportTransitionKind,
        duration_ms: u64,
        snapshot_path: Option<PathBuf>,
        cleanup_snapshot: bool,
        context: &ComponentContext<Self>,
    ) {
        if let Some(prev) = self.viewport_transition.take()
            && prev.cleanup_snapshot
            && let Some(old) = prev.snapshot_path
        {
            let _ = std::fs::remove_file(old);
        }
        self.viewport_transition = Some(ViewportTransitionState {
            kind,
            started: Instant::now(),
            duration_ms,
            snapshot_path,
            cleanup_snapshot,
        });
        self.ensure_animation_loop(context);
        self.sync_viewports(context);
    }

    fn ensure_animation_loop(&mut self, context: &ComponentContext<Self>) {
        if self.anim_running || !self.is_animating() {
            return;
        }
        self.anim_running = true;
        self.anim_last_tick = Instant::now();
        let _task = context.spawn_background(move |token| {
            if !token.is_cancelled() {
                std::thread::sleep(Duration::from_millis(8));
            }
            Message::AnimTick
        });
    }

    fn set_sidebar_visible(&mut self, visible: bool, context: &ComponentContext<Self>) {
        if self.sidebar_visible == visible && self.pending_sidebar_visible.is_none() {
            return;
        }
        let reduce_motion = self.services.snapshot_config().reduce_motion;
        self.pending_sidebar_visible = None;
        self.sidebar_visible = visible;
        self.sidebar_anim_start_visible = visible;
        self.sidebar_transition_phase = None;
        // NEVER hide live CEF HWNDs behind a snapshot on sidebar toggle — resize CEF
        // cleanly once while the fixed-240px sidebar glides in/out smoothly.
        if reduce_motion {
            self.sidebar_anim = if visible { 1.0 } else { 0.0 };
            self.sidebar_anim_from = self.sidebar_anim;
            self.sidebar_anim_started = None;
        } else {
            self.sidebar_anim_from = self.sidebar_anim;
            self.sidebar_anim_started = Some(Instant::now());
        }
        self.sync_floating_sidebar_popup(context);
        self.sync_viewports(context);
        self.ensure_animation_loop(context);
    }

    fn overview_card_index_for(&self, target_id: TabId) -> usize {
        let needle = self.tab_overview_search.trim().to_ascii_lowercase();
        self.tabs
            .tabs()
            .iter()
            .filter(|t| {
                if needle.is_empty() {
                    return true;
                }
                t.display_title().to_ascii_lowercase().contains(&needle)
                    || t.url.to_ascii_lowercase().contains(&needle)
            })
            .position(|t| t.id == target_id)
            .unwrap_or(0)
    }

    fn clear_overview_phase(&mut self) {
        if let Some(prev) = self.overview_phase.take() {
            let cleanup_path = match prev {
                OverviewTransitionPhase::EnteringPendingPaint {
                    snapshot_path,
                    cleanup_snapshot: true,
                    ..
                }
                | OverviewTransitionPhase::Entering {
                    snapshot_path,
                    cleanup_snapshot: true,
                    ..
                }
                | OverviewTransitionPhase::Exiting {
                    snapshot_path,
                    cleanup_snapshot: true,
                    ..
                }
                | OverviewTransitionPhase::ExitingPendingCleanup {
                    snapshot_path,
                    cleanup_snapshot: true,
                    ..
                } => snapshot_path,
                _ => None,
            };
            if let Some(old) = cleanup_path {
                let _ = std::fs::remove_file(old);
            }
        }
    }

    fn begin_close_tab_overview(
        &mut self,
        select_tab: Option<TabId>,
        context: &ComponentContext<Self>,
    ) {
        if self.active_popover != PopoverKind::TabOverview {
            return;
        }
        if matches!(
            self.overview_phase,
            Some(
                OverviewTransitionPhase::Exiting { .. }
                    | OverviewTransitionPhase::ExitingPendingCleanup { .. }
            )
        ) {
            return;
        }
        let target_id = select_tab.unwrap_or_else(|| self.tabs.active_tab_id());
        let card_index = self.overview_card_index_for(target_id);
        let hero_snap = self
            .tabs
            .tab_by_id(target_id)
            .and_then(|t| t.thumbnail_path.clone())
            .filter(|p| validate_bmp_snapshot(p));
        self.clear_overview_phase();
        self.popover_anim_started = None;
        self.popover_anim = 1.0;
        // Defer tab switch + toolbar URL pill update until Hero zoom-in completes so the
        // address bar updates in lockstep with the page swap and inactive CEF tabs stay hidden.
        self.overview_phase = Some(OverviewTransitionPhase::Exiting {
            started: Instant::now(),
            target_tab: select_tab,
            snapshot_path: hero_snap,
            cleanup_snapshot: false,
            card_index,
        });
        self.snap_chrome_tint();
        // Keep ALL CEF HWNDs hidden during the 240ms Hero zoom-in so non-selected tabs
        // never flash behind the zooming card; reveal target CEF only on completion.
        self.sync_viewports(context);
        self.ensure_animation_loop(context);
    }

    fn open_add_bookmark(&mut self, context: &ComponentContext<Self>) {
        let title = self
            .tabs
            .active_tab()
            .map(|t| t.display_title().to_owned())
            .unwrap_or_default();
        self.bookmark_title_draft = title;
        self.bookmark_folder_index = 0;
        self.set_popover(PopoverKind::AddBookmark, context);
    }

    fn set_popover(&mut self, next: PopoverKind, context: &ComponentContext<Self>) {
        if self.active_popover == PopoverKind::TabOverview
            && next == PopoverKind::None
            && !matches!(
                self.overview_phase,
                Some(
                    OverviewTransitionPhase::Exiting { .. }
                        | OverviewTransitionPhase::ExitingPendingCleanup { .. }
                )
            )
        {
            self.begin_close_tab_overview(None, context);
            return;
        }
        let mut overview_enter_idx = 0usize;
        if next == PopoverKind::TabOverview && self.active_popover != PopoverKind::TabOverview {
            let active_id = self.tabs.active_tab_id();
            // Refresh the active tab's thumbnail right before entering Tab Overview so
            // JS-heavy sites (e.g. YouTube) replace any early skeleton preview.
            self.capture_tab_thumbnail(active_id);
            self.capture_missing_tab_thumbnails();
            self.tab_overview_search.clear();
            overview_enter_idx = self.overview_card_index_for(active_id);
            // Auto-collapse sidebar so Tab Overview spans the full window cleanly.
            self.sidebar_visible = false;
            self.sidebar_anim = 0.0;
            self.sidebar_anim_from = 0.0;
            self.sidebar_anim_start_visible = false;
            self.sidebar_anim_started = None;
            self.sidebar_transition_phase = None;
            self.pending_sidebar_visible = None;
            self.sync_floating_sidebar_popup(context);
            self.clear_overview_phase();
        }
        let was_floating = matches!(
            self.active_popover,
            PopoverKind::SearchSuggestions | PopoverKind::StartPageEdit
        );
        let changed = self.active_popover != next;
        if changed && next != PopoverKind::None {
            let next_seq = self.popover_seq.fetch_add(1, Ordering::SeqCst) + 1;
            self.popover_window_seq = next_seq;
        }
        self.active_popover = next;
        if matches!(next, PopoverKind::AddBookmark | PopoverKind::VaultQuick) {
            self.cef.set_focus(self.tabs.active_tab_id(), false);
        }
        if next != PopoverKind::None {
            self.popover_opened_at = Instant::now();
        }
        if changed && next == PopoverKind::TabOverview {
            let active_id = self.tabs.active_tab_id();
            let (hero_snap, cleanup_snap) =
                if let Some(fresh) = self.capture_transition_snapshot(active_id) {
                    (Some(fresh), true)
                } else {
                    let cached = self
                        .tabs
                        .tab_by_id(active_id)
                        .and_then(|t| t.thumbnail_path.clone())
                        .filter(|p| validate_bmp_snapshot(p));
                    (cached, false)
                };
            self.snap_chrome_tint();
            self.popover_anim = 0.0;
            self.popover_anim_started = None;
            // Render the persistent Tab Overview grid + Hero for 1 frame before hiding CEF
            // so opening Tab Overview never flashes a 1-frame dark void.
            self.overview_phase = Some(OverviewTransitionPhase::EnteringPendingPaint {
                started: Instant::now(),
                snapshot_path: hero_snap,
                cleanup_snapshot: cleanup_snap,
                card_index: overview_enter_idx,
            });
            self.ensure_animation_loop(context);
        } else if changed && next != PopoverKind::None {
            self.clear_overview_phase();
            self.popover_anim = 0.0;
            self.popover_anim_started = Some(Instant::now());
            self.ensure_animation_loop(context);
        } else if changed {
            self.clear_overview_phase();
            self.popover_anim = 1.0;
            self.popover_anim_started = None;
            if was_floating {
                self.pending_cef_resync = Some(Instant::now());
            }
        }
        if self.is_animating() {
            self.ensure_animation_loop(context);
        }
        self.sync_floating_downloads_popup(context);
        self.sync_floating_suggestions_popup(context);
        self.sync_floating_toolbar_popover(context);
        self.sync_viewports(context);
    }

    fn request_favicon(&mut self, url: &str, context: &ComponentContext<Self>) {
        let host = extract_clean_domain(url);
        if host.is_empty() || host == "localhost" || !host.contains('.') {
            return;
        }
        if let Some(cached) = self.favicon_cache.get(&host).cloned() {
            self.attach_favicon_to_matching_tabs(&host, &cached);
            return;
        }
        let safe_name: String = host
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let fav_dir = self.services.user_data_dir.join("favicons");
        let file_path = fav_dir.join(format!("{safe_name}.png"));
        let legacy_path = self
            .services
            .user_data_dir
            .join("Favicons")
            .join(format!("{safe_name}.png"));
        if file_path.is_file() && std::fs::metadata(&file_path).is_ok_and(|m| m.len() > 64) {
            self.favicon_cache.insert(host.clone(), file_path.clone());
            self.attach_favicon_to_matching_tabs(&host, &file_path);
            return;
        }
        if legacy_path.is_file() && std::fs::metadata(&legacy_path).is_ok_and(|m| m.len() > 64) {
            let _ = std::fs::create_dir_all(&fav_dir);
            let _ = std::fs::copy(&legacy_path, &file_path);
            let resolved = if file_path.is_file() {
                file_path
            } else {
                legacy_path
            };
            self.favicon_cache.insert(host.clone(), resolved.clone());
            self.attach_favicon_to_matching_tabs(&host, &resolved);
            return;
        }
        if !self.favicon_inflight.insert(host.clone()) {
            return;
        }
        let fetch_host = host.clone();
        let _task = context.spawn_background(move |_| {
            let apple_url = format!("https://{fetch_host}/apple-touch-icon.png");
            let s2_url = format!("https://www.google.com/s2/favicons?domain={fetch_host}&sz=128");
            let fetched = window::host::http_get_bytes(&apple_url, 2500, 256 * 1024)
                .filter(|b| is_supported_image_bytes(b))
                .or_else(|| {
                    window::host::http_get_bytes(&s2_url, 3500, 256 * 1024).filter(|b| b.len() > 64)
                });
            if let Some(bytes) = fetched {
                let _ = std::fs::create_dir_all(&fav_dir);
                if std::fs::write(&file_path, &bytes).is_ok() {
                    return Message::FaviconLoaded {
                        host: fetch_host,
                        path: file_path,
                    };
                }
            }
            Message::FaviconLoaded {
                host: fetch_host,
                path: PathBuf::new(),
            }
        });
    }

    fn attach_favicon_to_matching_tabs(&mut self, host: &str, path: &PathBuf) {
        let matching_ids: Vec<TabId> = self
            .tabs
            .tabs()
            .iter()
            .filter(|t| extract_clean_domain(&t.url) == host)
            .map(|t| t.id)
            .collect();
        for tid in matching_ids {
            self.tabs.set_tab_favicon(tid, path.clone());
        }
    }

    fn favicon_for_url(&self, url: &str) -> Option<PathBuf> {
        let host = extract_clean_domain(url);
        if host.is_empty() {
            return None;
        }
        self.favicon_cache.get(&host).cloned()
    }

    fn record_history(&mut self, title: &str, url: &str) {
        if self.tabs.is_private_window()
            || url.is_empty()
            || url == START_PAGE_TOKEN
            || url.starts_with("data:")
            || url.starts_with("about:")
            || url.starts_with("chrome:")
            || url.starts_with("chronos-action:")
            || url.starts_with("https://chronos-action.local/")
        {
            return;
        }
        let updated = self.services.record_history(title, url);
        self.history = updated
            .into_iter()
            .map(|entry| (entry.title, entry.url))
            .collect();
    }

    fn reload_start_page_if_active(&mut self) {
        let cfg = self.services.snapshot_config();
        let total_blocked = self.services.ledger.total_blocked();
        let is_priv = self.tabs.is_private_window();
        let start_tabs: Vec<TabId> = self
            .tabs
            .tabs()
            .iter()
            .filter(|t| t.url == START_PAGE_TOKEN)
            .map(|t| t.id)
            .collect();
        for tid in start_tabs {
            let url = engine_url_for(
                START_PAGE_TOKEN,
                total_blocked,
                is_priv,
                &cfg,
                Some(&self.services.user_data_dir),
            );
            self.cef.navigate(tid, &url);
        }
        self.last_synced_blocked = total_blocked;
    }

    fn sync_start_page_privacy_counts(&mut self) {
        let total_blocked = self.services.ledger.total_blocked();
        for tab in self.tabs.tabs() {
            if tab.url == START_PAGE_TOKEN || tab.url.starts_with("data:text/html") {
                self.cef
                    .sync_start_page_privacy_count(tab.id, total_blocked);
            }
        }
        self.last_synced_blocked = total_blocked;
    }

    fn request_search_suggestions(&mut self, query: &str, context: &ComponentContext<Self>) {
        let trimmed = query.trim();
        let cfg = self.services.snapshot_config();
        if !cfg.include_search_suggestions || trimmed.len() < 2 || trimmed.contains("://") {
            self.remote_suggestions.clear();
            return;
        }
        let seq = self.suggestion_seq_counter.fetch_add(1, Ordering::SeqCst) + 1;
        self.suggestion_seq = seq;
        let counter = Arc::clone(&self.suggestion_seq_counter);
        let encoded = percent_encode(trimmed);
        let _task = context.spawn_background(move |token| {
            std::thread::sleep(Duration::from_millis(120));
            if token.is_cancelled() || counter.load(Ordering::SeqCst) != seq {
                return Message::SuggestionsFetched {
                    seq,
                    items: Vec::new(),
                };
            }
            let ddg_url = format!("https://duckduckgo.com/ac/?q={encoded}&type=list");
            let mut parsed = window::host::http_get_bytes(&ddg_url, 1800, 32 * 1024)
                .and_then(|b| String::from_utf8(b).ok())
                .map(|body| parse_opensearch_suggestions(&body))
                .unwrap_or_default();
            if parsed.is_empty() {
                let g_url = format!(
                    "https://suggestqueries.google.com/complete/search?client=firefox&q={encoded}"
                );
                parsed = window::host::http_get_bytes(&g_url, 1800, 32 * 1024)
                    .and_then(|b| String::from_utf8(b).ok())
                    .map(|body| parse_opensearch_suggestions(&body))
                    .unwrap_or_default();
            }
            parsed.truncate(5);
            Message::SuggestionsFetched { seq, items: parsed }
        });
    }

    fn build_suggestion_items(
        &self,
        cfg: &crate::state::BrowserConfigData,
    ) -> Vec<(
        &'static str,
        String,
        String,
        Option<PathBuf>,
        SuggestionTarget,
    )> {
        let query = self.address_draft.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let needle = query.to_ascii_lowercase();
        let mut out: Vec<(
            &'static str,
            String,
            String,
            Option<PathBuf>,
            SuggestionTarget,
        )> = Vec::new();

        // Score candidates strictly by priority tier so bare-domain / root-path host prefix
        // matches (e.g. `goo` -> `https://www.google.com`) always outrank search-result URLs
        // (`/search?q=...`) and title-only matches.
        let is_root_url = |url_lo: &str| -> bool {
            let after_scheme = url_lo
                .split_once("://")
                .map(|(_, rest)| rest)
                .unwrap_or(url_lo);
            match after_scheme.find('/') {
                None => !after_scheme.contains('?'),
                Some(idx) => {
                    let path = &after_scheme[idx..];
                    path == "/" || path.is_empty()
                }
            }
        };
        let is_search_url = |url_lo: &str| -> bool {
            url_lo.contains("/search?")
                || url_lo.contains("/search/")
                || url_lo.contains("?q=")
                || url_lo.contains("&q=")
                || url_lo.contains("?query=")
        };
        let score_candidate = |title: &str, url: &str| -> Option<u8> {
            let host = extract_clean_domain(url).to_ascii_lowercase();
            let norm_host = host.strip_prefix("www.").unwrap_or(&host);
            let title_lo = title.to_ascii_lowercase();
            let url_lo = url.to_ascii_lowercase();
            let root = is_root_url(&url_lo);
            let search = is_search_url(&url_lo);
            if !norm_host.is_empty() && norm_host == needle {
                if root {
                    Some(0)
                } else if !search {
                    Some(1)
                } else {
                    Some(5)
                }
            } else if !norm_host.is_empty() && norm_host.starts_with(&needle) {
                if root {
                    Some(2)
                } else if !search {
                    Some(3)
                } else {
                    Some(5)
                }
            } else if title_lo.starts_with(&needle) && !search {
                Some(4)
            } else if norm_host.contains(&needle)
                || title_lo.contains(&needle)
                || url_lo.contains(&needle)
            {
                Some(if search { 7 } else { 6 })
            } else {
                None
            }
        };

        let mut ranked_candidates: Vec<(u8, String, String)> = Vec::new();
        for (title, url) in &self.history {
            if let Some(tier) = score_candidate(title, url) {
                ranked_candidates.push((tier, title.clone(), url.clone()));
            }
        }
        for bm in &cfg.bookmarks {
            if bm.url != START_PAGE_TOKEN
                && let Some(tier) = score_candidate(&bm.title, &bm.url)
            {
                ranked_candidates.push((tier, bm.title.clone(), bm.url.clone()));
            }
        }
        if cfg.include_navi_suggestions {
            let favorites: [(&str, &str); 5] = [
                ("Google", "https://www.google.com"),
                ("DuckDuckGo Search", "https://duckduckgo.com"),
                ("YouTube", "https://www.youtube.com"),
                ("GitHub", "https://github.com"),
                ("Wikipedia", "https://en.wikipedia.org"),
            ];
            for (title, url) in favorites {
                if let Some(tier) = score_candidate(title, url) {
                    ranked_candidates.push((tier, title.to_owned(), url.to_owned()));
                }
            }
        }
        ranked_candidates.sort_by_key(|(tier, _, _)| *tier);
        let mut seen_urls: Vec<String> = Vec::new();
        ranked_candidates.retain(|(_, _, url)| {
            let key = url.to_ascii_lowercase();
            if seen_urls.contains(&key) {
                false
            } else {
                seen_urls.push(key);
                true
            }
        });

        // 1. Top Hit
        if !query.contains(' ') && (query.contains('.') || query.starts_with("localhost")) {
            let url = normalize_input_url(query, cfg.search_engine);
            let fav = self.favicon_for_url(&url);
            out.push((
                "Top Hit",
                query.to_owned(),
                url.clone(),
                fav,
                SuggestionTarget::Navigate(url),
            ));
        } else if let Some((_, title, url)) = ranked_candidates.first() {
            out.push((
                "Top Hit",
                title.clone(),
                url.clone(),
                self.favicon_for_url(url),
                SuggestionTarget::Navigate(url.clone()),
            ));
        } else {
            out.push((
                "Top Hit",
                format!(
                    "Search {} for \"{query}\"",
                    cfg.search_engine.display_name()
                ),
                String::new(),
                None,
                SuggestionTarget::Navigate(query.to_owned()),
            ));
        }

        // 2. Switch to Tab
        let mut tab_hits = 0usize;
        for tab in self.tabs.tabs() {
            if tab_hits >= 3 {
                break;
            }
            if tab.display_title().to_ascii_lowercase().contains(&needle)
                || tab.url.to_ascii_lowercase().contains(&needle)
            {
                out.push((
                    "Switch to Tab",
                    tab.display_title().to_owned(),
                    extract_clean_domain(&tab.url),
                    tab.favicon_path
                        .clone()
                        .or_else(|| self.favicon_for_url(&tab.url)),
                    SuggestionTarget::SwitchTab(tab.id),
                ));
                tab_hits += 1;
            }
        }

        // 3. Bookmarks & History (ordered strictly by priority tier)
        let mut hist_hits = 0usize;
        for (_, title, url) in &ranked_candidates {
            if hist_hits >= 4 {
                break;
            }
            if out.iter().any(|(_, _, sub, _, _)| sub == url) {
                continue;
            }
            out.push((
                "Bookmarks & History",
                title.clone(),
                url.clone(),
                self.favicon_for_url(url),
                SuggestionTarget::Navigate(url.clone()),
            ));
            hist_hits += 1;
        }

        // 4. Search Suggestions
        if cfg.include_search_suggestions {
            for s in self.remote_suggestions.iter().take(5) {
                out.push((
                    "Search Suggestions",
                    s.clone(),
                    String::new(),
                    None,
                    SuggestionTarget::Navigate(s.clone()),
                ));
            }
        }

        out
    }

    fn compute_pane_bounds(&self, parent: NativeWindow) -> Vec<(TabId, ChildBounds)> {
        let cfg = self.services.snapshot_config();
        let win_scale = window::host::window_scale_factor(parent);
        let scale = if self.has_rasterization_scale && self.viewport_scale > 0.0 {
            self.viewport_scale
        } else if win_scale > 0.0 {
            win_scale
        } else {
            1.0
        };

        let chrome_height_dips = cfg.tab_bar_mode.top_chrome_height();
        let y = (chrome_height_dips * scale).round() as i32;
        // Keep CEF permanently at full width (`x = 0, w = W`) while the Liquid Glass
        // sidebar floats cleanly in its own overlay window (zero resize lag, zero right-edge
        // dark band, and zero duplicated logo).
        let (left_inset_px, right_inset_px) = (0, 0);

        let (total_w, total_h) = if let Some((cw, ch)) = window::host::client_rect_pixels(parent)
            && cw > 0
            && ch > y
        {
            (cw, ch - y)
        } else {
            let (wd, hd) = match self.viewport_size_dips {
                Some((w, h)) if w > 0.0 && h > 0.0 => (w, h),
                _ => (
                    self.window_size.width,
                    (self.window_size.height - chrome_height_dips).max(0.0),
                ),
            };
            ((wd * scale).round() as i32, (hd * scale).round() as i32)
        };

        let avail_w = (total_w - left_inset_px - right_inset_px).max(1);
        let avail_h = total_h.max(1);
        let visible = self.tabs.visible_tab_ids();
        if visible.len() == 2 {
            let gap = (4.0 * scale).round().max(2.0) as i32;
            let left_w = ((avail_w - gap) / 2).max(1);
            let right_w = (avail_w - gap - left_w).max(1);
            vec![
                (
                    visible[0],
                    ChildBounds {
                        x: left_inset_px,
                        y,
                        width: left_w,
                        height: avail_h,
                    },
                ),
                (
                    visible[1],
                    ChildBounds {
                        x: left_inset_px + left_w + gap,
                        y,
                        width: right_w,
                        height: avail_h,
                    },
                ),
            ]
        } else {
            vec![(
                self.tabs.active_tab_id(),
                ChildBounds {
                    x: left_inset_px,
                    y,
                    width: avail_w,
                    height: avail_h,
                },
            )]
        }
    }

    fn sync_viewports(&mut self, context: &ComponentContext<Self>) {
        let needs_resolve = match self.native_window {
            Some(win) => !window::host::is_window_usable(win),
            None => true,
        };
        if needs_resolve {
            if let Some(old) = self.native_window.take() {
                window::host::release_window(old);
            }
            let claimed = window::host::claim_next_window(&[
                "Navi Settings",
                DOWNLOADS_POPUP_TITLE_PREFIX,
                SUGGESTIONS_POPUP_TITLE_PREFIX,
                TOOLBAR_POPOVER_TITLE_PREFIX,
                SIDEBAR_POPUP_TITLE_PREFIX,
            ]);
            if let Some(win) = claimed {
                let top_h = self
                    .services
                    .snapshot_config()
                    .tab_bar_mode
                    .top_bar_height();
                window::host::install_borderless_chrome(win, top_h);
                self.is_maximized = window::host::is_window_maximized(win);
                let sender = context.sender();
                window::host::install_window_shortcut_hook(
                    win,
                    Box::new(move |action| {
                        let _ = sender.send(Message::Shortcut(action));
                    }),
                );
                let init_cfg = self.services.snapshot_config();
                self.services.set_main_window_hwnd(win.as_isize());
                window::host::set_window_class_background(win, init_cfg.theme.is_light());
                window::host::apply_live_acrylic_backdrop(
                    win,
                    init_cfg.glass_tint,
                    init_cfg.theme.is_light(),
                    init_cfg.reduce_transparency,
                );
                self.services.prune_history();
                if !self.tabs.is_private_window()
                    && !self
                        .services
                        .settings_window_open
                        .load(std::sync::atomic::Ordering::Relaxed)
                {
                    if let Ok(mut ctrl) = self.services.settings_control.lock() {
                        ctrl.visible = false;
                    }
                    let prewarm_input = ui::settings::SettingsInput {
                        services: self.services.clone(),
                        initial_pane: SettingsPane::General,
                    };
                    let _ = context.open_window(View::component::<ui::settings::SettingsWindow>(
                        prewarm_input,
                    ));
                }
                if self.startup_cloaked {
                    window::host::set_window_cloaked(win, true);
                    self.startup_reveal_ticks = 0;
                    self.ensure_animation_loop(context);
                }
                self.native_window = Some(win);
            }
        }

        let Some(parent) = self.native_window else {
            return;
        };
        let cfg = self.services.snapshot_config();
        let sidebar_open = self.sidebar_visible;
        let drag_layout = ui::topbar::compute_drag_layout(
            cfg.tab_bar_mode,
            &cfg.toolbar,
            sidebar_open,
            self.tabs.tabs().len(),
            !self.downloads.is_empty(),
        );
        window::host::update_borderless_chrome_layout(parent, drag_layout);
        let specs = self.compute_pane_bounds(parent);
        let is_private = self.tabs.is_private_window();
        let total_blocked = self.services.ledger.total_blocked();

        for (tab_id, bounds) in &specs {
            let url = self
                .tabs
                .tab_by_id(*tab_id)
                .map(|t| t.url.clone())
                .unwrap_or_else(|| START_PAGE_TOKEN.to_owned());
            let engine_url = engine_url_for(
                &url,
                total_blocked,
                is_private,
                &cfg,
                Some(&self.services.user_data_dir),
            );
            self.cef.ensure_tab(
                self.window_id,
                *tab_id,
                parent,
                *bounds,
                &engine_url,
                is_private,
            );
        }

        let hide_cef_for_transition = self.viewport_transition.is_some()
            && !matches!(
                self.sidebar_transition_phase,
                Some(
                    SidebarTransitionPhase::PendingPaint(_)
                        | SidebarTransitionPhase::PendingCleanup(_)
                )
            );
        let overview_hides_cef = self.active_popover == PopoverKind::TabOverview
            && !matches!(
                self.overview_phase,
                Some(
                    OverviewTransitionPhase::EnteringPendingPaint { .. }
                        | OverviewTransitionPhase::ExitingPendingCleanup { .. }
                )
            );
        let overlay_open = overview_hides_cef || hide_cef_for_transition;
        self.cef
            .sync_window_viewports(self.window_id, parent, &specs, overlay_open);
        if self.sidebar_visible || self.sidebar_popup_state.is_some() {
            self.sync_floating_sidebar_popup(context);
        }
    }

    fn navigate_tab(&mut self, tab_id: TabId, raw_target: &str, context: &ComponentContext<Self>) {
        let cfg = self.services.snapshot_config();
        let normalized = normalize_input_url(raw_target, cfg.search_engine);
        match vault::policy::evaluate(&normalized) {
            vault::policy::GuardDecision::Allow => {
                self.policy_notice = None;
                self.active_popover = PopoverKind::None;
                self.close_floating_downloads_popup();
                self.close_floating_suggestions_popup();
                if let Some(tab) = self.tabs.tab_by_id_mut(tab_id) {
                    tab.url = normalized.clone();
                    tab.reader_active = false;
                    tab.is_loading = true;
                }
                if tab_id == self.tabs.active_tab_id() {
                    self.address_editing = false;
                    self.address_draft = display_url_for(&normalized, cfg.show_full_url, false);
                    if normalized != START_PAGE_TOKEN {
                        self.load_bar_progress = 0.08;
                        self.load_bar_opacity = 1.0;
                        self.load_bar_fade_started = None;
                    } else {
                        self.load_bar_progress = 0.0;
                        self.load_bar_opacity = 0.0;
                        self.load_bar_fade_started = None;
                    }
                }
                let engine_url = engine_url_for(
                    &normalized,
                    self.services.ledger.total_blocked(),
                    self.tabs.is_private_window(),
                    &cfg,
                    Some(&self.services.user_data_dir),
                );
                self.cef.navigate(tab_id, &engine_url);
                self.sync_viewports(context);
            }
            vault::policy::GuardDecision::Redirect {
                service,
                action,
                local_url,
            } => {
                self.policy_notice = Some(format!(
                    "Intercepted {} ({:?} -> {local_url}). Managed offline by Chronos Navi Vault.",
                    service.label(),
                    action
                ));
                self.set_popover(PopoverKind::VaultQuick, context);
            }
        }
    }

    fn open_new_tab(&mut self, raw_url: Option<&str>, context: &ComponentContext<Self>) {
        self.capture_visible_tab_thumbnails();
        let prev_visible_hwnds: Vec<NativeWindow> = self
            .tabs
            .visible_tab_ids()
            .into_iter()
            .filter_map(|id| self.tabs.tab_by_id(id).and_then(|t| t.cef_window))
            .collect();
        for old_hwnd in prev_visible_hwnds {
            window::host::set_child_visible(old_hwnd, false);
        }
        let cfg = self.services.snapshot_config();
        let target = raw_url
            .map(|u| normalize_input_url(u, cfg.search_engine))
            .unwrap_or_else(|| normalize_input_url(&cfg.home_url, cfg.search_engine));
        let group_id = self.tabs.active_tab().and_then(|t| t.group_id);
        let new_id = alloc_tab_id();
        self.tabs.push_created_tab(new_id, target, group_id, true);
        self.tab_open_anims.insert(new_id, Instant::now());
        self.active_popover = PopoverKind::None;
        self.address_editing = false;
        self.sync_address_from_active();
        self.ensure_animation_loop(context);
        self.sync_viewports(context);
    }

    fn apply_engine_event(&mut self, event: EngineEvent, context: &ComponentContext<Self>) {
        match event {
            EngineEvent::TabCreated { tab_id, hwnd } => {
                if let Some(tab) = self.tabs.tab_by_id_mut(tab_id)
                    && hwnd.is_valid()
                {
                    tab.cef_window = Some(hwnd);
                }
                if self.devtools_pending && tab_id == self.tabs.active_tab_id() {
                    self.devtools_pending = false;
                    self.cef.show_dev_tools(tab_id);
                }
                self.sync_viewports(context);
            }
            EngineEvent::AddressChanged { tab_id, url } => {
                let normalized = if url.starts_with("data:text/html") {
                    START_PAGE_TOKEN.to_owned()
                } else {
                    url
                };
                let is_private = self.tabs.is_private_window();
                if let Some(tab) = self.tabs.tab_by_id_mut(tab_id) {
                    tab.url = normalized.clone();
                    if normalized == START_PAGE_TOKEN && tab.title.is_empty() {
                        tab.title = if is_private {
                            "Private Browsing".to_owned()
                        } else {
                            "Start Page".to_owned()
                        };
                    }
                }
                let title_for_hist = self
                    .tabs
                    .tab_by_id(tab_id)
                    .map(|t| t.title.clone())
                    .unwrap_or_default();
                self.record_history(&title_for_hist, &normalized);
                self.request_favicon(&normalized, context);
                if tab_id == self.tabs.active_tab_id() && !self.address_editing {
                    let show_full = self.services.snapshot_config().show_full_url;
                    self.address_draft = display_url_for(&normalized, show_full, false);
                }
            }
            EngineEvent::TitleChanged { tab_id, title } => {
                let url_for_hist = if let Some(tab) = self.tabs.tab_by_id_mut(tab_id) {
                    tab.title = title.clone();
                    tab.url.clone()
                } else {
                    String::new()
                };
                self.record_history(&title, &url_for_hist);
            }
            EngineEvent::LoadingStateChanged {
                tab_id,
                is_loading,
                can_go_back,
                can_go_forward,
            } => {
                let is_start = self
                    .tabs
                    .tab_by_id(tab_id)
                    .is_some_and(|t| t.url == START_PAGE_TOKEN);
                if let Some(tab) = self.tabs.tab_by_id_mut(tab_id) {
                    tab.is_loading = is_loading;
                    tab.can_go_back = can_go_back;
                    tab.can_go_forward = can_go_forward;
                    if !is_loading {
                        tab.load_progress_milli = 1000;
                    }
                }
                if tab_id == self.tabs.active_tab_id() && !is_start {
                    if is_loading {
                        if self.load_bar_opacity <= 0.01 {
                            self.load_bar_progress = 0.08;
                        }
                        self.load_bar_opacity = 1.0;
                        self.load_bar_fade_started = None;
                    } else {
                        if self.load_bar_opacity > 0.01 {
                            self.load_bar_progress = 1.0;
                            self.load_bar_fade_started.get_or_insert_with(Instant::now);
                            self.ensure_animation_loop(context);
                        }
                        self.capture_tab_thumbnail(tab_id);
                        self.refresh_chrome_tint(context);
                        let _task = context.spawn_background(move |token| {
                            if !token.is_cancelled() {
                                std::thread::sleep(Duration::from_millis(1500));
                            }
                            Message::RefreshTabThumbnail(tab_id)
                        });
                    }
                }
            }
            EngineEvent::LoadingProgress {
                tab_id,
                progress_milli,
            } => {
                let progress = (progress_milli as f64 / 1000.0).clamp(0.0, 1.0);
                let is_start = self
                    .tabs
                    .tab_by_id(tab_id)
                    .is_some_and(|t| t.url == START_PAGE_TOKEN);
                if let Some(tab) = self.tabs.tab_by_id_mut(tab_id) {
                    tab.load_progress_milli = progress_milli;
                }
                if tab_id == self.tabs.active_tab_id() && !is_start {
                    self.load_bar_progress = progress.max(0.06);
                    if progress >= 0.999 {
                        self.load_bar_opacity = self.load_bar_opacity.max(0.05);
                        self.load_bar_fade_started.get_or_insert_with(Instant::now);
                        self.ensure_animation_loop(context);
                    } else {
                        self.load_bar_opacity = 1.0;
                        self.load_bar_fade_started = None;
                    }
                }
            }
            EngineEvent::LoadEnded { tab_id, url } => {
                let normalized = if url.starts_with("data:text/html") {
                    START_PAGE_TOKEN.to_owned()
                } else {
                    url
                };
                let title_for_hist = self
                    .tabs
                    .tab_by_id(tab_id)
                    .map(|t| t.title.clone())
                    .unwrap_or_default();
                self.record_history(&title_for_hist, &normalized);
                self.request_favicon(&normalized, context);
            }
            EngineEvent::DeleteBookmark { url } => {
                self.services.remove_bookmark(&url);
                self.reload_start_page_if_active();
            }
            EngineEvent::OpenStartPageEdit => {
                self.update(Message::TogglePopover(PopoverKind::StartPageEdit), context);
            }
            EngineEvent::TrackerBlocked { .. } => {
                self.sync_start_page_privacy_counts();
                if self.active_popover == PopoverKind::PrivacyReport {
                    self.sync_floating_toolbar_popover(context);
                }
            }
            EngineEvent::OpenTabRequested { url } => {
                self.open_new_tab(Some(&url), context);
            }
            EngineEvent::AppleCloudBlocked { tab_id: _, url } => {
                self.policy_notice = Some(format!(
                    "Blocked cloud credential request to {url}. Use Chronos Navi's offline vault."
                ));
                self.set_popover(PopoverKind::VaultQuick, context);
            }
            EngineEvent::Shortcut { action } => {
                self.handle_shortcut(action, context);
            }
            EngineEvent::DownloadUpdated(rec) => {
                let mut is_new = true;
                if let Some(existing) = self.downloads.iter_mut().find(|d| d.id == rec.id) {
                    is_new = false;
                    *existing = rec;
                } else {
                    self.downloads.insert(0, rec);
                    if self.downloads.len() > 25 {
                        self.downloads.truncate(25);
                    }
                }
                if is_new {
                    self.download_bounce = 1.0;
                    self.ensure_animation_loop(context);
                    self.sync_viewports(context);
                }
                if self.active_popover == PopoverKind::Downloads {
                    self.sync_floating_downloads_popup(context);
                }
            }
        }
    }

    fn handle_shortcut(&mut self, action: ShortcutAction, context: &ComponentContext<Self>) {
        match action {
            ShortcutAction::NewTab => self.open_new_tab(None, context),
            ShortcutAction::CloseTab => {
                let id = self.tabs.active_tab_id();
                self.close_tab_by_id(id, context);
            }
            ShortcutAction::NextTab => {
                self.capture_visible_tab_thumbnails();
                if self.tabs.cycle(true).is_some() {
                    self.address_editing = false;
                    self.sync_address_from_active();
                    self.sync_viewports(context);
                }
            }
            ShortcutAction::PrevTab => {
                self.capture_visible_tab_thumbnails();
                if self.tabs.cycle(false).is_some() {
                    self.address_editing = false;
                    self.sync_address_from_active();
                    self.sync_viewports(context);
                }
            }
            ShortcutAction::FocusAddress => {
                self.address_editing = true;
                self.sync_address_from_active();
                let _ = self.address_ref.request_focus();
            }
            ShortcutAction::Reload => {
                let active = self.tabs.active_tab_id();
                let loading = self.tabs.active_tab().is_some_and(|t| t.is_loading);
                self.cef.reload_or_stop(active, loading);
            }
            ShortcutAction::NewPrivateWindow => {
                self.spawn_private_window(context);
            }
            ShortcutAction::OpenSettings => {
                self.spawn_settings_window(SettingsPane::General, context);
            }
            ShortcutAction::ToggleSplitView => {
                self.toggle_split_view(context);
            }
            ShortcutAction::ToggleReaderMode => {
                self.toggle_reader_mode();
            }
            ShortcutAction::AddBookmark => {
                self.open_add_bookmark(context);
            }
            ShortcutAction::SuggestUp => {
                if self.active_popover == PopoverKind::SearchSuggestions {
                    let cfg = self.services.snapshot_config();
                    let count = self.build_suggestion_items(&cfg).len();
                    if count > 0 {
                        self.suggestion_selected = Some(match self.suggestion_selected {
                            Some(0) | None => count - 1,
                            Some(i) => i - 1,
                        });
                        self.sync_floating_suggestions_popup(context);
                    }
                }
            }
            ShortcutAction::SuggestDown => {
                if self.active_popover == PopoverKind::SearchSuggestions {
                    let cfg = self.services.snapshot_config();
                    let count = self.build_suggestion_items(&cfg).len();
                    if count > 0 {
                        self.suggestion_selected = Some(match self.suggestion_selected {
                            Some(i) if i + 1 < count => i + 1,
                            _ => 0,
                        });
                        self.sync_floating_suggestions_popup(context);
                    }
                }
            }
            ShortcutAction::DismissOverlay => {
                if self.active_popover != PopoverKind::None {
                    self.address_editing = false;
                    self.suggestion_selected = None;
                    self.set_popover(PopoverKind::None, context);
                }
            }
        }
    }

    fn close_tab_by_id(&mut self, id: TabId, context: &ComponentContext<Self>) {
        if self.tabs.tabs().len() > 1
            && self.active_popover != PopoverKind::TabOverview
            && self.closing_tab_anim.is_none()
        {
            self.closing_tab_anim = Some((id, Instant::now()));
            self.ensure_animation_loop(context);
            return;
        }
        self.finish_close_tab(id, context);
    }

    fn finish_close_tab(&mut self, id: TabId, context: &ComponentContext<Self>) {
        self.tab_open_anims.remove(&id);
        if let Some(tab) = self.tabs.tab_by_id(id)
            && let Some(old_path) = &tab.thumbnail_path
        {
            let _ = std::fs::remove_file(old_path);
        }
        self.cef.close_tab(id);
        match self.tabs.close_tab(id) {
            CloseTabOutcome::LastTabClosed => {
                let new_id = alloc_tab_id();
                self.tabs
                    .push_created_tab(new_id, START_PAGE_TOKEN.to_owned(), None, true);
                self.active_popover = PopoverKind::None;
                self.address_editing = false;
                self.sync_address_from_active();
                self.sync_viewports(context);
            }
            CloseTabOutcome::Switched { .. } => {
                self.address_editing = false;
                self.sync_address_from_active();
                self.sync_viewports(context);
            }
        }
    }

    fn toggle_split_view(&mut self, context: &ComponentContext<Self>) {
        let cfg = self.services.snapshot_config();
        let active_id = self.tabs.active_tab_id();
        let snap = if cfg.reduce_motion {
            None
        } else {
            self.capture_transition_snapshot(active_id)
        };
        let default_url = normalize_input_url(&cfg.home_url, cfg.search_engine);
        let next_id = alloc_tab_id();
        let _ = self.tabs.toggle_split_view(next_id, &default_url);
        self.active_popover = PopoverKind::None;
        if cfg.reduce_motion {
            self.sync_viewports(context);
        } else {
            self.start_viewport_transition(
                ui::popovers::ViewportTransitionKind::TabSwitch,
                ui::motion::SPRING_FLUID_DURATION_MS,
                snap,
                true,
                context,
            );
        }
    }

    fn toggle_reader_mode(&mut self) {
        let active = self.tabs.active_tab_id();
        if let Some(tab) = self.tabs.tab_by_id_mut(active) {
            tab.reader_active = !tab.reader_active;
            self.cef.set_reader_mode(active, tab.reader_active);
        }
    }

    fn spawn_private_window(&self, context: &ComponentContext<Self>) {
        let input = AppInput {
            options: self.options.clone(),
            cef: Arc::clone(&self.cef),
            services: self.services.clone(),
            is_private: true,
        };
        let _ = context.open_window(View::component::<Self>(input));
    }

    fn spawn_settings_window(&self, pane: SettingsPane, context: &ComponentContext<Self>) {
        if let Ok(mut ctrl) = self.services.settings_control.lock() {
            ctrl.visible = true;
            ctrl.pane = pane;
            ctrl.version = ctrl.version.wrapping_add(1);
        }
        if self
            .services
            .settings_window_open
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            if let Some(win) = window::host::find_window_by_title("Navi Settings") {
                window::host::show_and_focus_settings_window(win);
            }
            return;
        }
        let input = ui::settings::SettingsInput {
            services: self.services.clone(),
            initial_pane: pane,
        };
        let _ = context.open_window(View::component::<ui::settings::SettingsWindow>(input));
    }

    fn downloads_popup_title(&self) -> String {
        format!("{DOWNLOADS_POPUP_TITLE_PREFIX}_{}", self.window_id)
    }

    fn suggestions_popup_title(&self) -> String {
        format!("{SUGGESTIONS_POPUP_TITLE_PREFIX}_{}", self.window_id)
    }

    fn effective_scale(&self, parent: NativeWindow) -> f64 {
        let win_scale = window::host::window_scale_factor(parent);
        if self.has_rasterization_scale && self.viewport_scale > 0.0 {
            self.viewport_scale
        } else if win_scale > 0.0 {
            win_scale
        } else {
            1.0
        }
    }

    fn compute_downloads_anchor(&self) -> FloatingAnchor {
        let cfg = self.services.snapshot_config();
        let width_dips = 396.0;
        let row_count = self.downloads.len().clamp(1, 5) as f64;
        let height_dips = (128.0 + row_count * 64.0).clamp(192.0, 440.0);
        let Some(parent) = self.native_window else {
            return FloatingAnchor {
                owner_hwnd: None,
                x: 240,
                y: 80,
                width: width_dips as i32,
                height: height_dips as i32,
                width_dips,
                height_dips,
                caret_right_margin_dips: 28.0,
            };
        };
        let scale = self.effective_scale(parent);
        let client_w_dips = window::host::client_rect_pixels(parent)
            .map(|(cw, _)| cw as f64 / scale)
            .unwrap_or(self.window_size.width);

        // Estimate right-hand toolbar items sitting to the right of the Downloads button.
        let mut right_of_dl_dips = 142.0; // Minimize/Maximize/Close + right padding
        for item in [
            ToolbarItemId::Share,
            ToolbarItemId::SplitView,
            ToolbarItemId::TabOverview,
            ToolbarItemId::PasswordVault,
        ] {
            if cfg.toolbar.is_visible(item) {
                right_of_dl_dips += 34.0;
            }
        }
        right_of_dl_dips += 34.0; // Actions (...) button

        let dl_center_dips = (client_w_dips - right_of_dl_dips - 16.0).max(40.0);
        let left_dips = (dl_center_dips - width_dips + 36.0)
            .clamp(12.0, (client_w_dips - width_dips - 12.0).max(12.0));
        let top_dips = cfg.tab_bar_mode.top_bar_height() + 2.0;
        let caret_right_margin_dips =
            (left_dips + width_dips - dl_center_dips - 7.0).clamp(18.0, width_dips - 32.0);

        let (sx, sy) = window::host::client_to_screen_point(
            parent,
            (left_dips * scale).round() as i32,
            (top_dips * scale).round() as i32,
        )
        .unwrap_or((160, 80));

        FloatingAnchor {
            owner_hwnd: Some(parent),
            x: sx,
            y: sy,
            width: (width_dips * scale).ceil() as i32,
            height: (height_dips * scale).ceil() as i32,
            width_dips,
            height_dips,
            caret_right_margin_dips,
        }
    }

    fn build_floating_download_items(&self) -> Vec<FloatingDownloadItem> {
        self.downloads
            .iter()
            .map(|d| {
                let status_line = if d.is_canceled {
                    "Canceled".to_owned()
                } else if d.is_complete {
                    if d.total_bytes > 0 {
                        format!("Completed  ·  {}", format_bytes(d.total_bytes))
                    } else if d.received_bytes > 0 {
                        format!("Completed  ·  {}", format_bytes(d.received_bytes))
                    } else {
                        "Completed".to_owned()
                    }
                } else if d.is_paused {
                    if d.total_bytes > 0 {
                        format!(
                            "Paused  ·  {} of {}",
                            format_bytes(d.received_bytes),
                            format_bytes(d.total_bytes)
                        )
                    } else {
                        format!("Paused  ·  {}", format_bytes(d.received_bytes))
                    }
                } else if d.total_bytes > 0 {
                    format!(
                        "{} of {}",
                        format_bytes(d.received_bytes),
                        format_bytes(d.total_bytes)
                    )
                } else {
                    format!("Downloading  ·  {}", format_bytes(d.received_bytes))
                };
                FloatingDownloadItem {
                    id: d.id,
                    file_name: d.filename.clone(),
                    status_line,
                    progress_fraction: d.progress_fraction().unwrap_or(0.2),
                    in_progress: d.is_in_progress && !d.is_complete && !d.is_canceled,
                    is_paused: d.is_paused,
                    is_complete: d.is_complete,
                    full_path: d.full_path.clone(),
                }
            })
            .collect()
    }

    fn close_floating_downloads_popup(&mut self) {
        if let Some(state) = self.downloads_popup_state.take()
            && let Ok(mut guard) = state.lock()
        {
            guard.should_close = true;
            guard.version = guard.version.wrapping_add(1);
        }
        window::host::close_window_by_title(&self.downloads_popup_title());
    }

    fn sync_floating_downloads_popup(&mut self, context: &ComponentContext<Self>) {
        if self.active_popover != PopoverKind::Downloads {
            self.close_floating_downloads_popup();
            return;
        }
        let cfg = self.services.snapshot_config();
        let is_light = cfg.theme.is_light();
        let anchor = self.compute_downloads_anchor();
        let items = self.build_floating_download_items();
        let expected_seq = self.popover_seq.load(Ordering::SeqCst);
        let top_bar_px = self
            .native_window
            .map(|w| (cfg.tab_bar_mode.top_bar_height() * self.effective_scale(w)).ceil() as i32)
            .unwrap_or(52);

        let reuse_existing = self
            .downloads_popup_state
            .as_ref()
            .is_some_and(|st| st.lock().is_ok_and(|g| !g.should_close));
        if reuse_existing
            && let Some(state) = self.downloads_popup_state.as_ref()
            && let Ok(mut guard) = state.lock()
        {
            guard.expected_seq = expected_seq;
            guard.is_light = is_light;
            guard.glass_tint = cfg.glass_tint;
            guard.reduce_transparency = cfg.reduce_transparency;
            guard.reduce_motion = cfg.reduce_motion;
            guard.owner_window = self.native_window;
            guard.top_bar_px = top_bar_px;
            guard.anchor = anchor;
            guard.items = items;
            guard.version = guard.version.wrapping_add(1);
            return;
        }

        let shared = Arc::new(Mutex::new(FloatingDownloadsState {
            version: 1,
            expected_seq,
            should_close: false,
            is_light,
            glass_tint: cfg.glass_tint,
            reduce_transparency: cfg.reduce_transparency,
            reduce_motion: cfg.reduce_motion,
            owner_window: self.native_window,
            top_bar_px,
            anchor,
            items,
        }));
        self.downloads_popup_state = Some(Arc::clone(&shared));
        let tx = Mutex::new(self.floating_tx.clone());
        let on_action: Arc<dyn Fn(FloatingDownloadsAction) + Send + Sync> =
            Arc::new(move |action| {
                let cmd = match action {
                    FloatingDownloadsAction::PauseResume(id) => {
                        FloatingCommand::DownloadPauseResume(id)
                    }
                    FloatingDownloadsAction::Cancel(id) => FloatingCommand::DownloadCancel(id),
                    FloatingDownloadsAction::Reveal(path) => FloatingCommand::DownloadReveal(path),
                    FloatingDownloadsAction::ClearCompleted => {
                        FloatingCommand::DownloadClearCompleted
                    }
                    FloatingDownloadsAction::FocusLost(seq) => {
                        FloatingCommand::DownloadFocusLost(seq)
                    }
                    FloatingDownloadsAction::Dismiss => FloatingCommand::DismissOverlay,
                };
                if let Ok(guard) = tx.lock() {
                    let _ = guard.send(cmd);
                }
            });
        let input = FloatingDownloadsInput {
            popover_seq: Arc::clone(&self.popover_seq),
            expected_seq,
            window_title: self.downloads_popup_title(),
            state: shared,
            on_action,
        };
        let _ = context.open_window(View::component::<FloatingDownloadsWindow>(input));
    }

    fn compute_url_capsule_rect(&self, client_w_dips: f64) -> (f64, f64) {
        let cfg = self.services.snapshot_config();
        let drag = ui::topbar::compute_drag_layout(
            cfg.tab_bar_mode,
            &cfg.toolbar,
            self.sidebar_visible,
            self.tabs.tabs().len(),
            !self.downloads.is_empty(),
        );
        let active_url = self.tabs.active_tab().map(|t| t.url.as_str()).unwrap_or("");
        let is_web_page = active_url.starts_with("http://") || active_url.starts_with("https://");
        let mut actual_right_w = drag.right_controls_width;
        if !is_web_page {
            if cfg.toolbar.is_visible(ToolbarItemId::ReaderMode) {
                actual_right_w -= 38.0;
            }
            if cfg.toolbar.is_visible(ToolbarItemId::Pip) {
                actual_right_w -= 38.0;
            }
        }
        if drag.compact_mode {
            let pill_w = 320.0_f64.min((client_w_dips - 24.0).max(240.0));
            let min_x = drag.left_controls_width + 8.0;
            let max_x = (client_w_dips - actual_right_w - pill_w - 8.0).max(min_x);
            let pill_x = min_x.clamp(min_x, max_x);
            (pill_x, pill_w)
        } else {
            let pill_w = drag
                .separate_pill_width
                .min((client_w_dips - 24.0).max(260.0));
            let center_w = (client_w_dips - drag.left_controls_width - actual_right_w).max(pill_w);
            let pill_x = drag.left_controls_width + (center_w - pill_w) * 0.5;
            (pill_x, pill_w)
        }
    }

    fn compute_suggestions_anchor(&self, items: &[FloatingSuggestionItem]) -> FloatingAnchor {
        let cfg = self.services.snapshot_config();
        let mut content_h = 16.0_f64;
        let mut last_section = "";
        for (idx, item) in items.iter().enumerate() {
            if item.section != last_section {
                last_section = item.section;
                content_h += if idx == 0 { 20.0 } else { 24.0 };
            }
            content_h += if item.subtitle.is_empty() { 34.0 } else { 44.0 };
        }
        let height_dips = content_h.clamp(56.0, 420.0);
        let Some(parent) = self.native_window else {
            return FloatingAnchor {
                owner_hwnd: None,
                x: 240,
                y: 80,
                width: 540,
                height: height_dips as i32,
                width_dips: 540.0,
                height_dips,
                caret_right_margin_dips: 0.0,
            };
        };
        let scale = self.effective_scale(parent);
        let client_w_dips = window::host::client_rect_pixels(parent)
            .map(|(cw, _)| cw as f64 / scale)
            .unwrap_or(self.window_size.width);
        let (pill_x, pill_w) = self.compute_url_capsule_rect(client_w_dips);
        let width_dips = pill_w.clamp(280.0, (client_w_dips - 24.0).max(280.0));
        let left_dips = pill_x.clamp(12.0, (client_w_dips - width_dips - 12.0).max(12.0));
        let top_dips = cfg.tab_bar_mode.top_bar_height() + 4.0;
        let (sx, sy) = window::host::client_to_screen_point(
            parent,
            (left_dips * scale).round() as i32,
            (top_dips * scale).round() as i32,
        )
        .unwrap_or((240, 80));

        FloatingAnchor {
            owner_hwnd: Some(parent),
            x: sx,
            y: sy,
            width: (width_dips * scale).ceil() as i32,
            height: (height_dips * scale).ceil() as i32,
            width_dips,
            height_dips,
            caret_right_margin_dips: 0.0,
        }
    }

    fn close_floating_suggestions_popup(&mut self) {
        if let Some(state) = self.suggestions_popup_state.take()
            && let Ok(mut guard) = state.lock()
        {
            guard.should_close = true;
            guard.version = guard.version.wrapping_add(1);
        }
        window::host::close_window_by_title(&self.suggestions_popup_title());
    }

    fn sync_floating_suggestions_popup(&mut self, context: &ComponentContext<Self>) {
        if self.active_popover != PopoverKind::SearchSuggestions {
            self.close_floating_suggestions_popup();
            return;
        }
        let cfg = self.services.snapshot_config();
        let raw_items = self.build_suggestion_items(&cfg);
        if raw_items.is_empty() {
            self.close_floating_suggestions_popup();
            return;
        }
        let items: Vec<FloatingSuggestionItem> = raw_items
            .into_iter()
            .enumerate()
            .map(
                |(i, (section, title, subtitle, favicon_path, target))| FloatingSuggestionItem {
                    section,
                    title,
                    subtitle,
                    is_selected: self.suggestion_selected == Some(i),
                    favicon_path,
                    target,
                },
            )
            .collect();
        let anchor = self.compute_suggestions_anchor(&items);
        let is_light = cfg.theme.is_light();
        let top_bar_px = self
            .native_window
            .map(|w| (cfg.tab_bar_mode.top_bar_height() * self.effective_scale(w)).round() as i32)
            .unwrap_or(52);

        let reuse_existing = self
            .suggestions_popup_state
            .as_ref()
            .is_some_and(|st| st.lock().is_ok_and(|g| !g.should_close));
        if reuse_existing
            && let Some(state) = self.suggestions_popup_state.as_ref()
            && let Ok(mut guard) = state.lock()
        {
            guard.is_light = is_light;
            guard.glass_tint = cfg.glass_tint;
            guard.reduce_transparency = cfg.reduce_transparency;
            guard.reduce_motion = cfg.reduce_motion;
            guard.owner_window = self.native_window;
            guard.top_bar_px = top_bar_px;
            guard.anchor = anchor;
            guard.items = items;
            guard.version = guard.version.wrapping_add(1);
            return;
        }

        let shared = Arc::new(Mutex::new(FloatingSuggestionsState {
            version: 1,
            should_close: false,
            is_light,
            glass_tint: cfg.glass_tint,
            reduce_transparency: cfg.reduce_transparency,
            reduce_motion: cfg.reduce_motion,
            owner_window: self.native_window,
            top_bar_px,
            anchor,
            items,
        }));
        self.suggestions_popup_state = Some(Arc::clone(&shared));
        let tx = Mutex::new(self.floating_tx.clone());
        let on_action: Arc<dyn Fn(FloatingSuggestionsAction) + Send + Sync> =
            Arc::new(move |action| {
                let cmd = match action {
                    FloatingSuggestionsAction::Activate(target) => {
                        FloatingCommand::ActivateSuggestion(target)
                    }
                    FloatingSuggestionsAction::RefocusAddressBar => {
                        FloatingCommand::RefocusAddressBar
                    }
                    FloatingSuggestionsAction::Dismiss => FloatingCommand::DismissOverlay,
                };
                if let Ok(guard) = tx.lock() {
                    let _ = guard.send(cmd);
                }
            });
        let input = FloatingSuggestionsInput {
            window_title: self.suggestions_popup_title(),
            state: shared,
            on_action,
        };
        let _ = context.open_window(View::component::<FloatingSuggestionsWindow>(input));
    }

    fn toolbar_popover_title(&self) -> String {
        format!("{TOOLBAR_POPOVER_TITLE_PREFIX}-{}", self.window_id)
    }

    fn close_floating_toolbar_popover(&mut self) {
        if let Some(state) = self.toolbar_popover_state.as_ref()
            && let Ok(mut guard) = state.lock()
        {
            if guard.visible {
                guard.visible = false;
                guard.version = guard.version.wrapping_add(1);
            }
        }
    }

    fn destroy_floating_toolbar_popover(&mut self) {
        if let Some(state) = self.toolbar_popover_state.take()
            && let Ok(mut guard) = state.lock()
        {
            guard.visible = false;
            guard.should_close = true;
            guard.version = guard.version.wrapping_add(1);
        }
        window::host::close_window_by_title(&self.toolbar_popover_title());
    }

    fn compute_toolbar_popover_anchor(&self, kind: PopoverKind) -> (FloatingAnchor, bool) {
        let cfg = self.services.snapshot_config();
        let active_url = self.tabs.active_tab().map(|t| t.url.as_str()).unwrap_or("");
        let has_shareable_url =
            active_url.starts_with("http://") || active_url.starts_with("https://");
        let notice_extra = if self.share_notice.is_some() {
            24.0
        } else {
            0.0
        };
        let vault_extra = if self.vault_error.is_some() {
            24.0
        } else {
            0.0
        };
        let (width_dips, desired_height_dips): (f64, f64) = match kind {
            PopoverKind::PageMenu => (348.0, 349.0),
            PopoverKind::ActionsAndCustomize => (356.0, 887.0),
            PopoverKind::ShareHandoff => {
                if has_shareable_url {
                    let qr_h = ui::popovers::qr_card_height_for_url(active_url);
                    let header_h = if active_url.len() > 38 { 52.0 } else { 38.0 };
                    let h = header_h + qr_h + 24.0 + 196.0 + 35.0 + 40.0 + notice_extra;
                    (316.0, h)
                } else {
                    (316.0, 292.0 + notice_extra)
                }
            }
            PopoverKind::VaultQuick => {
                let h = match self.services.vault.status() {
                    vault::VaultStatus::Uninitialized => 280.0 + vault_extra,
                    vault::VaultStatus::Locked { .. } => 246.0 + vault_extra,
                    vault::VaultStatus::Unlocked { .. } => {
                        let matches = self
                            .services
                            .vault
                            .find_for_url(active_url)
                            .map(|v| v.len())
                            .unwrap_or(0);
                        (284.0 + (matches.min(3) as f64) * 44.0).min(436.0) + vault_extra
                    }
                };
                (360.0, h)
            }
            PopoverKind::PrivacyReport => {
                let report = self.services.ledger.report_for_url(active_url);
                let private_extra = if self.tabs.is_private_window() {
                    36.0
                } else {
                    0.0
                };
                let h = if report.blocked_domains.is_empty() {
                    345.0 + private_extra
                } else {
                    let tracker_rows = report.blocked_domains.len().min(12) as f64;
                    343.0 + tracker_rows * 34.0 + private_extra
                };
                (356.0, h)
            }
            PopoverKind::AddBookmark => (352.0, 245.0),
            PopoverKind::StartPageEdit => (304.0, 332.0),
            _ => (352.0, 340.0),
        };
        let Some(parent) = self.native_window else {
            return (
                FloatingAnchor {
                    owner_hwnd: None,
                    x: 240,
                    y: 80,
                    width: width_dips.ceil() as i32,
                    height: desired_height_dips.ceil() as i32,
                    width_dips,
                    height_dips: desired_height_dips,
                    caret_right_margin_dips: 28.0,
                },
                false,
            );
        };
        let scale = self.effective_scale(parent);
        let (client_w_dips, client_h_dips) = window::host::client_rect_pixels(parent)
            .map(|(cw, ch)| (cw as f64 / scale, ch as f64 / scale))
            .unwrap_or((self.window_size.width, self.window_size.height));
        let max_avail_h = (client_h_dips - cfg.tab_bar_mode.top_bar_height() - 16.0).max(220.0);
        let needs_scroll = desired_height_dips > max_avail_h;
        let height_dips = desired_height_dips.min(max_avail_h);

        let drag = ui::topbar::compute_drag_layout(
            cfg.tab_bar_mode,
            &cfg.toolbar,
            self.sidebar_visible,
            self.tabs.tabs().len(),
            !self.downloads.is_empty(),
        );
        let (pill_x, pill_w) = self.compute_url_capsule_rect(client_w_dips);
        // Right-toolbar icon anchor offset calibrated against live WinUI 3 layout.
        let menu_right = client_w_dips - 163.0;
        let menu_center = (menu_right - 17.0).max(40.0);
        let grouped_right_edge = menu_right - 34.0 - 4.0;
        let grouped_w = 6.0
            + 32.0
            + if cfg.toolbar.is_visible(ToolbarItemId::Share) {
                33.0
            } else {
                0.0
            }
            + if cfg.toolbar.is_visible(ToolbarItemId::TabOverview) {
                33.0
            } else {
                0.0
            };
        let grouped_left_edge = grouped_right_edge - grouped_w;
        let share_center = (grouped_left_edge + 2.0).max(40.0);
        let vault_center = (grouped_left_edge - 4.0 - 17.0).max(40.0);
        let blocked_count = self.services.ledger.report_for_url(active_url).site_blocked;
        let shield_center = if blocked_count > 0 {
            drag.left_controls_width - 33.0
        } else {
            drag.left_controls_width - 21.0
        };

        let target_center_dips = match kind {
            PopoverKind::ActionsAndCustomize => menu_center,
            PopoverKind::ShareHandoff => share_center,
            PopoverKind::VaultQuick => vault_center,
            PopoverKind::PageMenu => (pill_x + pill_w - 53.0).clamp(40.0, client_w_dips - 40.0),
            PopoverKind::PrivacyReport => shield_center.clamp(40.0, client_w_dips - 80.0),
            PopoverKind::AddBookmark => (pill_x + 16.0).clamp(40.0, client_w_dips - 80.0),
            PopoverKind::StartPageEdit => (client_w_dips - 44.0).clamp(40.0, client_w_dips - 24.0),
            _ => menu_center,
        };

        let left_dips = match kind {
            PopoverKind::PrivacyReport => (target_center_dips - 36.0)
                .clamp(12.0, (client_w_dips - width_dips - 12.0).max(12.0)),
            PopoverKind::AddBookmark => (target_center_dips - 32.0)
                .clamp(12.0, (client_w_dips - width_dips - 12.0).max(12.0)),
            PopoverKind::StartPageEdit => (client_w_dips - width_dips - 12.0).max(12.0),
            _ => (target_center_dips - width_dips + 36.0)
                .clamp(12.0, (client_w_dips - width_dips - 12.0).max(12.0)),
        };
        let top_dips = if kind == PopoverKind::StartPageEdit {
            (client_h_dips - height_dips - 64.0).max(cfg.tab_bar_mode.top_bar_height() + 8.0)
        } else {
            cfg.tab_bar_mode.top_bar_height() + 6.0
        };
        let caret_right_margin_dips =
            (left_dips + width_dips - target_center_dips - 7.0).clamp(18.0, width_dips - 32.0);

        let (sx, sy) = window::host::client_to_screen_point(
            parent,
            (left_dips * scale).round() as i32,
            (top_dips * scale).round() as i32,
        )
        .unwrap_or((160, 80));

        (
            FloatingAnchor {
                owner_hwnd: Some(parent),
                x: sx,
                y: sy,
                width: (width_dips * scale).ceil() as i32,
                height: (height_dips * scale).ceil() as i32,
                width_dips,
                height_dips,
                caret_right_margin_dips,
            },
            needs_scroll,
        )
    }

    fn build_floating_toolbar_content(&self, kind: PopoverKind) -> Option<FloatingToolbarContent> {
        let cfg = self.services.snapshot_config();
        let active_url = self
            .tabs
            .active_tab()
            .map(|t| t.url.as_str())
            .unwrap_or(START_PAGE_TOKEN);

        match kind {
            PopoverKind::PageMenu => {
                let active_tab = self.tabs.active_tab();
                Some(FloatingToolbarContent::PageMenu {
                    site_host: extract_clean_domain(active_url),
                    reader_active: active_tab.is_some_and(|t| t.reader_active),
                    zoom_percent: active_tab.map_or(100, |t| t.zoom_percent),
                    zapper_active: active_tab.is_some_and(|t| t.zapper_active),
                    translation_target_label: cfg.translation_target_lang.display_name().to_owned(),
                })
            }
            PopoverKind::ActionsAndCustomize => {
                let engine_connected = self
                    .tabs
                    .active_tab()
                    .is_some_and(|t| t.cef_window.is_some());
                Some(FloatingToolbarContent::BrowserMenu {
                    engine_connected,
                    tab_bar_mode: cfg.tab_bar_mode,
                    toolbar: cfg.toolbar,
                    policy_notice: self.policy_notice.clone(),
                })
            }
            PopoverKind::ShareHandoff => {
                let (title, url) = self
                    .tabs
                    .active_tab()
                    .map(|t| (t.display_title().to_owned(), t.url.clone()))
                    .unwrap_or_default();
                let clean_url = if url.starts_with("http://") || url.starts_with("https://") {
                    url
                } else {
                    String::new()
                };
                Some(FloatingToolbarContent::ShareHandoff {
                    title,
                    url: clean_url,
                    status_notice: self.share_notice.clone(),
                })
            }
            PopoverKind::VaultQuick => {
                let origin = vault::normalize_origin(active_url);
                let matches = self
                    .services
                    .vault
                    .find_for_url(active_url)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|c| FloatingVaultCred {
                        origin: c.origin,
                        username: c.username,
                        password: c.password,
                    })
                    .collect();
                let cards = self
                    .services
                    .vault
                    .list_payment_cards()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|card| FloatingVaultCard {
                        masked: card.masked_number(),
                        expiry: format!("{}/{}", card.exp_month, card.exp_year),
                        label: card.label,
                        cardholder: card.cardholder,
                        number: card.number,
                        exp_month: card.exp_month,
                        exp_year: card.exp_year,
                        cvc: card.cvc,
                    })
                    .collect();
                Some(FloatingToolbarContent::VaultQuick {
                    status: self.services.vault.status(),
                    current_origin: if active_url == START_PAGE_TOKEN {
                        String::new()
                    } else {
                        origin
                    },
                    password_draft: self.vault_pw_draft.clone(),
                    new_username_draft: self.vault_new_user_draft.clone(),
                    new_password_draft: self.vault_new_pass_draft.clone(),
                    setup_enroll_hello: self.vault_setup_hello,
                    hello_busy: self.vault_hello_busy,
                    error_banner: self.vault_error.clone(),
                    matches,
                    cards,
                })
            }
            PopoverKind::PrivacyReport => {
                let site_host = crate::privacy::extract_host(&active_url.to_ascii_lowercase())
                    .unwrap_or("Start Page")
                    .to_owned();
                let report = self.services.ledger.report_for_url(active_url);
                Some(FloatingToolbarContent::PrivacyReport {
                    site_host,
                    is_private: self.tabs.is_private_window(),
                    blocker_enabled: self.services.ledger.is_blocker_enabled(),
                    https_only_enabled: self.services.ledger.is_https_only_enabled(),
                    rule_count: self.services.blocker.rule_count(),
                    report,
                })
            }
            PopoverKind::AddBookmark => {
                let url = if active_url == START_PAGE_TOKEN {
                    String::new()
                } else {
                    active_url.to_owned()
                };
                Some(FloatingToolbarContent::AddBookmark {
                    title_draft: self.bookmark_title_draft.clone(),
                    url,
                    folder_index: self.bookmark_folder_index,
                })
            }
            PopoverKind::StartPageEdit => Some(FloatingToolbarContent::StartPageEdit {
                show_favorites: cfg.show_favorites_on_start,
                show_suggestions: cfg.show_suggestions_on_start,
                show_privacy: cfg.show_privacy_on_start,
                show_reading_list: cfg.show_reading_list_on_start,
                show_recently_closed: cfg.show_recently_closed_on_start,
                show_background: cfg.show_start_page_background,
                selected_background: cfg.start_page_background,
            }),
            _ => None,
        }
    }

    fn sync_floating_toolbar_popover(&mut self, context: &ComponentContext<Self>) {
        let Some(content) = self.build_floating_toolbar_content(self.active_popover) else {
            self.close_floating_toolbar_popover();
            return;
        };
        let cfg = self.services.snapshot_config();
        let is_light = cfg.theme.is_light();
        let (anchor, needs_scroll) = self.compute_toolbar_popover_anchor(self.active_popover);
        let no_activate = !matches!(
            self.active_popover,
            PopoverKind::AddBookmark | PopoverKind::VaultQuick
        );
        let top_bar_px = self
            .native_window
            .map(|w| (cfg.tab_bar_mode.top_bar_height() * self.effective_scale(w)).ceil() as i32)
            .unwrap_or(52);

        let expected_seq = self.popover_seq.load(Ordering::SeqCst);
        window::host::log_perf_event(&format!(
            "t_xaml_built seq={expected_seq} kind={:?} no_activate={no_activate}",
            self.active_popover
        ));
        let reuse_existing = self
            .toolbar_popover_state
            .as_ref()
            .is_some_and(|st| st.lock().is_ok_and(|g| !g.should_close));
        if reuse_existing
            && let Some(state) = self.toolbar_popover_state.as_ref()
            && let Ok(mut guard) = state.lock()
        {
            guard.expected_seq = expected_seq;
            guard.visible = true;
            guard.is_light = is_light;
            guard.glass_tint = cfg.glass_tint;
            guard.reduce_transparency = cfg.reduce_transparency;
            guard.reduce_motion = cfg.reduce_motion;
            guard.owner_window = self.native_window;
            guard.top_bar_px = top_bar_px;
            guard.no_activate = no_activate;
            guard.needs_scroll = needs_scroll;
            guard.anchor = anchor;
            guard.content = content;
            guard.version = guard.version.wrapping_add(1);
            return;
        }
        if self.toolbar_popover_state.is_some() {
            self.destroy_floating_toolbar_popover();
        }

        let shared = Arc::new(Mutex::new(FloatingToolbarPopoverState {
            version: 1,
            expected_seq,
            visible: true,
            should_close: false,
            is_light,
            glass_tint: cfg.glass_tint,
            reduce_transparency: cfg.reduce_transparency,
            reduce_motion: cfg.reduce_motion,
            owner_window: self.native_window,
            top_bar_px,
            no_activate,
            needs_scroll,
            anchor,
            content,
        }));
        self.toolbar_popover_state = Some(Arc::clone(&shared));
        let tx = Mutex::new(self.floating_tx.clone());
        let on_action: Arc<dyn Fn(FloatingToolbarAction) + Send + Sync> = Arc::new(move |action| {
            if let Ok(guard) = tx.lock() {
                let _ = guard.send(FloatingCommand::Toolbar(action));
            }
        });
        self.popover_window_seq = expected_seq;
        let input = FloatingToolbarPopoverInput {
            popover_seq: Arc::clone(&self.popover_seq),
            seq: expected_seq,
            window_title: self.toolbar_popover_title(),
            state: shared,
            on_action,
        };
        let _ = context.open_window(View::component::<FloatingToolbarPopoverWindow>(input));
    }
    fn sidebar_popup_title(&self) -> String {
        format!("{SIDEBAR_POPUP_TITLE_PREFIX}-{}", self.window_id)
    }

    fn close_floating_sidebar_popup(&mut self) {
        if let Some(state) = self.sidebar_popup_state.take()
            && let Ok(mut guard) = state.lock()
        {
            guard.visible = false;
            guard.should_close = true;
            guard.version = guard.version.wrapping_add(1);
        }
        window::host::close_window_by_title(&self.sidebar_popup_title());
    }

    fn sync_floating_sidebar_popup(&mut self, context: &ComponentContext<Self>) {
        if self.startup_cloaked {
            return;
        }
        if !self.sidebar_visible && self.sidebar_popup_state.is_none() {
            return;
        }
        let cfg = self.services.snapshot_config();
        let active_id = self.tabs.active_tab_id();
        let tabs: Vec<FloatingSidebarTabEntry> = self
            .tabs
            .tabs()
            .iter()
            .map(|t| {
                let grp = t.group_id.and_then(|gid| self.tabs.group_by_id(gid));
                FloatingSidebarTabEntry {
                    id: t.id,
                    title: t.display_title().to_owned(),
                    is_active: t.id == active_id,
                    group_name: grp.map(|g| g.name.clone()),
                    group_rgb: grp.map(|g| g.color.rgb()),
                    favicon_path: t.favicon_path.clone(),
                }
            })
            .collect();
        let groups: Vec<FloatingSidebarGroupEntry> = self
            .tabs
            .groups()
            .iter()
            .map(|g| FloatingSidebarGroupEntry {
                id: g.id,
                name: g.name.clone(),
                rgb: g.color.rgb(),
                collapsed: g.collapsed,
            })
            .collect();
        let mut favorites = vec![FloatingSidebarFavoriteEntry {
            title: "Start Page".to_owned(),
            url: START_PAGE_TOKEN.to_owned(),
            favicon_path: None,
            delete_url: None,
        }];
        for bm in &cfg.bookmarks {
            if bm.url.trim().eq_ignore_ascii_case(START_PAGE_TOKEN) {
                continue;
            }
            let label = if bm.folder == BookmarkFolder::ReadingList {
                format!("Reading List: {}", bm.title)
            } else {
                bm.title.clone()
            };
            favorites.push(FloatingSidebarFavoriteEntry {
                title: label,
                url: bm.url.clone(),
                favicon_path: self.favicon_for_url(&bm.url),
                delete_url: Some(bm.url.clone()),
            });
        }
        let history: Vec<FloatingSidebarHistoryEntry> = self
            .history
            .iter()
            .take(8)
            .map(|(title, url)| FloatingSidebarHistoryEntry {
                title: title.clone(),
                url: url.clone(),
                favicon_path: self.favicon_for_url(url),
            })
            .collect();
        let total_blocked = self.services.ledger.total_blocked();
        let top_chrome_dips = cfg.tab_bar_mode.top_chrome_height();
        let vertical_tabs_mode = cfg.tab_bar_mode == TabBarMode::Vertical;
        let is_private = self.tabs.is_private_window();
        let is_light = cfg.theme.is_light();
        let vault_unlocked = self.services.vault.is_unlocked();

        let reuse_existing = self
            .sidebar_popup_state
            .as_ref()
            .is_some_and(|st| st.lock().is_ok_and(|g| !g.should_close));
        if reuse_existing
            && let Some(state) = self.sidebar_popup_state.as_ref()
            && let Ok(mut guard) = state.lock()
        {
            guard.visible = self.sidebar_visible;
            guard.owner_window = self.native_window;
            guard.top_chrome_dips = top_chrome_dips;
            guard.is_private = is_private;
            guard.is_light = is_light;
            guard.vertical_tabs_mode = vertical_tabs_mode;
            guard.glass_tint = cfg.glass_tint;
            guard.reduce_transparency = cfg.reduce_transparency;
            guard.reduce_motion = cfg.reduce_motion;
            guard.vault_unlocked = vault_unlocked;
            guard.total_blocked = total_blocked;
            guard.tabs = tabs;
            guard.groups = groups;
            guard.favorites = favorites;
            guard.history = history;
            guard.version = guard.version.wrapping_add(1);
            return;
        }

        let shared = Arc::new(Mutex::new(FloatingSidebarState {
            version: 1,
            visible: self.sidebar_visible,
            should_close: false,
            owner_window: self.native_window,
            top_chrome_dips,
            is_private,
            is_light,
            vertical_tabs_mode,
            glass_tint: cfg.glass_tint,
            reduce_transparency: cfg.reduce_transparency,
            reduce_motion: cfg.reduce_motion,
            vault_unlocked,
            total_blocked,
            tabs,
            groups,
            favorites,
            history,
        }));
        self.sidebar_popup_state = Some(Arc::clone(&shared));
        let tx = Mutex::new(self.floating_tx.clone());
        let on_action: Arc<dyn Fn(FloatingSidebarAction) + Send + Sync> = Arc::new(move |action| {
            if let Ok(guard) = tx.lock() {
                let _ = guard.send(FloatingCommand::Sidebar(action));
            }
        });
        let input = FloatingSidebarInput {
            window_title: self.sidebar_popup_title(),
            state: shared,
            on_action,
        };
        let _ = context.open_window(View::component::<FloatingSidebarWindow>(input));
    }
}

impl Drop for ChronosNaviApp {
    fn drop(&mut self) {
        self.close_floating_downloads_popup();
        self.close_floating_suggestions_popup();
        self.close_floating_toolbar_popover();
        self.close_floating_sidebar_popup();
        window::host::destroy_all_secondary_windows();
        self.cef.unregister_window(self.window_id);
        if let Some(hwnd) = self.native_window.take() {
            window::host::release_window(hwnd);
        }
    }
}

impl Component for ChronosNaviApp {
    type Input = AppInput;
    type Message = Message;

    fn create(input: &Self::Input, context: &ComponentContext<Self>) -> Self {
        let (window_id, rx) = input.cef.register_window();
        let events_rx = Arc::new(Mutex::new(rx));
        let cfg = input.services.snapshot_config();
        input.cef.set_download_dir(&cfg.download_dir);
        input.cef.set_color_scheme(cfg.theme.web_color_scheme());

        let initial_tab_id = alloc_tab_id();
        let start_src = if !input.options.start_url.trim().is_empty() && !input.is_private {
            input.options.start_url.as_str()
        } else {
            cfg.home_url.as_str()
        };
        let initial_url = normalize_input_url(start_src, cfg.search_engine);
        let address_draft = display_url_for(&initial_url, cfg.show_full_url, false);

        let (floating_tx, floating_rx_raw) = mpsc::channel();
        let floating_rx = Arc::new(Mutex::new(floating_rx_raw));
        spawn_floating_listener(context, Arc::clone(&floating_rx));

        spawn_listener(
            context,
            Arc::clone(&events_rx),
            input.services.clone(),
            cfg.version,
            input.services.ledger.total_blocked(),
        );

        let initial_history: Vec<(String, String)> = if input.is_private {
            Vec::new()
        } else {
            input
                .services
                .snapshot_history()
                .into_iter()
                .map(|entry| (entry.title, entry.url))
                .collect()
        };

        let mut app = Self {
            window_id,
            options: input.options.clone(),
            tabs: TabManager::new(initial_tab_id, initial_url, input.is_private),
            address_draft,
            address_editing: false,
            sidebar_visible: cfg.tab_bar_mode == TabBarMode::Vertical,
            active_popover: PopoverKind::None,
            tab_overview_search: String::new(),
            thumb_seq: 0,
            downloads: Vec::new(),
            favicon_cache: HashMap::new(),
            favicon_inflight: HashSet::new(),
            history: initial_history,
            remote_suggestions: Vec::new(),
            suggestion_selected: None,
            suggestion_seq: 0,
            suggestion_seq_counter: Arc::new(AtomicU64::new(0)),
            downloads_popup_state: None,
            suggestions_popup_state: None,
            toolbar_popover_state: None,
            sidebar_popup_state: None,
            startup_cloaked: true,
            startup_reveal_ticks: 0,
            startup_fade_anim: 0.0,
            startup_fade_started: None,
            floating_tx,
            floating_rx,
            sidebar_anim: if cfg.tab_bar_mode == TabBarMode::Vertical {
                1.0
            } else {
                0.0
            },
            sidebar_anim_from: if cfg.tab_bar_mode == TabBarMode::Vertical {
                1.0
            } else {
                0.0
            },
            sidebar_anim_started: None,
            sidebar_anim_start_visible: cfg.tab_bar_mode == TabBarMode::Vertical,
            sidebar_transition_phase: None,
            pending_sidebar_visible: None,
            popover_anim: 1.0,
            download_bounce: 0.0,
            popover_anim_started: None,
            popover_opened_at: Instant::now(),
            popover_window_seq: 0,
            popover_seq: Arc::new(AtomicU64::new(0)),
            last_dismissed_popover: None,
            pending_address_focus_ticks: 0,
            overview_phase: None,
            load_bar_progress: 0.0,
            load_bar_opacity: 0.0,
            load_bar_fade_started: None,
            bookmark_title_draft: String::new(),
            bookmark_folder_index: 0,
            viewport_transition: None,
            tab_open_anims: HashMap::new(),
            closing_tab_anim: None,
            nav_press_pulse: None,
            last_is_light: cfg.theme.is_light(),
            last_synced_blocked: input.services.ledger.total_blocked(),
            anim_last_tick: Instant::now(),
            anim_running: false,
            policy_notice: None,
            vault_pw_draft: String::new(),
            vault_setup_hello: true,
            vault_new_user_draft: String::new(),
            vault_new_pass_draft: String::new(),
            vault_error: None,
            share_notice: None,
            vault_hello_busy: false,
            cef: Arc::clone(&input.cef),
            services: input.services.clone(),
            last_config_version: cfg.version,
            last_tab_bar_mode: cfg.tab_bar_mode,
            address_ref: ElementRef::new(),
            viewport_ref: ElementRef::new(),
            native_window: None,
            is_maximized: false,
            window_size: WindowSize {
                width: 1440.0,
                height: 900.0,
            },
            viewport_size_dips: None,
            viewport_scale: 1.0,
            has_rasterization_scale: false,
            events_rx,
            composition: Arc::new(Mutex::new(None)),
            devtools_pending: input.options.dev_tools && !input.is_private,
            pending_cef_resync: None,
            tab_chrome_tints: HashMap::new(),
            chrome_tint_current: start_page_wallpaper_top_rgb(&cfg, input.is_private)
                .map(|(r, g, b)| (f64::from(r), f64::from(g), f64::from(b))),
            chrome_tint_from: None,
            chrome_tint_target: start_page_wallpaper_top_rgb(&cfg, input.is_private)
                .map(|(r, g, b)| (f64::from(r), f64::from(g), f64::from(b))),
            chrome_tint_started: None,
        };
        for bm in &cfg.bookmarks {
            app.request_favicon(&bm.url, context);
        }
        app
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let cfg = self.services.snapshot_config();
        let backdrop = if cfg.reduce_transparency {
            WindowBackdrop::None
        } else {
            WindowBackdrop::Acrylic
        };
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(backdrop)
                .client_size(1440.0, 900.0)
                .theme(cfg.theme.to_window_theme()),
        );
        context.on_window_size(context.callback(Message::WindowResized));

        let active_tab = self.tabs.active_tab();
        let active_title = active_tab
            .map(crate::tabs::TabRecord::display_title)
            .unwrap_or("Start Page");
        let caption = if self.tabs.is_private_window() {
            format!("{active_title} — Chronos Navi (Private)")
        } else {
            format!("{active_title} — Chronos Navi")
        };
        context.window_title(caption);

        let composition = Arc::clone(&self.composition);
        context.use_effect("composition", (), move || {
            if let Ok(mut guard) = composition.lock()
                && guard.is_none()
            {
                *guard = Some(platform::composition::CompositionContext::new());
            }
            None
        });

        let viewport_ref = self.viewport_ref.clone();
        let sender = context.sender();
        context.use_effect("cef-viewport", (), move || {
            let observation = viewport_ref.observe_composition_host(move |event| match event {
                CompositionHostEvent::Ready {
                    width,
                    height,
                    scale,
                    ..
                }
                | CompositionHostEvent::Metrics {
                    width,
                    height,
                    scale,
                } => {
                    let _ = sender.send(Message::ViewportMetrics {
                        width,
                        height,
                        scale,
                    });
                }
            });
            Some(Box::new(move || drop(observation)))
        });

        let active_url = active_tab
            .map(|t| t.url.as_str())
            .unwrap_or(START_PAGE_TOKEN);
        let site_report = self.services.ledger.report_for_url(active_url);
        let split = self.tabs.split_view();
        let active_id = self.tabs.active_tab_id();

        let compact_tabs: Vec<ui::topbar::CompactTabEntry> =
            if cfg.tab_bar_mode == TabBarMode::Compact {
                self.tabs
                    .tabs()
                    .iter()
                    .map(|tab| {
                        let tid = tab.id;
                        let group_rgb = tab
                            .group_id
                            .and_then(|gid| self.tabs.group_by_id(gid))
                            .map(|g| g.color.rgb());
                        let split_badge = split.and_then(|s| {
                            if s.primary_tab_id == tid {
                                Some("L")
                            } else if s.secondary_tab_id == tid {
                                Some("R")
                            } else {
                                None
                            }
                        });
                        ui::topbar::CompactTabEntry {
                            id: tid,
                            title: tab.display_title().to_owned(),
                            is_active: tid == active_id,
                            is_loading: tab.is_loading,
                            is_private: tab.is_private,
                            split_badge,
                            group_rgb,
                            favicon_path: tab.favicon_path.clone(),
                            width_factor: self.tab_width_factor(tid),
                            on_select: context.message(Message::SelectTab(tid)),
                            on_close: context.message(Message::CloseTab(tid)),
                        }
                    })
                    .collect()
            } else {
                Vec::new()
            };

        let top_bar_model = ui::topbar::TopBarModel {
            url: self.address_draft.clone(),
            security_glyph: security_glyph_for(active_url).to_owned(),
            can_go_back: active_tab.is_some_and(|t| t.can_go_back),
            can_go_forward: active_tab.is_some_and(|t| t.can_go_forward),
            is_loading: active_tab.is_some_and(|t| t.is_loading),
            sidebar_visible: self.sidebar_visible,
            is_private: self.tabs.is_private_window(),
            tab_bar_mode: cfg.tab_bar_mode,
            glass_tint: cfg.glass_tint,
            reduce_transparency: cfg.reduce_transparency,
            show_color_in_compact_tab_bar: cfg.show_color_in_compact_tab_bar,
            always_show_website_titles: cfg.always_show_website_titles,
            toolbar: cfg.toolbar,
            blocked_site_count: site_report.site_blocked,
            split_active: split.is_some(),
            reader_active: active_tab.is_some_and(|t| t.reader_active),
            pip_active: active_tab.is_some_and(|t| t.pip_active),
            vault_unlocked: self.services.vault.is_unlocked(),
            is_maximized: self.is_maximized,
            active_popover: self.active_popover,
            show_full_url: cfg.show_full_url,
            address_editing: self.address_editing,
            has_active_url: !active_url.is_empty() && active_url != START_PAGE_TOKEN,
            is_web_url: active_url.starts_with("http://") || active_url.starts_with("https://"),
            downloads_visible: !self.downloads.is_empty(),
            downloads_active: self
                .downloads
                .iter()
                .any(|d| d.is_in_progress && !d.is_canceled),
            downloads_progress: {
                let active_dls: Vec<&DownloadRecord> = self
                    .downloads
                    .iter()
                    .filter(|d| d.is_in_progress && !d.is_canceled)
                    .collect();
                if active_dls.is_empty() {
                    0.0
                } else {
                    let sum: f64 = active_dls
                        .iter()
                        .map(|d| d.progress_fraction().unwrap_or(0.25))
                        .sum();
                    (sum / (active_dls.len() as f64)).clamp(0.05, 1.0)
                }
            },
            downloads_bounce: self.download_bounce,
            is_light: cfg.theme.is_light(),
            is_start_page: active_url == START_PAGE_TOKEN,
            chrome_tint_rgb: self.active_chrome_tint_rgb(&cfg),
            nav_press_pulse: self.current_nav_pulse(),
            load_progress: self.load_bar_progress,
            load_progress_opacity: self.load_bar_opacity,
        };

        let top_bar = ui::topbar::build_interactive(
            &top_bar_model,
            ui::topbar::TopBarCallbacks {
                address_ref: self.address_ref.clone(),
                on_sidebar: context.message(Message::ToggleSidebar),
                on_create_group: context.message(Message::CreateGroupForActiveTab),
                on_back: context.message(Message::GoBack),
                on_forward: context.message(Message::GoForward),
                on_reload: context.message(Message::Reload),
                on_add_bookmark: context.message(Message::OpenAddBookmark),
                on_privacy_shield: context
                    .message(Message::TogglePopover(PopoverKind::PrivacyReport)),
                on_page_menu: context.message(Message::TogglePopover(PopoverKind::PageMenu)),
                on_address_changed: context.callback(Message::AddressDraftChanged),
                on_begin_address_edit: context.message(Message::BeginAddressEdit),
                on_submit: context.message(Message::SubmitAddress),
                on_downloads: context.message(Message::TogglePopover(PopoverKind::Downloads)),
                on_share: context.message(Message::TogglePopover(PopoverKind::ShareHandoff)),
                on_split_view: context.message(Message::ToggleSplitView),
                on_tab_overview: context.message(Message::TogglePopover(PopoverKind::TabOverview)),
                on_reader_mode: context.message(Message::ToggleReaderMode),
                on_pip: context.message(Message::TogglePip),
                on_vault: context.message(Message::TogglePopover(PopoverKind::VaultQuick)),
                on_new_tab: context.message(Message::NewTab(None)),
                on_menu: context.message(Message::TogglePopover(PopoverKind::ActionsAndCustomize)),
                on_suggest_up: context.message(Message::SuggestUp),
                on_suggest_down: context.message(Message::SuggestDown),
                on_minimize: context.message(Message::WindowMinimize),
                on_maximize_restore: context.message(Message::WindowMaximizeRestore),
                on_close: context.message(Message::WindowClose),
                compact_tabs,
            },
        );

        let group_items: Vec<ui::tabstrip::TabGroupItem> = self
            .tabs
            .groups()
            .iter()
            .map(|g| {
                let gid = g.id;
                let count = self
                    .tabs
                    .tabs()
                    .iter()
                    .filter(|t| t.group_id == Some(gid))
                    .count();
                ui::tabstrip::TabGroupItem {
                    id: gid,
                    name: g.name.clone(),
                    rgb: g.color.rgb(),
                    collapsed: g.collapsed,
                    tab_count: count,
                    on_toggle_collapse: context.message(Message::ToggleGroupCollapsed(gid)),
                    on_cycle_color: context.message(Message::CycleGroupColor(gid)),
                }
            })
            .collect();

        let tab_items: Vec<ui::tabstrip::TabPillItem> = self
            .tabs
            .tabs()
            .iter()
            .filter(|t| {
                if t.id == active_id {
                    return true;
                }
                match t.group_id.and_then(|gid| self.tabs.group_by_id(gid)) {
                    Some(g) => !g.collapsed,
                    None => true,
                }
            })
            .map(|tab| {
                let tid = tab.id;
                let group_rgb = tab
                    .group_id
                    .and_then(|gid| self.tabs.group_by_id(gid))
                    .map(|g| g.color.rgb());
                let split_role = split.and_then(|s| {
                    if s.primary_tab_id == tid {
                        Some("L")
                    } else if s.secondary_tab_id == tid {
                        Some("R")
                    } else {
                        None
                    }
                });
                ui::tabstrip::TabPillItem {
                    id: tid,
                    title: tab.display_title().to_owned(),
                    is_active: tid == active_id,
                    is_loading: tab.is_loading,
                    is_private: tab.is_private,
                    split_role,
                    group_rgb,
                    favicon_path: tab.favicon_path.clone(),
                    width_factor: self.tab_width_factor(tid),
                    on_select: context.message(Message::SelectTab(tid)),
                    on_open_in_split: context.message(Message::OpenTabInSplitView(tid)),
                    on_close: context.message(Message::CloseTab(tid)),
                }
            })
            .collect();

        let tab_strip = ui::tabstrip::build_interactive(
            &ui::tabstrip::TabStripModel {
                active_title: active_title.to_owned(),
                is_loading: active_tab.is_some_and(|t| t.is_loading),
                tab_count: self.tabs.tabs().len(),
                mode: cfg.tab_bar_mode,
                glass_tint: cfg.glass_tint,
                is_private: self.tabs.is_private_window(),
                is_light: cfg.theme.is_light(),
                split_active: split.is_some(),
                groups: group_items,
                tabs: tab_items,
            },
            ui::tabstrip::TabStripCallbacks {
                on_new_tab: context.message(Message::NewTab(None)),
                on_new_group: context.message(Message::CreateGroupForActiveTab),
                on_swap_split: context.message(Message::SwapSplitPanes),
            },
        );

        let sidebar_view = View::empty();
        let popover_view = self.build_active_popover(active_url, &site_report, &cfg, context);

        let any_connected = active_tab.is_some_and(|t| t.cef_window.is_some());
        let viewport_placeholder = if any_connected {
            View::empty()
        } else {
            viewport::placeholder_view(cfg.theme.is_light())
        };

        let transition_overlay: View = if let Some(tr) = &self.viewport_transition {
            let elapsed_ms = tr.started.elapsed().as_secs_f64() * 1000.0;
            let raw = (elapsed_ms / (tr.duration_ms.max(1) as f64)).clamp(0.0, 1.0);
            let (vw, vh) = self.viewport_size_dips.unwrap_or((
                self.window_size.width,
                (self.window_size.height - cfg.tab_bar_mode.top_chrome_height()).max(240.0),
            ));
            ui::popovers::build_viewport_transition_overlay(
                &ui::popovers::ViewportTransitionModel {
                    kind: tr.kind,
                    progress: safari_ease_out(raw),
                    is_light: cfg.theme.is_light(),
                    viewport_width_dips: vw,
                    viewport_height_dips: vh,
                    snapshot_path: tr.snapshot_path.clone(),
                },
            )
        } else {
            View::empty()
        };

        // Sidebar floats in its own Liquid Glass overlay window so main_pane and
        // tab_strip never shift or trigger CEF resize lag.
        let sidebar_offset = 0.0_f64;

        let top_bar_wrap = Border::new()
            .grid_row(0)
            .grid_column(0)
            .margin(Thickness::new(0.0, 0.0, 0.0, 0.0))
            .content(top_bar);
        let tab_strip_wrap: View = if cfg.tab_bar_mode == TabBarMode::Separate {
            Border::new()
                .grid_row(1)
                .grid_column(0)
                .margin(Thickness::new(sidebar_offset, 0.0, 0.0, 0.0))
                .content(tab_strip)
                .into()
        } else {
            View::empty()
        };

        let full_bleed_transition = Border::new()
            .grid_row(2)
            .grid_column(0)
            .horizontal_alignment(windows_reactor::HorizontalAlignment::Stretch)
            .vertical_alignment(windows_reactor::VerticalAlignment::Stretch)
            .content(transition_overlay);

        let main_pane = Grid::new()
            .element_ref(&self.viewport_ref)
            .grid_row(2)
            .grid_column(0)
            .margin(Thickness::new(sidebar_offset, 0.0, 0.0, 0.0))
            .children((viewport_placeholder, popover_view));

        let row0_h = cfg.tab_bar_mode.top_bar_height();
        let row1_h = cfg.tab_bar_mode.tab_strip_height();

        let start_page_backdrop: View = if active_url == START_PAGE_TOKEN
            && !self.tabs.is_private_window()
            && cfg.show_start_page_background
        {
            if let Some((r, g, b)) = start_page_wallpaper_top_rgb(&cfg, false) {
                Border::new()
                    .grid_row(0)
                    .grid_row_span(3)
                    .grid_column(0)
                    .background(Brush::from(Color::argb(0x3E, r, g, b)))
                    .into()
            } else {
                View::empty()
            }
        } else {
            View::empty()
        };

        let root_bg = Color::argb(0x00, 0x00, 0x00, 0x00);
        let shell = Grid::new()
            .columns([GridLength::Star(1.0)])
            .rows([
                GridLength::Pixel(row0_h),
                GridLength::Pixel(row1_h),
                GridLength::Star(1.0),
            ])
            .children((
                start_page_backdrop,
                top_bar_wrap,
                tab_strip_wrap,
                main_pane,
                full_bleed_transition,
                sidebar_view,
            ));
        let root_opacity = if self.startup_cloaked {
            1.0
        } else {
            self.startup_fade_anim.clamp(0.0, 1.0)
        };
        Border::new()
            .background(Brush::from(root_bg))
            .opacity(root_opacity)
            .content(shell)
            .into()
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::AddressDraftChanged(text) => {
                if text == self.address_draft {
                    return;
                }
                self.address_draft = text.clone();
                self.address_editing = true;
                self.suggestion_selected = None;
                if text.trim().is_empty() {
                    self.remote_suggestions.clear();
                    if self.active_popover == PopoverKind::SearchSuggestions {
                        self.set_popover(PopoverKind::None, context);
                    }
                } else {
                    if self.active_popover != PopoverKind::SearchSuggestions {
                        self.set_popover(PopoverKind::SearchSuggestions, context);
                    } else {
                        self.sync_floating_suggestions_popup(context);
                    }
                    self.request_search_suggestions(&text, context);
                }
            }
            Message::BeginAddressEdit => {
                let active_id = self.tabs.active_tab_id();
                self.cef.set_focus(active_id, false);
                if let Some(parent) = self.native_window {
                    window::host::focus_winui_host(parent);
                }
                self.address_editing = true;
                self.pending_address_focus_ticks = 3;
                self.suggestion_selected = None;
                self.sync_address_from_active();
                let _ = self.address_ref.request_focus();
                self.ensure_animation_loop(context);
                if !self.address_draft.trim().is_empty() {
                    self.set_popover(PopoverKind::SearchSuggestions, context);
                    let q = self.address_draft.clone();
                    self.request_search_suggestions(&q, context);
                }
            }
            Message::SubmitAddress => {
                let cfg = self.services.snapshot_config();
                if self.active_popover == PopoverKind::SearchSuggestions
                    && let Some(sel) = self.suggestion_selected
                {
                    let items = self.build_suggestion_items(&cfg);
                    if let Some((_, _, _, _, target)) = items.get(sel).cloned() {
                        self.suggestion_selected = None;
                        self.address_editing = false;
                        match target {
                            SuggestionTarget::Navigate(u) => {
                                self.set_popover(PopoverKind::None, context);
                                let id = self.tabs.active_tab_id();
                                self.navigate_tab(id, &u, context);
                            }
                            SuggestionTarget::SwitchTab(tid) => {
                                self.tabs.switch_to(tid);
                                self.sync_address_from_active();
                                self.set_popover(PopoverKind::None, context);
                                self.pending_cef_resync = Some(Instant::now());
                                self.ensure_animation_loop(context);
                                self.sync_viewports(context);
                            }
                        }
                        return;
                    }
                }
                let draft = self.address_draft.clone();
                let id = self.tabs.active_tab_id();
                self.address_editing = false;
                self.suggestion_selected = None;
                self.navigate_tab(id, &draft, context);
            }
            Message::NavigateActive(target) => {
                let id = self.tabs.active_tab_id();
                self.navigate_tab(id, &target, context);
            }
            Message::NewTab(url) => {
                if self.active_popover != PopoverKind::None {
                    self.set_popover(PopoverKind::None, context);
                }
                self.nav_press_pulse = Some((13, Instant::now()));
                self.open_new_tab(url.as_deref(), context);
                self.snap_chrome_tint();
            }
            Message::DuplicateActiveTab => {
                let cur = self.tabs.active_tab().map(|t| t.url.clone());
                self.open_new_tab(cur.as_deref(), context);
            }
            Message::CloseTab(id) => self.close_tab_by_id(id, context),
            Message::SelectTab(id) => {
                if self.active_popover == PopoverKind::TabOverview {
                    self.begin_close_tab_overview(Some(id), context);
                    return;
                }
                let prev_active = self.tabs.active_tab_id();
                let target_is_start = self
                    .tabs
                    .tab_by_id(id)
                    .is_some_and(|t| t.url.is_empty() || t.url == START_PAGE_TOKEN);
                let prev_snap = if prev_active != id {
                    self.capture_visible_tab_thumbnails();
                    if target_is_start {
                        // Let sync_viewports show the Start Page CEF HWND before hiding the
                        // previous tab so switching to Start Page never flashes a dark void.
                        None
                    } else {
                        self.capture_transition_snapshot(prev_active)
                    }
                } else {
                    None
                };
                let switched = self.tabs.switch_to(id);
                if switched {
                    self.active_popover = PopoverKind::None;
                    self.tab_overview_search.clear();
                    self.address_editing = false;
                    self.sync_address_from_active();
                    self.snap_chrome_tint();
                    if prev_snap.is_some() {
                        self.start_viewport_transition(
                            ui::popovers::ViewportTransitionKind::TabSwitch,
                            150,
                            prev_snap,
                            true,
                            context,
                        );
                    } else {
                        self.sync_viewports(context);
                    }
                }
            }
            Message::CreateGroupForActiveTab => {
                if self.active_popover != PopoverKind::None {
                    self.set_popover(PopoverKind::None, context);
                }
                let active_id = self.tabs.active_tab_id();
                let existing = self.tabs.active_tab().and_then(|t| t.group_id);
                if let Some(gid) = existing {
                    self.tabs.assign_to_group(active_id, None);
                    let _ = gid;
                } else {
                    let count = self.tabs.groups().len();
                    let color = match count % 4 {
                        0 => TabGroupColor::Blue,
                        1 => TabGroupColor::Purple,
                        2 => TabGroupColor::Green,
                        _ => TabGroupColor::Orange,
                    };
                    self.tabs
                        .create_group(format!("Group {}", count + 1), color, active_id);
                }
            }
            Message::ToggleGroupCollapsed(gid) => self.tabs.toggle_group_collapsed(gid),
            Message::CycleGroupColor(gid) => self.tabs.cycle_group_color(gid),
            Message::ToggleSplitView => {
                if self.active_popover != PopoverKind::None {
                    self.set_popover(PopoverKind::None, context);
                }
                self.nav_press_pulse = Some((10, Instant::now()));
                self.ensure_animation_loop(context);
                self.toggle_split_view(context);
            }
            Message::OpenTabInSplitView(tid) => {
                let cfg = self.services.snapshot_config();
                let default_url = normalize_input_url(&cfg.home_url, cfg.search_engine);
                let next_id = alloc_tab_id();
                self.tabs.open_tab_in_split_view(tid, next_id, &default_url);
                self.set_popover(PopoverKind::None, context);
            }
            Message::SwapSplitPanes => {
                self.tabs.swap_split_panes();
                self.sync_viewports(context);
            }
            Message::ToggleReaderMode => {
                if self.active_popover != PopoverKind::None {
                    self.set_popover(PopoverKind::None, context);
                }
                self.toggle_reader_mode();
            }
            Message::ZoomIn => {
                let id = self.tabs.active_tab_id();
                if let Some(tab) = self.tabs.tab_by_id_mut(id) {
                    tab.zoom_percent = (tab.zoom_percent + 15).min(300);
                    let pct = tab.zoom_percent;
                    self.cef.set_zoom_percent(id, pct);
                }
            }
            Message::ZoomOut => {
                let id = self.tabs.active_tab_id();
                if let Some(tab) = self.tabs.tab_by_id_mut(id) {
                    tab.zoom_percent = tab.zoom_percent.saturating_sub(15).max(50);
                    let pct = tab.zoom_percent;
                    self.cef.set_zoom_percent(id, pct);
                }
            }
            Message::ZoomReset => {
                let id = self.tabs.active_tab_id();
                if let Some(tab) = self.tabs.tab_by_id_mut(id) {
                    tab.zoom_percent = 100;
                    self.cef.set_zoom_percent(id, 100);
                }
            }
            Message::ToggleDistractionZapper => {
                let id = self.tabs.active_tab_id();
                if let Some(tab) = self.tabs.tab_by_id_mut(id) {
                    tab.zapper_active = !tab.zapper_active;
                    let active = tab.zapper_active;
                    self.cef.set_distraction_zapper(id, active);
                }
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
            }
            Message::RestoreHiddenItems => {
                let id = self.tabs.active_tab_id();
                if let Some(tab) = self.tabs.tab_by_id_mut(id) {
                    tab.zapper_active = false;
                }
                self.cef.set_distraction_zapper(id, false);
                self.cef.restore_hidden_items(id);
            }
            Message::TranslateActivePage => {
                let active_id = self.tabs.active_tab_id();
                let cfg = self.services.snapshot_config();
                self.cef.translate_page(
                    active_id,
                    &cfg.translation_endpoint,
                    cfg.translation_target_lang.iso_code(),
                );
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
            }
            Message::FindOnPage => {
                let active_id = self.tabs.active_tab_id();
                self.cef.open_find_on_page(active_id);
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
            }
            Message::OpenHistoryPanel | Message::OpenBookmarksPanel => {
                self.set_sidebar_visible(true, context);
                self.set_popover(PopoverKind::None, context);
            }
            Message::OpenDownloadsFolder => {
                self.set_popover(PopoverKind::Downloads, context);
            }
            Message::AutofillPaymentCard {
                cardholder,
                number,
                exp_month,
                exp_year,
                cvc,
            } => {
                let active_id = self.tabs.active_tab_id();
                self.cef.autofill_payment_card(
                    active_id,
                    &cardholder,
                    &number,
                    &exp_month,
                    &exp_year,
                    &cvc,
                );
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
            }
            Message::ShareNative => {
                let (title, url) = self
                    .tabs
                    .active_tab()
                    .map(|t| (t.display_title().to_owned(), t.url.clone()))
                    .unwrap_or_default();
                let clean_url = if url == START_PAGE_TOKEN {
                    String::new()
                } else {
                    url
                };
                self.share_notice = Some(window::host::trigger_windows_share(&clean_url, &title));
            }
            Message::ShareCopyLink => {
                let url = self
                    .tabs
                    .active_tab()
                    .map(|t| t.url.clone())
                    .unwrap_or_default();
                if url.is_empty() || url == START_PAGE_TOKEN {
                    self.share_notice = Some("Open a website first to copy its link.".to_owned());
                } else if window::host::copy_text_to_clipboard(&url) {
                    self.share_notice = Some("Copied page link to Windows clipboard.".to_owned());
                }
            }
            Message::ShareSaveShortcut => {
                let cfg = self.services.snapshot_config();
                let (title, url) = self
                    .tabs
                    .active_tab()
                    .map(|t| (t.display_title().to_owned(), t.url.clone()))
                    .unwrap_or_default();
                let clean_url = if url == START_PAGE_TOKEN {
                    String::new()
                } else {
                    url
                };
                match window::host::save_url_shortcut(
                    std::path::Path::new(&cfg.download_dir),
                    &title,
                    &clean_url,
                ) {
                    Ok(path) => {
                        self.share_notice = Some(format!("Saved shortcut to {}", path.display()));
                    }
                    Err(err) => {
                        self.share_notice = Some(err);
                    }
                }
            }
            Message::OpenAddBookmark => {
                self.open_add_bookmark(context);
            }
            Message::AddToReadingList => {
                let (title, url) = self
                    .tabs
                    .active_tab()
                    .map(|t| (t.display_title().to_owned(), t.url.clone()))
                    .unwrap_or_default();
                if url.is_empty() || url == START_PAGE_TOKEN {
                    self.share_notice =
                        Some("Open a website first to add it to Reading List.".to_owned());
                } else {
                    self.services
                        .add_bookmark(title, url.clone(), BookmarkFolder::ReadingList);
                    self.request_favicon(&url, context);
                    self.share_notice = Some("Added to Reading List.".to_owned());
                }
                self.sync_floating_toolbar_popover(context);
            }
            Message::BookmarkTitleChanged(title) => {
                self.bookmark_title_draft = title;
            }
            Message::BookmarkFolderChanged(idx) => {
                self.bookmark_folder_index = idx.min(2);
            }
            Message::BookmarkConfirm(live_title) => {
                let (fallback_title, url) = self
                    .tabs
                    .active_tab()
                    .map(|t| (t.display_title().to_owned(), t.url.clone()))
                    .unwrap_or_default();
                if !url.is_empty() && url != START_PAGE_TOKEN {
                    let trimmed = live_title.trim();
                    let title = if trimmed.is_empty() {
                        fallback_title
                    } else {
                        trimmed.to_owned()
                    };
                    self.bookmark_title_draft = title.clone();
                    let folder = BookmarkFolder::from_index(self.bookmark_folder_index);
                    self.services.add_bookmark(title, url.clone(), folder);
                    self.request_favicon(&url, context);
                    self.reload_start_page_if_active();
                }
                self.set_popover(PopoverKind::None, context);
            }
            Message::DeleteBookmark(url) => {
                self.services.remove_bookmark(&url);
                self.reload_start_page_if_active();
            }
            Message::ToggleStartFavorites(enabled) => {
                let _ = self.services.update_config(|cfg| {
                    cfg.show_favorites_on_start = enabled;
                });
                self.reload_start_page_if_active();
            }
            Message::ToggleStartSuggestions(enabled) => {
                let _ = self.services.update_config(|cfg| {
                    cfg.show_suggestions_on_start = enabled;
                });
                self.reload_start_page_if_active();
            }
            Message::ToggleStartPrivacy(enabled) => {
                let _ = self.services.update_config(|cfg| {
                    cfg.show_privacy_on_start = enabled;
                });
                self.reload_start_page_if_active();
            }
            Message::ToggleStartReadingList(enabled) => {
                let _ = self.services.update_config(|cfg| {
                    cfg.show_reading_list_on_start = enabled;
                });
                self.reload_start_page_if_active();
            }
            Message::ToggleStartRecentlyClosed(enabled) => {
                let _ = self.services.update_config(|cfg| {
                    cfg.show_recently_closed_on_start = enabled;
                });
                self.reload_start_page_if_active();
            }
            Message::ToggleStartBackground(enabled) => {
                let _ = self.services.update_config(|cfg| {
                    cfg.show_start_page_background = enabled;
                });
                self.reload_start_page_if_active();
                self.refresh_chrome_tint(context);
                self.sync_floating_toolbar_popover(context);
            }
            Message::SelectStartBackground(bg) => {
                let _ = self.services.update_config(|cfg| {
                    cfg.show_start_page_background = true;
                    cfg.start_page_background = bg;
                });
                self.reload_start_page_if_active();
                self.refresh_chrome_tint(context);
                self.sync_floating_toolbar_popover(context);
            }
            Message::TogglePip => {
                if self.active_popover != PopoverKind::None {
                    self.set_popover(PopoverKind::None, context);
                }
                let id = self.tabs.active_tab_id();
                if let Some(tab) = self.tabs.tab_by_id_mut(id) {
                    tab.pip_active = !tab.pip_active;
                }
                self.cef.toggle_picture_in_picture(id);
            }
            Message::GoBack => {
                if self.active_popover != PopoverKind::None {
                    self.set_popover(PopoverKind::None, context);
                }
                let id = self.tabs.active_tab_id();
                self.nav_press_pulse = Some((1, Instant::now()));
                let snap = if self.tabs.active_tab().is_some_and(|t| t.can_go_back) {
                    self.capture_transition_snapshot(id)
                } else {
                    None
                };
                self.cef.go_back(id);
                if snap.is_some() {
                    self.start_viewport_transition(
                        ui::popovers::ViewportTransitionKind::BackSlide,
                        220,
                        snap,
                        true,
                        context,
                    );
                } else {
                    self.ensure_animation_loop(context);
                }
            }
            Message::GoForward => {
                if self.active_popover != PopoverKind::None {
                    self.set_popover(PopoverKind::None, context);
                }
                let id = self.tabs.active_tab_id();
                self.nav_press_pulse = Some((2, Instant::now()));
                let snap = if self.tabs.active_tab().is_some_and(|t| t.can_go_forward) {
                    self.capture_transition_snapshot(id)
                } else {
                    None
                };
                self.cef.go_forward(id);
                if snap.is_some() {
                    self.start_viewport_transition(
                        ui::popovers::ViewportTransitionKind::ForwardSlide,
                        220,
                        snap,
                        true,
                        context,
                    );
                } else {
                    self.ensure_animation_loop(context);
                }
            }
            Message::Reload => {
                if self.active_popover != PopoverKind::None {
                    self.set_popover(PopoverKind::None, context);
                }
                let id = self.tabs.active_tab_id();
                self.nav_press_pulse = Some((3, Instant::now()));
                let loading = self.tabs.active_tab().is_some_and(|t| t.is_loading);
                self.cef.reload_or_stop(id, loading);
                self.ensure_animation_loop(context);
            }
            Message::ToggleSidebar => {
                if self.active_popover != PopoverKind::None {
                    self.set_popover(PopoverKind::None, context);
                }
                let next = !self.sidebar_visible;
                if next {
                    for fav_url in [
                        "https://duckduckgo.com",
                        "https://www.youtube.com",
                        "https://github.com",
                    ] {
                        self.request_favicon(fav_url, context);
                    }
                }
                self.set_sidebar_visible(next, context);
                self.sync_start_page_privacy_counts();
            }
            Message::TogglePopover(kind) => {
                self.vault_error = None;
                let pulse_id = match kind {
                    PopoverKind::PrivacyReport => 6,
                    PopoverKind::VaultQuick => 11,
                    PopoverKind::ShareHandoff => 12,
                    PopoverKind::TabOverview => 14,
                    PopoverKind::ActionsAndCustomize => 15,
                    _ => 0,
                };
                if pulse_id != 0 {
                    self.nav_press_pulse = Some((pulse_id, Instant::now()));
                    self.ensure_animation_loop(context);
                }
                if self.active_popover == PopoverKind::None
                    && let Some((last_kind, at)) = self.last_dismissed_popover
                    && last_kind == kind
                    && at.elapsed() < Duration::from_millis(180)
                {
                    self.last_dismissed_popover = None;
                    return;
                }
                self.last_dismissed_popover = None;
                let next = if self.active_popover == kind {
                    PopoverKind::None
                } else {
                    kind
                };
                window::host::log_perf_event(&format!("t_click kind={kind:?} next={next:?}"));
                if matches!(next, PopoverKind::AddBookmark | PopoverKind::VaultQuick) {
                    self.cef.set_focus(self.tabs.active_tab_id(), false);
                } else if next != PopoverKind::None
                    && let Some(win) = self.native_window
                {
                    window::host::set_foreground_window(win);
                }
                self.set_popover(next, context);
            }
            Message::TabOverviewSearchChanged(query) => {
                self.tab_overview_search = query;
            }
            Message::SuggestUp => {
                if self.active_popover == PopoverKind::SearchSuggestions {
                    let cfg = self.services.snapshot_config();
                    let count = self.build_suggestion_items(&cfg).len();
                    if count > 0 {
                        self.suggestion_selected = Some(match self.suggestion_selected {
                            Some(0) | None => count - 1,
                            Some(i) => i - 1,
                        });
                        self.sync_floating_suggestions_popup(context);
                    }
                }
            }
            Message::SuggestDown => {
                if self.active_popover == PopoverKind::SearchSuggestions {
                    let cfg = self.services.snapshot_config();
                    let count = self.build_suggestion_items(&cfg).len();
                    if count > 0 {
                        self.suggestion_selected = Some(match self.suggestion_selected {
                            Some(i) if i + 1 < count => i + 1,
                            _ => 0,
                        });
                        self.sync_floating_suggestions_popup(context);
                    }
                }
            }
            Message::ActivateSuggestion(target) => {
                self.address_editing = false;
                self.suggestion_selected = None;
                match target {
                    SuggestionTarget::Navigate(u) => {
                        self.set_popover(PopoverKind::None, context);
                        let id = self.tabs.active_tab_id();
                        self.navigate_tab(id, &u, context);
                    }
                    SuggestionTarget::SwitchTab(tid) => {
                        self.tabs.switch_to(tid);
                        self.sync_address_from_active();
                        self.set_popover(PopoverKind::None, context);
                        self.pending_cef_resync = Some(Instant::now());
                        self.ensure_animation_loop(context);
                        self.sync_viewports(context);
                    }
                }
            }
            Message::SuggestionsFetched { seq, items } => {
                if seq == self.suggestion_seq {
                    self.remote_suggestions = items;
                    if self.active_popover == PopoverKind::SearchSuggestions {
                        self.sync_floating_suggestions_popup(context);
                    }
                }
            }
            Message::FaviconLoaded { host, path } => {
                self.favicon_inflight.remove(&host);
                if !path.as_os_str().is_empty() && path.is_file() {
                    self.favicon_cache.insert(host.clone(), path.clone());
                    self.attach_favicon_to_matching_tabs(&host, &path);
                    let cfg = self.services.snapshot_config();
                    if cfg
                        .bookmarks
                        .iter()
                        .any(|bm| extract_clean_domain(&bm.url) == host)
                    {
                        self.reload_start_page_if_active();
                    }
                }
            }
            Message::DownloadPauseResume(id) => {
                if let Some(rec) = self.downloads.iter_mut().find(|d| d.id == id) {
                    if rec.is_paused {
                        rec.is_paused = false;
                        self.cef.control_download(id, DownloadControl::Resume);
                    } else {
                        rec.is_paused = true;
                        self.cef.control_download(id, DownloadControl::Pause);
                    }
                }
                self.sync_floating_downloads_popup(context);
            }
            Message::DownloadCancel(id) => {
                if let Some(rec) = self.downloads.iter_mut().find(|d| d.id == id) {
                    rec.is_canceled = true;
                    rec.is_in_progress = false;
                }
                self.cef.control_download(id, DownloadControl::Cancel);
                self.sync_floating_downloads_popup(context);
            }
            Message::DownloadReveal(path) => {
                window::host::reveal_in_file_explorer(&path);
            }
            Message::DownloadClearCompleted => {
                self.downloads
                    .retain(|d| d.is_in_progress && !d.is_canceled);
                if self.downloads.is_empty() && self.active_popover == PopoverKind::Downloads {
                    self.set_popover(PopoverKind::None, context);
                } else {
                    self.sync_floating_downloads_popup(context);
                }
            }
            Message::AnimTick => {
                let now = Instant::now();
                let dt = now
                    .duration_since(self.anim_last_tick)
                    .as_secs_f64()
                    .clamp(0.008, 0.05);
                self.anim_last_tick = now;

                let mut need_viewport_sync = false;

                // 3-phase frame-synced sidebar snapshot handoff (zero flash, zero per-frame CEF resize):
                // PendingPaint (1 frame) -> Animating (200ms) -> PendingCleanup (1 frame).
                if let Some(SidebarTransitionPhase::PendingPaint(started)) =
                    self.sidebar_transition_phase
                    && started.elapsed() >= Duration::from_millis(16)
                {
                    if let Some(target_vis) = self.pending_sidebar_visible.take() {
                        self.sidebar_visible = target_vis;
                    }
                    self.sidebar_anim_from = self.sidebar_anim;
                    self.sidebar_anim_started = Some(Instant::now());
                    self.sidebar_transition_phase = Some(SidebarTransitionPhase::Animating);
                    need_viewport_sync = true;
                }

                if self.startup_cloaked
                    && let Some(win) = self.native_window
                {
                    self.startup_reveal_ticks = self.startup_reveal_ticks.saturating_add(1);
                    if self.startup_reveal_ticks >= 2 {
                        self.startup_cloaked = false;
                        let reduce_motion = self.services.snapshot_config().reduce_motion;
                        if reduce_motion {
                            self.startup_fade_anim = 1.0;
                            self.startup_fade_started = None;
                        } else {
                            self.startup_fade_anim = 0.05;
                            self.startup_fade_started = Some(Instant::now());
                        }
                        window::host::set_window_cloaked(win, false);
                        if self.sidebar_visible {
                            self.sync_floating_sidebar_popup(context);
                        }
                    }
                } else if let Some(started) = self.startup_fade_started {
                    let reduce_motion = self.services.snapshot_config().reduce_motion;
                    let elapsed = started.elapsed().as_secs_f64();
                    let dur = 0.160_f64;
                    self.startup_fade_anim =
                        ui::motion::ease_crossfade(elapsed, dur, reduce_motion);
                    if elapsed >= dur || reduce_motion {
                        self.startup_fade_anim = 1.0;
                        self.startup_fade_started = None;
                    }
                }

                let target_sidebar = if self.sidebar_visible { 1.0 } else { 0.0 };
                let prev_sidebar = self.sidebar_anim;
                if let Some(started) = self.sidebar_anim_started {
                    let elapsed = started.elapsed().as_secs_f64();
                    let reduce_motion = self.services.snapshot_config().reduce_motion;
                    let eased = ui::motion::spring_fluid(elapsed, reduce_motion);
                    self.sidebar_anim =
                        self.sidebar_anim_from + (target_sidebar - self.sidebar_anim_from) * eased;
                    if reduce_motion || elapsed >= ui::motion::SPRING_FLUID_DURATION_SECS {
                        self.sidebar_anim = target_sidebar;
                        self.sidebar_anim_from = target_sidebar;
                        self.sidebar_anim_started = None;
                        need_viewport_sync = true;
                    }
                } else {
                    self.sidebar_anim = target_sidebar;
                }

                if self.sidebar_transition_phase == Some(SidebarTransitionPhase::Animating)
                    && self.sidebar_anim_started.is_none()
                {
                    self.sidebar_transition_phase =
                        Some(SidebarTransitionPhase::PendingCleanup(Instant::now()));
                    need_viewport_sync = true;
                } else if let Some(SidebarTransitionPhase::PendingCleanup(started)) =
                    self.sidebar_transition_phase
                    && started.elapsed() >= Duration::from_millis(48)
                {
                    self.sidebar_transition_phase = None;
                    if let Some(done) = self.viewport_transition.take()
                        && done.cleanup_snapshot
                        && let Some(old) = done.snapshot_path
                    {
                        let _ = std::fs::remove_file(old);
                    }
                }

                // Tab Overview 140ms clean opacity fade with 180ms fallback guard.
                match self.overview_phase.clone() {
                    Some(OverviewTransitionPhase::EnteringPendingPaint {
                        started,
                        snapshot_path,
                        cleanup_snapshot,
                        card_index,
                    }) => {
                        if started.elapsed() >= Duration::from_millis(16) {
                            self.overview_phase = Some(OverviewTransitionPhase::Entering {
                                started: Instant::now(),
                                snapshot_path,
                                cleanup_snapshot,
                                card_index,
                            });
                            need_viewport_sync = true;
                        }
                    }
                    Some(OverviewTransitionPhase::Entering {
                        started,
                        snapshot_path,
                        cleanup_snapshot,
                        ..
                    }) => {
                        let reduce_motion = self.services.snapshot_config().reduce_motion;
                        let elapsed = started.elapsed();
                        let grid_dur = if reduce_motion { 0.10 } else { 0.20 };
                        self.popover_anim = (elapsed.as_secs_f64() / grid_dur).clamp(0.0, 1.0);
                        let dur = ui::motion::effective_duration(
                            ui::motion::TAB_OVERVIEW_HERO_MS,
                            reduce_motion,
                        );
                        if elapsed >= dur {
                            self.popover_anim = 1.0;
                            self.overview_phase = None;
                            if cleanup_snapshot && let Some(old) = snapshot_path {
                                let _ = std::fs::remove_file(old);
                            }
                        }
                    }
                    Some(OverviewTransitionPhase::Exiting {
                        started,
                        target_tab,
                        snapshot_path,
                        cleanup_snapshot,
                        ..
                    }) => {
                        let reduce_motion = self.services.snapshot_config().reduce_motion;
                        let elapsed = started.elapsed();
                        let fade_dur = if reduce_motion { 0.08 } else { 0.14 };
                        self.popover_anim =
                            (1.0 - (elapsed.as_secs_f64() / fade_dur)).clamp(0.0, 1.0);
                        let dur = ui::motion::effective_duration(
                            ui::motion::TAB_OVERVIEW_HERO_MS,
                            reduce_motion,
                        );
                        if elapsed >= dur {
                            if let Some(tid) = target_tab {
                                self.tabs.switch_to(tid);
                                self.address_editing = false;
                                self.sync_address_from_active();
                            }
                            self.popover_anim = 0.0;
                            // Reveal ONLY the selected tab's CEF HWND now that Hero zoom-in finished.
                            self.overview_phase =
                                Some(OverviewTransitionPhase::ExitingPendingCleanup {
                                    started: Instant::now(),
                                    snapshot_path,
                                    cleanup_snapshot,
                                });
                            need_viewport_sync = true;
                        }
                    }
                    Some(OverviewTransitionPhase::ExitingPendingCleanup {
                        started,
                        snapshot_path,
                        cleanup_snapshot,
                    }) => {
                        if started.elapsed() >= Duration::from_millis(32) {
                            self.overview_phase = None;
                            self.active_popover = PopoverKind::None;
                            self.tab_overview_search.clear();
                            self.popover_anim = 1.0;
                            if cleanup_snapshot && let Some(old) = snapshot_path {
                                let _ = std::fs::remove_file(old);
                            }
                            need_viewport_sync = true;
                        }
                    }
                    None => {
                        if self.active_popover != PopoverKind::None && self.popover_anim < 1.0 {
                            let t = self
                                .popover_anim_started
                                .map(|s| (s.elapsed().as_secs_f64() / 0.16).clamp(0.0, 1.0))
                                .unwrap_or(1.0);
                            self.popover_anim = safari_hero_ease(t);
                            if t >= 1.0 {
                                self.popover_anim = 1.0;
                                self.popover_anim_started = None;
                            }
                        }
                    }
                }

                // Smooth 220ms toolbar chrome tint crossfade.
                if let Some(started) = self.chrome_tint_started {
                    let t = (started.elapsed().as_secs_f64() / 0.22).clamp(0.0, 1.0);
                    let eased = safari_hero_ease(t);
                    match (self.chrome_tint_from, self.chrome_tint_target) {
                        (Some((fr, fg, fb)), Some((tr, tg, tb))) => {
                            self.chrome_tint_current = Some((
                                fr + (tr - fr) * eased,
                                fg + (tg - fg) * eased,
                                fb + (tb - fb) * eased,
                            ));
                        }
                        (None, Some((tr, tg, tb))) => {
                            let base = if self.last_is_light {
                                (245.0, 245.0, 247.0)
                            } else {
                                (22.0, 24.0, 31.0)
                            };
                            self.chrome_tint_current = Some((
                                base.0 + (tr - base.0) * eased,
                                base.1 + (tg - base.1) * eased,
                                base.2 + (tb - base.2) * eased,
                            ));
                        }
                        (Some((fr, fg, fb)), None) => {
                            if t >= 1.0 {
                                self.chrome_tint_current = None;
                            } else {
                                let base = if self.last_is_light {
                                    (245.0, 245.0, 247.0)
                                } else {
                                    (22.0, 24.0, 31.0)
                                };
                                self.chrome_tint_current = Some((
                                    fr + (base.0 - fr) * eased,
                                    fg + (base.1 - fg) * eased,
                                    fb + (base.2 - fb) * eased,
                                ));
                            }
                        }
                        (None, None) => {
                            self.chrome_tint_current = None;
                        }
                    }
                    if t >= 1.0 {
                        self.chrome_tint_current = self.chrome_tint_target;
                        self.chrome_tint_started = None;
                    }
                }

                // Safari URL loading progress bar 200ms fade-out.
                if let Some(started) = self.load_bar_fade_started {
                    let t = (started.elapsed().as_secs_f64() / 0.20).clamp(0.0, 1.0);
                    self.load_bar_opacity = (1.0 - t).clamp(0.0, 1.0);
                    if t >= 1.0 {
                        self.load_bar_opacity = 0.0;
                        self.load_bar_progress = 0.0;
                        self.load_bar_fade_started = None;
                    }
                }

                if self.download_bounce > 0.0 {
                    let bounce_step = 1.0 - (-dt * 12.0).exp();
                    self.download_bounce *= 1.0 - bounce_step;
                    if self.download_bounce <= 0.015 {
                        self.download_bounce = 0.0;
                    }
                }

                if self.sidebar_transition_phase.is_none() {
                    if !self.sidebar_visible && prev_sidebar > 0.01 && self.sidebar_anim <= 0.01 {
                        need_viewport_sync = true;
                    }
                    if let Some(tr) = &self.viewport_transition
                        && tr.started.elapsed().as_millis() as u64 >= tr.duration_ms
                    {
                        if let Some(done) = self.viewport_transition.take()
                            && done.cleanup_snapshot
                            && let Some(old) = done.snapshot_path
                        {
                            let _ = std::fs::remove_file(old);
                        }
                        need_viewport_sync = true;
                    }
                }

                self.tab_open_anims
                    .retain(|_, started| started.elapsed().as_millis() < 185);

                if let Some((_, started)) = self.nav_press_pulse
                    && started.elapsed().as_millis() >= 145
                {
                    self.nav_press_pulse = None;
                }

                if let Some((closing_id, started)) = self.closing_tab_anim
                    && started.elapsed().as_millis() >= 160
                {
                    self.closing_tab_anim = None;
                    self.finish_close_tab(closing_id, context);
                    need_viewport_sync = false;
                }

                if self.pending_address_focus_ticks > 0 {
                    self.pending_address_focus_ticks -= 1;
                    if self.address_editing {
                        if let Some(parent) = self.native_window {
                            window::host::focus_winui_host(parent);
                        }
                        let _ = self.address_ref.request_focus();
                    }
                }

                if let Some(started) = self.pending_cef_resync
                    && started.elapsed() >= Duration::from_millis(48)
                {
                    self.pending_cef_resync = None;
                    need_viewport_sync = true;
                }

                if need_viewport_sync {
                    self.sync_viewports(context);
                }

                if self.is_animating() {
                    let _task = context.spawn_background(move |token| {
                        if !token.is_cancelled() {
                            std::thread::sleep(Duration::from_millis(8));
                        }
                        Message::AnimTick
                    });
                } else {
                    self.anim_running = false;
                }
            }
            Message::RefreshTabThumbnail(tab_id) => {
                if tab_id == self.tabs.active_tab_id()
                    && self.active_popover != PopoverKind::TabOverview
                    && self.viewport_transition.is_none()
                {
                    self.capture_tab_thumbnail(tab_id);
                }
            }
            Message::DismissOverlay => {
                self.address_editing = false;
                self.suggestion_selected = None;
                self.set_popover(PopoverKind::None, context);
            }
            Message::FloatingCommand(cmd) => {
                spawn_floating_listener(context, Arc::clone(&self.floating_rx));
                match cmd {
                    FloatingCommand::DownloadPauseResume(id) => {
                        self.update(Message::DownloadPauseResume(id), context);
                    }
                    FloatingCommand::DownloadCancel(id) => {
                        self.update(Message::DownloadCancel(id), context);
                    }
                    FloatingCommand::DownloadReveal(path) => {
                        self.update(Message::DownloadReveal(path), context);
                    }
                    FloatingCommand::DownloadClearCompleted => {
                        self.update(Message::DownloadClearCompleted, context);
                    }
                    FloatingCommand::DownloadFocusLost(seq) => {
                        if seq != self.popover_seq.load(Ordering::SeqCst) {
                            return;
                        }
                        if self.active_popover == PopoverKind::Downloads {
                            self.last_dismissed_popover =
                                Some((PopoverKind::Downloads, Instant::now()));
                            self.update(Message::DismissOverlay, context);
                        }
                    }
                    FloatingCommand::ActivateSuggestion(target) => {
                        self.update(Message::ActivateSuggestion(target), context);
                    }
                    FloatingCommand::RefocusAddressBar => {
                        let _ = self.address_ref.request_focus();
                    }
                    FloatingCommand::Toolbar(act) => {
                        let msg = match act {
                            FloatingToolbarAction::ToggleReader => Message::ToggleReaderMode,
                            FloatingToolbarAction::ZoomOut => Message::ZoomOut,
                            FloatingToolbarAction::ZoomReset => Message::ZoomReset,
                            FloatingToolbarAction::ZoomIn => Message::ZoomIn,
                            FloatingToolbarAction::ToggleZapper => Message::ToggleDistractionZapper,
                            FloatingToolbarAction::TranslatePage => Message::TranslateActivePage,
                            FloatingToolbarAction::FindOnPage => Message::FindOnPage,
                            FloatingToolbarAction::RestoreHidden => Message::RestoreHiddenItems,
                            FloatingToolbarAction::OpenSettings(pane) => {
                                Message::OpenSettings(pane)
                            }
                            FloatingToolbarAction::NewTab => Message::NewTab(None),
                            FloatingToolbarAction::DuplicateTab => Message::DuplicateActiveTab,
                            FloatingToolbarAction::NewPrivateWindow => Message::NewPrivateWindow,
                            FloatingToolbarAction::OpenHistory => Message::OpenHistoryPanel,
                            FloatingToolbarAction::OpenBookmarks => Message::OpenBookmarksPanel,
                            FloatingToolbarAction::OpenDownloads => Message::OpenDownloadsFolder,
                            FloatingToolbarAction::ToggleTabMode => Message::ToggleCompactMode,
                            FloatingToolbarAction::ToggleSplitView => Message::ToggleSplitView,
                            FloatingToolbarAction::OpenDevTools => Message::OpenDevTools,
                            FloatingToolbarAction::OpenStartPage => {
                                Message::NavigateActive(START_PAGE_TOKEN.into())
                            }
                            FloatingToolbarAction::ToggleToolbarItem(id, v) => {
                                Message::ToggleToolbarItem(id, v)
                            }
                            FloatingToolbarAction::ResetToolbar => Message::ResetToolbar,
                            FloatingToolbarAction::ShareNative => Message::ShareNative,
                            FloatingToolbarAction::ShareCopyLink => Message::ShareCopyLink,
                            FloatingToolbarAction::ShareAddBookmark => Message::OpenAddBookmark,
                            FloatingToolbarAction::ShareAddReadingList => Message::AddToReadingList,
                            FloatingToolbarAction::ShareSaveShortcut => Message::ShareSaveShortcut,
                            FloatingToolbarAction::BookmarkTitleChanged(t) => {
                                Message::BookmarkTitleChanged(t)
                            }
                            FloatingToolbarAction::BookmarkFolderChanged(idx) => {
                                Message::BookmarkFolderChanged(idx)
                            }
                            FloatingToolbarAction::BookmarkConfirm(t) => {
                                Message::BookmarkConfirm(t)
                            }
                            FloatingToolbarAction::VaultMasterPasswordDraft(p) => {
                                Message::VaultMasterPasswordDraft(p)
                            }
                            FloatingToolbarAction::VaultToggleSetupHello(v) => {
                                Message::VaultToggleSetupHello(v)
                            }
                            FloatingToolbarAction::VaultSetup => Message::VaultSetup,
                            FloatingToolbarAction::VaultUnlockPassword => {
                                Message::VaultUnlockPassword
                            }
                            FloatingToolbarAction::VaultUnlockHello => Message::VaultUnlockHello,
                            FloatingToolbarAction::VaultNewUserDraft(u) => {
                                Message::VaultNewUserDraft(u)
                            }
                            FloatingToolbarAction::VaultNewPassDraft(p) => {
                                Message::VaultNewPassDraft(p)
                            }
                            FloatingToolbarAction::VaultSaveCredential => {
                                Message::VaultSaveCredential
                            }
                            FloatingToolbarAction::VaultLock => Message::VaultLock,
                            FloatingToolbarAction::AutofillCredential { username, password } => {
                                Message::AutofillCredential { username, password }
                            }
                            FloatingToolbarAction::AutofillPaymentCard {
                                cardholder,
                                number,
                                exp_month,
                                exp_year,
                                cvc,
                            } => Message::AutofillPaymentCard {
                                cardholder,
                                number,
                                exp_month,
                                exp_year,
                                cvc,
                            },
                            FloatingToolbarAction::TogglePrivacyBlocker(v) => {
                                Message::TogglePrivacyBlocker(v)
                            }
                            FloatingToolbarAction::ToggleHttpsOnly(v) => {
                                Message::ToggleHttpsOnly(v)
                            }
                            FloatingToolbarAction::ClearPrivacyStats => Message::ClearPrivacyStats,
                            FloatingToolbarAction::ToggleStartFavorites(v) => {
                                Message::ToggleStartFavorites(v)
                            }
                            FloatingToolbarAction::ToggleStartSuggestions(v) => {
                                Message::ToggleStartSuggestions(v)
                            }
                            FloatingToolbarAction::ToggleStartPrivacy(v) => {
                                Message::ToggleStartPrivacy(v)
                            }
                            FloatingToolbarAction::ToggleStartReadingList(v) => {
                                Message::ToggleStartReadingList(v)
                            }
                            FloatingToolbarAction::ToggleStartRecentlyClosed(v) => {
                                Message::ToggleStartRecentlyClosed(v)
                            }
                            FloatingToolbarAction::ToggleStartBackground(v) => {
                                Message::ToggleStartBackground(v)
                            }
                            FloatingToolbarAction::SelectStartBackground(bg) => {
                                Message::SelectStartBackground(bg)
                            }
                            FloatingToolbarAction::FocusLost(seq) => {
                                if seq != self.popover_seq.load(Ordering::SeqCst) {
                                    return;
                                }
                                if self.active_popover != PopoverKind::None {
                                    self.last_dismissed_popover =
                                        Some((self.active_popover, Instant::now()));
                                }
                                Message::DismissOverlay
                            }
                            FloatingToolbarAction::Dismiss => Message::DismissOverlay,
                        };
                        self.update(msg, context);
                        self.sync_floating_toolbar_popover(context);
                    }
                    FloatingCommand::Sidebar(act) => {
                        let msg = match act {
                            FloatingSidebarAction::NewTab => Message::NewTab(None),
                            FloatingSidebarAction::NewPrivateWindow => Message::NewPrivateWindow,
                            FloatingSidebarAction::CreateGroup => Message::CreateGroupForActiveTab,
                            FloatingSidebarAction::ToggleSidebar => Message::ToggleSidebar,
                            FloatingSidebarAction::OpenSettings => {
                                Message::OpenSettings(SettingsPane::General)
                            }
                            FloatingSidebarAction::SelectTab(id) => Message::SelectTab(id),
                            FloatingSidebarAction::CloseTab(id) => Message::CloseTab(id),
                            FloatingSidebarAction::ToggleGroup(gid) => {
                                Message::ToggleGroupCollapsed(gid)
                            }
                            FloatingSidebarAction::Navigate(url) => Message::NavigateActive(url),
                            FloatingSidebarAction::OpenNewTab(url) => Message::NewTab(Some(url)),
                            FloatingSidebarAction::DeleteBookmark(url) => {
                                Message::DeleteBookmark(url)
                            }
                        };
                        self.update(msg, context);
                        self.sync_floating_sidebar_popup(context);
                    }
                    FloatingCommand::DismissOverlay => {
                        self.update(Message::DismissOverlay, context);
                    }
                }
            }
            Message::OpenSettings(pane) => {
                self.set_popover(PopoverKind::None, context);
                self.sync_viewports(context);
                self.spawn_settings_window(pane, context);
            }
            Message::NewPrivateWindow => {
                self.set_popover(PopoverKind::None, context);
                self.sync_viewports(context);
                self.spawn_private_window(context);
            }
            Message::OpenDevTools => {
                self.set_popover(PopoverKind::None, context);
                self.sync_viewports(context);
                self.cef.show_dev_tools(self.tabs.active_tab_id());
            }
            Message::ToggleCompactMode => {
                let updated = self.services.update_config(|c| {
                    c.tab_bar_mode = c.tab_bar_mode.next();
                });
                self.last_tab_bar_mode = updated.tab_bar_mode;
                if updated.tab_bar_mode == TabBarMode::Vertical {
                    self.sidebar_visible = true;
                }
                self.sync_viewports(context);
            }
            Message::ToggleToolbarItem(item, enabled) => {
                self.services.update_config(|c| {
                    if c.toolbar.is_visible(item) != enabled {
                        c.toolbar.toggle(item);
                    }
                });
            }
            Message::ResetToolbar => {
                self.services.update_config(|c| c.toolbar.reset_defaults());
            }
            Message::TogglePrivacyBlocker(v) => {
                self.services.ledger.set_blocker_enabled(v);
                self.services.update_config(|c| c.blocker_enabled = v);
            }
            Message::ToggleHttpsOnly(v) => {
                self.services.ledger.set_https_only_enabled(v);
                self.services.update_config(|c| c.https_only_enabled = v);
            }
            Message::ClearPrivacyStats => {
                self.services.ledger.clear_stats();
                self.sync_start_page_privacy_counts();
            }
            Message::VaultMasterPasswordDraft(p) => self.vault_pw_draft = p,
            Message::VaultToggleSetupHello(v) => self.vault_setup_hello = v,
            Message::VaultSetup => {
                let pw = std::mem::take(&mut self.vault_pw_draft);
                match self.services.vault.setup_vault(&pw, self.vault_setup_hello) {
                    Ok(_) => self.vault_error = None,
                    Err(e) => self.vault_error = Some(e.to_string()),
                }
            }
            Message::VaultUnlockPassword => {
                let pw = std::mem::take(&mut self.vault_pw_draft);
                match self.services.vault.unlock_with_password(&pw) {
                    Ok(_) => self.vault_error = None,
                    Err(_) => self.vault_error = Some("Incorrect Master Password.".into()),
                }
            }
            Message::VaultUnlockHello => {
                if self.vault_hello_busy {
                    return;
                }
                self.vault_hello_busy = true;
                self.vault_error = Some("Waiting for Windows Hello...".into());
                let vault = self.services.vault.clone();
                let hwnd = self.native_window.map(|w| w.as_isize());
                let _task = context.spawn_background(move |_| {
                    let res = vault.unlock_with_hello(hwnd).map_err(|e| e.to_string());
                    Message::VaultHelloFinished(res)
                });
            }
            Message::VaultHelloFinished(res) => {
                self.vault_hello_busy = false;
                match res {
                    Ok(_) => self.vault_error = None,
                    Err(err) => self.vault_error = Some(err),
                }
                self.sync_floating_toolbar_popover(context);
            }
            Message::VaultNewUserDraft(u) => self.vault_new_user_draft = u,
            Message::VaultNewPassDraft(p) => self.vault_new_pass_draft = p,
            Message::VaultSaveCredential => {
                let site = self
                    .tabs
                    .active_tab()
                    .map(|t| t.url.clone())
                    .unwrap_or_default();
                let user = self.vault_new_user_draft.trim().to_owned();
                let pass = std::mem::take(&mut self.vault_new_pass_draft);
                match self
                    .services
                    .vault
                    .save_entry(None, &site, &user, &pass, None)
                {
                    Ok(_) => {
                        self.vault_new_user_draft.clear();
                        self.vault_error = None;
                    }
                    Err(e) => self.vault_error = Some(e.to_string()),
                }
            }
            Message::VaultLock => {
                self.services.vault.lock();
                self.vault_error = None;
            }
            Message::AutofillCredential { username, password } => {
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
                self.cef
                    .autofill_credentials(self.tabs.active_tab_id(), &username, &password);
            }
            Message::WindowMinimize => {
                if let Some(win) = self.native_window {
                    window::host::minimize_window(win);
                }
            }
            Message::WindowMaximizeRestore => {
                if let Some(win) = self.native_window {
                    self.is_maximized = window::host::toggle_maximize_window(win);
                }
            }
            Message::WindowClose => {
                self.close_floating_downloads_popup();
                self.close_floating_suggestions_popup();
                self.close_floating_toolbar_popover();
                if let Some(win) = self.native_window {
                    window::host::close_window(win);
                }
            }
            Message::Shortcut(action) => self.handle_shortcut(action, context),
            Message::WindowResized(size) => {
                self.window_size = size;
                if let Some(win) = self.native_window {
                    self.is_maximized = window::host::is_window_maximized(win);
                }
                let chrome_h = self
                    .services
                    .snapshot_config()
                    .tab_bar_mode
                    .top_chrome_height();
                self.viewport_size_dips = Some((size.width, (size.height - chrome_h).max(0.0)));
                self.sync_viewports(context);
            }
            Message::ViewportMetrics {
                width,
                height,
                scale,
            } => {
                if scale > 0.0 {
                    self.viewport_scale = scale;
                    self.has_rasterization_scale = true;
                }
                if width > 0.0 && height > 0.0 {
                    self.viewport_size_dips = Some((width, height));
                }
                self.sync_viewports(context);
            }
            Message::EngineEvents(events) => {
                for ev in events {
                    self.apply_engine_event(ev, context);
                }
                let ver = self.last_config_version;
                spawn_listener(
                    context,
                    Arc::clone(&self.events_rx),
                    self.services.clone(),
                    ver,
                    self.last_synced_blocked,
                );
            }
            Message::ExternalSync => {
                let live_blocked = self.services.ledger.total_blocked();
                if live_blocked != self.last_synced_blocked {
                    self.sync_start_page_privacy_counts();
                }
                let cfg = self.services.snapshot_config();
                if cfg.version != self.last_config_version {
                    self.last_config_version = cfg.version;
                    self.cef.set_download_dir(&cfg.download_dir);
                    let is_light = cfg.theme.is_light();
                    if let Some(win) = self.native_window {
                        window::host::apply_live_acrylic_backdrop(
                            win,
                            cfg.glass_tint,
                            is_light,
                            cfg.reduce_transparency,
                        );
                    }
                    if is_light != self.last_is_light {
                        self.last_is_light = is_light;
                        if let Some(win) = self.native_window {
                            window::host::set_window_class_background(win, is_light);
                        }
                        self.cef.set_color_scheme(cfg.theme.web_color_scheme());
                        let start_tabs: Vec<TabId> = self
                            .tabs
                            .tabs()
                            .iter()
                            .filter(|t| t.url == START_PAGE_TOKEN)
                            .map(|t| t.id)
                            .collect();
                        let total_blocked = self.services.ledger.total_blocked();
                        let is_priv = self.tabs.is_private_window();
                        for tid in start_tabs {
                            let url = engine_url_for(
                                START_PAGE_TOKEN,
                                total_blocked,
                                is_priv,
                                &cfg,
                                Some(&self.services.user_data_dir),
                            );
                            self.cef.navigate(tid, &url);
                        }
                    }
                    if cfg.tab_bar_mode != self.last_tab_bar_mode {
                        self.last_tab_bar_mode = cfg.tab_bar_mode;
                        if cfg.tab_bar_mode == TabBarMode::Vertical {
                            self.sidebar_visible = true;
                        }
                    }
                    if !self.address_editing {
                        self.sync_address_from_active();
                    }
                    if let Some(st) = self.toolbar_popover_state.as_ref()
                        && let Ok(mut guard) = st.lock()
                    {
                        guard.is_light = is_light;
                        guard.glass_tint = cfg.glass_tint;
                        guard.reduce_transparency = cfg.reduce_transparency;
                        guard.reduce_motion = cfg.reduce_motion;
                        guard.version = guard.version.wrapping_add(1);
                    }
                    if let Some(st) = self.downloads_popup_state.as_ref()
                        && let Ok(mut guard) = st.lock()
                    {
                        guard.is_light = is_light;
                        guard.glass_tint = cfg.glass_tint;
                        guard.reduce_transparency = cfg.reduce_transparency;
                        guard.reduce_motion = cfg.reduce_motion;
                        guard.version = guard.version.wrapping_add(1);
                    }
                    if let Some(st) = self.suggestions_popup_state.as_ref()
                        && let Ok(mut guard) = st.lock()
                    {
                        guard.is_light = is_light;
                        guard.glass_tint = cfg.glass_tint;
                        guard.reduce_transparency = cfg.reduce_transparency;
                        guard.reduce_motion = cfg.reduce_motion;
                        guard.version = guard.version.wrapping_add(1);
                    }
                    self.refresh_chrome_tint(context);
                    self.sync_viewports(context);
                }
                if let Some(cmd) = self.services.take_command() {
                    match cmd {
                        CrossWindowCommand::OpenDevTools => {
                            self.cef.show_dev_tools(self.tabs.active_tab_id());
                        }
                        CrossWindowCommand::ReloadAllStartPages => {
                            let id = self.tabs.active_tab_id();
                            self.navigate_tab(id, START_PAGE_TOKEN, context);
                        }
                        CrossWindowCommand::ExportTabsSession => {
                            let cfg = self.services.snapshot_config();
                            let sync_dir = std::path::PathBuf::from(&cfg.tab_sync_folder);
                            let _ = std::fs::create_dir_all(&sync_dir);
                            let path = sync_dir.join("chronos-navi-tabs.json");
                            if let Ok(json) = self.tabs.export_session_json() {
                                let _ = std::fs::write(&path, json);
                            }
                        }
                        CrossWindowCommand::ImportTabsSession => {
                            let cfg = self.services.snapshot_config();
                            let path = std::path::PathBuf::from(&cfg.tab_sync_folder)
                                .join("chronos-navi-tabs.json");
                            if let Ok(raw) = std::fs::read_to_string(&path)
                                && let Ok(spawned) =
                                    self.tabs.import_session_json(&raw, alloc_tab_id)
                                && !spawned.is_empty()
                            {
                                self.sync_address_from_active();
                                self.sync_viewports(context);
                            }
                        }
                    }
                }
                let ver = self.last_config_version;
                spawn_listener(
                    context,
                    Arc::clone(&self.events_rx),
                    self.services.clone(),
                    ver,
                    self.last_synced_blocked,
                );
            }
        }
    }
}

impl ChronosNaviApp {
    #[allow(dead_code)]
    fn build_sidebar_view(
        &self,
        cfg: &crate::state::BrowserConfigData,
        total_blocked: u64,
        context: &mut ViewContext<Self>,
    ) -> View {
        let vertical_tabs_mode = cfg.tab_bar_mode == TabBarMode::Vertical;
        let active_id = self.tabs.active_tab_id();
        let tabs: Vec<ui::sidebar::SidebarTabEntry> = self
            .tabs
            .tabs()
            .iter()
            .map(|t| {
                let grp = t.group_id.and_then(|gid| self.tabs.group_by_id(gid));
                ui::sidebar::SidebarTabEntry {
                    id: t.id,
                    title: t.display_title().to_owned(),
                    is_active: t.id == active_id,
                    group_name: grp.map(|g| g.name.clone()),
                    group_rgb: grp.map(|g| g.color.rgb()),
                    favicon_path: t.favicon_path.clone(),
                    on_select: context.message(Message::SelectTab(t.id)),
                    on_close: context.message(Message::CloseTab(t.id)),
                }
            })
            .collect();
        let groups: Vec<ui::sidebar::SidebarGroupSummary> = self
            .tabs
            .groups()
            .iter()
            .map(|g| ui::sidebar::SidebarGroupSummary {
                id: g.id,
                name: g.name.clone(),
                rgb: g.color.rgb(),
                collapsed: g.collapsed,
                on_toggle: context.message(Message::ToggleGroupCollapsed(g.id)),
            })
            .collect();
        let mut favorites = vec![ui::sidebar::SidebarFavorite {
            title: "Start Page".to_owned(),
            url: START_PAGE_TOKEN.to_owned(),
            favicon_path: None,
            on_open: context.message(Message::NavigateActive(START_PAGE_TOKEN.into())),
            on_open_new_tab: None,
            on_delete: None,
        }];
        for bm in &cfg.bookmarks {
            if bm.url.trim().eq_ignore_ascii_case(START_PAGE_TOKEN) {
                continue;
            }
            let label = if bm.folder == BookmarkFolder::ReadingList {
                format!("Reading List: {}", bm.title)
            } else {
                bm.title.clone()
            };
            favorites.push(ui::sidebar::SidebarFavorite {
                title: label,
                url: bm.url.clone(),
                favicon_path: self.favicon_for_url(&bm.url),
                on_open: context.message(Message::NavigateActive(bm.url.clone())),
                on_open_new_tab: Some(context.message(Message::NewTab(Some(bm.url.clone())))),
                on_delete: Some(context.message(Message::DeleteBookmark(bm.url.clone()))),
            });
        }

        let history: Vec<ui::sidebar::SidebarHistoryEntry> = self
            .history
            .iter()
            .take(8)
            .map(|(title, url)| ui::sidebar::SidebarHistoryEntry {
                title: title.clone(),
                url: url.clone(),
                favicon_path: self.favicon_for_url(url),
                on_open: context.message(Message::NavigateActive(url.clone())),
            })
            .collect();

        ui::sidebar::build(ui::sidebar::SidebarModel {
            visible: self.sidebar_visible,
            anim_progress: self.sidebar_anim,
            is_private: self.tabs.is_private_window(),
            is_light: cfg.theme.is_light(),
            vertical_tabs_mode,
            glass_tint: cfg.glass_tint,
            reduce_transparency: cfg.reduce_transparency,
            vault_unlocked: self.services.vault.is_unlocked(),
            total_blocked,
            tabs,
            groups,
            favorites,
            history,
            on_new_tab: context.message(Message::NewTab(None)),
            on_new_private_window: context.message(Message::NewPrivateWindow),
            on_create_group: context.message(Message::CreateGroupForActiveTab),
            on_toggle_sidebar: context.message(Message::ToggleSidebar),
            on_open_settings: context.message(Message::OpenSettings(SettingsPane::General)),
        })
    }

    fn build_active_popover(
        &self,
        _active_url: &str,
        _site_report: &crate::privacy::SitePrivacyReport,
        cfg: &crate::state::BrowserConfigData,
        context: &mut ViewContext<Self>,
    ) -> View {
        // Keep Tab Overview mounted persistently behind CEF (opacity 0 when inactive) so
        // card visuals and decoded thumbnail Images remain resident with zero blank-card flash.
        let overview_active = self.active_popover == PopoverKind::TabOverview;
        let active_id = self.tabs.active_tab_id();
        let needle = if overview_active {
            self.tab_overview_search.trim().to_ascii_lowercase()
        } else {
            String::new()
        };
        let total_tabs = self.tabs.tabs().len();
        let cards: Vec<ui::popovers::TabOverviewCard> = self
            .tabs
            .tabs()
            .iter()
            .filter(|t| {
                if needle.is_empty() {
                    return true;
                }
                t.display_title().to_ascii_lowercase().contains(&needle)
                    || t.url.to_ascii_lowercase().contains(&needle)
            })
            .map(|t| {
                let tid = t.id;
                ui::popovers::TabOverviewCard {
                    id: tid,
                    title: t.display_title().to_owned(),
                    domain: extract_clean_domain(&t.url),
                    is_active: tid == active_id,
                    is_private: t.is_private,
                    favicon_path: t.favicon_path.clone(),
                    thumbnail_path: t.thumbnail_path.clone(),
                    on_select: context.message(Message::SelectTab(tid)),
                    on_close: context.message(Message::CloseTab(tid)),
                }
            })
            .collect();
        let (viewport_width_dips, viewport_height_dips) = self.viewport_size_dips.unwrap_or((
            self.window_size.width,
            (self.window_size.height - cfg.tab_bar_mode.top_chrome_height()).max(240.0),
        ));
        let hero = if overview_active {
            match &self.overview_phase {
                Some(OverviewTransitionPhase::EnteringPendingPaint {
                    snapshot_path,
                    card_index,
                    ..
                }) => Some(ui::popovers::TabOverviewHeroModel {
                    snapshot_path: snapshot_path.clone(),
                    card_index: *card_index,
                    progress: 0.0,
                    entering: true,
                }),
                Some(OverviewTransitionPhase::Entering {
                    started,
                    snapshot_path,
                    card_index,
                    ..
                }) => Some(ui::popovers::TabOverviewHeroModel {
                    snapshot_path: snapshot_path.clone(),
                    card_index: *card_index,
                    progress: ui::motion::tab_overview_hero(
                        started.elapsed().as_secs_f64(),
                        cfg.reduce_motion,
                    ),
                    entering: true,
                }),
                Some(OverviewTransitionPhase::Exiting {
                    started,
                    snapshot_path,
                    card_index,
                    ..
                }) => Some(ui::popovers::TabOverviewHeroModel {
                    snapshot_path: snapshot_path.clone(),
                    card_index: *card_index,
                    progress: ui::motion::tab_overview_hero(
                        started.elapsed().as_secs_f64(),
                        cfg.reduce_motion,
                    ),
                    entering: false,
                }),
                Some(OverviewTransitionPhase::ExitingPendingCleanup { snapshot_path, .. }) => {
                    Some(ui::popovers::TabOverviewHeroModel {
                        snapshot_path: snapshot_path.clone(),
                        card_index: 0,
                        progress: 1.0,
                        entering: false,
                    })
                }
                None => None,
            }
        } else {
            None
        };
        ui::popovers::build_tab_overview(ui::popovers::TabOverviewPopoverModel {
            anim_progress: if overview_active {
                self.popover_anim
            } else {
                0.0
            },
            is_light: cfg.theme.is_light(),
            tabs: cards,
            total_tabs,
            search_query: self.tab_overview_search.clone(),
            viewport_width_dips,
            viewport_height_dips,
            hero,
            split_active: self.tabs.split_view().is_some(),
            on_search_changed: context.callback(Message::TabOverviewSearchChanged),
            on_new_tab: context.message(Message::NewTab(None)),
            on_toggle_split_view: context.message(Message::ToggleSplitView),
            on_close: context.message(Message::DismissOverlay),
        })
    }
}

fn spawn_floating_listener(
    context: &ComponentContext<ChronosNaviApp>,
    rx: Arc<Mutex<Receiver<FloatingCommand>>>,
) {
    let _task = context.spawn_background(move |token| {
        while !token.is_cancelled() {
            let recv_result = match rx.lock() {
                Ok(guard) => guard.recv_timeout(Duration::from_millis(200)),
                Err(_) => break,
            };
            match recv_result {
                Ok(cmd) => return Message::FloatingCommand(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        Message::ExternalSync
    });
}

fn spawn_listener(
    context: &ComponentContext<ChronosNaviApp>,
    rx: Arc<Mutex<Receiver<EngineEvent>>>,
    services: AppServices,
    observed_version: u64,
    observed_blocked: u64,
) {
    let _task = context.spawn_background(move |token| {
        let mut batch = Vec::new();
        while !token.is_cancelled() {
            let recv_result = match rx.lock() {
                Ok(guard) => guard.recv_timeout(Duration::from_millis(160)),
                Err(_) => break,
            };
            match recv_result {
                Ok(first) => {
                    batch.push(first);
                    if let Ok(guard) = rx.lock() {
                        while let Ok(next) = guard.try_recv() {
                            batch.push(next);
                        }
                    }
                    return Message::EngineEvents(batch);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if services.snapshot_config().version != observed_version
                        || services.ledger.total_blocked() != observed_blocked
                        || services.pending_command.lock().is_ok_and(|g| g.is_some())
                    {
                        return Message::ExternalSync;
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        Message::EngineEvents(batch)
    });
}

/// Normalizes user address-bar input into a navigable URL or search query.
pub fn normalize_input_url(raw: &str, engine: SearchEngine) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case(START_PAGE_TOKEN)
        || trimmed.eq_ignore_ascii_case("chronos://start")
        || trimmed.eq_ignore_ascii_case("about:blank")
    {
        return START_PAGE_TOKEN.to_owned();
    }
    if trimmed.contains("://")
        || trimmed.starts_with("data:")
        || trimmed.starts_with("about:")
        || trimmed.starts_with("chrome:")
    {
        return trimmed.to_owned();
    }
    if !trimmed.contains(' ') && (trimmed.contains('.') || trimmed.starts_with("localhost")) {
        let scheme = if trimmed.starts_with("localhost") {
            "http://"
        } else {
            "https://"
        };
        return format!("{scheme}{trimmed}");
    }
    engine.search_url(&percent_encode(trimmed))
}

fn engine_url_for(
    normalized: &str,
    blocked_total: u64,
    is_private: bool,
    cfg: &crate::state::BrowserConfigData,
    user_data_dir: Option<&std::path::Path>,
) -> String {
    if normalized == START_PAGE_TOKEN || normalized.is_empty() {
        return start_page_data_url_with_config(blocked_total, is_private, cfg, user_data_dir);
    }
    normalized.to_owned()
}

fn extract_clean_domain(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed == START_PAGE_TOKEN {
        return String::new();
    }
    let after_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"));
    let Some(rest) = after_scheme else {
        return trimmed.to_owned();
    };
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = host_port
        .split('@')
        .next_back()
        .unwrap_or(host_port)
        .strip_prefix("www.")
        .unwrap_or(host_port);
    if host.is_empty() {
        trimmed.to_owned()
    } else {
        host.to_owned()
    }
}

fn display_url_for(normalized: &str, show_full_url: bool, editing: bool) -> String {
    if normalized == START_PAGE_TOKEN {
        String::new()
    } else if show_full_url || editing {
        normalized.to_owned()
    } else {
        extract_clean_domain(normalized)
    }
}

fn security_glyph_for(url: &str) -> &'static str {
    if url.is_empty()
        || url == START_PAGE_TOKEN
        || url.starts_with("chrome://")
        || url.starts_with("data:")
    {
        "\u{EA18}"
    } else if url.starts_with("https://") {
        "\u{E72E}"
    } else {
        "\u{E7BA}"
    }
}

/// Builds the authentic macOS Safari Start Page `data:text/html` URI with
/// Favorites squircles, Privacy Report card, Recently Closed Tabs, and the
/// bottom-right floating `Edit` popover.
pub fn start_page_data_url(
    blocked_total: u64,
    is_private: bool,
    show_favorites: bool,
    show_privacy: bool,
    is_light: bool,
) -> String {
    let mut cfg = crate::state::BrowserConfigData::default();
    cfg.show_favorites_on_start = show_favorites;
    cfg.show_privacy_on_start = show_privacy;
    cfg.theme = if is_light {
        crate::state::ThemePreference::Light
    } else {
        crate::state::ThemePreference::Dark
    };
    start_page_data_url_with_config(blocked_total, is_private, &cfg, None)
}

fn escape_html_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn is_supported_image_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 128 {
        return false;
    }
    let is_png = bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    let is_jpeg = bytes.starts_with(&[0xFF, 0xD8, 0xFF]);
    let is_ico = bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]);
    let is_webp = bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP";
    is_png || is_jpeg || is_ico || is_webp
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn load_cached_favicon_data_uri(
    user_data_dir: Option<&std::path::Path>,
    domain: &str,
) -> Option<String> {
    let dir = user_data_dir?;
    if domain.is_empty() || domain == "localhost" || !domain.contains('.') {
        return None;
    }
    let safe_name: String = domain
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let candidates = [
        dir.join("favicons").join(format!("{safe_name}.png")),
        dir.join("Favicons").join(format!("{safe_name}.png")),
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path)
            && bytes.len() > 64
        {
            let mime = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
                "image/jpeg"
            } else if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
                "image/x-icon"
            } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
                "image/webp"
            } else {
                "image/png"
            };
            return Some(format!("data:{mime};base64,{}", base64_encode(&bytes)));
        }
    }
    None
}

fn is_light_start_page_background(bg: &str) -> bool {
    let lower = bg.trim().to_ascii_lowercase();
    lower.contains("#dbeafe") || lower.contains("#ffedd5") || lower.contains("#cffafe")
}

fn parse_first_hex_rgb(text: &str) -> Option<(u8, u8, u8)> {
    let bytes = text.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'#' && i + 7 <= bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 7]).ok()?;
            if hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                return Some((r, g, b));
            }
        }
    }
    None
}

fn start_page_wallpaper_top_rgb(
    cfg: &crate::state::BrowserConfigData,
    is_private: bool,
) -> Option<(u8, u8, u8)> {
    if is_private || !cfg.show_start_page_background {
        return None;
    }
    if let Some(rgb) = parse_first_hex_rgb(&cfg.start_page_background) {
        return Some(rgb);
    }
    if cfg.theme.is_light() {
        Some((0xE8, 0xEC, 0xF4))
    } else {
        Some((0x1E, 0x22, 0x2E))
    }
}

fn start_page_data_url_with_config(
    blocked_total: u64,
    is_private: bool,
    cfg: &crate::state::BrowserConfigData,
    user_data_dir: Option<&std::path::Path>,
) -> String {
    let show_favorites = cfg.show_favorites_on_start;
    let show_suggestions = cfg.show_suggestions_on_start;
    let show_privacy = cfg.show_privacy_on_start;
    let show_reading_list = cfg.show_reading_list_on_start;
    let show_recently_closed = cfg.show_recently_closed_on_start;
    let is_light = cfg.theme.is_light();
    let has_custom_wallpaper = !is_private
        && cfg.show_start_page_background
        && !cfg.start_page_background.trim().is_empty();
    let has_light_wallpaper =
        has_custom_wallpaper && is_light_start_page_background(&cfg.start_page_background);
    let has_dark_wallpaper = has_custom_wallpaper && !has_light_wallpaper;
    let bookmarks = &cfg.bookmarks;
    let fav_palette = [
        "linear-gradient(145deg,#ff2d20,#cc0000)",
        "linear-gradient(145deg,#ff6a3d,#de5833)",
        "linear-gradient(145deg,#3b4048,#1b1f23)",
        "linear-gradient(145deg,#636366,#3a3a3c)",
        "linear-gradient(145deg,#007aff,#0051d5)",
        "linear-gradient(145deg,#34c759,#1f9d45)",
    ];
    let tile_bg = if has_dark_wallpaper {
        "rgba(36,36,44,0.78)"
    } else if (is_light && !is_private) || has_light_wallpaper {
        "rgba(255,255,255,0.84)"
    } else {
        "rgba(58,58,64,0.88)"
    };
    let mut fav_html = String::new();
    for (idx, bm) in bookmarks
        .iter()
        .filter(|b| b.folder == BookmarkFolder::Favorites)
        .enumerate()
    {
        let bg = fav_palette[idx % fav_palette.len()];
        let glyph: String = bm
            .title
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let badge = if glyph.is_empty() {
            "★".to_owned()
        } else {
            escape_html_attr(&glyph)
        };
        let href = escape_html_attr(&bm.url);
        let label = escape_html_attr(&bm.title);
        let domain = extract_clean_domain(&bm.url);
        let is_internal = bm.url.starts_with("chronos://")
            || bm.url == START_PAGE_TOKEN
            || domain.is_empty()
            || !domain.contains('.');
        if is_internal {
            let compass_svg = r#"<svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76" fill="currentColor" stroke="none"/></svg>"#;
            fav_html.push_str(&format!(
                r#"<a class="fav-item" href="{href}" data-url="{href}" data-title="{label}"><div class="squircle" style="background:{bg}">{compass_svg}</div><span class="fav-label">{label}</span></a>"#
            ));
        } else {
            let cached = load_cached_favicon_data_uri(user_data_dir, &domain);
            let icon_src = cached.unwrap_or_else(|| {
                let dom_esc = escape_html_attr(&domain);
                format!("https://www.google.com/s2/favicons?domain={dom_esc}&sz=128")
            });
            fav_html.push_str(&format!(
                r#"<a class="fav-item" href="{href}" data-url="{href}" data-title="{label}"><div class="squircle has-icon" style="background:{tile_bg}" data-fallback-bg="{bg}"><img class="fav-img" src="{icon_src}" alt="" loading="eager" onerror="var p=this.parentElement;this.remove();p.classList.remove('has-icon');p.style.background=p.dataset.fallbackBg;var f=p.querySelector('.fav-fallback');if(f)f.style.display='flex';" /><span class="fav-fallback" style="display:none">{badge}</span></div><span class="fav-label">{label}</span></a>"#
            ));
        }
        fav_html.push('\n');
    }
    let title = if is_private {
        "Private Browsing"
    } else {
        "Chronos Navi Start Page"
    };
    let light = if has_custom_wallpaper {
        has_light_wallpaper
    } else {
        is_light && !is_private
    };
    let scheme = if light { "light" } else { "dark" };
    let (
        page_bg,
        primary_fg,
        secondary_fg,
        card_bg,
        card_border,
        card_shadow,
        pill_bg,
        pill_hover,
        popover_bg,
        divider_col,
    ) = if is_private {
        (
            "linear-gradient(160deg, #1a1624 0%, #231b30 55%, #181421 100%)",
            "#f5f5f7",
            "#a1a1a6",
            "rgba(40, 34, 54, 0.86)",
            "rgba(255, 255, 255, 0.14)",
            "0 8px 28px rgba(0, 0, 0, 0.32)",
            "rgba(255, 255, 255, 0.10)",
            "rgba(255, 255, 255, 0.17)",
            "rgba(36, 32, 48, 0.96)",
            "rgba(255, 255, 255, 0.10)",
        )
    } else if has_light_wallpaper {
        (
            "linear-gradient(180deg, #f5f5f7 0%, #eceef2 100%)",
            "#1d1d1f",
            "#48484a",
            "rgba(255, 255, 255, 0.60)",
            "rgba(255, 255, 255, 0.72)",
            "0 6px 22px rgba(0, 0, 0, 0.08)",
            "rgba(255, 255, 255, 0.64)",
            "rgba(255, 255, 255, 0.84)",
            "rgba(255, 255, 255, 0.92)",
            "rgba(0, 0, 0, 0.10)",
        )
    } else if light {
        (
            "linear-gradient(180deg, #f5f5f7 0%, #eceef2 100%)",
            "#1d1d1f",
            "#6e6e73",
            "rgba(255, 255, 255, 0.86)",
            "rgba(0, 0, 0, 0.08)",
            "0 4px 18px rgba(0, 0, 0, 0.06)",
            "rgba(255, 255, 255, 0.88)",
            "#ffffff",
            "rgba(255, 255, 255, 0.96)",
            "rgba(0, 0, 0, 0.08)",
        )
    } else {
        (
            "linear-gradient(180deg, #1c1c1e 0%, #161618 100%)",
            "#f5f5f7",
            "#98989f",
            "rgba(44, 44, 46, 0.88)",
            "rgba(255, 255, 255, 0.12)",
            "0 8px 28px rgba(0, 0, 0, 0.36)",
            "rgba(58, 58, 60, 0.82)",
            "rgba(72, 72, 74, 0.92)",
            "rgba(40, 40, 44, 0.96)",
            "rgba(255, 255, 255, 0.10)",
        )
    };

    let page_bg_resolved: String = if !is_private
        && cfg.show_start_page_background
        && !cfg.start_page_background.trim().is_empty()
    {
        cfg.start_page_background.trim().to_owned()
    } else {
        page_bg.to_owned()
    };
    let page_bg = page_bg_resolved.as_str();
    let fav_checked = if show_favorites { "checked" } else { "" };
    let priv_checked = if show_privacy { "checked" } else { "" };
    let fav_hidden = if show_favorites { "" } else { " hidden" };
    let sug_hidden = if show_suggestions { "" } else { " hidden" };
    let priv_hidden = if show_privacy { "" } else { " hidden" };
    let read_hidden = if show_reading_list { "" } else { " hidden" };
    let closed_hidden = if show_recently_closed { "" } else { " hidden" };
    let private_banner = if is_private {
        r#"<div class="private-banner">
      <div class="pb-title">Private Browsing Enabled</div>
      <div class="pb-sub">Chronos Navi will not remember the pages you visited, your search history, or your AutoFill information after you close this window.</div>
    </div>"#
    } else {
        ""
    };

    let html = format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>{title}</title>
<style>
  :root {{ color-scheme: {scheme}; }}
  * {{ box-sizing: border-box; }}
  body {{
    margin: 0; min-height: 100vh; padding: 54px 36px 92px;
    font-family: -apple-system, "SF Pro Text", "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
    background: {page_bg}; color: {primary_fg};
    background-attachment: fixed;
    transition: background 300ms cubic-bezier(0.25, 0.1, 0.25, 1.0), color 240ms ease;
  }}
  .container {{ max-width: 820px; margin: 0 auto; }}
  .section {{
    margin-bottom: 34px;
    transition: opacity 180ms ease, transform 180ms cubic-bezier(0.22, 1.0, 0.36, 1.0);
  }}
  .section.hidden {{ display: none; }}
  .sec-head {{
    display: flex; align-items: baseline; justify-content: space-between;
    margin: 0 0 14px;
  }}
  .sec-title {{ font-size: 20px; font-weight: 700; letter-spacing: -0.02em; margin: 0; }}
  .link-btn {{
    background: none; border: none; padding: 0; cursor: pointer;
    color: #007aff; font-size: 13px; font-weight: 500; font-family: inherit;
  }}
  .link-btn:hover {{ text-decoration: underline; }}
  .private-banner {{
    padding: 18px 22px; border-radius: 16px; margin-bottom: 30px;
    background: {card_bg}; border: 1px solid {card_border}; box-shadow: {card_shadow};
  }}
  .pb-title {{ font-size: 16px; font-weight: 600; margin-bottom: 4px; }}
  .pb-sub {{ font-size: 13px; color: {secondary_fg}; line-height: 1.45; }}
  .fav-grid {{
    display: grid; grid-template-columns: repeat(auto-fill, minmax(92px, 1fr));
    gap: 18px 16px;
  }}
  a.fav-item {{
    display: flex; flex-direction: column; align-items: center; gap: 8px;
    text-decoration: none; color: {primary_fg};
  }}
  .squircle {{
    width: 62px; height: 62px; border-radius: 15px; overflow: hidden;
    display: flex; align-items: center; justify-content: center;
    color: #ffffff; font-size: 24px; font-weight: 700; letter-spacing: -0.03em;
    box-shadow: 0 6px 16px rgba(0, 0, 0, 0.14);
    transition: transform 140ms cubic-bezier(0.22, 1.0, 0.36, 1.0), box-shadow 140ms ease;
  }}
  a.fav-item:hover .squircle {{
    transform: scale(1.04) translateY(-2px);
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.22);
  }}
  a.fav-item:active .squircle {{ transform: scale(0.95); }}
  @media (prefers-reduced-motion: reduce) {{
    body, .section, .squircle {{ transition: none !important; }}
    a.fav-item:hover .squircle, a.fav-item:active .squircle {{ transform: none !important; }}
  }}
  .squircle.has-icon {{ border: 1px solid {card_border}; }}
  .fav-img {{ width: 38px; height: 38px; border-radius: 9px; object-fit: contain; }}
  .fav-fallback {{
    width: 100%; height: 100%; align-items: center; justify-content: center;
    color: #ffffff; font-size: 22px; font-weight: 700;
  }}
  .fav-ctx-menu {{
    display: none; position: fixed; z-index: 60; min-width: 184px; padding: 6px;
    border-radius: 12px; background: {popover_bg}; border: 1px solid {card_border};
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.28); backdrop-filter: blur(24px);
  }}
  .fav-ctx-menu.open {{ display: block; }}
  .fav-ctx-btn {{
    display: block; width: 100%; text-align: left; background: none; border: none;
    padding: 8px 12px; border-radius: 8px; cursor: pointer; font-family: inherit;
    font-size: 13px; font-weight: 500; color: {primary_fg};
  }}
  .fav-ctx-btn:hover {{ background: rgba(0, 122, 255, 0.18); }}
  .fav-ctx-btn.danger {{ color: #ff453a; }}
  .fav-ctx-btn.danger:hover {{ background: rgba(255, 69, 58, 0.16); }}
  a.fav-item:hover .squircle {{ transform: translateY(-2px) scale(1.03); box-shadow: 0 10px 22px rgba(0,0,0,0.18); }}
  .fav-label {{
    font-size: 12px; font-weight: 500; text-align: center;
    max-width: 88px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  }}
  .privacy-card {{
    display: flex; align-items: center; justify-content: space-between; gap: 16px;
    padding: 16px 20px; border-radius: 16px;
    background: {card_bg}; border: 1px solid {card_border}; box-shadow: {card_shadow};
    backdrop-filter: blur(20px);
  }}
  .privacy-left {{ display: flex; align-items: center; gap: 14px; }}
  .shield-badge {{
    width: 40px; height: 40px; border-radius: 11px; flex: 0 0 auto;
    background: linear-gradient(145deg, #34c759, #24a148);
    display: flex; align-items: center; justify-content: center; color: #ffffff;
    box-shadow: 0 4px 12px rgba(52, 199, 89, 0.30);
  }}
  .privacy-count {{ font-size: 22px; font-weight: 700; letter-spacing: -0.02em; line-height: 1.1; }}
  .privacy-desc {{ font-size: 13px; color: {secondary_fg}; margin-top: 2px; }}
  .privacy-more {{
    display: none; margin-top: 10px; padding: 12px 16px; border-radius: 12px;
    background: {card_bg}; border: 1px solid {card_border}; font-size: 12.5px; color: {secondary_fg};
  }}
  .privacy-more.open {{ display: block; }}
  .pill-list {{ display: flex; flex-wrap: wrap; gap: 10px; }}
  a.closed-pill {{
    display: inline-flex; align-items: center; gap: 8px;
    padding: 9px 14px; border-radius: 999px; text-decoration: none;
    background: {pill_bg}; border: 1px solid {card_border}; color: {primary_fg};
    font-size: 13px; font-weight: 500; box-shadow: 0 2px 8px rgba(0,0,0,0.04);
    transition: background 0.14s ease, transform 0.14s ease;
  }}
  a.closed-pill:hover {{ background: {pill_hover}; transform: translateY(-1px); }}
  .pill-dot {{ width: 8px; height: 8px; border-radius: 50%; background: #007aff; }}
  .info-card {{
    padding: 14px 18px; border-radius: 14px;
    background: {card_bg}; border: 1px solid {card_border};
    font-size: 13px; color: {secondary_fg};
  }}
  .edit-btn {{
    position: fixed; right: 24px; bottom: 22px; z-index: 20;
    padding: 8px 18px; border-radius: 999px; cursor: pointer;
    background: {pill_bg}; border: 1px solid {card_border}; color: {primary_fg};
    font-size: 13px; font-weight: 600; font-family: inherit;
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.12); backdrop-filter: blur(20px);
  }}
  .edit-btn:hover {{ background: {pill_hover}; }}
  .edit-popover {{
    display: none; position: fixed; right: 24px; bottom: 66px; z-index: 30;
    width: 288px; padding: 16px; border-radius: 16px;
    background: {popover_bg}; border: 1px solid {card_border};
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.24); backdrop-filter: blur(28px);
  }}
  .edit-popover.open {{ display: block; }}
  .pop-title {{ font-size: 12px; font-weight: 600; color: {secondary_fg}; margin: 0 0 10px; }}
  .chk-row {{
    display: flex; align-items: center; gap: 10px; padding: 6px 0;
    font-size: 13px; cursor: pointer; user-select: none;
  }}
  .chk-row input {{ accent-color: #007aff; width: 15px; height: 15px; cursor: pointer; }}
  .pop-divider {{ height: 1px; background: {divider_col}; margin: 10px 0 12px; }}
  .bg-swatches {{ display: grid; grid-template-columns: repeat(6, 1fr); gap: 8px; margin-top: 8px; }}
  .swatch {{
    width: 34px; height: 34px; border-radius: 8px; cursor: pointer;
    border: 2px solid transparent; padding: 0;
  }}
  .swatch.active {{ border-color: #007aff; }}
</style>
</head>
<body>
  <div class="container">
    {private_banner}
    <section id="sec-favorites" class="section{fav_hidden}">
      <div class="sec-head"><h2 class="sec-title">Favorites</h2></div>
      <div class="fav-grid">
        {fav_html}
      </div>
    </section>

    <section id="sec-privacy" class="section{priv_hidden}">
      <div class="sec-head"><h2 class="sec-title">Privacy Report</h2></div>
      <div class="privacy-card">
        <div class="privacy-left">
          <div class="shield-badge">
            <svg width="20" height="20" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
              <path d="M8 1.5L13.5 3.7V7.9C13.5 11.3 11.1 13.7 8 14.7C4.9 13.7 2.5 11.3 2.5 7.9V3.7L8 1.5ZM8 3.0V13.2C10.4 12.3 12.1 10.4 12.1 7.9V4.6L8 3.0Z"/>
            </svg>
          </div>
          <div>
            <div class="privacy-count">{blocked_total} trackers prevented</div>
            <div class="privacy-desc">From profiling you by EasyList &amp; EasyPrivacy.</div>
          </div>
        </div>
        <button id="privacy-more-btn" class="link-btn" type="button">Show More</button>
      </div>
      <div id="privacy-more-panel" class="privacy-more">
        Intelligent Tracking Prevention, HTTPS-Only upgrades, and local-only EasyList/EasyPrivacy filtering are active in Chronos Navi. Zero telemetry is sent to external servers.
      </div>
    </section>

    <section id="sec-suggestions" class="section{sug_hidden}">
      <div class="sec-head"><h2 class="sec-title">Suggestions</h2></div>
      <div class="info-card">Frequently visited sites and smart suggestions appear here as you browse.</div>
    </section>

    <section id="sec-reading" class="section{read_hidden}">
      <div class="sec-head"><h2 class="sec-title">Reading List</h2></div>
      <div class="info-card">Save articles from the sidebar to read them later offline in Reader View.</div>
    </section>

    <section id="sec-closed" class="section{closed_hidden}">
      <div class="sec-head">
        <h2 class="sec-title">Recently Closed Tabs</h2>
        <button id="clear-closed-btn" class="link-btn" type="button">Clear All</button>
      </div>
      <div id="closed-list" class="pill-list">
        <a class="closed-pill" href="https://duckduckgo.com"><span class="pill-dot"></span>DuckDuckGo Search</a>
        <a class="closed-pill" href="https://github.com"><span class="pill-dot"></span>GitHub</a>
        <a class="closed-pill" href="https://www.youtube.com"><span class="pill-dot"></span>YouTube</a>
      </div>
    </section>
  </div>

  <div id="fav-ctx-menu" class="fav-ctx-menu" role="menu">
    <button id="fav-ctx-open" class="fav-ctx-btn" type="button">Open in New Tab</button>
    <button id="fav-ctx-delete" class="fav-ctx-btn danger" type="button">Delete Bookmark</button>
  </div>

  <button id="edit-btn" class="edit-btn" type="button">Edit</button>
  <div id="edit-popover" class="edit-popover" role="dialog" aria-label="Customize Start Page">
    <div class="pop-title">Drag to Reorder</div>
    <label class="chk-row"><input type="checkbox" data-target="sec-favorites" {fav_checked} />Favorites</label>
    <label class="chk-row"><input type="checkbox" data-target="sec-suggestions" />Suggestions</label>
    <label class="chk-row"><input type="checkbox" data-target="sec-privacy" {priv_checked} />Privacy Report</label>
    <label class="chk-row"><input type="checkbox" data-target="sec-reading" />Reading List</label>
    <label class="chk-row"><input type="checkbox" data-target="sec-closed" checked />Recently Closed Tabs</label>
    <div class="pop-divider"></div>
    <div class="pop-title">Background Image</div>
    <div class="bg-swatches">
      <button class="swatch active" type="button" data-bg="" style="background:{page_bg}" title="Default"></button>
      <button class="swatch" type="button" data-bg="linear-gradient(145deg,#dbeafe,#ede9fe,#fce7f3)" style="background:linear-gradient(145deg,#dbeafe,#ede9fe,#fce7f3)" title="Sequoia Mist"></button>
      <button class="swatch" type="button" data-bg="linear-gradient(145deg,#ffedd5,#fed7aa,#fecaca)" style="background:linear-gradient(145deg,#ffedd5,#fed7aa,#fecaca)" title="Golden Gate"></button>
      <button class="swatch" type="button" data-bg="linear-gradient(145deg,#cffafe,#bfdbfe,#c7d2fe)" style="background:linear-gradient(145deg,#cffafe,#bfdbfe,#c7d2fe)" title="Ocean Glass"></button>
      <button class="swatch" type="button" data-bg="linear-gradient(145deg,#1e293b,#0f172a)" style="background:linear-gradient(145deg,#1e293b,#0f172a)" title="Midnight Slate"></button>
      <button class="swatch" type="button" data-bg="linear-gradient(145deg,#3b0764,#1e1b4b,#0f172a)" style="background:linear-gradient(145deg,#3b0764,#1e1b4b,#0f172a)" title="Tahoe Dusk"></button>
    </div>
  </div>

  <script>
    (function() {{
      const editBtn = document.getElementById('edit-btn');
      const pop = document.getElementById('edit-popover');
      editBtn.addEventListener('click', function(e) {{
        e.stopPropagation();
        window.location.href = 'https://chronos-action.local/open-start-edit';
      }});
      document.addEventListener('click', function(e) {{
        if (!pop.contains(e.target) && e.target !== editBtn) pop.classList.remove('open');
      }});
      document.querySelectorAll('.chk-row input').forEach(function(cb) {{
        cb.addEventListener('change', function() {{
          const sec = document.getElementById(cb.dataset.target);
          if (sec) sec.classList.toggle('hidden', !cb.checked);
        }});
      }});
      const moreBtn = document.getElementById('privacy-more-btn');
      const morePanel = document.getElementById('privacy-more-panel');
      moreBtn.addEventListener('click', function() {{
        const open = morePanel.classList.toggle('open');
        moreBtn.textContent = open ? 'Show Less' : 'Show More';
      }});
      document.getElementById('clear-closed-btn').addEventListener('click', function() {{
        const list = document.getElementById('closed-list');
        list.innerHTML = '<div class="info-card">No recently closed tabs.</div>';
      }});
      document.querySelectorAll('.swatch').forEach(function(sw) {{
        sw.addEventListener('click', function() {{
          document.querySelectorAll('.swatch').forEach(function(x) {{ x.classList.remove('active'); }});
          sw.classList.add('active');
          document.body.style.background = sw.dataset.bg || '';
        }});
      }});
      const ctxMenu = document.getElementById('fav-ctx-menu');
      const ctxOpen = document.getElementById('fav-ctx-open');
      const ctxDelete = document.getElementById('fav-ctx-delete');
      let ctxUrl = '';
      document.querySelectorAll('a.fav-item').forEach(function(tile) {{
        tile.addEventListener('contextmenu', function(e) {{
          e.preventDefault();
          ctxUrl = tile.dataset.url || tile.getAttribute('href') || '';
          if (!ctxUrl) return;
          ctxMenu.style.left = Math.min(e.clientX, window.innerWidth - 200) + 'px';
          ctxMenu.style.top = Math.min(e.clientY, window.innerHeight - 96) + 'px';
          ctxMenu.classList.add('open');
        }});
      }});
      document.addEventListener('click', function(e) {{
        if (!ctxMenu.contains(e.target)) ctxMenu.classList.remove('open');
      }});
      ctxOpen.addEventListener('click', function() {{
        ctxMenu.classList.remove('open');
        if (ctxUrl) window.location.href = 'https://chronos-action.local/open-new-tab?url=' + encodeURIComponent(ctxUrl);
      }});
      ctxDelete.addEventListener('click', function() {{
        ctxMenu.classList.remove('open');
        if (ctxUrl) window.location.href = 'https://chronos-action.local/delete-bookmark?url=' + encodeURIComponent(ctxUrl);
      }});
    }})();
  </script>
</body>
</html>"##
    );

    format!(
        "data:text/html;charset=utf-8,{}",
        percent_encode_data_uri(&html)
    )
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push('%');
                out.push(hex_digit(other >> 4));
                out.push(hex_digit(other & 0x0F));
            }
        }
    }
    out
}

fn percent_encode_data_uri(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 64);
    for byte in input.bytes() {
        match byte {
            b'#' | b'%' | b'?' | b'\r' | b'\n' => {
                out.push('%');
                out.push(hex_digit(byte >> 4));
                out.push(hex_digit(byte & 0x0F));
            }
            other => out.push(other as char),
        }
    }
    out
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'A' + (nibble - 10)) as char,
    }
}

/// Boots Chronos Navi and blocks until all browser windows close.
pub fn run(
    options: Options,
    cef: Arc<CefController>,
    services: AppServices,
) -> crate::error::AppResult<()> {
    std::fs::create_dir_all(&options.data_dir)?;
    let _ = options.vault_path();
    let _ = vault::schema::SCHEMA_VERSION;

    App::run_component::<ChronosNaviApp>(AppInput {
        options,
        cef,
        services,
        is_private: false,
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_urls_and_queries() {
        assert_eq!(
            normalize_input_url("", SearchEngine::DuckDuckGo),
            START_PAGE_TOKEN
        );
        assert_eq!(
            normalize_input_url("chronos://start", SearchEngine::DuckDuckGo),
            START_PAGE_TOKEN
        );
        assert_eq!(
            normalize_input_url("youtube.com", SearchEngine::DuckDuckGo),
            "https://youtube.com"
        );
        assert_eq!(
            normalize_input_url("chrome://gpu", SearchEngine::DuckDuckGo),
            "chrome://gpu"
        );
        assert_eq!(
            normalize_input_url("localhost:3000", SearchEngine::DuckDuckGo),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_input_url("4k hdr video test", SearchEngine::BraveSearch),
            "https://search.brave.com/search?q=4k+hdr+video+test"
        );
    }

    #[test]
    fn start_page_data_uri_escapes_hash_and_renders_chronos_navi() {
        let uri = start_page_data_url(42, false, true, true, false);
        assert!(uri.starts_with("data:text/html;charset=utf-8,"));
        assert!(!uri.contains('#'));
        assert!(uri.contains("Chronos Navi Start Page"));
        assert!(uri.contains("42 trackers prevented"));
    }

    #[test]
    fn icloud_navigation_triggers_policy_interception() {
        let target = normalize_input_url("icloud.com", SearchEngine::DuckDuckGo);
        assert!(matches!(
            vault::policy::evaluate(&target),
            vault::policy::GuardDecision::Redirect { .. }
        ));
    }

    #[test]
    fn user_data_paths_resolve_under_chronos_navi_user_data() {
        let opts = Options::default();
        let data_str = opts.data_dir.to_string_lossy();
        if std::env::var_os("LOCALAPPDATA").is_some() {
            assert!(
                data_str.ends_with(r"Chronos Navi\UserData"),
                "unexpected data_dir: {data_str}"
            );
        }
        assert_eq!(opts.profile_path(), opts.data_dir.join("Default"));
        assert_eq!(opts.vault_path(), opts.data_dir.join("vault.sqlite"));
    }
}

fn format_bytes(bytes: i64) -> String {
    let b = bytes.max(0) as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / (1024.0 * 1024.0 * 1024.0))
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn parse_opensearch_suggestions(raw: &str) -> Vec<String> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let Some(items) = arr.get(1).and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|v| v.as_str().map(str::trim))
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}
