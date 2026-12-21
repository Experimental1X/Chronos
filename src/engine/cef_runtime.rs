//! Multi-tab, privacy-hardened Chromium Embedded Framework (CEF) runtime integration
//! for Chronos Navi.
//!
//! Uses `tauri-apps/cef-rs` (`multi_threaded_message_loop = 1`) hosting Alloy-style
//! Chromium child `HWND`s inside normal and Private Browsing WinUI 3 windows, with
//! EasyList/EasyPrivacy filtering, HTTPS-Only request upgrading, Split View sizing,
//! Reader Mode / Picture-in-Picture / Autofill JS bridges, and global shortcuts.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use crate::app::Options;
use crate::error::AppResult;
use crate::privacy::{PrivacyBlocker, PrivacyLedger};
use crate::tabs::TabId;
use crate::window::{NativeWindow, ShortcutAction};

/// Logical browser window identifier inside CEF event routing.
pub type WindowId = u64;

/// Events emitted by CEF threads and delivered to owning browser windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    /// A tab's Chromium child `HWND` was created and attached.
    TabCreated {
        tab_id: TabId,
        hwnd: NativeWindow,
    },
    /// A tab's main frame URL changed.
    AddressChanged {
        tab_id: TabId,
        url: String,
    },
    /// A tab's document title changed.
    TitleChanged {
        tab_id: TabId,
        title: String,
    },
    /// A tab's loading progress changed (`0..=1000` mapped to `0.0..=1.0`).
    LoadingProgress {
        tab_id: TabId,
        progress_milli: u16,
    },
    /// Navigation loading state and history stack availability changed.
    LoadingStateChanged {
        tab_id: TabId,
        is_loading: bool,
        can_go_back: bool,
        can_go_forward: bool,
    },
    /// A tab's main frame finished loading (`OnLoadEnd`).
    LoadEnded {
        tab_id: TabId,
        url: String,
    },
    /// The Start Page right-click context menu requested deleting a bookmark.
    DeleteBookmark {
        url: String,
    },
    OpenStartPageEdit,
    TrackerBlocked {
        tab_id: TabId,
    },
    /// A link or popup requested a new tab inside the same window.
    OpenTabRequested {
        url: String,
    },
    /// Apple-cloud authentication URL was blocked by offline vault policy.
    AppleCloudBlocked {
        tab_id: TabId,
        url: String,
    },
    /// A global Safari keyboard shortcut was pressed while CEF held focus.
    Shortcut {
        action: ShortcutAction,
    },
    /// A CEF file download started, progressed, paused, completed, or canceled.
    DownloadUpdated(DownloadRecord),
}

/// Live state of a file download managed by CEF's `DownloadHandler`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRecord {
    pub id: u32,
    pub filename: String,
    pub full_path: String,
    pub url: String,
    pub received_bytes: i64,
    pub total_bytes: i64,
    pub percent: i32,
    pub is_complete: bool,
    pub is_canceled: bool,
    pub is_paused: bool,
    pub is_in_progress: bool,
}

impl DownloadRecord {
    pub fn progress_fraction(&self) -> Option<f64> {
        if self.total_bytes > 0 {
            Some(((self.received_bytes as f64) / (self.total_bytes as f64)).clamp(0.0, 1.0))
        } else if self.percent >= 0 {
            Some(((self.percent as f64) / 100.0).clamp(0.0, 1.0))
        } else {
            None
        }
    }
}

/// User control actions for an active CEF download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadControl {
    Pause,
    Resume,
    Cancel,
}

/// Physical pixel bounds for an embedded browser child `HWND`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChildBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Thread-safe handle shared across all Chronos Navi browser windows.
pub struct CefController {
    inner: Arc<imp::CefShared>,
}

impl CefController {
    /// Registers a browser window event channel and returns `(window_id, rx)`.
    pub fn register_window(&self) -> (WindowId, Receiver<EngineEvent>) {
        self.inner.register_window()
    }

    /// Unregisters a closing window and requests closure of any remaining tabs.
    pub fn unregister_window(&self, window_id: WindowId) {
        self.inner.unregister_window(window_id);
    }

    /// Spawns or attaches the Chromium browser for `(window_id, tab_id)`.
    pub fn ensure_tab(
        &self,
        window_id: WindowId,
        tab_id: TabId,
        parent: NativeWindow,
        bounds: ChildBounds,
        initial_url: &str,
        is_private: bool,
    ) {
        self.inner
            .ensure_tab(window_id, tab_id, parent, bounds, initial_url, is_private);
    }

    /// Atomically positions visible tabs (single or Split View) and hides all others
    /// belonging to `window_id`. When `overlay_open` is true, every tab HWND is hidden.
    pub fn sync_window_viewports(
        &self,
        window_id: WindowId,
        parent: NativeWindow,
        visible_specs: &[(TabId, ChildBounds)],
        overlay_open: bool,
    ) {
        self.inner
            .sync_window_viewports(window_id, parent, visible_specs, overlay_open);
    }

    /// Closes a single tab's underlying CEF browser instance.
    pub fn close_tab(&self, tab_id: TabId) {
        self.inner.close_tab(tab_id);
    }

    /// Navigates `tab_id` to `url`.
    pub fn navigate(&self, tab_id: TabId, url: &str) {
        self.inner.navigate(tab_id, url);
    }

    /// Navigates back in `tab_id`.
    pub fn go_back(&self, tab_id: TabId) {
        self.inner.go_back(tab_id);
    }

    /// Navigates forward in `tab_id`.
    pub fn go_forward(&self, tab_id: TabId) {
        self.inner.go_forward(tab_id);
    }

    /// Reloads `tab_id`, or cancels load if `stop` is true.
    pub fn reload_or_stop(&self, tab_id: TabId, stop: bool) {
        self.inner.reload_or_stop(tab_id, stop);
    }

    /// Explicitly grants or releases Chromium keyboard focus on `tab_id`.
    pub fn set_focus(&self, tab_id: TabId, focus: bool) {
        self.inner.set_focus(tab_id, focus);
    }

    /// Updates the target download directory used by CEF's `DownloadHandler`.
    pub fn set_download_dir(&self, dir: &str) {
        self.inner.set_download_dir(dir);
    }

    /// Force-closes every live CEF browser instance during application teardown.
    pub fn close_all_browsers(&self) {
        self.inner.close_all_browsers();
    }

    /// Pauses, resumes, or cancels an active CEF download by `id`.
    pub fn control_download(&self, id: u32, action: DownloadControl) {
        self.inner.control_download(id, action);
    }

    /// Propagates the active Light/Dark `prefers-color-scheme` to all open web tabs.
    pub fn set_color_scheme(&self, scheme: &'static str) {
        self.inner.set_color_scheme(scheme);
    }

    /// Toggles Safari-style Reader Mode typography overlay on `tab_id`.
    pub fn set_reader_mode(&self, tab_id: TabId, enable: bool) {
        self.inner.execute_script(
            tab_id,
            if enable {
                READER_MODE_ENABLE_JS
            } else {
                READER_MODE_DISABLE_JS
            },
        );
    }

    /// Toggles Picture-in-Picture on the active HTML5 `<video>` element in `tab_id`.
    pub fn toggle_picture_in_picture(&self, tab_id: TabId) {
        self.inner.execute_script(tab_id, PIP_TOGGLE_JS);
    }

    /// Updates the Start Page's live `.privacy-count` counter without reloading the document.
    pub fn sync_start_page_privacy_count(&self, tab_id: TabId, total_blocked: u64) {
        let script = format!(
            "(() => {{ const el = document.querySelector('.privacy-count'); if (el) el.textContent = '{total_blocked} trackers prevented'; }})()"
        );
        self.inner.execute_script(tab_id, &script);
    }

