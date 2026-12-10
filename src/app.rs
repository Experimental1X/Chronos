//! The root application shell for Chronos Navi.
//!
//! Each `ChronosNaviApp` component instance owns one top-level WinUI 3 browser
//! window (normal or Private Browsing), managing multi-tab CEF viewports,
//! Compact/Separate Tahoe liquid-glass chrome, Tab Groups, Split View, Sidebar,
//! Privacy Report popover, Quick Vault popover, and global shortcuts.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows_reactor::{
    App, ChildrenControl, Component, ComponentContext, CompositionHostEvent, ElementRef, Grid,
    GridChildExt, GridLength, TextBox, View, ViewContext, WindowBackdrop, WindowSize,
    WindowVisuals,
};

use crate::engine::{CefController, ChildBounds, EngineEvent, WindowId, viewport};
use crate::platform;
use crate::state::{
    AppServices, CrossWindowCommand, START_PAGE_TOKEN, SearchEngine, SettingsPane,
    default_user_data_dir,
};
use crate::tabs::{
    CloseTabOutcome, GroupId, TabBarMode, TabGroupColor, TabId, TabManager, ToolbarItemId,
};
use crate::ui;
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
    TogglePip,
    GoBack,
    GoForward,
    Reload,
    ToggleSidebar,
    TogglePopover(PopoverKind),
    TabOverviewSearchChanged(String),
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
    EngineEvents(Vec<EngineEvent>),
    ExternalSync,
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
}

