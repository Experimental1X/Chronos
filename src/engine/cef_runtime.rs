//! Live Chromium Embedded Framework (CEF) runtime integration.
//!
//! Uses `tauri-apps/cef-rs` with `multi_threaded_message_loop = 1` so CEF runs
//! its own browser UI/IO/GPU threads alongside `windows-reactor`'s WinUI 3
//! message loop, hosting an Alloy-style Chromium child `HWND` inside the main
//! application window.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};

use crate::app::Options;
use crate::error::{AppError, AppResult};
use crate::window::NativeWindow;

/// Events emitted by CEF on background threads and consumed by `SafariApp`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    /// The Chromium browser HWND has been created and attached.
    Created,
    /// The main frame's active URL changed.
    AddressChanged(String),
    /// The page title changed.
    TitleChanged(String),
    /// Navigation loading state and history availability changed.
    LoadingStateChanged {
        /// Whether navigation is currently in flight.
        is_loading: bool,
        /// Whether Back navigation is available.
        can_go_back: bool,
        /// Whether Forward navigation is available.
        can_go_forward: bool,
    },
}

/// Physical pixel bounds for the embedded browser child `HWND`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChildBounds {
    /// X offset in parent client pixels.
    pub x: i32,
    /// Y offset in parent client pixels.
    pub y: i32,
    /// Width in pixels.
    pub width: i32,
    /// Height in pixels.
    pub height: i32,
}

/// Shared interface to control the embedded browser from `SafariApp`.
pub struct CefController {
    inner: Arc<imp::CefShared>,
    events_rx: Mutex<Option<Receiver<EngineEvent>>>,
}

impl CefController {
    /// Takes the one-shot event receiver used by `SafariApp`'s background listener.
    pub fn take_event_receiver(&self) -> Option<Receiver<EngineEvent>> {
        self.events_rx.lock().ok().and_then(|mut rx| rx.take())
    }

    /// Ensures the CEF child browser is created under `parent`, or resizes it
    /// to `bounds` if already alive.
    pub fn attach_or_resize(&self, parent: NativeWindow, bounds: ChildBounds, initial_url: &str) {
        self.inner.attach_or_resize(parent, bounds, initial_url);
    }

    /// Shows or hides the CEF child window (for example while an overlay is open).
    pub fn set_visible(&self, visible: bool) {
        self.inner.set_visible(visible);
    }

    /// Re-asserts `HWND_TOP` Z-order on the CEF child window when visible so
    /// WinUI 3 bridge HWNDs never occlude loaded web content.
    pub fn ensure_visible_on_top(&self) {
        self.inner.ensure_visible_on_top();
    }

    /// Navigates the active main frame to `url`.
    pub fn navigate(&self, url: &str) {
        self.inner.navigate(url);
    }

    /// Navigates back in browser history.
    pub fn go_back(&self) {
        self.inner.go_back();
    }

    /// Navigates forward in browser history.
    pub fn go_forward(&self) {
        self.inner.go_forward();
    }

    /// Reloads the active page, or stops loading if `stop` is true.
    pub fn reload_or_stop(&self, stop: bool) {
        self.inner.reload_or_stop(stop);
    }
}

#[cfg(feature = "engine-chromium")]
mod imp {
    use std::time::Duration;

    use cef::*;

    use super::*;
    use crate::engine::process;
    use crate::window::host::{prepare_host_window, set_child_bounds, set_child_visible};

    struct PendingBrowser {
        parent: NativeWindow,
        bounds: ChildBounds,
        url: String,
    }

    struct CefState {
        context_ready: bool,
        browser: Option<Browser>,
        parent: Option<NativeWindow>,
        latest_bounds: Option<ChildBounds>,
        pending: Option<PendingBrowser>,
        visible: bool,
        closed_signal: bool,
    }

    pub(super) struct CefShared {
        state: Mutex<CefState>,
        cv: Condvar,
        events_tx: Mutex<Sender<EngineEvent>>,
    }