    /// Autofills username and password fields in `tab_id` using safe string literals.
    pub fn autofill_credentials(&self, tab_id: TabId, username: &str, password: &str) {
        let user_lit = js_string_literal(username);
        let pass_lit = js_string_literal(password);
        let script = format!(
            "(() => {{
                const u = {user_lit};
                const p = {pass_lit};
                const pwInputs = Array.from(document.querySelectorAll('input[type=\"password\"]'));
                const userInputs = Array.from(document.querySelectorAll(
                    'input[type=\"email\"],input[type=\"text\"],input[name*=\"user\" i],input[name*=\"login\" i]'
                )).filter(el => el.offsetParent !== null);
                const setVal = (el, val) => {{
                    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set;
                    if (setter) setter.call(el, val); else el.value = val;
                    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
                    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
                }};
                if (userInputs.length > 0 && u) setVal(userInputs[0], u);
                if (pwInputs.length > 0 && p) setVal(pwInputs[0], p);
            }})();"
        );
        self.inner.execute_script(tab_id, &script);
    }

    /// Opens Chromium DevTools inspector for `tab_id`.
    pub fn show_dev_tools(&self, tab_id: TabId) {
        self.inner.show_dev_tools(tab_id);
    }

    /// Sets the CEF zoom level for `tab_id` from a percentage (`50..=300`, `100` = default).
    pub fn set_zoom_percent(&self, tab_id: TabId, percent: u32) {
        let clamped = percent.clamp(50, 300);
        let level = if clamped == 100 {
            0.0
        } else {
            (f64::from(clamped) / 100.0).ln() / 1.2_f64.ln()
        };
        self.inner.set_zoom_level(tab_id, level);
    }

    /// Toggles Safari's "Hide Distracting Items" interactive element zapper on `tab_id`.
    pub fn set_distraction_zapper(&self, tab_id: TabId, enabled: bool) {
        let script = if enabled {
            DISTRACTION_ZAPPER_ENABLE_JS
        } else {
            DISTRACTION_ZAPPER_DISABLE_JS
        };
        self.inner.execute_script(tab_id, script);
    }

    /// Restores all elements previously hidden by the distraction zapper on `tab_id`.
    pub fn restore_hidden_items(&self, tab_id: TabId) {
        self.inner.execute_script(tab_id, DISTRACTION_RESTORE_JS);
    }

    /// Autofills a locally decrypted payment card into checkout form fields in `tab_id`.
    pub fn autofill_payment_card(
        &self,
        tab_id: TabId,
        cardholder: &str,
        number: &str,
        exp_month: &str,
        exp_year: &str,
        cvc: &str,
    ) {
        let holder_lit = js_string_literal(cardholder);
        let num_lit = js_string_literal(number);
        let mm_lit = js_string_literal(exp_month);
        let yy_lit = js_string_literal(exp_year);
        let exp_lit = js_string_literal(&format!("{exp_month}/{exp_year}"));
        let cvc_lit = js_string_literal(cvc);
        let script = format!(
            r#"(() => {{
                const setVal = (sel, val) => {{
                    if (!val) return;
                    const el = document.querySelector(sel);
                    if (!el) return;
                    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set;
                    if (setter) setter.call(el, val); else el.value = val;
                    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
                    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
                }};
                setVal('input[autocomplete="cc-name"],input[name*="cardholder" i],input[name*="ccname" i]', {holder_lit});
                setVal('input[autocomplete="cc-number"],input[name*="cardnumber" i],input[name*="ccnum" i],input[name*="card" i][type="text"]', {num_lit});
                setVal('input[autocomplete="cc-exp-month"],input[name*="exp_month" i],input[name*="expmonth" i]', {mm_lit});
                setVal('input[autocomplete="cc-exp-year"],input[name*="exp_year" i],input[name*="expyear" i]', {yy_lit});
                setVal('input[autocomplete="cc-exp"],input[name*="exp" i]', {exp_lit});
                setVal('input[autocomplete="cc-csc"],input[name*="cvc" i],input[name*="cvv" i]', {cvc_lit});
            }})();"#
        );
        self.inner.execute_script(tab_id, &script);
    }

    /// Translates visible page text via the user-configured local or custom translation endpoint
    /// (default `http://127.0.0.1:5000` for offline LibreTranslate).
    pub fn translate_page(&self, tab_id: TabId, endpoint: &str, target_lang: &str) {
        let base = endpoint.trim().trim_end_matches('/');
        let url = if base.ends_with("/translate") {
            base.to_owned()
        } else {
            format!("{base}/translate")
        };
        let url_lit = js_string_literal(&url);
        let lang_lit = js_string_literal(target_lang);
        let script = format!(
            "(() => {{
                const endpoint = {url_lit};
                const target = {lang_lit};
                const toastId = '__chronos_translate_toast__';
                const showToast = (msg, isErr) => {{
                    let el = document.getElementById(toastId);
                    if (!el) {{
                        el = document.createElement('div');
                        el.id = toastId;
                        el.style.cssText = 'position:fixed;top:14px;right:14px;z-index:2147483647;padding:10px 14px;border-radius:10px;font:12px/1.4 system-ui,sans-serif;color:#fff;box-shadow:0 8px 24px rgba(0,0,0,0.4);max-width:340px;';
                        document.body.appendChild(el);
                    }}
                    el.style.background = isErr ? 'rgba(180,45,45,0.94)' : 'rgba(24,28,36,0.92)';
                    el.textContent = msg;
                    clearTimeout(el.__t);
                    el.__t = setTimeout(() => el.remove(), isErr ? 6000 : 3500);
                }};
                const nodes = Array.from(document.querySelectorAll('h1,h2,h3,h4,p,li,blockquote,figcaption'))
                    .filter(el => el.offsetParent !== null && (el.innerText || '').trim().length > 2)
                    .slice(0, 36);
                if (!nodes.length) {{ showToast('No translatable text found on this page.', false); return; }}
                showToast('Translating ' + nodes.length + ' blocks to ' + target + '...', false);
                (async () => {{
                    let ok = 0;
                    for (const el of nodes) {{
                        const text = el.innerText.trim();
                        if (!text) continue;
                        try {{
                            const res = await fetch(endpoint, {{
                                method: 'POST',
                                headers: {{ 'Content-Type': 'application/json' }},
                                body: JSON.stringify({{ q: text, source: 'auto', target, format: 'text' }})
                            }});
                            if (!res.ok) throw new Error('HTTP ' + res.status);
                            const data = await res.json();
                            if (data && typeof data.translatedText === 'string') {{
                                el.innerText = data.translatedText;
                                ok++;
                            }}
                        }} catch (err) {{
                            showToast('Translation endpoint unreachable (' + endpoint + '). Start local LibreTranslate or configure endpoint in Navi Settings.', true);
                            return;
                        }}
                    }}
                    showToast('Translated ' + ok + ' blocks to ' + target + '.', false);
                }})();
            }})();"
        );
        self.inner.execute_script(tab_id, &script);
    }

    /// Opens a floating in-page Find bar inside `tab_id` (Safari Page Menu -> Find on Page).
    pub fn open_find_on_page(&self, tab_id: TabId) {
        self.inner.execute_script(tab_id, FIND_ON_PAGE_JS);
    }
}

const FIND_ON_PAGE_JS: &str = r#"(() => {
    const id = '__chronos_find_bar__';
    let bar = document.getElementById(id);
    if (bar) {
        const inp = bar.querySelector('input');
        if (inp) { inp.focus(); inp.select(); }
        return;
    }
    bar = document.createElement('div');
    bar.id = id;
    bar.style.cssText = 'position:fixed;top:14px;right:16px;z-index:2147483647;display:flex;align-items:center;gap:6px;padding:8px 10px;border-radius:12px;background:rgba(28,30,36,0.94);border:1px solid rgba(255,255,255,0.22);box-shadow:0 10px 28px rgba(0,0,0,0.45);font:13px system-ui,sans-serif;color:#fff;backdrop-filter:blur(16px);';
    const input = document.createElement('input');
    input.type = 'search';
    input.placeholder = 'Find on page...';
    input.style.cssText = 'width:190px;padding:4px 8px;border-radius:6px;border:1px solid rgba(255,255,255,0.2);background:rgba(255,255,255,0.1);color:#fff;outline:none;font-size:12px;';
    const mkBtn = (label, fn) => {
        const b = document.createElement('button');
        b.textContent = label;
        b.style.cssText = 'padding:4px 8px;border-radius:6px;border:none;background:rgba(255,255,255,0.14);color:#fff;cursor:pointer;font-size:12px;';
        b.onclick = fn;
        return b;
    };
    const doFind = (backwards) => {
        if (!input.value) return;
        window.find(input.value, false, backwards, true, false, false, false);
    };
    input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter') { e.preventDefault(); doFind(e.shiftKey); }
        if (e.key === 'Escape') { bar.remove(); }
    });
    bar.append(
        input,
        mkBtn('Prev', () => doFind(true)),
        mkBtn('Next', () => doFind(false)),
        mkBtn('Done', () => bar.remove())
    );
    document.body.appendChild(bar);
    input.focus();
})();"#;