static NEXT_GLOBAL_TAB_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn alloc_tab_id() -> TabId {
    NEXT_GLOBAL_TAB_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl ChronosNaviApp {
    fn sync_address_from_active(&mut self) {
        let show_full = self.services.snapshot_config().show_full_url;
        if let Some(tab) = self.tabs.active_tab() {
            self.address_draft = display_url_for(&tab.url, show_full, self.address_editing);
        }
    }

    fn capture_tab_thumbnail(&mut self, tab_id: TabId) {
        if self.tabs.is_private_window() {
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
            && let Some(old_path) = self.tabs.set_tab_thumbnail(tab_id, out_path)
        {
            let _ = std::fs::remove_file(old_path);
        }
    }

    fn capture_visible_tab_thumbnails(&mut self) {
        let visible_ids = self.tabs.visible_tab_ids();
        for tid in visible_ids {
            self.capture_tab_thumbnail(tid);
        }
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
        let sidebar_px = if self.sidebar_visible {
            (ui::sidebar::SIDEBAR_WIDTH_DIPS * scale).round() as i32
        } else {
            0
        };
        let popover_px = (self.active_popover.drawer_width() * scale).round() as i32;
        let (left_inset_px, right_inset_px) = match self.active_popover {
            PopoverKind::None | PopoverKind::TabOverview => (sidebar_px, 0),
            PopoverKind::PrivacyReport => (sidebar_px + popover_px, 0),
            PopoverKind::PageMenu
            | PopoverKind::VaultQuick
            | PopoverKind::ShareHandoff
            | PopoverKind::ActionsAndCustomize => (sidebar_px, popover_px),
        };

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
            let claimed = window::host::claim_next_window(&["Navi Settings"]);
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
            let engine_url = engine_url_for(&url, total_blocked, is_private, &cfg);
            self.cef.ensure_tab(
                self.window_id,
                *tab_id,
                parent,
                *bounds,
                &engine_url,
                is_private,
            );
        }

        let overlay_open = self.active_popover == PopoverKind::TabOverview;
        self.cef
            .sync_window_viewports(self.window_id, parent, &specs, overlay_open);
    }

    fn navigate_tab(&mut self, tab_id: TabId, raw_target: &str, context: &ComponentContext<Self>) {
        let cfg = self.services.snapshot_config();
        let normalized = normalize_input_url(raw_target, cfg.search_engine);
        match vault::policy::evaluate(&normalized) {
            vault::policy::GuardDecision::Allow => {
                self.policy_notice = None;
                self.active_popover = PopoverKind::None;
                if let Some(tab) = self.tabs.tab_by_id_mut(tab_id) {
                    tab.url = normalized.clone();
                    tab.reader_active = false;
                    tab.is_loading = true;
                }
                if tab_id == self.tabs.active_tab_id() {
                    self.address_editing = false;
                    self.address_draft = display_url_for(&normalized, cfg.show_full_url, false);
                }
                let engine_url = engine_url_for(
                    &normalized,
                    self.services.ledger.total_blocked(),
                    self.tabs.is_private_window(),
                    &cfg,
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
                self.active_popover = PopoverKind::VaultQuick;
                self.sync_viewports(context);
            }
        }
    }

    fn open_new_tab(&mut self, raw_url: Option<&str>, context: &ComponentContext<Self>) {
        self.capture_visible_tab_thumbnails();
        let cfg = self.services.snapshot_config();
        let target = raw_url
            .map(|u| normalize_input_url(u, cfg.search_engine))
            .unwrap_or_else(|| normalize_input_url(&cfg.home_url, cfg.search_engine));
        let group_id = self.tabs.active_tab().and_then(|t| t.group_id);
        let new_id = alloc_tab_id();
        self.tabs.push_created_tab(new_id, target, group_id, true);
        self.active_popover = PopoverKind::None;
        self.address_editing = false;
        self.sync_address_from_active();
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
                if tab_id == self.tabs.active_tab_id() && !self.address_editing {
                    let show_full = self.services.snapshot_config().show_full_url;
                    self.address_draft = display_url_for(&normalized, show_full, false);
                }
            }
            EngineEvent::TitleChanged { tab_id, title } => {
                if let Some(tab) = self.tabs.tab_by_id_mut(tab_id) {
                    tab.title = title;
                }
            }
            EngineEvent::LoadingStateChanged {
                tab_id,
                is_loading,
                can_go_back,
                can_go_forward,
            } => {
                if let Some(tab) = self.tabs.tab_by_id_mut(tab_id) {
                    tab.is_loading = is_loading;
                    tab.can_go_back = can_go_back;
                    tab.can_go_forward = can_go_forward;
                }
            }
            EngineEvent::OpenTabRequested { url } => {
                self.open_new_tab(Some(&url), context);
            }
            EngineEvent::AppleCloudBlocked { tab_id: _, url } => {
                self.policy_notice = Some(format!(
                    "Blocked cloud credential request to {url}. Use Chronos Navi's offline vault."
                ));
                self.active_popover = PopoverKind::VaultQuick;
                self.sync_viewports(context);
            }
            EngineEvent::Shortcut { action } => {
                self.handle_shortcut(action, context);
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
        }
    }

    fn close_tab_by_id(&mut self, id: TabId, context: &ComponentContext<Self>) {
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
        let default_url = normalize_input_url(&cfg.home_url, cfg.search_engine);
        let next_id = alloc_tab_id();
        let _ = self.tabs.toggle_split_view(next_id, &default_url);
        self.active_popover = PopoverKind::None;
        self.sync_viewports(context);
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
        let input = ui::settings::SettingsInput {
            services: self.services.clone(),
            initial_pane: pane,
        };
        let _ = context.open_window(View::component::<ui::settings::SettingsWindow>(input));
    }
}

impl Drop for ChronosNaviApp {
    fn drop(&mut self) {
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

        let initial_tab_id = alloc_tab_id();
        let start_src = if !input.options.start_url.trim().is_empty() && !input.is_private {
            input.options.start_url.as_str()
        } else {
            cfg.home_url.as_str()
        };
        let initial_url = normalize_input_url(start_src, cfg.search_engine);
        let address_draft = display_url_for(&initial_url, cfg.show_full_url, false);

        spawn_listener(
            context,
            Arc::clone(&events_rx),
            input.services.clone(),
            cfg.version,
        );

        Self {
            window_id,
            options: input.options.clone(),
            tabs: TabManager::new(initial_tab_id, initial_url, input.is_private),
            address_draft,
            address_editing: false,
            sidebar_visible: cfg.tab_bar_mode == TabBarMode::Vertical,
            active_popover: PopoverKind::None,
            tab_overview_search: String::new(),
            thumb_seq: 0,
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
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let cfg = self.services.snapshot_config();
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(WindowBackdrop::Acrylic)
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
        };

        let top_bar = ui::topbar::build_interactive(
            &top_bar_model,
            ui::topbar::TopBarCallbacks {
                address_ref: self.address_ref.clone(),
                on_sidebar: context.message(Message::ToggleSidebar),
                on_back: context.message(Message::GoBack),
                on_forward: context.message(Message::GoForward),
                on_reload: context.message(Message::Reload),
                on_privacy_shield: context
                    .message(Message::TogglePopover(PopoverKind::PrivacyReport)),
                on_page_menu: context.message(Message::TogglePopover(PopoverKind::PageMenu)),
                on_address_changed: context.callback(Message::AddressDraftChanged),
                on_begin_address_edit: context.message(Message::BeginAddressEdit),
                on_submit: context.message(Message::SubmitAddress),
                on_share: context.message(Message::TogglePopover(PopoverKind::ShareHandoff)),
                on_tab_overview: context.message(Message::TogglePopover(PopoverKind::TabOverview)),
                on_reader_mode: context.message(Message::ToggleReaderMode),
                on_pip: context.message(Message::TogglePip),
                on_vault: context.message(Message::TogglePopover(PopoverKind::VaultQuick)),
                on_new_tab: context.message(Message::NewTab(None)),
                on_menu: context.message(Message::TogglePopover(PopoverKind::ActionsAndCustomize)),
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
                    on_select: context.message(Message::SelectTab(tid)),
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

        let sidebar_view = self.build_sidebar_view(&cfg, site_report.total_blocked, context);
        let popover_view = self.build_active_popover(active_url, &site_report, &cfg, context);

        let any_connected = active_tab.is_some_and(|t| t.cef_window.is_some());
        let viewport_placeholder = if any_connected {
            View::empty()
        } else {
            viewport::placeholder_view()
        };

        let main_pane = Grid::new()
            .element_ref(&self.viewport_ref)
            .grid_row(2)
            .grid_column(1)
            .children((viewport_placeholder, popover_view));

        let row0_h = cfg.tab_bar_mode.top_bar_height();
        let row1_h = cfg.tab_bar_mode.tab_strip_height();

        Grid::new()
            .columns([GridLength::Auto, GridLength::Star(1.0)])
            .rows([
                GridLength::Pixel(row0_h),
                GridLength::Pixel(row1_h),
                GridLength::Star(1.0),
            ])
            .children((sidebar_view, top_bar, tab_strip, main_pane))
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::AddressDraftChanged(text) => self.address_draft = text,
            Message::BeginAddressEdit => {
                self.address_editing = true;
                self.sync_address_from_active();
                let _ = self.address_ref.request_focus();
            }
            Message::SubmitAddress => {
                let draft = self.address_draft.clone();
                let id = self.tabs.active_tab_id();
                self.address_editing = false;
                self.navigate_tab(id, &draft, context);
            }
            Message::NavigateActive(target) => {
                let id = self.tabs.active_tab_id();
                self.navigate_tab(id, &target, context);
            }
            Message::NewTab(url) => self.open_new_tab(url.as_deref(), context),
            Message::DuplicateActiveTab => {
                let cur = self.tabs.active_tab().map(|t| t.url.clone());
                self.open_new_tab(cur.as_deref(), context);
            }
            Message::CloseTab(id) => self.close_tab_by_id(id, context),
            Message::SelectTab(id) => {
                if self.active_popover != PopoverKind::TabOverview {
                    self.capture_visible_tab_thumbnails();
                }
                let switched = self.tabs.switch_to(id);
                let closing_overview = self.active_popover == PopoverKind::TabOverview;
                if switched || closing_overview {
                    self.active_popover = PopoverKind::None;
                    self.tab_overview_search.clear();
                    self.address_editing = false;
                    self.sync_address_from_active();
                    self.sync_viewports(context);
                }
            }
            Message::CreateGroupForActiveTab => {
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
            Message::ToggleSplitView => self.toggle_split_view(context),
            Message::SwapSplitPanes => {
                self.tabs.swap_split_panes();
                self.sync_viewports(context);
            }
            Message::ToggleReaderMode => self.toggle_reader_mode(),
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
                self.sidebar_visible = true;
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
            }
            Message::OpenDownloadsFolder => {
                let cfg = self.services.snapshot_config();
                let _ = std::fs::create_dir_all(&cfg.download_dir);
                let _ = std::process::Command::new("explorer")
                    .arg(&cfg.download_dir)
                    .spawn();
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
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
            Message::TogglePip => {
                let id = self.tabs.active_tab_id();
                if let Some(tab) = self.tabs.tab_by_id_mut(id) {
                    tab.pip_active = !tab.pip_active;
                }
                self.cef.toggle_picture_in_picture(id);
            }
            Message::GoBack => self.cef.go_back(self.tabs.active_tab_id()),
            Message::GoForward => self.cef.go_forward(self.tabs.active_tab_id()),
            Message::Reload => {
                let id = self.tabs.active_tab_id();
                let loading = self.tabs.active_tab().is_some_and(|t| t.is_loading);
                self.cef.reload_or_stop(id, loading);
            }
            Message::ToggleSidebar => {
                self.sidebar_visible = !self.sidebar_visible;
                self.sync_viewports(context);
            }
            Message::TogglePopover(kind) => {
                self.vault_error = None;
                let opening_overview = kind == PopoverKind::TabOverview
                    && self.active_popover != PopoverKind::TabOverview;
                if opening_overview {
                    self.capture_visible_tab_thumbnails();
                    self.tab_overview_search.clear();
                }
                self.active_popover = if self.active_popover == kind {
                    PopoverKind::None
                } else {
                    kind
                };
                self.sync_viewports(context);
            }
            Message::TabOverviewSearchChanged(query) => {
                self.tab_overview_search = query;
            }
            Message::DismissOverlay => {
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
            }
            Message::OpenSettings(pane) => {
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
                self.spawn_settings_window(pane, context);
            }
            Message::NewPrivateWindow => {
                self.active_popover = PopoverKind::None;
                self.sync_viewports(context);
                self.spawn_private_window(context);
            }
            Message::OpenDevTools => {
                self.active_popover = PopoverKind::None;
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
            Message::ClearPrivacyStats => self.services.ledger.clear_stats(),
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
                );
            }
            Message::ExternalSync => {
                let cfg = self.services.snapshot_config();
                if cfg.version != self.last_config_version {
                    self.last_config_version = cfg.version;
                    if cfg.tab_bar_mode != self.last_tab_bar_mode {
                        self.last_tab_bar_mode = cfg.tab_bar_mode;
                        if cfg.tab_bar_mode == TabBarMode::Vertical {
                            self.sidebar_visible = true;
                        }
                    }
                    if !self.address_editing {
                        self.sync_address_from_active();
                    }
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
                );
            }
        }
    }
}

impl ChronosNaviApp {
    fn build_sidebar_view(
        &self,
        cfg: &crate::state::BrowserConfigData,
        total_blocked: u64,
        context: &mut ViewContext<Self>,
    ) -> View {
        let vertical_tabs_mode = cfg.tab_bar_mode == TabBarMode::Vertical;
        if !self.sidebar_visible {
            return View::empty();
        }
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
        let favorites = vec![
            ui::sidebar::SidebarFavorite {
                title: "Start Page",
                url: START_PAGE_TOKEN,
                on_open: context.message(Message::NavigateActive(START_PAGE_TOKEN.into())),
            },
            ui::sidebar::SidebarFavorite {
                title: "DuckDuckGo Search",
                url: "https://duckduckgo.com",
                on_open: context.message(Message::NavigateActive("https://duckduckgo.com".into())),
            },
            ui::sidebar::SidebarFavorite {
                title: "YouTube (4K/8K Codecs)",
                url: "https://www.youtube.com",
                on_open: context.message(Message::NavigateActive("https://www.youtube.com".into())),
            },
            ui::sidebar::SidebarFavorite {
                title: "GitHub",
                url: "https://github.com",
                on_open: context.message(Message::NavigateActive("https://github.com".into())),
            },
        ];

        ui::sidebar::build(ui::sidebar::SidebarModel {
            visible: true,
            is_private: self.tabs.is_private_window(),
            vertical_tabs_mode,
            glass_tint: cfg.glass_tint,
            vault_unlocked: self.services.vault.is_unlocked(),
            total_blocked,
            tabs,
            groups,
            favorites,
            on_new_tab: context.message(Message::NewTab(None)),
            on_new_private_window: context.message(Message::NewPrivateWindow),
            on_create_group: context.message(Message::CreateGroupForActiveTab),
            on_open_settings: context.message(Message::OpenSettings(SettingsPane::General)),
        })
    }

    fn build_active_popover(
        &self,
        active_url: &str,
        site_report: &crate::privacy::SitePrivacyReport,
        cfg: &crate::state::BrowserConfigData,
        context: &mut ViewContext<Self>,
    ) -> View {
        match self.active_popover {
            PopoverKind::None => View::empty(),
            PopoverKind::PrivacyReport => {
                let host = crate::privacy::extract_host(&active_url.to_ascii_lowercase())
                    .unwrap_or("Start Page")
                    .to_owned();
                ui::popovers::build_privacy_report(ui::popovers::PrivacyPopoverModel {
                    site_host: host,
                    is_private: self.tabs.is_private_window(),
                    blocker_enabled: self.services.ledger.is_blocker_enabled(),
                    https_only_enabled: self.services.ledger.is_https_only_enabled(),
                    rule_count: self.services.blocker.rule_count(),
                    report: site_report.clone(),
                    on_toggle_blocker: context.callback(Message::TogglePrivacyBlocker),
                    on_toggle_https_only: context.callback(Message::ToggleHttpsOnly),
                    on_clear_stats: context.message(Message::ClearPrivacyStats),
                    on_close: context.message(Message::DismissOverlay),
                })
            }
            PopoverKind::PageMenu => {
                let active_tab = self.tabs.active_tab();
                let host = extract_clean_domain(active_url);
                ui::popovers::build_page_menu(ui::popovers::PageMenuPopoverModel {
                    site_host: host,
                    reader_active: active_tab.is_some_and(|t| t.reader_active),
                    zoom_percent: active_tab.map_or(100, |t| t.zoom_percent),
                    zapper_active: active_tab.is_some_and(|t| t.zapper_active),
                    on_toggle_reader: context.message(Message::ToggleReaderMode),
                    on_zoom_out: context.message(Message::ZoomOut),
                    on_zoom_reset: context.message(Message::ZoomReset),
                    on_zoom_in: context.message(Message::ZoomIn),
                    on_toggle_zapper: context.message(Message::ToggleDistractionZapper),
                    translation_target_label: cfg.translation_target_lang.display_name().to_owned(),
                    on_translate_page: context.message(Message::TranslateActivePage),
                    on_find_on_page: context.message(Message::FindOnPage),
                    on_restore_hidden: context.message(Message::RestoreHiddenItems),
                    on_website_settings: context
                        .message(Message::OpenSettings(SettingsPane::Websites)),
                    on_close: context.message(Message::DismissOverlay),
                })
            }
            PopoverKind::TabOverview => {
                let active_id = self.tabs.active_tab_id();
                let needle = self.tab_overview_search.trim().to_ascii_lowercase();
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
                            title: t.display_title().to_owned(),
                            domain: extract_clean_domain(&t.url),
                            is_active: tid == active_id,
                            is_private: t.is_private,
                            thumbnail_path: t.thumbnail_path.clone(),
                            on_select: context.message(Message::SelectTab(tid)),
                            on_close: context.message(Message::CloseTab(tid)),
                        }
                    })
                    .collect();
                let viewport_width_dips = self
                    .viewport_size_dips
                    .map(|(w, _)| w)
                    .unwrap_or(self.window_size.width);
                ui::popovers::build_tab_overview(ui::popovers::TabOverviewPopoverModel {
                    tabs: cards,
                    total_tabs,
                    search_query: self.tab_overview_search.clone(),
                    viewport_width_dips,
                    split_active: self.tabs.split_view().is_some(),
                    on_search_changed: context.callback(Message::TabOverviewSearchChanged),
                    on_new_tab: context.message(Message::NewTab(None)),
                    on_toggle_split_view: context.message(Message::ToggleSplitView),
                    on_close: context.message(Message::DismissOverlay),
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
                    .map(|c| {
                        let user = c.username.clone();
                        let pass = c.password.clone();
                        ui::popovers::VaultQuickCredential {
                            origin: c.origin,
                            username: c.username,
                            on_autofill: context.message(Message::AutofillCredential {
                                username: user,
                                password: pass,
                            }),
                        }
                    })
                    .collect();

                let cards = self
                    .services
                    .vault
                    .list_payment_cards()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|card| {
                        let masked = card.masked_number();
                        let expiry = format!("{}/{}", card.exp_month, card.exp_year);
                        ui::popovers::VaultQuickCard {
                            label: card.label,
                            masked,
                            expiry,
                            on_autofill: context.message(Message::AutofillPaymentCard {
                                cardholder: card.cardholder,
                                number: card.number,
                                exp_month: card.exp_month,
                                exp_year: card.exp_year,
                                cvc: card.cvc,
                            }),
                        }
                    })
                    .collect();

                ui::popovers::build_vault_quick(ui::popovers::VaultPopoverModel {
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
                    error_banner: self.vault_error.clone(),
                    matches,
                    cards,
                    on_password_changed: context.callback(Message::VaultMasterPasswordDraft),
                    on_toggle_setup_hello: context.callback(Message::VaultToggleSetupHello),
                    on_setup_vault: context.message(Message::VaultSetup),
                    on_unlock_password: context.message(Message::VaultUnlockPassword),
                    on_unlock_hello: context.message(Message::VaultUnlockHello),
                    on_new_username_changed: context.callback(Message::VaultNewUserDraft),
                    on_new_password_changed: context.callback(Message::VaultNewPassDraft),
                    on_save_credential: context.message(Message::VaultSaveCredential),
                    on_lock: context.message(Message::VaultLock),
                    on_open_passwords_settings: context
                        .message(Message::OpenSettings(SettingsPane::AutoFill)),
                    on_close: context.message(Message::DismissOverlay),
                })
            }
            PopoverKind::ShareHandoff => {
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
                ui::popovers::build_share_handoff(ui::popovers::ShareHandoffPopoverModel {
                    title,
                    url: clean_url,
                    status_notice: self.share_notice.clone(),
                    on_native_share: context.message(Message::ShareNative),
                    on_copy_link: context.message(Message::ShareCopyLink),
                    on_save_shortcut: context.message(Message::ShareSaveShortcut),
                    on_close: context.message(Message::DismissOverlay),
                })
            }
            PopoverKind::ActionsAndCustomize => {
                let any_connected = self
                    .tabs
                    .active_tab()
                    .is_some_and(|t| t.cef_window.is_some());
                let toolbar_toggles = [
                    (ToolbarItemId::Sidebar, "Show Sidebar Button"),
                    (ToolbarItemId::PrivacyShield, "Show Privacy Shield"),
                    (ToolbarItemId::Share, "Show Share Button"),
                    (ToolbarItemId::TabOverview, "Show Tab Overview Button"),
                    (ToolbarItemId::ReaderMode, "Show Reader Mode Button"),
                    (ToolbarItemId::Pip, "Show Picture-in-Picture Button"),
                    (ToolbarItemId::PasswordVault, "Show Passwords Vault Button"),
                ]
                .into_iter()
                .map(|(id, label)| {
                    (
                        id,
                        label,
                        context.callback(move |v| Message::ToggleToolbarItem(id, v)),
                    )
                })
                .collect();
                ui::popovers::build_actions_customize(ui::popovers::ActionsPopoverModel {
                    engine_connected: any_connected,
                    tab_bar_mode: cfg.tab_bar_mode,
                    toolbar: cfg.toolbar,
                    policy_notice: self.policy_notice.clone(),
                    on_new_tab: context.message(Message::NewTab(None)),
                    on_duplicate_tab: context.message(Message::DuplicateActiveTab),
                    on_new_private_window: context.message(Message::NewPrivateWindow),
                    on_open_history: context.message(Message::OpenHistoryPanel),
                    on_open_bookmarks: context.message(Message::OpenBookmarksPanel),
                    on_open_downloads: context.message(Message::OpenDownloadsFolder),
                    on_toggle_tab_mode: context.message(Message::ToggleCompactMode),
                    on_toggle_split_view: context.message(Message::ToggleSplitView),
                    on_open_settings: context.message(Message::OpenSettings(SettingsPane::General)),
                    on_open_devtools: context.message(Message::OpenDevTools),
                    on_open_start_page: context
                        .message(Message::NavigateActive(START_PAGE_TOKEN.into())),
                    toolbar_toggles,
                    on_reset_toolbar: context.message(Message::ResetToolbar),
                    on_close: context.message(Message::DismissOverlay),
                })
            }
        }
    }
}

