//! The root component and the application's message loop entry point.
//!
//! `SafariApp` is the only top-level component. It owns the chrome state and
//! renders three regions: the unified Safari top bar, the tab strip, and the
//! engine viewport hosting the Chromium Embedded Framework child surface.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows_reactor::{
    App, ChildrenControl, Component, ComponentContext, CompositionHostEvent, ElementRef, Grid,
    GridChildExt, GridLength, View, ViewContext, WindowBackdrop, WindowSize, WindowTheme,
    WindowVisuals,
};

use crate::engine::{self, CefController, ChildBounds, EngineEvent};
use crate::platform;
use crate::ui;
use crate::vault;
use crate::window::{self, NativeWindow, chrome};

/// Virtual internal address used for the offline Tahoe Start Page.
const START_PAGE_URL: &str = "chronos://start";

/// YouTube URL used to validate 4K/8K proprietary codec playback (H.264/VP9/AV1).
const YOUTUBE_TEST_URL: &str = "https://www.youtube.com";

/// Offline Tahoe Start Page HTML rendered inside Chromium before network use.
const START_PAGE_HTML: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<title>Start Page</title>
<style>
  :root { color-scheme: dark; }
  body {
    margin: 0;
    min-height: 100vh;
    font-family: "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
    background: radial-gradient(circle at 20% 15%, rgba(48, 86, 150, 0.35), transparent 45%),
                radial-gradient(circle at 80% 80%, rgba(120, 62, 160, 0.25), transparent 50%),
                #16171d;
    color: #f5f5f7;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .shell {
    width: min(760px, 88vw);
    padding: 36px;
    border-radius: 24px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(255, 255, 255, 0.14);
    backdrop-filter: blur(24px);
  }
  h1 { margin: 0 0 8px; font-size: 28px; font-weight: 600; letter-spacing: -0.02em; }
  p { margin: 0 0 24px; color: rgba(245, 245, 247, 0.72); font-size: 14px; }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 14px;
  }
  a.card {
    display: block;
    padding: 16px;
    border-radius: 16px;
    text-decoration: none;
    color: #f5f5f7;
    background: rgba(255, 255, 255, 0.07);
    border: 1px solid rgba(255, 255, 255, 0.10);
    transition: transform 0.15s ease, background 0.15s ease;
  }
  a.card:hover { background: rgba(255, 255, 255, 0.13); transform: translateY(-2px); }
  .title { font-size: 14px; font-weight: 600; margin-bottom: 4px; }
  .sub { font-size: 12px; color: rgba(245, 245, 247, 0.62); }
</style>
</head>
<body>
  <div class="shell">
    <h1>Chronos Start Page</h1>
    <p>Privacy-hardened CEF 150 with proprietary codecs (H.264 / VP9 / AV1) &amp; local SQLite vault.</p>
    <div class="grid">
      <a class="card" href="https://www.youtube.com">
        <div class="title">YouTube</div>
        <div class="sub">4K/8K codec &amp; hardware decode test</div>
      </a>
      <a class="card" href="chrome://gpu">
        <div class="title">GPU &amp; Video</div>
        <div class="sub">Inspect DX11 / D3D11VA hardware acceleration</div>
      </a>
      <a class="card" href="https://html5test.co">
        <div class="title">HTML5 Codecs</div>
        <div class="sub">Verify H.264, MSE, and EME support</div>
      </a>
      <a class="card" href="https://duckduckgo.com">
        <div class="title">DuckDuckGo</div>
        <div class="sub">Private search without telemetry</div>
      </a>
    </div>
  </div>
</body>
</html>
"##;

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
            data_dir: default_data_dir(),
            dev_tools: false,
        }
    }
}

impl Options {
    /// Parses the process command line.
    ///
    /// A bare argument is treated as the start URL; `--dev-tools` opens the
    /// inspector; `--data-dir` relocates the runtime state.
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

    /// Path of the vault database inside `%LOCALAPPDATA%\Chronos\UserData`.
    pub fn vault_path(&self) -> PathBuf {
        self.data_dir.join("vault.sqlite")
    }