/// Encodes an arbitrary UTF-8 string safely for inline JavaScript execution.
pub fn js_string_literal(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

const READER_MODE_ENABLE_JS: &str = r#"(() => {
    if (document.getElementById('__chronos_reader_overlay')) return;
    const src = document.querySelector('article, main, [role="main"]') || document.body;
    if (!src) return;
    const title = document.title || location.hostname;
    const overlay = document.createElement('div');
    overlay.id = '__chronos_reader_overlay';
    overlay.style.cssText = 'position:fixed;inset:0;z-index:2147483647;overflow:auto;' +
        'background:#fbf7ef;color:#1c1917;padding:56px 24px 96px;' +
        'font-family:"Georgia","Times New Roman",serif;font-size:19px;line-height:1.72;';
    const wrap = document.createElement('div');
    wrap.style.cssText = 'max-width:700px;margin:0 auto;';
    const h = document.createElement('h1');
    h.textContent = title;
    h.style.cssText = 'font-size:34px;line-height:1.25;margin-bottom:24px;font-weight:700;';
    const body = document.createElement('div');
    const blocks = src.querySelectorAll('h1,h2,h3,p,blockquote,pre,li');
    if (blocks.length > 0) {
        blocks.forEach(n => {
            const t = (n.innerText || '').trim();
            if (t.length > 2) {
                const p = document.createElement(n.tagName === 'PRE' ? 'pre' : 'p');
                p.textContent = t;
                p.style.cssText = 'margin:0 0 16px;';
                body.appendChild(p);
            }
        });
    } else {
        const p = document.createElement('p');
        p.textContent = src.innerText || '';
        body.appendChild(p);
    }
    wrap.appendChild(h);
    wrap.appendChild(body);
    overlay.appendChild(wrap);
    document.body.appendChild(overlay);
})();"#;

const READER_MODE_DISABLE_JS: &str = r#"(() => {
    const el = document.getElementById('__chronos_reader_overlay');
    if (el) el.remove();
})();"#;

const PIP_TOGGLE_JS: &str = r#"(() => {
    if (document.pictureInPictureElement) {
        document.exitPictureInPicture().catch(() => {});
        return;
    }
    const videos = Array.from(document.querySelectorAll('video'))
        .filter(v => v.readyState >= 1 || v.src || v.currentSrc);
    if (videos.length > 0 && videos[0].requestPictureInPicture) {
        videos[0].requestPictureInPicture().catch(() => {});
    }
})();"#;

const DISTRACTION_ZAPPER_ENABLE_JS: &str = r#"(() => {
    if (window.__chronosZapperActive) return;
    window.__chronosZapperActive = true;
    let lastEl = null;
    const onOver = (e) => {
        if (!window.__chronosZapperActive) return;
        const t = e.target;
        if (!t || t === document.body || t === document.documentElement) return;
        if (lastEl && lastEl !== t) lastEl.style.outline = lastEl.dataset.chronosOrigOutline || '';
        lastEl = t;
        if (t.dataset.chronosOrigOutline === undefined) t.dataset.chronosOrigOutline = t.style.outline || '';
        t.style.outline = '2px solid #0A84FF';
    };
    const onClick = (e) => {
        if (!window.__chronosZapperActive) return;
        const t = e.target;
        if (!t || t === document.body || t === document.documentElement) return;
        e.preventDefault();
        e.stopPropagation();
        t.style.outline = t.dataset.chronosOrigOutline || '';
        t.dataset.chronosZapped = '1';
        t.dataset.chronosOrigDisplay = t.style.display || '';
        t.style.display = 'none';
    };
    window.__chronosZapperCleanup = () => {
        window.__chronosZapperActive = false;
        if (lastEl) lastEl.style.outline = lastEl.dataset.chronosOrigOutline || '';
        document.removeEventListener('mouseover', onOver, true);
        document.removeEventListener('click', onClick, true);
    };
    document.addEventListener('mouseover', onOver, true);
    document.addEventListener('click', onClick, true);
})();"#;

const DISTRACTION_ZAPPER_DISABLE_JS: &str = r#"(() => {
    if (window.__chronosZapperCleanup) {
        window.__chronosZapperCleanup();
        window.__chronosZapperCleanup = null;
    }
})();"#;

const DISTRACTION_RESTORE_JS: &str = r#"(() => {
    document.querySelectorAll('[data-chronos-zapped="1"]').forEach((el) => {
        el.style.display = el.dataset.chronosOrigDisplay || '';
        delete el.dataset.chronosZapped;
    });
})();"#;

#[cfg(feature = "engine-chromium")]
mod imp {
    use std::collections::HashMap;
    use std::sync::Condvar;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use cef::*;

    use super::*;
    use crate::engine::process;
    use crate::privacy::BlockDecision;
    use crate::vault::policy::{self, GuardDecision};
    use crate::window::host::{
        classify_shortcut, destroy_child_window, prepare_host_window_multi, set_child_bounds,
        set_child_visible,
    };

    const EVENTFLAG_SHIFT_DOWN: u32 = 1 << 1;
    const EVENTFLAG_CONTROL_DOWN: u32 = 1 << 2;
    const EVENTFLAG_ALT_DOWN: u32 = 1 << 3;

    struct PendingTab {
        window_id: WindowId,
        tab_id: TabId,
        parent: NativeWindow,
        bounds: ChildBounds,
        url: String,
        is_private: bool,
    }

    struct ManagedBrowser {
        window_id: WindowId,
        parent: NativeWindow,
        bounds: ChildBounds,
        visible: bool,
        is_private: bool,
        browser: Option<Browser>,
        hwnd: Option<NativeWindow>,
        url: String,
    }

    struct CefState {
        context_ready: bool,
        browsers: HashMap<TabId, ManagedBrowser>,
        pending: Vec<PendingTab>,
        visible_by_window: HashMap<WindowId, (NativeWindow, Vec<(TabId, ChildBounds)>, bool)>,
        private_contexts: HashMap<WindowId, RequestContext>,
    }

    pub(super) struct CefShared {
        state: Mutex<CefState>,
        cv: Condvar,
        listeners: Mutex<HashMap<WindowId, Sender<EngineEvent>>>,
        next_window_id: AtomicU64,
        blocker: Arc<PrivacyBlocker>,
        ledger: Arc<PrivacyLedger>,
        download_dir: Mutex<String>,
        download_callbacks: Mutex<HashMap<u32, DownloadItemCallback>>,
        download_paused: Mutex<HashMap<u32, bool>>,
        color_scheme: Mutex<&'static str>,
    }