    impl CefShared {
        fn new(events_tx: Sender<EngineEvent>) -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(CefState {
                    context_ready: false,
                    browser: None,
                    parent: None,
                    latest_bounds: None,
                    pending: None,
                    visible: true,
                    closed_signal: false,
                }),
                cv: Condvar::new(),
                events_tx: Mutex::new(events_tx),
            })
        }

        fn emit(&self, event: EngineEvent) {
            if let Ok(tx) = self.events_tx.lock() {
                let _ = tx.send(event);
            }
        }

        fn mark_context_ready(self: &Arc<Self>) {
            let pending = {
                let mut guard = self.state.lock().expect("cef state lock");
                guard.context_ready = true;
                guard.pending.take()
            };
            if let Some(req) = pending {
                self.create_browser_on_ui(req);
            }
        }

        fn create_browser_on_ui(self: &Arc<Self>, req: PendingBrowser) {
            prepare_host_window(req.parent, None, true);
            let parent = cef::sys::HWND(req.parent.as_raw().cast());
            let bounds = cef::Rect {
                x: req.bounds.x,
                y: req.bounds.y,
                width: req.bounds.width.max(1),
                height: req.bounds.height.max(1),
            };
            let window_info = WindowInfo {
                runtime_style: cef::sys::cef_runtime_style_t::CEF_RUNTIME_STYLE_ALLOY.into(),
                ..Default::default()
            }
            .set_as_child(parent, &bounds);

            let browser_settings = BrowserSettings {
                background_color: 0xFF16_171D,
                ..Default::default()
            };

            let mut client = ChronosClient::new(Arc::clone(self));
            let url = CefString::from(req.url.as_str());
            browser_host_create_browser(
                Some(&window_info),
                Some(&mut client),
                Some(&url),
                Some(&browser_settings),
                None,
                None,
            );
        }

        fn sync_child_window_on_ui(&self) {
            let (browser, parent, bounds, visible) = {
                let guard = self.state.lock().expect("cef state lock");
                (
                    guard.browser.clone(),
                    guard.parent,
                    guard.latest_bounds,
                    guard.visible,
                )
            };
            let Some(browser) = browser else {
                return;
            };
            let Some(host) = browser.host() else {
                return;
            };
            let hwnd = unsafe { NativeWindow::from_raw(host.window_handle().0.cast()) };
            if !hwnd.is_valid() {
                return;
            }
            if let (Some(parent), Some(bounds)) = (parent, bounds) {
                set_child_bounds(
                    hwnd,
                    parent,
                    bounds.x,
                    bounds.y,
                    bounds.width.max(1),
                    bounds.height.max(1),
                    visible,
                );
                if visible {
                    host.was_resized();
                }
            } else {
                set_child_visible(hwnd, visible);
            }
        }

        pub(super) fn attach_or_resize(
            self: &Arc<Self>,
            parent: NativeWindow,
            bounds: ChildBounds,
            initial_url: &str,
        ) {
            if !parent.is_valid() {
                return;
            }
            prepare_host_window(parent, None, false);

            let mut guard = self.state.lock().expect("cef state lock");
            guard.parent = Some(parent);
            guard.latest_bounds = Some(bounds);
            let visible = guard.visible;

            if guard.browser.is_some() {
                drop(guard);
                if visible {
                    let mut task = SyncChildWindowTask::new(Arc::clone(self));
                    post_task(ThreadId::UI, Some(&mut task));
                }
                return;
            }

            let req = PendingBrowser {
                parent,
                bounds,
                url: initial_url.to_string(),
            };

            if !guard.context_ready {
                guard.pending = Some(req);
                return;
            }
            drop(guard);

            let pending = Arc::new(Mutex::new(Some(req)));
            let mut task = CreateBrowserTask::new(Arc::clone(self), pending);
            post_task(ThreadId::UI, Some(&mut task));
        }

        pub(super) fn set_visible(self: &Arc<Self>, visible: bool) {
            let browser = {
                let mut guard = self.state.lock().expect("cef state lock");
                if guard.visible == visible {
                    return;
                }
                guard.visible = visible;
                guard.browser.clone()
            };
            if let Some(browser) = browser {
                if !visible && let Some(host) = browser.host() {
                    let hwnd = unsafe { NativeWindow::from_raw(host.window_handle().0.cast()) };
                    set_child_visible(hwnd, false);
                }
                let mut task = SyncChildWindowTask::new(Arc::clone(self));
                post_task(ThreadId::UI, Some(&mut task));
            }
        }

        pub(super) fn ensure_visible_on_top(self: &Arc<Self>) {
            let should_raise = {
                let guard = self.state.lock().expect("cef state lock");
                guard.browser.is_some() && guard.visible
            };
            if should_raise {
                let mut task = SyncChildWindowTask::new(Arc::clone(self));
                post_task(ThreadId::UI, Some(&mut task));
            }
        }

        pub(super) fn navigate(&self, url: &str) {
            let mut guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = &guard.browser {
                if let Some(frame) = browser.main_frame() {
                    let target = CefString::from(url);
                    frame.load_url(Some(&target));
                }
            } else if let Some(pending) = &mut guard.pending {
                pending.url = url.to_string();
            }
        }

        pub(super) fn go_back(&self) {
            let guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = &guard.browser
                && browser.can_go_back() != 0
            {
                browser.go_back();
            }
        }

        pub(super) fn go_forward(&self) {
            let guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = &guard.browser
                && browser.can_go_forward() != 0
            {
                browser.go_forward();
            }
        }

        pub(super) fn reload_or_stop(&self, stop: bool) {
            let guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = &guard.browser {
                if stop {
                    browser.stop_load();
                } else {
                    browser.reload();
                }
            }
        }

        fn close_and_wait(self: &Arc<Self>) {
            let browser = {
                let guard = self.state.lock().expect("cef state lock");
                guard.browser.clone()
            };

            if let Some(browser) = browser {
                let mut task = CloseBrowserTask::new(browser);
                post_task(ThreadId::UI, Some(&mut task));

                let mut guard = self.state.lock().expect("cef state lock");
                while guard.browser.is_some() && !guard.closed_signal {
                    let (new_guard, timeout) = self
                        .cv
                        .wait_timeout(guard, Duration::from_secs(3))
                        .expect("cef condvar wait");
                    guard = new_guard;
                    if timeout.timed_out() {
                        break;
                    }
                }
            }
        }
    }

    wrap_app! {
        struct ChronosCefApp {
            shared: Option<Arc<CefShared>>,
        }

        impl App {
            fn on_before_command_line_processing(
                &self,
                _process_type: Option<&CefString>,
                command_line: Option<&mut CommandLine>,
            ) {
                let Some(cmd) = command_line else {
                    return;
                };

                for (name, value) in process::engine_switches() {
                    let key = CefString::from(name);
                    match value {
                        Some(val) => {
                            let val_str = CefString::from(val);
                            cmd.append_switch_with_value(Some(&key), Some(&val_str));
                        }
                        None => cmd.append_switch(Some(&key)),
                    }
                }
                cmd.append_switch(Some(&CefString::from("no-sandbox")));
            }

            fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
                self.shared
                    .as_ref()
                    .map(|shared| ChronosBrowserProcessHandler::new(Arc::clone(shared)))
            }
        }
    }

    wrap_browser_process_handler! {
        struct ChronosBrowserProcessHandler {
            shared: Arc<CefShared>,
        }

        impl BrowserProcessHandler {
            fn on_context_initialized(&self) {
                self.shared.mark_context_ready();
            }
        }
    }

    wrap_client! {
        struct ChronosClient {
            shared: Arc<CefShared>,
        }

        impl Client {
            fn display_handler(&self) -> Option<DisplayHandler> {
                Some(ChronosDisplayHandler::new(Arc::clone(&self.shared)))
            }

            fn life_span_handler(&self) -> Option<LifeSpanHandler> {
                Some(ChronosLifeSpanHandler::new(Arc::clone(&self.shared)))
            }

            fn load_handler(&self) -> Option<LoadHandler> {
                Some(ChronosLoadHandler::new(Arc::clone(&self.shared)))
            }
        }
    }

    wrap_display_handler! {
        struct ChronosDisplayHandler {
            shared: Arc<CefShared>,
        }

        impl DisplayHandler {
            fn on_address_change(
                &self,
                _browser: Option<&mut Browser>,
                frame: Option<&mut Frame>,
                url: Option<&CefString>,
            ) {
                let is_main = frame.is_some_and(|f| f.is_main() != 0);
                if is_main && let Some(url) = url {
                    self.shared.emit(EngineEvent::AddressChanged(url.to_string()));
                }
            }

            fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
                if let Some(title) = title {
                    self.shared.emit(EngineEvent::TitleChanged(title.to_string()));
                }
            }
        }
    }

    wrap_life_span_handler! {
        struct ChronosLifeSpanHandler {
            shared: Arc<CefShared>,
        }

        impl LifeSpanHandler {
            fn on_after_created(&self, browser: Option<&mut Browser>) {
                let Some(browser) = browser.cloned() else {
                    return;
                };
                {
                    let mut guard = self.shared.state.lock().expect("cef state lock");
                    guard.browser = Some(browser);
                }
                self.shared.sync_child_window_on_ui();
                self.shared.emit(EngineEvent::Created);
            }

            fn on_before_close(&self, _browser: Option<&mut Browser>) {
                let mut guard = self.shared.state.lock().expect("cef state lock");
                guard.browser = None;
                guard.closed_signal = true;
                self.shared.cv.notify_all();
            }
        }
    }

    wrap_load_handler! {
        struct ChronosLoadHandler {
            shared: Arc<CefShared>,
        }

        impl LoadHandler {
            fn on_loading_state_change(
                &self,
                _browser: Option<&mut Browser>,
                is_loading: ::std::os::raw::c_int,
                can_go_back: ::std::os::raw::c_int,
                can_go_forward: ::std::os::raw::c_int,
            ) {
                self.shared.emit(EngineEvent::LoadingStateChanged {
                    is_loading: is_loading != 0,
                    can_go_back: can_go_back != 0,
                    can_go_forward: can_go_forward != 0,
                });
            }
        }
    }

    wrap_task! {
        struct CreateBrowserTask {
            shared: Arc<CefShared>,
            pending: Arc<Mutex<Option<PendingBrowser>>>,
        }

        impl Task {
            fn execute(&self) {
                let req = self.pending.lock().expect("pending lock").take();
                if let Some(req) = req {
                    self.shared.create_browser_on_ui(req);
                }
            }
        }
    }

    wrap_task! {
        struct SyncChildWindowTask {
            shared: Arc<CefShared>,
        }

        impl Task {
            fn execute(&self) {
                self.shared.sync_child_window_on_ui();
            }
        }
    }

    wrap_task! {
        struct CloseBrowserTask {
            browser: Browser,
        }

        impl Task {
            fn execute(&self) {
                if let Some(host) = self.browser.host() {
                    host.close_browser(1);
                }
            }
        }
    }

    /// Initializes the CEF API hash and executes a CEF subprocess if this
    /// invocation is a Chromium helper process (`--type=...`).
    ///
    /// Returns `Some(exit_code)` for helper subprocesses, or `None` when
    /// running as the main browser process.
    pub fn execute_subprocess_if_needed() -> Option<i32> {
        let _ = api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
        let args = args::Args::new();
        let mut app = ChronosCefApp::new(None);
        let code = execute_process(
            Some(args.as_main_args()),
            Some(&mut app),
            std::ptr::null_mut(),
        );
        if code >= 0 { Some(code) } else { None }
    }

    /// Owns the initialized CEF runtime for the main browser process.
    pub struct CefRuntime {
        shared: Arc<CefShared>,
        controller: Arc<CefController>,
    }

    impl CefRuntime {
        /// Starts CEF with `multi_threaded_message_loop = 1` and the hardened
        /// Ungoogled/media flags.
        pub fn initialize(options: &Options) -> AppResult<Self> {
            let _ = api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
            std::fs::create_dir_all(&options.data_dir)?;
            std::fs::create_dir_all(options.profile_path())?;

            let (tx, rx) = mpsc::channel();
            let shared = CefShared::new(tx);
            let args = args::Args::new();
            let mut app = ChronosCefApp::new(Some(Arc::clone(&shared)));

            let root_cache_str = options.data_dir.to_string_lossy().into_owned();
            let cache_str = options.profile_path().to_string_lossy().into_owned();
            let mut settings = Settings {
                no_sandbox: 1,
                multi_threaded_message_loop: 1,
                persist_session_cookies: 1,
                background_color: 0xFF16_171D,
                root_cache_path: CefString::from(root_cache_str.as_str()),
                cache_path: CefString::from(cache_str.as_str()),
                ..Default::default()
            };

            if let Ok(exe) = std::env::current_exe()
                && let Some(dir) = exe.parent()
            {
                let dir_str = dir.to_string_lossy().into_owned();
                let locales_str = dir.join("locales").to_string_lossy().into_owned();
                settings.resources_dir_path = CefString::from(dir_str.as_str());
                settings.locales_dir_path = CefString::from(locales_str.as_str());
            }

            let ok = initialize(
                Some(args.as_main_args()),
                Some(&settings),
                Some(&mut app),
                std::ptr::null_mut(),
            );
            if ok != 1 {
                return Err(AppError::Engine("cef::initialize returned failure".into()));
            }

            let controller = Arc::new(CefController {
                inner: Arc::clone(&shared),
                events_rx: Mutex::new(Some(rx)),
            });

            Ok(Self { shared, controller })
        }

        /// Returns a thread-safe handle to control the embedded CEF browser.
        pub fn controller(&self) -> Arc<CefController> {
            Arc::clone(&self.controller)
        }

        /// Gracefully closes active browsers and shuts down CEF.
        pub fn shutdown(self) {
            self.shared.close_and_wait();
            shutdown();
        }
    }
}