    /// Path of the active Chromium profile inside `%LOCALAPPDATA%\Chronos\UserData`.
    pub fn profile_path(&self) -> PathBuf {
        self.data_dir.join("Default")
    }
}

/// The persistent runtime user data directory, `%LOCALAPPDATA%\Chronos\UserData`.
fn default_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA")
        && !local.is_empty()
    {
        return PathBuf::from(local).join("Chronos").join("UserData");
    }
    if let Ok(profile) = std::env::var("USERPROFILE")
        && !profile.is_empty()
    {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Local")
            .join("Chronos")
            .join("UserData");
    }
    PathBuf::from(".").join(".runtime")
}

/// Startup input passed to [`SafariApp`].
#[derive(Clone)]
pub struct AppInput {
    /// Command-line and runtime directory configuration.
    pub options: Options,
    /// Shared CEF controller driving the embedded Chromium view.
    pub cef: Arc<CefController>,
}

impl PartialEq for AppInput {
    fn eq(&self, other: &Self) -> bool {
        self.options == other.options && Arc::ptr_eq(&self.cef, &other.cef)
    }
}

/// Messages dispatched through [`SafariApp`].
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// Editable text inside the address field changed.
    AddressDraftChanged(String),
    /// The user pressed Enter or clicked Go in the address field.
    SubmitAddress,
    /// Navigate directly to a specific URL.
    Navigate(String),
    /// Open the offline Start Page.
    OpenStartPage,
    /// The user pressed Back.
    GoBack,
    /// The user pressed Forward.
    GoForward,
    /// The user pressed Reload or Stop.
    Reload,
    /// Toggle the sidebar visibility flag.
    ToggleSidebar,
    /// Toggle the settings popover and manage child HWND visibility.
    ToggleSettings,
    /// Dismiss any open overlay and reveal the browser surface.
    DismissOverlay,
    /// Toggle the local vault lock state.
    ToggleVault,
    /// The top-level WinUI client area resized (DIPs).
    WindowResized(WindowSize),
    /// The row-2 viewport grid reported composition bounds and DPI scale.
    ViewportMetrics {
        /// Viewport width in DIPs.
        width: f64,
        /// Viewport height in DIPs.
        height: f64,
        /// Scale converting DIPs to physical pixels.
        scale: f64,
    },
    /// Batch of asynchronous browser events reported by CEF.
    EngineEvents(Vec<EngineEvent>),
}

/// Mutable shell state.
#[derive(Debug, Default)]
pub struct AppState {
    /// Normalized URL of the active navigation.
    pub url: String,
    /// Editable address bar contents.
    pub address_draft: String,
    /// Title of the active page.
    pub page_title: String,
    /// Whether the shell can navigate back.
    pub can_go_back: bool,
    /// Whether the shell can navigate forward.
    pub can_go_forward: bool,
    /// Whether navigation is in progress.
    pub is_loading: bool,
    /// Whether the sidebar is visible.
    pub sidebar_visible: bool,
    /// Whether the settings popover is open.
    pub settings_open: bool,
    /// Whether the vault is unlocked.
    pub vault_unlocked: bool,
    /// Whether the CEF child browser HWND has been created.
    pub engine_connected: bool,
    /// Explanation shown when an Apple cloud endpoint is intercepted locally.
    pub policy_notice: Option<String>,
}

/// The root WinUI component driving Chronos.
pub struct SafariApp {
    state: AppState,
    cef: Arc<CefController>,
    viewport_ref: ElementRef<Grid>,
    native_window: Option<NativeWindow>,
    window_size: WindowSize,
    viewport_size_dips: Option<(f64, f64)>,
    viewport_scale: f64,
    has_rasterization_scale: bool,
    events_rx: Option<Arc<Mutex<Receiver<EngineEvent>>>>,
    composition: Arc<Mutex<Option<platform::composition::CompositionContext>>>,
}