    impl CefShared {
        fn new(blocker: Arc<PrivacyBlocker>, ledger: Arc<PrivacyLedger>) -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(CefState {
                    context_ready: false,
                    browsers: HashMap::new(),
                    pending: Vec::new(),
                    visible_by_window: HashMap::new(),
                    private_contexts: HashMap::new(),
                }),
                cv: Condvar::new(),
                listeners: Mutex::new(HashMap::new()),
                next_window_id: AtomicU64::new(1),
                blocker,
                ledger,
                download_dir: Mutex::new(crate::state::default_downloads_dir()),
                download_callbacks: Mutex::new(HashMap::new()),
                download_paused: Mutex::new(HashMap::new()),
                color_scheme: Mutex::new("dark"),
            })
        }

        pub(super) fn register_window(&self) -> (WindowId, Receiver<EngineEvent>) {
            let id = self.next_window_id.fetch_add(1, Ordering::Relaxed);
            let (tx, rx) = mpsc::channel();
            if let Ok(mut guard) = self.listeners.lock() {
                guard.insert(id, tx);
            }
            (id, rx)
        }

        pub(super) fn unregister_window(self: &Arc<Self>, window_id: WindowId) {
            if let Ok(mut listeners) = self.listeners.lock() {
                listeners.remove(&window_id);
            }
            let to_close: Vec<Browser> = {
                let mut guard = self.state.lock().expect("cef state lock");
                guard.visible_by_window.remove(&window_id);
                guard.private_contexts.remove(&window_id);
                guard.pending.retain(|p| p.window_id != window_id);
                guard
                    .browsers
                    .values()
                    .filter(|b| b.window_id == window_id)
                    .filter_map(|b| b.browser.clone())
                    .collect()
            };
            if !to_close.is_empty() {
                let mut task = CloseBrowsersTask::new(to_close);
                post_task(ThreadId::UI, Some(&mut task));
            }
        }

        fn emit(&self, window_id: WindowId, event: EngineEvent) {
            if let Ok(guard) = self.listeners.lock()
                && let Some(tx) = guard.get(&window_id)
            {
                let _ = tx.send(event);
            }
        }

        fn tab_url(&self, tab_id: TabId) -> String {
            self.state
                .lock()
                .ok()
                .and_then(|g| g.browsers.get(&tab_id).map(|b| b.url.clone()))
                .unwrap_or_default()
        }

        fn mark_context_ready(self: &Arc<Self>) {
            let pending = {
                let mut guard = self.state.lock().expect("cef state lock");
                guard.context_ready = true;
                std::mem::take(&mut guard.pending)
            };
            for req in pending {
                self.create_browser_on_ui(req);
            }
        }

        fn handle_app_relaunch(&self, url: Option<String>) {
            if crate::window::host::is_shutting_down() {
                return;
            }
            let _restored = crate::window::host::restore_and_focus_main_window();
            let target_url = url.unwrap_or_else(|| crate::state::START_PAGE_TOKEN.to_owned());
            let first_win = self
                .listeners
                .lock()
                .ok()
                .and_then(|g| g.keys().copied().min());
            if let Some(wid) = first_win {
                self.emit(wid, EngineEvent::OpenTabRequested { url: target_url });
            }
        }

        pub(super) fn close_all_browsers(&self) {
            let browsers: Vec<Browser> = self
                .state
                .lock()
                .ok()
                .map(|g| {
                    g.browsers
                        .values()
                        .filter_map(|m| m.browser.clone())
                        .collect()
                })
                .unwrap_or_default();
            for browser in browsers {
                if let Some(host) = browser.host() {
                    host.close_browser(1);
                }
            }
        }

        fn create_browser_on_ui(self: &Arc<Self>, req: PendingTab) {
            prepare_host_window_multi(req.parent, &[], true);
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

            let mut private_ctx = if req.is_private {
                let mut guard = self.state.lock().expect("cef state lock");
                let existing = guard.private_contexts.get(&req.window_id).cloned();
                if let Some(ctx) = existing {
                    Some(ctx)
                } else {
                    let ctx_settings = RequestContextSettings {
                        persist_session_cookies: 0,
                        ..Default::default()
                    };
                    let created = request_context_create_context(Some(&ctx_settings), None);
                    if let Some(ref c) = created {
                        guard.private_contexts.insert(req.window_id, c.clone());
                    }
                    created
                }
            } else {
                None
            };

            let mut client = ChronosClient::new(Arc::clone(self), req.window_id, req.tab_id);
            let url = CefString::from(req.url.as_str());
            browser_host_create_browser(
                Some(&window_info),
                Some(&mut client),
                Some(&url),
                Some(&browser_settings),
                None,
                private_ctx.as_mut(),
            );
        }

        fn sync_window_on_ui(&self, window_id: WindowId) {
            let (parent, specs, overlay_open, tabs_snapshot) = {
                let mut guard = self.state.lock().expect("cef state lock");
                let Some((parent, specs, overlay_open)) =
                    guard.visible_by_window.get(&window_id).cloned()
                else {
                    return;
                };
                for (tab_id, entry) in &mut guard.browsers {
                    if entry.window_id != window_id {
                        continue;
                    }
                    if let Some((_, b)) = specs.iter().find(|(id, _)| id == tab_id) {
                        entry.bounds = *b;
                        entry.visible = !overlay_open;
                    } else {
                        entry.visible = false;
                    }
                    entry.parent = parent;
                }
                let list: Vec<(TabId, Option<Browser>, ChildBounds, bool)> = guard
                    .browsers
                    .iter()
                    .filter(|(_, e)| e.window_id == window_id)
                    .map(|(&id, e)| (id, e.browser.clone(), e.bounds, e.visible))
                    .collect();
                (parent, specs, overlay_open, list)
            };

            let active_cefs: Vec<NativeWindow> = tabs_snapshot
                .iter()
                .filter(|(id, _, _, vis)| *vis && specs.iter().any(|(s, _)| s == id))
                .filter_map(|(_, b, _, _)| {
                    b.as_ref()
                        .and_then(|br| br.host())
                        .map(|h| unsafe { NativeWindow::from_raw(h.window_handle().0.cast()) })
                })
                .filter(|w| w.is_valid())
                .collect();

            let mut ordered_tabs = tabs_snapshot;
            ordered_tabs.sort_by_key(|(_, _, _, vis)| !*vis);
            let waiting_for_new_tab = !overlay_open && !specs.is_empty() && active_cefs.is_empty();

            for (id, browser_opt, bounds, visible) in ordered_tabs {
                if !visible && waiting_for_new_tab {
                    continue;
                }
                let Some(browser) = browser_opt else {
                    continue;
                };
                let Some(host) = browser.host() else {
                    continue;
                };
                let hwnd = unsafe { NativeWindow::from_raw(host.window_handle().0.cast()) };
                if !hwnd.is_valid() {
                    continue;
                }
                if let Some((_, spec)) = specs.iter().find(|(s, _)| *s == id) {
                    if visible && !overlay_open {
                        set_child_bounds(
                            hwnd,
                            parent,
                            spec.x,
                            spec.y,
                            spec.width.max(1),
                            spec.height.max(1),
                            true,
                            &active_cefs,
                        );
                        host.was_resized();
                    } else {
                        set_child_visible(hwnd, false);
                        set_child_bounds(
                            hwnd,
                            parent,
                            spec.x,
                            spec.y,
                            spec.width.max(1),
                            spec.height.max(1),
                            false,
                            &[],
                        );
                        host.was_hidden(0);
                        host.was_resized();
                    }
                } else {
                    let _ = bounds;
                    set_child_visible(hwnd, false);
                }
            }
        }

        pub(super) fn ensure_tab(
            self: &Arc<Self>,
            window_id: WindowId,
            tab_id: TabId,
            parent: NativeWindow,
            bounds: ChildBounds,
            initial_url: &str,
            is_private: bool,
        ) {
            if !parent.is_valid() {
                return;
            }
            prepare_host_window_multi(parent, &[], false);

            let mut guard = self.state.lock().expect("cef state lock");
            if guard.browsers.contains_key(&tab_id) {
                return;
            }
            guard.browsers.insert(
                tab_id,
                ManagedBrowser {
                    window_id,
                    parent,
                    bounds,
                    visible: true,
                    is_private,
                    browser: None,
                    hwnd: None,
                    url: initial_url.to_owned(),
                },
            );

            let req = PendingTab {
                window_id,
                tab_id,
                parent,
                bounds,
                url: initial_url.to_owned(),
                is_private,
            };

            if !guard.context_ready {
                guard.pending.push(req);
                return;
            }
            drop(guard);

            let pending = Arc::new(Mutex::new(Some(req)));
            let mut task = CreateTabTask::new(Arc::clone(self), pending);
            post_task(ThreadId::UI, Some(&mut task));
        }

        pub(super) fn sync_window_viewports(
            self: &Arc<Self>,
            window_id: WindowId,
            parent: NativeWindow,
            visible_specs: &[(TabId, ChildBounds)],
            overlay_open: bool,
        ) {
            if !parent.is_valid() {
                return;
            }
            {
                let mut guard = self.state.lock().expect("cef state lock");
                guard
                    .visible_by_window
                    .insert(window_id, (parent, visible_specs.to_vec(), overlay_open));
            }
            let mut task = SyncWindowTask::new(Arc::clone(self), window_id);
            post_task(ThreadId::UI, Some(&mut task));
        }

        pub(super) fn close_tab(self: &Arc<Self>, tab_id: TabId) {
            let browser = {
                let mut guard = self.state.lock().expect("cef state lock");
                guard.pending.retain(|p| p.tab_id != tab_id);
                guard.browsers.get(&tab_id).and_then(|e| {
                    if let Some(hwnd) = e.hwnd {
                        set_child_visible(hwnd, false);
                    }
                    e.browser.clone()
                })
            };
            if let Some(browser) = browser {
                let mut task = CloseBrowsersTask::new(vec![browser]);
                post_task(ThreadId::UI, Some(&mut task));
            }
        }

        pub(super) fn navigate(&self, tab_id: TabId, url: &str) {
            let mut guard = self.state.lock().expect("cef state lock");
            if let Some(entry) = guard.browsers.get_mut(&tab_id) {
                entry.url = url.to_owned();
                if let Some(browser) = &entry.browser
                    && let Some(frame) = browser.main_frame()
                {
                    let target = CefString::from(url);
                    frame.load_url(Some(&target));
                }
            }
            if let Some(pending) = guard.pending.iter_mut().find(|p| p.tab_id == tab_id) {
                pending.url = url.to_owned();
            }
        }

        pub(super) fn go_back(&self, tab_id: TabId) {
            let guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = guard.browsers.get(&tab_id).and_then(|e| e.browser.as_ref())
                && browser.can_go_back() != 0
            {
                browser.go_back();
            }
        }

        pub(super) fn go_forward(&self, tab_id: TabId) {
            let guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = guard.browsers.get(&tab_id).and_then(|e| e.browser.as_ref())
                && browser.can_go_forward() != 0
            {
                browser.go_forward();
            }
        }

        pub(super) fn set_focus(&self, tab_id: TabId, focus: bool) {
            let guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = guard.browsers.get(&tab_id).and_then(|e| e.browser.as_ref())
                && let Some(host) = browser.host()
            {
                host.set_focus(i32::from(focus));
            }
        }

        pub(super) fn reload_or_stop(&self, tab_id: TabId, stop: bool) {
            let guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = guard.browsers.get(&tab_id).and_then(|e| e.browser.as_ref()) {
                if stop {
                    browser.stop_load();
                } else {
                    browser.reload();
                }
            }
        }

        pub(super) fn set_zoom_level(&self, tab_id: TabId, level: f64) {
            let guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = guard.browsers.get(&tab_id).and_then(|e| e.browser.as_ref())
                && let Some(host) = browser.host()
            {
                host.set_zoom_level(level);
            }
        }

        pub(super) fn execute_script(&self, tab_id: TabId, code: &str) {
            let guard = self.state.lock().expect("cef state lock");
            if let Some(browser) = guard.browsers.get(&tab_id).and_then(|e| e.browser.as_ref())
                && let Some(frame) = browser.main_frame()
            {
                let script = CefString::from(code);
                let empty_url = CefString::from("chronos://internal/script");
                frame.execute_java_script(Some(&script), Some(&empty_url), 1);
            }
        }

        pub(super) fn show_dev_tools(&self, tab_id: TabId) {
            let browser = self
                .state
                .lock()
                .ok()
                .and_then(|g| g.browsers.get(&tab_id).and_then(|e| e.browser.clone()));
            if let Some(browser) = browser {
                let mut task = ShowDevToolsTask::new(browser);
                post_task(ThreadId::UI, Some(&mut task));
            }
        }

        pub(super) fn set_download_dir(&self, dir: &str) {
            if let Ok(mut guard) = self.download_dir.lock()
                && !dir.trim().is_empty()
            {
                *guard = dir.trim().to_owned();
            }
        }

        pub(super) fn set_color_scheme(&self, scheme: &'static str) {
            if let Ok(mut guard) = self.color_scheme.lock() {
                *guard = scheme;
            }
            let js = build_color_scheme_sync_js(scheme);
            let tab_ids: Vec<TabId> = self
                .state
                .lock()
                .map(|g| g.browsers.keys().copied().collect())
                .unwrap_or_default();
            for tid in tab_ids {
                self.execute_script(tid, &js);
            }
        }

        pub(super) fn control_download(self: &Arc<Self>, id: u32, action: DownloadControl) {
            if let Ok(mut paused) = self.download_paused.lock() {
                match action {
                    DownloadControl::Pause => {
                        paused.insert(id, true);
                    }
                    DownloadControl::Resume => {
                        paused.insert(id, false);
                    }
                    DownloadControl::Cancel => {
                        paused.remove(&id);
                    }
                }
            }
            let mut task = DownloadControlTask::new(Arc::clone(self), id, action);
            post_task(ThreadId::UI, Some(&mut task));
        }

        fn close_all_and_wait(self: &Arc<Self>) {
            let browsers: Vec<Browser> = {
                let guard = self.state.lock().expect("cef state lock");
                guard
                    .browsers
                    .values()
                    .filter_map(|b| b.browser.clone())
                    .collect()
            };
            if browsers.is_empty() {
                return;
            }
            let mut task = CloseBrowsersTask::new(browsers);
            post_task(ThreadId::UI, Some(&mut task));

            let mut guard = self.state.lock().expect("cef state lock");
            while guard.browsers.values().any(|b| b.browser.is_some()) {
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
                let cfg = crate::state::BrowserConfigData::load_from_dir(
                    &crate::state::default_user_data_dir(),
                );
                if cfg.doh_enabled
                    && let Some(doh_url) = cfg.doh_provider.template_url(&cfg.custom_doh_url)
                {
                    cmd.append_switch_with_value(
                        Some(&CefString::from("dns-over-https-mode")),
                        Some(&CefString::from("secure")),
                    );
                    cmd.append_switch_with_value(
                        Some(&CefString::from("dns-over-https-templates")),
                        Some(&CefString::from(doh_url.as_str())),
                    );
                }
                if cfg.strict_anti_fingerprinting {
                    cmd.append_switch(Some(&CefString::from(
                        "fingerprinting-canvas-image-data-noise",
                    )));
                    cmd.append_switch(Some(&CefString::from("disable-webgl-draft-extensions")));
                    cmd.append_switch_with_value(
                        Some(&CefString::from("force-webrtc-ip-handling-policy")),
                        Some(&CefString::from("disable_non_proxied_udp")),
                    );
                }
                let proxy = cfg.custom_proxy_url.trim();
                if !proxy.is_empty() {
                    cmd.append_switch_with_value(
                        Some(&CefString::from("proxy-server")),
                        Some(&CefString::from(proxy)),
                    );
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

            fn on_already_running_app_relaunch(
                &self,
                command_line: Option<&mut CommandLine>,
                _current_directory: Option<&CefString>,
            ) -> ::std::os::raw::c_int {
                let mut url_to_open: Option<String> = None;
                if let Some(cmd) = command_line {
                    let raw = CefString::from(&cmd.command_line_string()).to_string();
                    for tok in raw.split_whitespace().skip(1) {
                        let clean = tok.trim_matches('"');
                        if !clean.is_empty() && !clean.starts_with('-') {
                            url_to_open = Some(clean.to_owned());
                            break;
                        }
                    }
                }
                self.shared.handle_app_relaunch(url_to_open);
                // Always return 1 (true) so CEF never falls back to a stock Chromium window.
                1
            }
        }
    }

    wrap_client! {
        struct ChronosClient {
            shared: Arc<CefShared>,
            window_id: WindowId,
            tab_id: TabId,
        }

        impl Client {
            fn display_handler(&self) -> Option<DisplayHandler> {
                Some(ChronosDisplayHandler::new(
                    Arc::clone(&self.shared),
                    self.window_id,
                    self.tab_id,
                ))
            }

            fn life_span_handler(&self) -> Option<LifeSpanHandler> {
                Some(ChronosLifeSpanHandler::new(
                    Arc::clone(&self.shared),
                    self.window_id,
                    self.tab_id,
                ))
            }

            fn load_handler(&self) -> Option<LoadHandler> {
                Some(ChronosLoadHandler::new(
                    Arc::clone(&self.shared),
                    self.window_id,
                    self.tab_id,
                ))
            }

            fn request_handler(&self) -> Option<RequestHandler> {
                Some(ChronosRequestHandler::new(
                    Arc::clone(&self.shared),
                    self.window_id,
                    self.tab_id,
                ))
            }

            fn download_handler(&self) -> Option<DownloadHandler> {
                Some(ChronosDownloadHandler::new(
                    Arc::clone(&self.shared),
                    self.window_id,
                ))
            }

            fn keyboard_handler(&self) -> Option<KeyboardHandler> {
                Some(ChronosKeyboardHandler::new(
                    Arc::clone(&self.shared),
                    self.window_id,
                ))
            }
        }
    }

    wrap_display_handler! {
        struct ChronosDisplayHandler {
            shared: Arc<CefShared>,
            window_id: WindowId,
            tab_id: TabId,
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
                    let s = url.to_string();
                    if let Ok(mut guard) = self.shared.state.lock()
                        && let Some(entry) = guard.browsers.get_mut(&self.tab_id)
                    {
                        entry.url = s.clone();
                    }
                    self.shared.emit(
                        self.window_id,
                        EngineEvent::AddressChanged {
                            tab_id: self.tab_id,
                            url: s,
                        },
                    );
                }
            }

            fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
                if let Some(title) = title {
                    self.shared.emit(
                        self.window_id,
                        EngineEvent::TitleChanged {
                            tab_id: self.tab_id,
                            title: title.to_string(),
                        },
                    );
                }
            }

            fn on_loading_progress_change(&self, _browser: Option<&mut Browser>, progress: f64) {
                let clamped = (progress.clamp(0.0, 1.0) * 1000.0).round() as u16;
                self.shared.emit(
                    self.window_id,
                    EngineEvent::LoadingProgress {
                        tab_id: self.tab_id,
                        progress_milli: clamped,
                    },
                );
            }
        }
    }

    wrap_life_span_handler! {
        struct ChronosLifeSpanHandler {
            shared: Arc<CefShared>,
            window_id: WindowId,
            tab_id: TabId,
        }

        impl LifeSpanHandler {
            fn on_after_created(&self, browser: Option<&mut Browser>) {
                let Some(browser) = browser.cloned() else {
                    return;
                };
                let hwnd = browser
                    .host()
                    .map(|h| unsafe { NativeWindow::from_raw(h.window_handle().0.cast()) })
                    .unwrap_or(unsafe { NativeWindow::from_raw(std::ptr::null_mut()) });

                if let Ok(mut guard) = self.shared.state.lock()
                    && let Some(entry) = guard.browsers.get_mut(&self.tab_id)
                {
                    entry.browser = Some(browser);
                    if hwnd.is_valid() {
                        entry.hwnd = Some(hwnd);
                    }
                }
                self.shared.sync_window_on_ui(self.window_id);
                self.shared.emit(
                    self.window_id,
                    EngineEvent::TabCreated {
                        tab_id: self.tab_id,
                        hwnd,
                    },
                );
            }

            fn on_before_popup(
                &self,
                _browser: Option<&mut Browser>,
                _frame: Option<&mut Frame>,
                _popup_id: ::std::os::raw::c_int,
                target_url: Option<&CefString>,
                _target_frame_name: Option<&CefString>,
                _target_disposition: WindowOpenDisposition,
                _user_gesture: ::std::os::raw::c_int,
                _popup_features: Option<&PopupFeatures>,
                _window_info: Option<&mut WindowInfo>,
                _client: Option<&mut Option<Client>>,
                _settings: Option<&mut BrowserSettings>,
                _extra_info: Option<&mut Option<DictionaryValue>>,
                _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
            ) -> ::std::os::raw::c_int {
                if let Some(url) = target_url {
                    let s = url.to_string();
                    let lower = s.to_ascii_lowercase();
                    if !s.is_empty()
                        && lower != "about:blank"
                        && !lower.starts_with("chrome-extension://")
                    {
                        self.shared
                            .emit(self.window_id, EngineEvent::OpenTabRequested { url: s });
                    }
                }
                // Always return 1 so CEF never spawns an unstyled raw Chromium popup window.
                1
            }

            fn do_close(&self, browser: Option<&mut Browser>) -> ::std::os::raw::c_int {
                if let Some(browser) = browser
                    && let Some(host) = browser.host()
                {
                    let hwnd = unsafe { NativeWindow::from_raw(host.window_handle().0.cast()) };
                    if hwnd.is_valid() {
                        set_child_visible(hwnd, false);
                        destroy_child_window(hwnd);
                    }
                }
                // Return 1 (true) so CEF never sends WM_CLOSE to the parent WinUI 3 window.
                1
            }

            fn on_before_close(&self, _browser: Option<&mut Browser>) {
                let mut guard = self.shared.state.lock().expect("cef state lock");
                guard.browsers.remove(&self.tab_id);
                self.shared.cv.notify_all();
            }
        }
    }

    wrap_load_handler! {
        struct ChronosLoadHandler {
            shared: Arc<CefShared>,
            window_id: WindowId,
            tab_id: TabId,
        }

        impl LoadHandler {
            fn on_loading_state_change(
                &self,
                _browser: Option<&mut Browser>,
                is_loading: ::std::os::raw::c_int,
                can_go_back: ::std::os::raw::c_int,
                can_go_forward: ::std::os::raw::c_int,
            ) {
                if is_loading == 0 {
                    let scheme = self
                        .shared
                        .color_scheme
                        .lock()
                        .map(|g| *g)
                        .unwrap_or("dark");
                    let js = build_color_scheme_sync_js(scheme);
                    self.shared.execute_script(self.tab_id, &js);
                }
                self.shared.emit(
                    self.window_id,
                    EngineEvent::LoadingStateChanged {
                        tab_id: self.tab_id,
                        is_loading: is_loading != 0,
                        can_go_back: can_go_back != 0,
                        can_go_forward: can_go_forward != 0,
                    },
                );
            }

            fn on_load_end(
                &self,
                _browser: Option<&mut Browser>,
                frame: Option<&mut Frame>,
                _http_status_code: ::std::os::raw::c_int,
            ) {
                if frame.is_some_and(|f| f.is_main() != 0) {
                    let url = self.shared.tab_url(self.tab_id);
                    self.shared.emit(
                        self.window_id,
                        EngineEvent::LoadEnded {
                            tab_id: self.tab_id,
                            url,
                        },
                    );
                }
            }
        }
    }

    wrap_request_handler! {
        struct ChronosRequestHandler {
            shared: Arc<CefShared>,
            window_id: WindowId,
            tab_id: TabId,
        }

        impl RequestHandler {
            fn resource_request_handler(
                &self,
                _browser: Option<&mut Browser>,
                _frame: Option<&mut Frame>,
                _request: Option<&mut Request>,
                _is_navigation: ::std::os::raw::c_int,
                _is_download: ::std::os::raw::c_int,
                request_initiator: Option<&CefString>,
                _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
            ) -> Option<ResourceRequestHandler> {
                let initiator = request_initiator.map(|s| s.to_string()).unwrap_or_default();
                Some(ChronosResourceRequestHandler::new(
                    Arc::clone(&self.shared),
                    self.window_id,
                    self.tab_id,
                    initiator,
                ))
            }
        }
    }

    wrap_resource_request_handler! {
        struct ChronosResourceRequestHandler {
            shared: Arc<CefShared>,
            window_id: WindowId,
            tab_id: TabId,
            initiator: String,
        }

        impl ResourceRequestHandler {
            fn on_before_resource_load(
                &self,
                _browser: Option<&mut Browser>,
                frame: Option<&mut Frame>,
                request: Option<&mut Request>,
                _callback: Option<&mut Callback>,
            ) -> ReturnValue {
                let Some(req) = request else {
                    return ReturnValue::CONTINUE;
                };
                let url = CefString::from(&req.url()).to_string();
                let res_type = req.resource_type();

                if res_type == ResourceType::MAIN_FRAME {
                    if let Some(encoded) = url
                        .strip_prefix("chronos-action://delete-bookmark?url=")
                        .or_else(|| {
                            url.strip_prefix("https://chronos-action.local/delete-bookmark?url=")
                        })
                    {
                        self.shared.emit(
                            self.window_id,
                            EngineEvent::DeleteBookmark {
                                url: percent_decode_url(encoded),
                            },
                        );
                        return ReturnValue::CANCEL;
                    }
                    if let Some(encoded) = url
                        .strip_prefix("chronos-action://open-new-tab?url=")
                        .or_else(|| {
                            url.strip_prefix("https://chronos-action.local/open-new-tab?url=")
                        })
                    {
                        self.shared.emit(
                            self.window_id,
                            EngineEvent::OpenTabRequested {
                                url: percent_decode_url(encoded),
                            },
                        );
                        return ReturnValue::CANCEL;
                    }
                    if url.starts_with("chronos-action://open-start-edit")
                        || url.starts_with("https://chronos-action.local/open-start-edit")
                    {
                        self.shared
                            .emit(self.window_id, EngineEvent::OpenStartPageEdit);
                        return ReturnValue::CANCEL;
                    }
                    if let GuardDecision::Redirect { .. } = policy::evaluate(&url) {
                        self.shared.emit(
                            self.window_id,
                            EngineEvent::AppleCloudBlocked {
                                tab_id: self.tab_id,
                                url,
                            },
                        );
                        return ReturnValue::CANCEL;
                    }
                    if req.is_read_only() == 0
                        && let Some(upgraded) = self.shared.ledger.maybe_upgrade_https(&url)
                    {
                        let target = CefString::from(upgraded.as_str());
                        req.set_url(Some(&target));
                    }
                    return ReturnValue::CONTINUE;
                }

                if self.shared.ledger.is_blocker_enabled() {
                    let first_party = {
                        let tab_u = self.shared.tab_url(self.tab_id);
                        if tab_u.starts_with("http://") || tab_u.starts_with("https://") {
                            tab_u
                        } else {
                            let frame_u = frame
                                .as_ref()
                                .map(|f| CefString::from(&f.url()).to_string())
                                .unwrap_or_default();
                            if frame_u.starts_with("http://") || frame_u.starts_with("https://") {
                                frame_u
                            } else if self.initiator.starts_with("http://")
                                || self.initiator.starts_with("https://")
                            {
                                self.initiator.clone()
                            } else {
                                let fp =
                                    CefString::from(&req.first_party_for_cookies()).to_string();
                                if fp.is_empty() { tab_u } else { fp }
                            }
                        }
                    };
                    if let BlockDecision::Block {
                        domain, category, ..
                    } = self.shared.blocker.evaluate(&url, &first_party)
                    {
                        self.shared
                            .ledger
                            .record_block(&first_party, &domain, category);
                        self.shared.emit(
                            self.window_id,
                            EngineEvent::TrackerBlocked {
                                tab_id: self.tab_id,
                            },
                        );
                        return ReturnValue::CANCEL;
                    }
                }

                ReturnValue::CONTINUE
            }
        }
    }

    wrap_keyboard_handler! {
        struct ChronosKeyboardHandler {
            shared: Arc<CefShared>,
            window_id: WindowId,
        }

        impl KeyboardHandler {
            fn on_pre_key_event(
                &self,
                _browser: Option<&mut Browser>,
                event: Option<&KeyEvent>,
                _os_event: Option<&mut cef::sys::MSG>,
                is_keyboard_shortcut: Option<&mut ::std::os::raw::c_int>,
            ) -> ::std::os::raw::c_int {
                let Some(ev) = event else {
                    return 0;
                };
                if ev.type_ != KeyEventType::RAWKEYDOWN {
                    return 0;
                }
                let ctrl = (ev.modifiers & EVENTFLAG_CONTROL_DOWN) != 0;
                let shift = (ev.modifiers & EVENTFLAG_SHIFT_DOWN) != 0;
                let alt = (ev.modifiers & EVENTFLAG_ALT_DOWN) != 0;
                if let Some(action) =
                    classify_shortcut(ctrl, shift, alt, ev.windows_key_code as u32)
                {
                    if let Some(flag) = is_keyboard_shortcut {
                        *flag = 1;
                    }
                    self.shared
                        .emit(self.window_id, EngineEvent::Shortcut { action });
                    return 1;
                }
                0
            }
        }
    }

    wrap_task! {
        struct CreateTabTask {
            shared: Arc<CefShared>,
            pending: Arc<Mutex<Option<PendingTab>>>,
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
        struct SyncWindowTask {
            shared: Arc<CefShared>,
            window_id: WindowId,
        }

        impl Task {
            fn execute(&self) {
                self.shared.sync_window_on_ui(self.window_id);
            }
        }
    }

    wrap_task! {
        struct CloseBrowsersTask {
            browsers: Vec<Browser>,
        }

        impl Task {
            fn execute(&self) {
                for browser in &self.browsers {
                    if let Some(host) = browser.host() {
                        host.close_browser(1);
                    }
                }
            }
        }
    }

    wrap_task! {
        struct ShowDevToolsTask {
            browser: Browser,
        }

        impl Task {
            fn execute(&self) {
                if let Some(host) = self.browser.host() {
                    let info = WindowInfo {
                        window_name: CefString::from("Chronos Navi Inspector"),
                        ..Default::default()
                    };
                    let settings = BrowserSettings::default();
                    host.show_dev_tools(Some(&info), None, Some(&settings), None);
                }
            }
        }
    }

    fn percent_decode_url(input: &str) -> String {
        let bytes = input.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                let hex = &input[i + 1..i + 3];
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8(out).unwrap_or_else(|_| input.to_owned())
    }

    fn unique_download_path(dir: &std::path::Path, suggested: &str) -> std::path::PathBuf {
        let safe: String = suggested
            .chars()
            .map(|c| match c {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
                _ => c,
            })
            .collect();
        let name = if safe.trim().is_empty() {
            "download.bin".to_owned()
        } else {
            safe.trim().to_owned()
        };
        let candidate = dir.join(&name);
        if !candidate.exists() {
            return candidate;
        }
        let p = std::path::Path::new(&name);
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("download");
        let ext = p.extension().and_then(|s| s.to_str());
        for idx in 1u32..1000 {
            let numbered = match ext {
                Some(e) if !e.is_empty() => format!("{stem} ({idx}).{e}"),
                _ => format!("{stem} ({idx})"),
            };
            let next = dir.join(numbered);
            if !next.exists() {
                return next;
            }
        }
        candidate
    }

    wrap_download_handler! {
        struct ChronosDownloadHandler {
            shared: Arc<CefShared>,
            window_id: WindowId,
        }

        impl DownloadHandler {
            fn can_download(
                &self,
                _browser: Option<&mut Browser>,
                _url: Option<&CefString>,
                _request_method: Option<&CefString>,
            ) -> ::std::os::raw::c_int {
                1
            }

            fn on_before_download(
                &self,
                _browser: Option<&mut Browser>,
                download_item: Option<&mut DownloadItem>,
                suggested_name: Option<&CefString>,
                callback: Option<&mut BeforeDownloadCallback>,
            ) -> ::std::os::raw::c_int {
                let Some(callback) = callback else {
                    return 0;
                };
                let dir_str = self
                    .shared
                    .download_dir
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| crate::state::default_downloads_dir());
                let dir = std::path::PathBuf::from(&dir_str);
                let _ = std::fs::create_dir_all(&dir);

                let suggested = suggested_name
                    .map(ToString::to_string)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        download_item
                            .as_ref()
                            .map(|d| CefString::from(&d.suggested_file_name()).to_string())
                            .filter(|s| !s.trim().is_empty())
                    })
                    .unwrap_or_else(|| "download.bin".to_owned());

                let target = unique_download_path(&dir, &suggested);
                let target_str = target.to_string_lossy().into_owned();
                let cef_path = CefString::from(target_str.as_str());
                callback.cont(Some(&cef_path), 0);
                1
            }

            fn on_download_updated(
                &self,
                _browser: Option<&mut Browser>,
                download_item: Option<&mut DownloadItem>,
                callback: Option<&mut DownloadItemCallback>,
            ) {
                let Some(item) = download_item else {
                    return;
                };
                let id = item.id();
                let is_complete = item.is_complete() != 0;
                let is_canceled = item.is_canceled() != 0;
                let is_in_progress = item.is_in_progress() != 0;
                let full_path = CefString::from(&item.full_path()).to_string();
                let suggested = CefString::from(&item.suggested_file_name()).to_string();
                let filename = std::path::Path::new(&full_path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(ToOwned::to_owned)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        if suggested.is_empty() {
                            format!("download-{id}")
                        } else {
                            suggested
                        }
                    });
                let url = CefString::from(&item.url()).to_string();
                let received_bytes = item.received_bytes();
                let total_bytes = item.total_bytes();
                let percent = item.percent_complete();

                if let Ok(mut cbs) = self.shared.download_callbacks.lock() {
                    if is_complete || is_canceled {
                        cbs.remove(&id);
                    } else if let Some(cb) = callback {
                        cbs.insert(id, cb.clone());
                    }
                }
                let is_paused = if is_complete || is_canceled {
                    if let Ok(mut p) = self.shared.download_paused.lock() {
                        p.remove(&id);
                    }
                    false
                } else {
                    self.shared
                        .download_paused
                        .lock()
                        .ok()
                        .and_then(|p| p.get(&id).copied())
                        .unwrap_or(false)
                };

                // If a .crx extension finished downloading, register a copy in Extensions/
                if is_complete && filename.to_ascii_lowercase().ends_with(".crx") {
                    let ext_dir = crate::state::default_user_data_dir().join("Extensions");
                    let _ = std::fs::create_dir_all(&ext_dir);
                    let dest = ext_dir.join(&filename);
                    let _ = std::fs::copy(&full_path, dest);
                }

                self.shared.emit(
                    self.window_id,
                    EngineEvent::DownloadUpdated(DownloadRecord {
                        id,
                        filename,
                        full_path,
                        url,
                        received_bytes,
                        total_bytes,
                        percent,
                        is_complete,
                        is_canceled,
                        is_paused,
                        is_in_progress,
                    }),
                );
            }
        }
    }

    wrap_task! {
        struct DownloadControlTask {
            shared: Arc<CefShared>,
            download_id: u32,
            action: DownloadControl,
        }

        impl Task {
            fn execute(&self) {
                let cb = self
                    .shared
                    .download_callbacks
                    .lock()
                    .ok()
                    .and_then(|g| g.get(&self.download_id).cloned());
                if let Some(cb) = cb {
                    match self.action {
                        DownloadControl::Pause => cb.pause(),
                        DownloadControl::Resume => cb.resume(),
                        DownloadControl::Cancel => cb.cancel(),
                    }
                }
            }
        }
    }

    /// Initializes the CEF API hash and executes a CEF subprocess if this
    /// invocation is a Chromium helper process (`--type=...`).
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
        /// Starts CEF with `multi_threaded_message_loop = 1`, Ungoogled flags,
        /// proprietary codec support, and `%LOCALAPPDATA%\Chronos Navi\UserData`.
        pub fn initialize(
            options: &Options,
            blocker: Arc<PrivacyBlocker>,
            ledger: Arc<PrivacyLedger>,
        ) -> AppResult<Option<Self>> {
            let _ = api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
            std::fs::create_dir_all(&options.data_dir)?;
            std::fs::create_dir_all(options.profile_path())?;

            let shared = CefShared::new(blocker, ledger);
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
                // Process Singleton handed launch off to the already-running Chronos Navi instance.
                return Ok(None);
            }

            let controller = Arc::new(CefController {
                inner: Arc::clone(&shared),
            });

            Ok(Some(Self { shared, controller }))
        }

        pub fn controller(&self) -> Arc<CefController> {
            Arc::clone(&self.controller)
        }

        pub fn shutdown(self) {
            self.shared.close_all_and_wait();
            shutdown();
        }
    }
}

