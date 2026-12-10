# Chronos Navi

A hardware-accelerated, privacy-first browser for Windows, written in pure
Rust on top of WinUI 3 (Windows App SDK), `Windows.UI.Composition`, and
prebuilt Chromium Embedded Framework (CEF 150) with proprietary codecs.

> **Phase 1 — Initialization & Architecture Scaffolding.**
> This tree delivers the module boundaries, the working WinUI 3 window with a
> Mica Alt backdrop, the XAML-driven chrome, the encrypted vault and the
> engine seams. The Chromium engine itself is a phase 2 item.

---

## Architecture

```
src/
├── main.rs               Entry point: options, process setup, message loop
├── app.rs                Root component (MVU): owns chrome state and layout
├── error.rs              Application-wide error type
├── platform/
│   ├── runtime.rs        Process-wide setup (DPI awareness) before the UI thread
│   └── composition.rs    Animation policy: easing curves + scale bookkeeping
├── window/
│   ├── host.rs           Native HWND resolution (raw Win32 FFI)
│   ├── backdrop.rs       Mica / Mica Alt / Acrylic policy (WinUI + DWM)
│   └── chrome.rs         Chronos Navi chrome metrics and caption hit-testing
├── engine/
│   ├── bindings.rs       C ABI of the native Chromium surface wrapper
│   ├── process.rs        Launching and supervising the engine processes
│   └── viewport.rs       Hosting the engine surface in the visual tree
├── vault/
│   ├── crypto.rs         Argon2id KDF + AES-256-GCM sealing
│   ├── schema.rs         DDL and forward-only migrations
│   ├── records.rs        Credential model
│   ├── store.rs          Encrypted CRUD over SQLite
│   ├── policy.rs         Apple-cloud interception (iCloud -> local vault)
│   └── error.rs          Vault error type
└── ui/
    ├── node.rs           Platform-neutral layout tree
    ├── xaml_loader.rs    Dependency-free parser for the XAML subset
    ├── render.rs         Layout tree -> live WinUI controls
    ├── topbar.rs         The unified Chronos Navi Liquid Glass top bar
    ├── tabstrip.rs       The tab strip
    ├── dropdown.rs       The settings popover
    └── xaml/             The markup templates (TopBar, TabStrip, SettingsDropdown)
```

## The load-bearing decision: which WinUI 3 binding

WinUI 3 from Rust is, today, a narrow door. The search that produced this
design:

| Option | State | Verdict |
|--------|-------|---------|
| `windows-app` (Microsoft's WinAppSDK projection) | **Yanked**; last release 0.17.2 (Jul 2021), pins `windows` 0.17.2 | Unusable — the whole `windows` API was reshaped after 0.48 |
| `windows-ui-xaml` | UWP-era `Windows.UI.Xaml` only, 2021 vintage | Wrong namespace; not the WinUI 3 desktop framework |
| Hand-written COM vtables for `Microsoft.UI.Xaml` | Doable, but thousands of lines of unverifiable ABI | Rejected: silent corruption risk, no compile-time checking |
| Build-time `windows-bindgen` over the WinAppSDK `.winmd` | Viable, but needs a NuGet download + SHA-256 verification + an experimental codegen tool at every build | Deferred to phase 2, behind a feature flag |
| **`windows-reactor`** | **Published 0.100.0 (Apr 2026), Microsoft-authored, inside `microsoft/windows-rs`** | **Chosen** |

`windows-reactor` is the maintained, Rust-native path to the Windows App SDK.
It owns the hard parts that have no Rust projection:

* the WinAppSDK runtime bootstrap for unpackaged apps,
* the `Microsoft.UI.Xaml.Application` subclass and `Application::Start`,
* the WinUI message loop (`Pump` / `LivePump`),
* the system backdrop (`WindowVisuals::backdrop` -> `WindowBackdrop::MicaAlt`),
* `WebView2` and `SwapChainPanel` surfaces.

It is, however, **XAML-less by design** — it is a declarative Rust UI
framework. That is the one place where this project does not match the
original brief, and it is handled explicitly rather than papered over:

* the markup in `src/ui/xaml/` is a **strict subset of WinUI XAML** and is
  written to be loadable by `Microsoft.UI.Xaml.Markup.XamlReader` unchanged;
* `src/ui/xaml_loader.rs` parses that subset with no dependencies, and
  `src/ui/render.rs` binds the tree to WinUI controls;
* when the raw WinAppSDK projection lands (phase 2), the loader is replaced
  by `XamlReader::Load` and the templates do not change.

This keeps a single source of truth for layout (the XAML), keeps the markup
unit-testable on any machine, and confines the `windows-reactor` API surface
that has to track upstream to exactly one file.

### Two generations of windows-rs

`windows-reactor` 0.100 belongs to the current generation of the windows-rs
project, whose plumbing crates are all at `0.100` (`windows-core`,
`windows-collections`, `windows-future`, `windows-numerics`,
`windows-reference`, `windows-threading`, `windows-time`).

The umbrella `windows` crate is the *previous* generation. Its newest release
ever is **0.62.2**, and it pins the same underlying crates at incompatible
versions:

| Crate | `windows` 0.62.2 wants | `windows-reactor` 0.100 wants |
|-------|----------------------|-------------------------------|
| `windows-core` | `^0.62.2` | `^0.100.0` |
| `windows-collections` | `^0.3.2` | `^0.100.0` |
| `windows-future` | `^0.3.2` | `^0.100.0` |
| `windows-numerics` | `^0.3.1` | `^0.100.0` |

There is no 0.100 release of the umbrella crate to align with, so declaring it
alongside `windows-reactor` is an unresolvable dependency graph — that is what
broke the first CI run. The umbrella crate is therefore **not** a dependency
of this project.

Nothing is lost by that. The Win32 and DWM calls the shell needs — window
enumeration and the system backdrop — were already hand-written FFI in
`src/window/`, with no dependency on the umbrella crate. The only casualty is
the raw `Windows.UI.Composition` WinRT calls, which are isolated behind
`src/platform/composition.rs`: the easing curves, durations and per-frame
sampling live there now, and the direct compositor drive returns in phase 2
through `windows-bindgen`, which emits `windows-core` 0.100 bindings and
resolves cleanly.

## Prerequisites

* Windows 11 22H2 or newer (Mica/Acrylic require it)
* Rust 1.95+ (edition 2024; `rust-toolchain.toml` pins stable)
* Visual Studio Build Tools with the MSVC v143 toolset and the Windows 11 SDK
* The Windows App SDK runtime — **not** a manual prerequisite: `windows-reactor`
  bootstraps it automatically for unpackaged apps

## Build and run

```bash
cargo build --release
cargo run --release
cargo test
```

Pass a URL to open it directly:

```bash
cargo run --release -- https://example.com
```

## The vault

The vault is the local replacement for iCloud Keychain. Nothing leaves the
machine.

* SQLite via `rusqlite` (`bundled`, so no external SQLite is needed),
* secrets sealed with **AES-256-GCM**; the sealed blob is
  `nonce || ciphertext || tag`,
* the key derived from the master password with **Argon2id** (default
  parameters: 256 MiB, t=3, p=1) and a per-vault random salt,
* the record origin is bound as **additional authenticated data**, so a
  ciphertext cannot be replayed against a different origin,
* key material is held in a `Zeroizing` buffer and wiped on drop.

Apple-cloud URLs are intercepted before they reach the network stack by
`src/vault/policy.rs`, which maps iCloud Keychain, iCloud Drive, iCloud
Photos, Find My and Apple ID onto local, offline equivalents.

## Continuous integration

`.github/workflows/build.yml` builds and tests the project on
`windows-latest` and uploads the release binary as an artifact. Pushing to
`main` triggers it.

The formatting check (`cargo fmt --all -- --check`) is a real gate: the tree
is rustfmt clean, and the step prints an exact diff if it ever stops being
so. Because the authoring machine has no Rust toolchain, that diff is the
fastest way to find a formatting slip.

## Roadmap

| Phase | Scope |
|-------|-------|
| 1 | **This tree.** Module boundaries, Mica Alt window, XAML-driven chrome, encrypted vault, engine seams. |
| 2 | Vendor the Ungoogled Chromium build; implement the `engine-chromium` FFI surface; host the child window in the visual tree; bind the composition layer to WinUI elements. |
| 3 | Custom caption and hit-testing (`WM_NCHITTEST`), tab model and session restore, real navigation history. |
| 4 | The macOS-style keychain UI: a pixel-matched, animated copy of the Keychain window over the local vault. |

## Status of verification

The scaffold was authored on a machine **without a Rust toolchain, the MSVC
toolchain or the Windows SDK**, so **GitHub Actions is the verification
path** — nothing here has been checked by a local `cargo build`.

CI has since carried the tree through dependency resolution and type
checking, which is what verifies the `windows-reactor` API usage: the
`App`, `Component`, `View`, `ViewContext`, `WindowVisuals`,
`WindowBackdrop`, `TitleBar` and control builders all type-check against
the real 0.100.0 crate. The stages still ahead are linking (which needs the
Windows App SDK native libraries on the runner) and the test run.

The parts that are *not* dependent on WinUI — the vault (crypto, schema,
store, policy), the XAML loader and the animation policy — are covered by
unit tests.

## Licence

MIT OR Apache-2.0.