impl SafariApp {
    /// Resolves physical pixel child bounds below the unified toolbar and tab strip.
    fn compute_child_bounds(&self, parent: NativeWindow) -> Option<ChildBounds> {
        let win_scale = window::host::window_scale_factor(parent);
        let scale = if self.has_rasterization_scale && self.viewport_scale > 0.0 {
            self.viewport_scale
        } else if win_scale > 0.0 {
            win_scale
        } else {
            1.0
        };
        let chrome_height_dips =
            chrome::SAFARI_METRICS.top_bar_height + chrome::SAFARI_METRICS.tab_strip_height;
        let y = (chrome_height_dips * scale).round() as i32;

        if let Some((client_w, client_h)) = window::host::client_rect_pixels(parent)
            && client_w > 0
            && client_h > y
        {
            return Some(ChildBounds {
                x: 0,
                y,
                width: client_w,
                height: client_h - y,
            });
        }

        let (width_dips, height_dips) = match self.viewport_size_dips {
            Some((width, height)) if width > 0.0 && height > 0.0 => (width, height),
            _ => (
                self.window_size.width,
                (self.window_size.height - chrome_height_dips).max(0.0),
            ),
        };
        let width = (width_dips * scale).round() as i32;
        let height = (height_dips * scale).round() as i32;
        if width <= 0 || height <= 0 {
            return None;
        }
        Some(ChildBounds {
            x: 0,
            y,
            width,
            height,
        })
    }

    /// Attaches or resizes the CEF child HWND to match the current viewport bounds.
    fn sync_viewport(&mut self) {
        let needs_resolve = match self.native_window {
            Some(win) => !window::host::is_window_usable(win),
            None => true,
        };
        if needs_resolve {
            self.native_window = window::resolve_current_window();
        }
        let Some(parent) = self.native_window else {
            return;
        };
        let Some(bounds) = self.compute_child_bounds(parent) else {
            return;
        };
        let initial_url = engine_url_for(&self.state.url);
        self.cef.attach_or_resize(parent, bounds, &initial_url);
        if self.state.settings_open {
            self.cef.set_visible(false);
        }
    }

    /// Applies the Apple-cloud interception policy and drives CEF navigation.
    fn navigate_with_policy(&mut self, raw_target: &str) {
        let normalized = normalize_input_url(raw_target);
        match vault::policy::evaluate(&normalized) {
            vault::policy::GuardDecision::Allow => {
                self.state.policy_notice = None;
                self.state.url = normalized.clone();
                self.state.address_draft = display_url_for(&normalized);
                self.state.is_loading = true;
                if self.state.settings_open {
                    self.state.settings_open = false;
                    self.cef.set_visible(true);
                }
                self.cef.navigate(&engine_url_for(&normalized));
            }
            vault::policy::GuardDecision::Redirect {
                service,
                action,
                local_url,
            } => {
                self.state.policy_notice = Some(format!(
                    "Intercepted {} ({:?} -> {local_url})",
                    service.label(),
                    action
                ));
                self.state.settings_open = true;
                self.cef.set_visible(false);
            }
        }
    }

    /// Applies a single asynchronous browser event from CEF.
    fn apply_engine_event(&mut self, event: EngineEvent) {
        match event {
            EngineEvent::Created => {
                self.state.engine_connected = true;
                self.sync_viewport();
                self.cef.set_visible(!self.state.settings_open);
            }
            EngineEvent::AddressChanged(url) => {
                if url.starts_with("data:text/html") {
                    self.state.url = START_PAGE_URL.to_string();
                    self.state.address_draft.clear();
                    if self.state.page_title.is_empty() {
                        self.state.page_title = "Start Page".to_string();
                    }
                } else {
                    self.state.url = url.clone();
                    self.state.address_draft = url;
                }
                if !self.state.settings_open {
                    self.cef.ensure_visible_on_top();
                }
            }
            EngineEvent::TitleChanged(title) => {
                self.state.page_title = title;
            }
            EngineEvent::LoadingStateChanged {
                is_loading,
                can_go_back,
                can_go_forward,
            } => {
                self.state.is_loading = is_loading;
                self.state.can_go_back = can_go_back;
                self.state.can_go_forward = can_go_forward;
                if !self.state.settings_open {
                    self.cef.ensure_visible_on_top();
                }
            }
        }
    }
}

