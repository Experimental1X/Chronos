# Chronos Navi

A hardware-accelerated, privacy-first browser for Windows 11, written in pure
Rust on top of WinUI 3 (`windows-reactor` / Windows App SDK), DWM Mica Alt
Liquid Glass framing, and prebuilt Chromium Embedded Framework (CEF 150 with
`BoCEFwPC` proprietary codecs).

## Key Features (Slice 2)

- **Borderless Liquid Glass Chrome**: Custom `WM_NCCALCSIZE` / `WM_NCHITTEST`
  borderless frame with Windows 11 rounded corners (`DWMWCP_ROUND`), full-sheet
  DWM Mica Alt backdrop extension, integrated caption controls, and drag/snap
  support.
- **Multi-Tab & Tahoe Tab Bar**: Full multi-tab CEF browser instances
  (`Create`, `Close`, `Switch`, `Duplicate`, `Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`,
  `Ctrl+L`), **Compact vs. Separate** tab bar layout toggle, collapsible
  colored **Tab Groups**, **Split View** (side-by-side dual CEF viewports),
  **Reader Mode**, **Picture-in-Picture**, customizable **Start Page** &
  toolbar, and a standalone multi-pane **Settings** window (`General`, `Tabs`,
  `AutoFill & Passwords`, `Privacy`, `Advanced`).
- **Privacy Engine**: Rust EasyList / EasyPrivacy filter engine wired into
  CEF's `ResourceRequestHandler::on_before_resource_load`, **HTTPS-Only Mode**,
  live **Privacy Report** popover, and isolated in-memory **Private Browsing**
  windows (`cef::RequestContext`).
- **Encrypted Local Vault**: Argon2id + AES-256-GCM SQLite store (`%LOCALAPPDATA%\Chronos Navi\UserData`)
  integrated with Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`),
  Windows Hello (`UserConsentVerifier`) biometric unlock, a Passwords Settings
  pane, and a page autofill bridge.

## Portable CI Build (Zero Local Tools Required)

Everything builds, tests, lints (`rustfmt`, `clippy`), verifies the embedded
reg-free WinRT manifest, and packages into `chronos-navi-windows-x64.zip` on
GitHub Actions (`windows-latest`, MSVC) via `.github/workflows/build.yml`.

## Architecture

```text
src/
├── main.rs                 Entry point: CEF subprocess fork, services, WinUI loop
├── app.rs                  Root WinUI component: multi-tab, Split View, shortcuts
├── state.rs                Shared AppServices, BrowserConfigData, UserData path
├── tabs.rs                 TabManager, TabBarMode, Tab Groups, Split View, Toolbar
├── engine/
│   ├── cef_runtime.rs      CEF 150 multi-tab controller, RequestHandler, JS bridges
│   ├── bindings.rs         Non-CEF fallback surface stubs
│   ├── process.rs          Engine process supervision
│   └── viewport.rs         Viewport placeholder & bounds host
├── privacy/
│   └── blocker.rs          EasyList/EasyPrivacy rule matcher, HTTPS-Only, ledger
├── platform/
│   ├── runtime.rs          Process DPI awareness setup
│   ├── composition.rs      Animation easing curves & scale bookkeeping
│   └── security.rs         Windows DPAPI + Windows Hello UserConsentVerifier
├── vault/
│   ├── crypto.rs           Argon2id KDF + AES-256-GCM sealing
│   ├── schema.rs           SQLite DDL and migrations
│   ├── store.rs            Encrypted credential CRUD
│   ├── session.rs          VaultManager (DPAPI + Hello + unlock lifecycle)
│   └── policy.rs           Offline Apple-cloud interception
├── ui/
│   ├── topbar.rs           Liquid Glass unified/compact top bar + caption buttons
│   ├── tabstrip.rs         Floating tab pills, colored Tab Groups, Split swap
│   ├── sidebar.rs          Translucent sidebar (Tab Groups, Favorites, Reading List)
│   ├── popovers.rs         Privacy Report, Quick Vault, Actions & Customize popovers
│   ├── settings.rs         Multi-pane Settings window
│   └── xaml/               WinUI XAML markup templates
└── window/
    ├── backdrop.rs         DWM MicaAlt/Acrylic + DWMWCP_ROUND + glass margins
    ├── chrome.rs           Chrome metrics and WM_NCHITTEST region classifier
    └── host.rs             HWND claiming, borderless WM_NCHITTEST subclass, hooks
```

## License

MIT OR Apache-2.0.