fn spawn_listener(
    context: &ComponentContext<ChronosNaviApp>,
    rx: Arc<Mutex<Receiver<EngineEvent>>>,
    services: AppServices,
    observed_version: u64,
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
) -> String {
    if normalized == START_PAGE_TOKEN || normalized.is_empty() {
        return start_page_data_url(
            blocked_total,
            is_private,
            cfg.show_favorites_on_start,
            cfg.show_privacy_on_start,
        );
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

/// Builds the customizable, branded Chronos Navi Start Page `data:text/html` URI.
pub fn start_page_data_url(
    blocked_total: u64,
    is_private: bool,
    show_favorites: bool,
    show_privacy: bool,
) -> String {
    let title = if is_private {
        "Chronos Navi — Private Browsing"
    } else {
        "Chronos Navi Start Page"
    };
    let subtitle = if is_private {
        "Chronos Navi does not record your browsing history, cookies, or site data once you close this Private Window."
    } else {
        "Privacy-hardened CEF 150 with H.264/VP9/AV1 codecs, EasyList tracker blocking & local encrypted vault."
    };
    let accent = if is_private { "#6b38b5" } else { "#305696" };

    let fav_block = if show_favorites {
        r#"<div class="grid">
      <a class="card" href="https://www.youtube.com">
        <div class="title">YouTube 4K/8K</div>
        <div class="sub">Proprietary H.264 / VP9 / AV1 codec check</div>
      </a>
      <a class="card" href="chrome://gpu">
        <div class="title">GPU &amp; Video</div>
        <div class="sub">Hardware D3D11VA acceleration status</div>
      </a>
      <a class="card" href="https://duckduckgo.com">
        <div class="title">DuckDuckGo</div>
        <div class="sub">Zero-tracking private search</div>
      </a>
      <a class="card" href="https://github.com">
        <div class="title">GitHub</div>
        <div class="sub">Repositories &amp; workflows</div>
      </a>
    </div>"#
    } else {
        ""
    };

    let privacy_block = if show_privacy {
        format!(
            r#"<div class="privacy">
      <span class="privacy-label"><svg class="shield" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 1.5L13.5 3.7V7.9C13.5 11.3 11.1 13.7 8 14.7C4.9 13.7 2.5 11.3 2.5 7.9V3.7L8 1.5ZM8 3.0V13.2C10.4 12.3 12.1 10.4 12.1 7.9V4.6L8 3.0Z"/></svg>Privacy Report</span>
      <strong>{blocked_total} trackers prevented from profiling you</strong>
    </div>"#
        )
    } else {
        String::new()
    };

    let html = format!(
        r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>{title}</title>
<style>
  :root {{ color-scheme: dark; }}
  body {{
    margin: 0; min-height: 100vh;
    font-family: "SF Pro", -apple-system, "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
    background:
      radial-gradient(ellipse 68% 58% at 18% 16%, {accent}66, transparent 62%),
      radial-gradient(ellipse 58% 52% at 84% 20%, rgba(92, 132, 255, 0.30), transparent 60%),
      radial-gradient(ellipse 64% 56% at 78% 86%, rgba(168, 76, 198, 0.34), transparent 62%),
      radial-gradient(ellipse 50% 45% at 22% 84%, rgba(44, 152, 212, 0.24), transparent 60%),
      linear-gradient(145deg, #0d101b 0%, #141224 52%, #111520 100%);
    color: #f5f5f7; display: flex; align-items: center; justify-content: center;
  }}
  .shell {{
    width: min(780px, 88vw); padding: 38px; border-radius: 26px;
    background: linear-gradient(160deg, rgba(255,255,255,0.12), rgba(255,255,255,0.05));
    border: 1px solid rgba(255,255,255,0.18);
    box-shadow: 0 28px 80px rgba(0,0,0,0.45), inset 0 1px 0 rgba(255,255,255,0.22);
    backdrop-filter: blur(28px) saturate(165%);
  }}
  h1 {{ margin: 0 0 8px; font-size: 30px; font-weight: 600; letter-spacing: -0.025em; }}
  p {{ margin: 0 0 24px; color: rgba(245,245,247,0.74); font-size: 14px; line-height: 1.5; }}
  .grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(156px, 1fr)); gap: 14px; margin-bottom: 20px; }}
  a.card {{
    display: block; padding: 16px 18px; border-radius: 16px; text-decoration: none; color: #f5f5f7;
    background: rgba(255,255,255,0.08); border: 1px solid rgba(255,255,255,0.18);
    box-shadow: inset 0 1px 0 rgba(255,255,255,0.16);
    backdrop-filter: blur(24px);
    transition: transform 0.16s ease, background 0.16s ease, border-color 0.16s ease;
  }}
  a.card:hover {{
    background: rgba(255,255,255,0.15); border-color: rgba(255,255,255,0.30);
    transform: translateY(-2px);
  }}
  .title {{ font-size: 14px; font-weight: 600; margin-bottom: 4px; }}
  .sub {{ font-size: 12px; color: rgba(245,245,247,0.66); }}
  .privacy {{
    display: flex; justify-content: space-between; align-items: center; flex-wrap: wrap; gap: 10px;
    padding: 13px 18px; border-radius: 16px; background: rgba(255,255,255,0.08);
    border: 1px solid rgba(255,255,255,0.18); backdrop-filter: blur(24px); font-size: 13px;
  }}
  .privacy-label {{ display: inline-flex; align-items: center; gap: 8px; font-weight: 500; }}
  .shield {{ width: 16px; height: 16px; color: #64d2ff; flex: 0 0 auto; }}
</style>
</head>
<body>
  <div class="shell">
    <h1>{title}</h1>
    <p>{subtitle}</p>
    {fav_block}
    {privacy_block}
  </div>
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
        let uri = start_page_data_url(42, false, true, true);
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
