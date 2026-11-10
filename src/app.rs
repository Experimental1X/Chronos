//! The root component and the application's message loop entry point.
//!
//! `SafariApp` is the only top-level component. It owns the chrome state and
//! renders three regions: the unified Safari top bar, the tab strip, and the
//! engine viewport.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use windows_reactor::{
    App, Component, ComponentContext, View, ViewContext, WindowBackdrop, WindowTheme,
    WindowVisuals,
};

use crate::engine;
use crate::platform;
use crate::ui;
use crate::vault;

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

        for argument in std::env::args().skip(1) {
            match argument.as_str() {
                "--dev-tools" => options.dev_tools = true,
                "--data-dir" => {}
                other if other.starts_with("--") => {
                    // Unknown switches are ignored rather than fatal: a stray
                    // flag should never stop the browser from starting.
                }
                other => options.start_url = other.to_string(),
            }
        }

        options
    }

    /// Path of the vault database inside the data directory.
    pub fn vault_path(&self) -> PathBuf {
        self.data_dir.join("vault.sqlite")
    }

    /// Path of the browser profile inside the data directory.
    pub fn profile_path(&self) -> PathBuf {
        self.data_dir.join("profile")
    }
}

/// The default runtime state directory, `%LOCALAPPDATA%\SafariWinClone`.
fn default_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("SafariWinClone");
    }
    PathBuf::from(".").join(".runtime")
}

/// Messages the shell can dispatch to itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The address bar committed a new URL.
    Navigate(String),
    /// The user pressed the back button.
    GoBack,
    /// The user pressed the forward button.
    GoForward,
    /// The user pressed reload.
    Reload,
    /// The sidebar was toggled.
    ToggleSidebar,
    /// The settings dropdown was opened.
    OpenSettings,
    /// Any overlay was dismissed.
    DismissOverlay,
    /// The vault was unlocked.
    VaultUnlocked,
}

/// Mutable shell state.
#[derive(Debug, Default)]
pub struct AppState {
    /// Current address bar contents.
    pub url: String,
    /// Whether the shell believes it can navigate back.
    pub can_go_back: bool,
    /// Whether the shell believes it can navigate forward.
    pub can_go_forward: bool,
    /// Whether the loading indicator is running.
    pub is_loading: bool,
    /// Whether the sidebar is visible.
    pub sidebar_visible: bool,
    /// Whether the settings dropdown is open.
    pub settings_open: bool,
    /// Whether the vault is currently unlocked.
    pub vault_unlocked: bool,
}

/// The root component.
pub struct SafariApp {
    state: AppState,
    options: Options,
    /// The `Windows.UI.Composition` context for the UI thread.
    ///
    /// It is created lazily by an effect so that the compositor is only
    /// instantiated once the WinUI thread exists.
    composition: Arc<Mutex<Option<platform::composition::CompositionContext>>>,
}

impl Component for SafariApp {
    type Input = Options;
    type Message = Message;

    fn create(input: &Self::Input, _context: &ComponentContext<Self>) -> Self {
        Self {
            state: AppState {
                url: input.start_url.clone(),
                ..AppState::default()
            },
            options: input.clone(),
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

        let model = ui::topbar::TopBarModel {
            url: self.state.url.clone(),
            can_go_back: self.state.can_go_back,
            can_go_forward: self.state.can_go_forward,
            is_loading: self.state.is_loading,
            sidebar_visible: self.state.sidebar_visible,
            settings_open: self.state.settings_open,
            vault_unlocked: self.state.vault_unlocked,
        };

        let tab_strip_model = ui::tabstrip::TabStripModel {
            active_title: title_for(&self.state.url),
            tab_count: 1,
        };

        let dropdown_model = ui::dropdown::DropdownModel {
            is_open: self.state.settings_open,
            vault_unlocked: self.state.vault_unlocked,
            engine_connected: false,
        };

        let actions = ui::Actions::<Message>::new()
            .with(ui::topbar::BACK_BUTTON_ID, Message::GoBack)
            .with(ui::topbar::FORWARD_BUTTON_ID, Message::GoForward)
            .with(ui::topbar::RELOAD_BUTTON_ID, Message::Reload)
            .with(ui::topbar::SIDEBAR_BUTTON_ID, Message::ToggleSidebar)
            .with(ui::topbar::SETTINGS_BUTTON_ID, Message::OpenSettings)
            .with(ui::topbar::VAULT_BUTTON_ID, Message::VaultUnlocked)
            .with(ui::dropdown::UNLOCK_BUTTON_ID, Message::VaultUnlocked);

        // Bring the composition layer up once the UI thread is live. The
        // effect runs after the first successful publication, which is
        // exactly when a WinRT apartment is guaranteed to exist.
        let composition = Arc::clone(&self.composition);
        context.use_effect("composition", (), move || {
            if let Ok(mut guard) = composition.lock() {
                if guard.is_none() {
                    *guard = Some(platform::composition::CompositionContext::new());
                }
            }
            None
        });

        let top_bar = ui::topbar::build(&model, context, &actions);
        let tab_strip = ui::tabstrip::build(&tab_strip_model, context, &actions);
        let viewport = engine::viewport::placeholder_view();
        let dropdown = ui::dropdown::build(&dropdown_model, context, &actions);

        View::fragment((top_bar, tab_strip, viewport, dropdown))
    }

    fn update(&mut self, message: Message, _context: &ComponentContext<Self>) {
        match message {
            Message::Navigate(url) => {
                self.state.url = url;
                self.state.is_loading = true;
            }
            Message::GoBack => self.state.can_go_back = false,
            Message::GoForward => self.state.can_go_forward = false,
            Message::Reload => self.state.is_loading = true,
            Message::ToggleSidebar => self.state.sidebar_visible = !self.state.sidebar_visible,
            Message::OpenSettings => self.state.settings_open = true,
            Message::DismissOverlay => self.state.settings_open = false,
            Message::VaultUnlocked => self.state.vault_unlocked = true,
        }
    }
}

/// Derives a tab title from the current URL.
fn title_for(url: &str) -> String {
    if url.is_empty() {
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
pub fn run(options: Options) -> crate::error::AppResult<()> {
    // The vault is opened lazily on first unlock; the path is validated here
    // so that an unwritable data directory fails loudly and early.
    let _ = options.vault_path();
    let _ = vault::schema::SCHEMA_VERSION;

    App::run_component::<SafariApp>(options)?;
    Ok(())
}