#[cfg(not(feature = "engine-chromium"))]
mod imp {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    pub(super) struct CefShared {
        next_window_id: AtomicU64,
    }

    impl CefShared {
        pub(super) fn register_window(&self) -> (WindowId, Receiver<EngineEvent>) {
            let id = self.next_window_id.fetch_add(1, Ordering::Relaxed);
            let (_tx, rx) = mpsc::channel();
            (id, rx)
        }

        pub(super) fn unregister_window(&self, _window_id: WindowId) {}

        pub(super) fn close_all_browsers(&self) {}

        pub(super) fn ensure_tab(
            &self,
            _window_id: WindowId,
            _tab_id: TabId,
            _parent: NativeWindow,
            _bounds: ChildBounds,
            _initial_url: &str,
            _is_private: bool,
        ) {
        }

        pub(super) fn sync_window_viewports(
            &self,
            _window_id: WindowId,
            _parent: NativeWindow,
            _visible_specs: &[(TabId, ChildBounds)],
            _overlay_open: bool,
        ) {
        }

        pub(super) fn close_tab(&self, _tab_id: TabId) {}
        pub(super) fn navigate(&self, _tab_id: TabId, _url: &str) {}
        pub(super) fn go_back(&self, _tab_id: TabId) {}
        pub(super) fn go_forward(&self, _tab_id: TabId) {}
        pub(super) fn reload_or_stop(&self, _tab_id: TabId, _stop: bool) {}
        pub(super) fn set_focus(&self, _tab_id: TabId, _focus: bool) {}
        pub(super) fn set_zoom_level(&self, _tab_id: TabId, _level: f64) {}
        pub(super) fn execute_script(&self, _tab_id: TabId, _code: &str) {}
        pub(super) fn show_dev_tools(&self, _tab_id: TabId) {}
        pub(super) fn set_download_dir(&self, _dir: &str) {}
        pub(super) fn control_download(&self, _id: u32, _action: DownloadControl) {}
        pub(super) fn set_color_scheme(&self, _scheme: &'static str) {}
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
        pub fn initialize(
            _options: &Options,
            _blocker: Arc<PrivacyBlocker>,
            _ledger: Arc<PrivacyLedger>,
        ) -> AppResult<Option<Self>> {
            Ok(Some(Self {
                controller: Arc::new(CefController {
                    inner: Arc::new(CefShared {
                        next_window_id: AtomicU64::new(1),
                    }),
                }),
            }))
        }

        pub fn controller(&self) -> Arc<CefController> {
            Arc::clone(&self.controller)
        }

        pub fn shutdown(self) {}
    }
}

pub use imp::{CefRuntime, execute_subprocess_if_needed};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_string_literal_escapes_control_and_html_chars() {
        let escaped = js_string_literal("a\"b\\c<script>\n");
        assert_eq!(escaped, "\"a\\\"b\\\\c\\u003cscript\\u003e\\n\"");
    }
}