impl Component for SafariApp {
    type Input = AppInput;
    type Message = Message;

    fn create(input: &Self::Input, context: &ComponentContext<Self>) -> Self {
        let initial = normalize_input_url(&input.options.start_url);
        let address_draft = display_url_for(&initial);
        let events_rx = input
            .cef
            .take_event_receiver()
            .map(|rx| Arc::new(Mutex::new(rx)));

        if let Some(rx) = events_rx.as_ref() {
            spawn_event_listener(context, Arc::clone(rx));
        }

        Self {
            state: AppState {
                url: initial,
                address_draft,
                page_title: "Start Page".to_string(),
                ..AppState::default()
            },
            cef: Arc::clone(&input.cef),
            viewport_ref: ElementRef::new(),
            native_window: None,
            window_size: WindowSize {
                width: 1440.0,
                height: 900.0,
            },
            viewport_size_dips: None,
            viewport_scale: 1.0,
            has_rasterization_scale: false,
            events_rx,
            composition: Arc::new(Mutex::new(None)),
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        // Window-level appearance. `MicaAlt` is the tabbed variant that keeps
        // the material legible behind the unified Safari chrome.
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(WindowBackdrop::MicaAlt)
                .client_size(1440.0, 900.0)
                .theme(WindowTheme::System),
        );
        context.on_window_size(context.callback(Message::WindowResized));

        let window_title = if self.state.page_title.is_empty() {
            "Chronos".to_string()
        } else {
            format!("{} — Chronos", self.state.page_title)
        };
        context.window_title(window_title);

        let top_bar_model = ui::topbar::TopBarModel {
            url: self.state.address_draft.clone(),
            security_glyph: security_glyph_for(&self.state.url).to_string(),
            can_go_back: self.state.can_go_back,
            can_go_forward: self.state.can_go_forward,
            is_loading: self.state.is_loading,
            sidebar_visible: self.state.sidebar_visible,
            settings_open: self.state.settings_open,
            vault_unlocked: self.state.vault_unlocked,
        };

        let tab_title = if self.state.page_title.is_empty() {
            title_for(&self.state.url)
        } else {
            self.state.page_title.clone()
        };
        let tab_strip_model = ui::tabstrip::TabStripModel {
            active_title: tab_title,
            is_loading: self.state.is_loading,
            tab_count: 1,
        };

        let dropdown_model = ui::dropdown::DropdownModel {
            is_open: self.state.settings_open,
            vault_unlocked: self.state.vault_unlocked,
            engine_connected: self.state.engine_connected,
            policy_notice: self.state.policy_notice.clone(),
        };

        // Bring the composition layer up once the UI thread is live.
        let composition = Arc::clone(&self.composition);
        context.use_effect("composition", (), move || {
            if let Ok(mut guard) = composition.lock()
                && guard.is_none()
            {
                *guard = Some(platform::composition::CompositionContext::new());
            }
            None
        });

        // Observe the row-2 Grid to attach and track the CEF child HWND.
        let viewport_ref = self.viewport_ref.clone();
        let sender = context.sender();
        context.use_effect("cef-viewport", (), move || {
            let observation = viewport_ref.observe_composition_host(move |event| match event {
                CompositionHostEvent::Ready {
                    compositor: _,
                    width,
                    height,
                    scale,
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

        let top_bar = ui::topbar::build_interactive(
            &top_bar_model,
            ui::topbar::TopBarCallbacks {
                on_sidebar: context.message(Message::ToggleSidebar),
                on_back: context.message(Message::GoBack),
                on_forward: context.message(Message::GoForward),
                on_reload: context.message(Message::Reload),
                on_address_changed: context.callback(Message::AddressDraftChanged),
                on_submit: context.message(Message::SubmitAddress),
                on_vault: context.message(Message::ToggleVault),
                on_settings: context.message(Message::ToggleSettings),
            },
        );
        let tab_strip = ui::tabstrip::build_interactive(
            &tab_strip_model,
            context.message(Message::OpenStartPage),
        );
        let dropdown = ui::dropdown::build_interactive(
            &dropdown_model,
            ui::dropdown::DropdownCallbacks {
                on_toggle_vault: context.message(Message::ToggleVault),
                on_open_start_page: context.message(Message::OpenStartPage),
                on_open_youtube: context.message(Message::Navigate(YOUTUBE_TEST_URL.to_string())),
                on_close: context.message(Message::DismissOverlay),
            },
        );

        let placeholder = if self.state.engine_connected {
            View::empty()
        } else {
            engine::viewport::placeholder_view()
        };

        let viewport_layer = Grid::new()
            .element_ref(&self.viewport_ref)
            .grid_row(2)
            .children((placeholder, dropdown));

        Grid::new()
            .rows([
                GridLength::Pixel(chrome::SAFARI_METRICS.top_bar_height),
                GridLength::Pixel(chrome::SAFARI_METRICS.tab_strip_height),
                GridLength::Star(1.0),
            ])
            .children((top_bar, tab_strip, viewport_layer))
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::AddressDraftChanged(text) => {
                self.state.address_draft = text;
            }
            Message::SubmitAddress => {
                let draft = self.state.address_draft.clone();
                self.navigate_with_policy(&draft);
            }
            Message::Navigate(target) => {
                self.navigate_with_policy(&target);
            }
            Message::OpenStartPage => {
                self.navigate_with_policy(START_PAGE_URL);
            }
            Message::GoBack => {
                self.cef.go_back();
            }
            Message::GoForward => {
                self.cef.go_forward();
            }
            Message::Reload => {
                self.cef.reload_or_stop(self.state.is_loading);
            }
            Message::ToggleSidebar => {
                self.state.sidebar_visible = !self.state.sidebar_visible;
            }
            Message::ToggleSettings => {
                self.state.settings_open = !self.state.settings_open;
                self.cef.set_visible(!self.state.settings_open);
            }
            Message::DismissOverlay => {
                self.state.settings_open = false;
                self.cef.set_visible(true);
            }
            Message::ToggleVault => {
                self.state.vault_unlocked = !self.state.vault_unlocked;
            }
            Message::WindowResized(size) => {
                self.window_size = size;
                let chrome_height =
                    chrome::SAFARI_METRICS.top_bar_height + chrome::SAFARI_METRICS.tab_strip_height;
                self.viewport_size_dips =
                    Some((size.width, (size.height - chrome_height).max(0.0)));
                self.sync_viewport();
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
                self.sync_viewport();
            }
            Message::EngineEvents(events) => {
                if events.is_empty() {
                    return;
                }
                for event in events {
                    self.apply_engine_event(event);
                }
                if let Some(rx) = self.events_rx.as_ref() {
                    spawn_event_listener(context, Arc::clone(rx));
                }
            }
        }
    }
}

/// Polls `rx` on a Reactor background task and forwards batched events to `update`.
fn spawn_event_listener(
    context: &ComponentContext<SafariApp>,
    rx: Arc<Mutex<Receiver<EngineEvent>>>,
) {
    let _task = context.spawn_background(move |token| {
        let mut batch = Vec::new();
        while !token.is_cancelled() {
            let recv_result = match rx.lock() {
                Ok(guard) => guard.recv_timeout(Duration::from_millis(120)),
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
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        Message::EngineEvents(batch)
    });
}

/// Normalizes user address-bar input into a navigable URL or search query.
pub fn normalize_input_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case(START_PAGE_URL)
        || trimmed.eq_ignore_ascii_case("about:blank")
    {
        return START_PAGE_URL.to_string();
    }
    if trimmed.contains("://")
        || trimmed.starts_with("data:")
        || trimmed.starts_with("about:")
        || trimmed.starts_with("chrome:")
    {
        return trimmed.to_string();
    }
    if !trimmed.contains(' ') && (trimmed.contains('.') || trimmed.starts_with("localhost")) {
        let scheme = if trimmed.starts_with("localhost") {
            "http://"
        } else {
            "https://"
        };
        return format!("{scheme}{trimmed}");
    }
    format!("https://duckduckgo.com/?q={}", percent_encode(trimmed))
}

/// Converts a normalized URL into the actual URL handed to CEF.
fn engine_url_for(normalized: &str) -> String {
    if normalized == START_PAGE_URL || normalized.is_empty() {
        return start_page_data_url();
    }
    normalized.to_string()
}

/// Formats the URL displayed inside the address field.
fn display_url_for(normalized: &str) -> String {
    if normalized == START_PAGE_URL {
        String::new()
    } else {
        normalized.to_string()
    }
}

/// Chooses the security indicator glyph for the address bar pill.
fn security_glyph_for(url: &str) -> &'static str {
    if url.is_empty()
        || url == START_PAGE_URL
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

/// Builds the `data:text/html` URI for the offline Tahoe Start Page.
fn start_page_data_url() -> String {
    format!(
        "data:text/html;charset=utf-8,{}",
        percent_encode_data_uri(START_PAGE_HTML)
    )
}

/// Percent-encodes query components cleanly for DuckDuckGo searches.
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

/// Encodes characters that would truncate or confuse a `data:` URI (notably `#` and `%`).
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

/// Derives a fallback tab title from the current URL.
fn title_for(url: &str) -> String {
    if url.is_empty() || url == START_PAGE_URL {
        return "Start Page".to_string();
    }
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or(url)
        .to_string()
}

/// Boots the shell and blocks until the last window closes.
pub fn run(options: Options, cef: Arc<CefController>) -> crate::error::AppResult<()> {
    std::fs::create_dir_all(&options.data_dir)?;
    // The vault is opened lazily on first unlock; the path is validated here
    // so that an unwritable data directory fails loudly and early.
    let _ = options.vault_path();
    let _ = vault::schema::SCHEMA_VERSION;

    App::run_component::<SafariApp>(AppInput { options, cef })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_urls_and_queries() {
        assert_eq!(normalize_input_url(""), START_PAGE_URL);
        assert_eq!(normalize_input_url("chronos://start"), START_PAGE_URL);
        assert_eq!(normalize_input_url("youtube.com"), "https://youtube.com");
        assert_eq!(
            normalize_input_url("https://www.youtube.com/watch?v=1"),
            "https://www.youtube.com/watch?v=1"
        );
        assert_eq!(normalize_input_url("chrome://gpu"), "chrome://gpu");
        assert_eq!(
            normalize_input_url("localhost:3000"),
            "http://localhost:3000"
        );
        assert_eq!(
            normalize_input_url("4k hdr video test"),
            "https://duckduckgo.com/?q=4k+hdr+video+test"
        );
    }

    #[test]
    fn start_page_data_uri_escapes_hash() {
        let uri = start_page_data_url();
        assert!(uri.starts_with("data:text/html;charset=utf-8,"));
        assert!(!uri.contains('#'));
        assert!(uri.contains("%2316171d"));
    }

    #[test]
    fn icloud_navigation_triggers_policy_interception() {
        let target = normalize_input_url("icloud.com");
        assert!(matches!(
            vault::policy::evaluate(&target),
            vault::policy::GuardDecision::Redirect { .. }
        ));
    }

    #[test]
    fn user_data_paths_resolve_under_chronos_user_data() {
        let opts = Options::default();
        let data_str = opts.data_dir.to_string_lossy();
        if std::env::var_os("LOCALAPPDATA").is_some() {
            assert!(
                data_str.ends_with(r"Chronos\UserData"),
                "unexpected data_dir: {data_str}"
            );
        }
        assert_eq!(opts.profile_path(), opts.data_dir.join("Default"));
        assert_eq!(opts.vault_path(), opts.data_dir.join("vault.sqlite"));
    }
}