#[cfg(not(feature = "engine-chromium"))]
mod imp {
    use super::*;

    pub(super) struct CefShared;

    impl CefShared {
        pub(super) fn attach_or_resize(
            &self,
            _parent: NativeWindow,
            _bounds: ChildBounds,
            _initial_url: &str,
        ) {
        }

        pub(super) fn set_visible(&self, _visible: bool) {}

        pub(super) fn ensure_visible_on_top(&self) {}

        pub(super) fn navigate(&self, _url: &str) {}

        pub(super) fn go_back(&self) {}

        pub(super) fn go_forward(&self) {}

        pub(super) fn reload_or_stop(&self, _stop: bool) {}
    }

    /// No-op when compiled without `engine-chromium`.
    pub fn execute_subprocess_if_needed() -> Option<i32> {
        None
    }

    /// Inert CEF runtime placeholder when compiled without `engine-chromium`.
    pub struct CefRuntime {
        controller: Arc<CefController>,
    }

    impl CefRuntime {
        /// Initializes an inert controller stub.
        pub fn initialize(_options: &Options) -> AppResult<Self> {
            let (_tx, rx) = mpsc::channel();
            Ok(Self {
                controller: Arc::new(CefController {
                    inner: Arc::new(CefShared),
                    events_rx: Mutex::new(Some(rx)),
                }),
            })
        }

        /// Returns the inert controller handle.
        pub fn controller(&self) -> Arc<CefController> {
            Arc::clone(&self.controller)
        }

        /// Shuts down the inert stub.
        pub fn shutdown(self) {}
    }
}

pub use imp::{CefRuntime, execute_subprocess_if_needed};