fn build_color_scheme_sync_js(scheme: &str) -> String {
    let is_light = scheme == "light";
    let mode = if is_light { "light" } else { "dark" };
    format!(
        r#"(function() {{
  try {{
    var mode = '{mode}';
    var isLight = {is_light};
    if (document.documentElement) {{
      document.documentElement.style.colorScheme = mode;
      var host = (location && location.hostname) ? location.hostname.toLowerCase() : '';
      if (host.indexOf('youtube.com') !== -1) {{
        if (isLight) {{
          document.documentElement.removeAttribute('dark');
        }} else {{
          document.documentElement.setAttribute('dark', '');
        }}
      }}
      if (host.indexOf('github.com') !== -1) {{
        document.documentElement.setAttribute('data-color-mode', mode);
      }}
    }}
    var meta = document.querySelector('meta[name="color-scheme"]');
    if (!meta && document.head) {{
      meta = document.createElement('meta');
      meta.setAttribute('name', 'color-scheme');
      document.head.appendChild(meta);
    }}
    if (meta) {{ meta.setAttribute('content', mode); }}
    if (!window.__chronosMatchMediaPatched && window.matchMedia) {{
      window.__chronosMatchMediaPatched = true;
      window.__chronosOrigMatchMedia = window.matchMedia.bind(window);
      window.__chronosColorListeners = [];
      window.matchMedia = function(q) {{
        var res = window.__chronosOrigMatchMedia(q);
        var lq = String(q || '').toLowerCase();
        if (lq.indexOf('prefers-color-scheme') !== -1) {{
          var wantDark = lq.indexOf('dark') !== -1;
          var wantLight = lq.indexOf('light') !== -1;
          var proxy = {{
            media: q,
            get matches() {{
              var m = window.__chronosColorScheme || 'dark';
              if (wantDark) return m === 'dark';
              if (wantLight) return m === 'light';
              return res.matches;
            }},
            onchange: null,
            addEventListener: function(t, fn) {{
              if (t === 'change' && typeof fn === 'function') window.__chronosColorListeners.push({{ fn: fn, proxy: proxy }});
            }},
            removeEventListener: function(t, fn) {{
              window.__chronosColorListeners = window.__chronosColorListeners.filter(function(x) {{ return x.fn !== fn; }});
            }},
            addListener: function(fn) {{
              if (typeof fn === 'function') window.__chronosColorListeners.push({{ fn: fn, proxy: proxy }});
            }},
            removeListener: function(fn) {{
              window.__chronosColorListeners = window.__chronosColorListeners.filter(function(x) {{ return x.fn !== fn; }});
            }}
          }};
          return proxy;
        }}
        return res;
      }};
    }}
    window.__chronosColorScheme = mode;
    if (window.__chronosColorListeners) {{
      window.__chronosColorListeners.forEach(function(entry) {{
        try {{ entry.fn({{ matches: entry.proxy.matches, media: entry.proxy.media }}); }} catch (_) {{}}
      }});
    }}
  }} catch (_) {{}}
}})();"#
    )
}
