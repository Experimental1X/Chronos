//! Unified and Compact macOS 27 Golden Gate Safari "Refined Liquid Glass" top bar.
//!
//! Renders either the 48 DIP Compact single-row Liquid Glass bar (default,
//! merging the floating capsule address bar and floating tab pills on one row)
//! or the 48 DIP Separate / Vertical top bar with a centered floating capsule.

use windows_reactor::{
    AcceleratorKey, AcceleratorModifiers, Border, Brush, Button, ButtonStyle, Callback,
    ChildrenControl, Color, Component, ContentControl, CornerRadius, ElementRef, FontWeight, Grid,
    GridChildExt, GridLength, HorizontalAlignment, Image, Key, KeyAccelerator, KeyAccelerators,
    LayoutControl, Orientation, PathIcon, ResourceOverrides, ResourceValue, ScrollBarVisibility,
    ScrollViewer, StackPanel, TextBlock, TextBox, TextTrimming, Thickness, VerticalAlignment, View,
    ViewContext,
};

use crate::tabs::{TabBarMode, TabId, ToolbarConfig, ToolbarItemId};
use crate::ui::popovers::PopoverKind;
use crate::ui::{Actions, render, xaml_loader};
use crate::window::chrome::TopBarDragLayout;

pub const SIDEBAR_BUTTON_ID: &str = "TopBarSidebarButton";
pub const BACK_BUTTON_ID: &str = "TopBarBackButton";
pub const FORWARD_BUTTON_ID: &str = "TopBarForwardButton";
pub const RELOAD_BUTTON_ID: &str = "TopBarReloadButton";
pub const VAULT_BUTTON_ID: &str = "TopBarVaultButton";
pub const SETTINGS_BUTTON_ID: &str = "TopBarSettingsButton";
pub const ADDRESS_FIELD_ID: &str = "TopBarAddressText";

const TEMPLATE: &str = include_str!("xaml/TopBar.xaml");

/// Button dimensions sized so 16x16 vector `PathIcon` paths render with zero
/// clipping under WinUI 3's default `ButtonPadding` (11, 5, 11, 6).
const TOOLBAR_BTN_H: f64 = 32.0;
const COMPACT_ADDRESS_PILL_W: f64 = 320.0;
const COMPACT_TAB_PILL_W: f64 = 148.0;
const COMPACT_ADD_BTN_W: f64 = 38.0;
const SEPARATE_ADDRESS_PILL_W: f64 = 520.0;

// Authentic macOS 27 Golden Gate Safari SF-Symbol 16x16 thin-stroke vector paths.
// `plus.square.on.square`: crisp overlapping squares with a centered `+` (zero sub-pixel arcs).
const ICON_TAB_GROUP: &str = "M 2,2 H 10 V 4.5 H 8.7 V 3.3 H 3.3 V 8.7 H 4.5 V 10 H 2 Z M 5.5,5.5 H 14 V 14 H 5.5 Z M 6.8,6.8 V 12.7 H 12.7 V 6.8 Z M 9.15,7.7 H 10.35 V 9.15 H 11.8 V 10.35 H 10.35 V 11.8 H 9.15 V 10.35 H 7.7 V 9.15 H 9.15 Z";
// `sidebar.left`: rounded rect, divider at x=5.4, 2 horizontal bars in left pane.
const ICON_SIDEBAR: &str = "M 3.2,2.4 H 12.8 A 1.8,1.8 0 0 1 14.6,4.2 V 11.8 A 1.8,1.8 0 0 1 12.8,13.6 H 3.2 A 1.8,1.8 0 0 1 1.4,11.8 V 4.2 A 1.8,1.8 0 0 1 3.2,2.4 Z M 3.2,3.6 A 0.6,0.6 0 0 0 2.6,4.2 V 11.8 A 0.6,0.6 0 0 0 3.2,12.4 H 5.6 V 3.6 Z M 6.8,3.6 V 12.4 H 12.8 A 0.6,0.6 0 0 0 13.4,11.8 V 4.2 A 0.6,0.6 0 0 0 12.8,3.6 Z M 3.3,5.1 H 5.0 V 6.0 H 3.3 Z M 3.3,7.5 H 5.0 V 8.4 H 3.3 Z M 3.3,9.9 H 5.0 V 10.8 H 3.3 Z";
// `chevron.left` & `chevron.right`: crisp 1.4px thin chevrons.
const ICON_BACK: &str = "M 10.3,2.9 L 5.2,8 L 10.3,13.1 L 9.3,14.1 L 3.2,8 L 9.3,1.9 Z";
const ICON_FORWARD: &str = "M 5.7,2.9 L 10.8,8 L 5.7,13.1 L 6.7,14.1 L 12.8,8 L 6.7,1.9 Z";
// `shield.lefthalf.filled`: pointed heraldic shield with left half filled.
const ICON_SHIELD: &str = "M 8,1.5 L 13.5,3.7 V 7.9 C 13.5,11.3 11.1,13.7 8,14.7 C 4.9,13.7 2.5,11.3 2.5,7.9 V 3.7 Z M 8,3.0 V 13.2 C 10.4,12.3 12.1,10.4 12.1,7.9 V 4.6 Z";
// `lock`: thin-stroke rounded padlock for HTTPS status.
const ICON_LOCK: &str = "M 5.2,6.8 V 5.2 A 2.8,2.8 0 0 1 10.8,5.2 V 6.8 H 12 A 1.3,1.3 0 0 1 13.3,8.1 V 12.7 A 1.3,1.3 0 0 1 12,14 H 4 A 1.3,1.3 0 0 1 2.7,12.7 V 8.1 A 1.3,1.3 0 0 1 4,6.8 Z M 6.5,5.2 V 6.8 H 9.5 V 5.2 A 1.5,1.5 0 0 0 6.5,5.2 Z M 4,8.1 V 12.7 H 12 V 8.1 Z";
// `magnifyingglass`: thin-stroke search icon for Start Page URL capsule.
const ICON_SEARCH: &str = "M 6.8,2.0 A 4.8,4.8 0 1 0 10.1,10.2 L 13.4,13.5 L 14.4,12.5 L 11.1,9.2 A 4.8,4.8 0 0 0 6.8,2.0 Z M 6.8,3.3 A 3.5,3.5 0 1 1 3.3,6.8 A 3.5,3.5 0 0 1 6.8,3.3 Z";
// `textformat.size` (aA): crisp Safari Page Menu vector glyph (small A + large A).
const ICON_PAGE_MENU: &str = "M 3.8,6.4 L 6.5,12.8 H 5.2 L 4.65,11.3 H 2.95 L 2.4,12.8 H 1.1 Z M 3.8,8.1 L 3.25,10.2 H 4.35 Z M 11.1,3.0 L 14.9,12.8 H 13.45 L 12.55,10.4 H 9.65 L 8.75,12.8 H 7.3 Z M 11.1,5.0 L 10.05,9.1 H 12.15 Z";
// `arrow.clockwise`: clean thin circular arrow.
const ICON_RELOAD: &str = "M 12.7,8 A 4.7,4.7 0 1 1 11.1,4.4 L 9.4,4.4 V 5.7 H 13.5 V 1.6 H 12.2 V 3.2 A 6.0,6.0 0 1 0 14.0,8 Z";
// `plus`: thin-stroke plus.
const ICON_PLUS: &str =
    "M 7.3,2.5 H 8.7 V 7.3 H 13.5 V 8.7 H 8.7 V 13.5 H 7.3 V 8.7 H 2.5 V 7.3 H 7.3 Z";
// `square.and.arrow.up`: rounded square open at top with upward arrow.
const ICON_SHARE: &str = "M 8,1.8 L 10.9,4.7 L 9.9,5.7 L 8.7,4.5 V 10.2 H 7.3 V 4.5 L 6.1,5.7 L 5.1,4.7 Z M 4.2,6.2 H 5.8 V 7.5 H 4.2 A 0.4,0.4 0 0 0 3.8,7.9 V 12.6 A 0.4,0.4 0 0 0 4.2,13.0 H 11.8 A 0.4,0.4 0 0 0 12.2,12.6 V 7.9 A 0.4,0.4 0 0 0 11.8,7.5 H 10.2 V 6.2 H 11.8 A 1.7,1.7 0 0 1 13.5,7.9 V 12.6 A 1.7,1.7 0 0 1 11.8,14.3 H 4.2 A 1.7,1.7 0 0 1 2.5,12.6 V 7.9 A 1.7,1.7 0 0 1 4.2,6.2 Z";
// `square.on.square`: two overlapping rounded squares for Tab Overview / Split.
const ICON_TAB_OVERVIEW: &str = "M 3.6,2.0 H 9.4 A 1.6,1.6 0 0 1 11.0,3.6 V 4.8 H 9.7 V 3.6 A 0.3,0.3 0 0 0 9.4,3.3 H 3.6 A 0.3,0.3 0 0 0 3.3,3.6 V 9.4 A 0.3,0.3 0 0 0 3.6,9.7 H 4.8 V 11.0 H 3.6 A 1.6,1.6 0 0 1 2.0,9.4 V 3.6 A 1.6,1.6 0 0 1 3.6,2.0 Z M 6.6,5.0 H 12.4 A 1.6,1.6 0 0 1 14.0,6.6 V 12.4 A 1.6,1.6 0 0 1 12.4,14.0 H 6.6 A 1.6,1.6 0 0 1 5.0,12.4 V 6.6 A 1.6,1.6 0 0 1 6.6,5.0 Z M 6.6,6.3 A 0.3,0.3 0 0 0 6.3,6.6 V 12.4 A 0.3,0.3 0 0 0 6.6,12.7 H 12.4 A 0.3,0.3 0 0 0 12.7,12.4 V 6.6 A 0.3,0.3 0 0 0 12.4,6.3 Z";
// `key`: thin-stroke key icon for Password Vault (distinct from address bar padlock).
const ICON_KEY: &str = "M 5.2,4.8 A 3.2,3.2 0 1 0 8.2,8.7 H 11.0 V 10.5 H 12.3 V 8.7 H 13.3 V 10.5 H 14.6 V 7.3 H 8.2 A 3.2,3.2 0 0 0 5.2,4.8 Z M 5.2,6.2 A 1.8,1.8 0 1 1 5.2,9.8 A 1.8,1.8 0 1 1 5.2,6.2 Z";
// `ellipsis.circle`: thin circle with 3 centered dots for Settings / More.
// Clean Safari borderless `⋯` (three horizontal dots, no outer circle).
const ICON_MORE: &str = "M 2.6,8 A 1.15,1.15 0 1 1 4.9,8 A 1.15,1.15 0 1 1 2.6,8 Z M 6.85,8 A 1.15,1.15 0 1 1 9.15,8 A 1.15,1.15 0 1 1 6.85,8 Z M 11.1,8 A 1.15,1.15 0 1 1 13.4,8 A 1.15,1.15 0 1 1 11.1,8 Z";
// `rectangle.split.2x1`: two side-by-side rounded rectangles for Safari Split View.
const ICON_SPLIT_VIEW: &str = "M 2.4,2.4 H 6.1 A 1.3,1.3 0 0 1 7.4,3.7 V 12.3 A 1.3,1.3 0 0 1 6.1,13.6 H 2.4 A 1.3,1.3 0 0 1 1.1,12.3 V 3.7 A 1.3,1.3 0 0 1 2.4,2.4 Z M 2.5,3.7 V 12.3 H 6.0 V 3.7 Z M 9.9,2.4 H 13.6 A 1.3,1.3 0 0 1 14.9,3.7 V 12.3 A 1.3,1.3 0 0 1 13.6,13.6 H 9.9 A 1.3,1.3 0 0 1 8.6,12.3 V 3.7 A 1.3,1.3 0 0 1 9.9,2.4 Z M 10.0,3.7 V 12.3 H 13.5 V 3.7 Z";
// `arrow.down.circle`: clean downward arrow for Safari Downloads button.
const ICON_DOWNLOAD_ARROW: &str =
    "M 7.3,3.2 H 8.7 V 9.8 L 10.7,7.8 L 11.7,8.8 L 8.0,12.5 L 4.3,8.8 L 5.3,7.8 L 7.3,9.8 Z";
// Optional Reader Mode (`doc.plaintext`) & PiP (`pip`) icons when enabled in Customize.
const ICON_READER: &str = "M 3.6,2.0 H 12.4 A 1.4,1.4 0 0 1 13.8,3.4 V 12.6 A 1.4,1.4 0 0 1 12.4,14.0 H 3.6 A 1.4,1.4 0 0 1 2.2,12.6 V 3.4 A 1.4,1.4 0 0 1 3.6,2.0 Z M 3.6,3.3 V 12.7 H 12.4 V 3.3 Z M 4.8,5.2 H 11.2 V 6.4 H 4.8 Z M 4.8,7.6 H 11.2 V 8.8 H 4.8 Z M 4.8,10.0 H 8.8 V 11.2 H 4.8 Z";
const ICON_PIP: &str = "M 3.2,2.4 H 12.8 A 1.8,1.8 0 0 1 14.6,4.2 V 11.8 A 1.8,1.8 0 0 1 12.8,13.6 H 3.2 A 1.8,1.8 0 0 1 1.4,11.8 V 4.2 A 1.8,1.8 0 0 1 3.2,2.4 Z M 3.2,3.7 A 0.5,0.5 0 0 0 2.7,4.2 V 11.8 A 0.5,0.5 0 0 0 3.2,12.3 H 12.8 A 0.5,0.5 0 0 0 13.3,11.8 V 4.2 A 0.5,0.5 0 0 0 12.8,3.7 Z M 7.6,7.6 H 12.0 V 11.0 H 7.6 Z";
const ICON_CLOSE: &str = "M 3.9,2.8 L 8,6.9 L 12.1,2.8 L 13.2,3.9 L 9.1,8 L 13.2,12.1 L 12.1,13.2 L 8,9.1 L 3.9,13.2 L 2.8,12.1 L 6.9,8 L 2.8,3.9 Z";
const ICON_SMALL_CLOSE: &str = "M 4.6,3.8 L 7.5,6.7 L 10.4,3.8 L 11.2,4.6 L 8.3,7.5 L 11.2,10.4 L 10.4,11.2 L 7.5,8.3 L 4.6,11.2 L 3.8,10.4 L 6.7,7.5 L 3.8,4.6 Z";
const ICON_GLOBE: &str = "M 8,2 A 6,6 0 1 0 8,14 A 6,6 0 1 0 8,2 Z M 8,3.3 C 9.3,3.3 10.4,5.3 10.5,7.3 H 5.5 C 5.6,5.3 6.7,3.3 8,3.3 Z M 5.5,8.7 H 10.5 C 10.4,10.7 9.3,12.7 8,12.7 C 6.7,12.7 5.6,10.7 5.5,8.7 Z";
const ICON_MINIMIZE: &str = "M 3,7.4 H 13 V 8.6 H 3 Z";
const ICON_MAXIMIZE: &str = "M 3,3 H 13 V 13 H 3 Z M 4.3,4.3 V 11.7 H 11.7 V 4.3 Z";
const ICON_RESTORE: &str = "M 5,2.5 H 13.5 V 11 H 12.2 V 3.8 H 5 Z M 2.5,5 H 11 V 13.5 H 2.5 Z M 3.8,6.3 V 12.2 H 9.7 V 6.3 Z";

/// Tab representation displayed inline when [`TabBarMode::Compact`] is active.
#[derive(Debug, Clone)]
pub struct CompactTabEntry {
    pub id: TabId,
    pub title: String,
    pub is_active: bool,
    pub is_loading: bool,
    pub is_private: bool,
    pub split_badge: Option<&'static str>,
    pub group_rgb: Option<(u8, u8, u8)>,
    pub favicon_path: Option<std::path::PathBuf>,
    pub width_factor: f64,
    pub on_select: Callback<()>,
    pub on_close: Callback<()>,
}

/// State rendered by the Chronos Navi top bar.
#[derive(Debug, Clone, Default)]
pub struct TopBarModel {
    pub url: String,
    pub security_glyph: String,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub is_loading: bool,
    pub sidebar_visible: bool,
    pub is_private: bool,
    pub tab_bar_mode: TabBarMode,
    pub glass_tint: f64,
    pub show_color_in_compact_tab_bar: bool,
    pub always_show_website_titles: bool,
    pub toolbar: ToolbarConfig,
    pub blocked_site_count: u64,
    pub split_active: bool,
    pub reader_active: bool,
    pub pip_active: bool,
    pub vault_unlocked: bool,
    pub is_maximized: bool,
    pub active_popover: PopoverKind,
    pub show_full_url: bool,
    pub address_editing: bool,
    pub has_active_url: bool,
    pub downloads_visible: bool,
    pub downloads_active: bool,
    pub downloads_progress: f64,
    pub downloads_bounce: f64,
    pub is_light: bool,
    pub nav_press_pulse: (u8, f64),
    pub load_progress: f64,
    pub load_progress_opacity: f64,
}

/// Interactive callbacks bound into the Chronos Navi toolbar.
pub struct TopBarCallbacks {
    pub address_ref: ElementRef<TextBox>,
    pub on_sidebar: Callback<()>,
    pub on_create_group: Callback<()>,
    pub on_back: Callback<()>,
    pub on_forward: Callback<()>,
    pub on_reload: Callback<()>,
    pub on_add_bookmark: Callback<()>,
    pub on_privacy_shield: Callback<()>,
    pub on_page_menu: Callback<()>,
    pub on_address_changed: Callback<String>,
    pub on_begin_address_edit: Callback<()>,
    pub on_submit: Callback<()>,
    pub on_downloads: Callback<()>,
    pub on_share: Callback<()>,
    pub on_split_view: Callback<()>,
    pub on_tab_overview: Callback<()>,
    pub on_reader_mode: Callback<()>,
    pub on_pip: Callback<()>,
    pub on_vault: Callback<()>,
    pub on_new_tab: Callback<()>,
    pub on_menu: Callback<()>,
    pub on_suggest_up: Callback<()>,
    pub on_suggest_down: Callback<()>,
    pub on_minimize: Callback<()>,
    pub on_maximize_restore: Callback<()>,
    pub on_close: Callback<()>,
    pub compact_tabs: Vec<CompactTabEntry>,
}

/// Computes the exact DIP horizontal layout of the top bar so `WM_NCHITTEST`
/// drag rectangles cover every empty glass area while keeping every button and
/// the address `TextBox` interactive.
pub fn compute_drag_layout(
    tab_bar_mode: TabBarMode,
    toolbar: &ToolbarConfig,
    sidebar_open: bool,
    total_tabs: usize,
    downloads_visible: bool,
) -> TopBarDragLayout {
    let sidebar_width = if sidebar_open { 240.0 } else { 0.0 };
    let brand_width = 0.0;
    // Margins (10+4) + nav pill (2 border + 4 padding + 30 + 1 + 30 = 67).
    let mut left_controls_width = sidebar_width + 14.0 + 67.0;
    if !sidebar_open && toolbar.is_visible(ToolbarItemId::Sidebar) {
        left_controls_width += 40.0; // 34x34 circle pill + 6 spacing
    }
    if toolbar.is_visible(ToolbarItemId::PrivacyShield) {
        left_controls_width += 40.0; // 34x34 circle pill + 6 spacing
    }

    // Exact summed DIP width of right_controls: margins (4+6) + spacing (4) between items.
    let mut right_controls_width = 10.0;
    if downloads_visible {
        right_controls_width += 38.0;
    }
    if toolbar.is_visible(ToolbarItemId::SplitView) {
        right_controls_width += 38.0;
    }
    if toolbar.is_visible(ToolbarItemId::ReaderMode) {
        right_controls_width += 38.0;
    }
    if toolbar.is_visible(ToolbarItemId::Pip) {
        right_controls_width += 38.0;
    }
    if toolbar.is_visible(ToolbarItemId::PasswordVault) {
        right_controls_width += 38.0;
    }
    let mut grouped_w = 30.0 + 6.0; // always-present New Tab (30) + pill border/padding (6)
    if toolbar.is_visible(ToolbarItemId::Share) {
        grouped_w += 31.0; // Share (30) + divider (1)
    }
    if toolbar.is_visible(ToolbarItemId::TabOverview) {
        grouped_w += 31.0; // divider (1) + Tab Overview (30)
    }
    right_controls_width += grouped_w + 4.0;
    right_controls_width += 38.0; // More / Browser Menu 34x34 circle + spacing (4)
    right_controls_width += 13.0; // vertical divider (1 + 8 margin + 4 spacing)
    right_controls_width += 128.0; // 3 caption buttons (3*40 + 2*4)

    let inactive_tabs = total_tabs.saturating_sub(1);
    let compact_content_width = 6.0
        + (COMPACT_ADDRESS_PILL_W + 4.0)
        + 4.0
        + (inactive_tabs as f64) * (COMPACT_TAB_PILL_W + 8.0)
        + COMPACT_ADD_BTN_W
        + 6.0;

    TopBarDragLayout {
        top_bar_height: tab_bar_mode.top_bar_height(),
        sidebar_width,
        brand_width,
        left_controls_width,
        right_controls_width,
        compact_mode: tab_bar_mode == TabBarMode::Compact,
        compact_content_width,
        separate_pill_width: SEPARATE_ADDRESS_PILL_W,
    }
}

/// Builds the live, interactive Liquid Glass top bar for Compact or Separate mode.
pub fn build_interactive(model: &TopBarModel, callbacks: TopBarCallbacks) -> View {
    let light = model.is_light && !model.is_private;
    let glyph_fg = if light {
        Color::rgb(0x3A, 0x3A, 0x3C)
    } else {
        Color::rgb(0xE5, 0xE5, 0xEA)
    };
    let (pulse_kind, pulse_amt) = model.nav_press_pulse;
    let back_pulse = if pulse_kind == 1 { pulse_amt } else { 0.0 };
    let fwd_pulse = if pulse_kind == 2 { pulse_amt } else { 0.0 };

    let sidebar_toggle_pill = || -> View {
        let on_sb = callbacks.on_sidebar.clone();
        let sb_btn = square_icon_button(ICON_SIDEBAR, glyph_fg, true, on_sb);
        floating_glass_circle_frosted(sb_btn, light, model.sidebar_visible)
    };

    let nav_pill = floating_glass_grouped_pill(
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(0.0)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                grouped_segment_button(
                    ICON_BACK,
                    model.can_go_back,
                    false,
                    back_pulse,
                    callbacks.on_back,
                ),
                pill_divider(light),
                grouped_segment_button(
                    ICON_FORWARD,
                    model.can_go_forward,
                    false,
                    fwd_pulse,
                    callbacks.on_forward,
                ),
            ))
            .into(),
        light,
    );

    let mut content_left_items: Vec<View> = Vec::new();
    if !model.sidebar_visible && model.toolbar.is_visible(ToolbarItemId::Sidebar) {
        content_left_items.push(sidebar_toggle_pill());
    }
    content_left_items.push(nav_pill);
    if model.toolbar.is_visible(ToolbarItemId::PrivacyShield) {
        let shield_active = model.active_popover == PopoverKind::PrivacyReport;
        let shield_btn = privacy_shield_button(
            model.blocked_site_count,
            light,
            callbacks.on_privacy_shield,
        );
        if model.blocked_site_count > 0 {
            content_left_items.push(floating_glass_pill(shield_btn, light, shield_active));
        } else {
            content_left_items.push(floating_glass_circle(shield_btn, light, shield_active));
        }
    }

    let keyed_content_left: Vec<(Key, View)> = content_left_items
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    let content_left_stack = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(6.0)
        .margin(Thickness::new(10.0, 0.0, 4.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .keyed_children(keyed_content_left);

    let left_controls: View = if model.sidebar_visible {
        let sb_divider = if light {
            Color::rgb(0xD2, 0xD2, 0xD7)
        } else {
            Color::argb(0x28, 0xFF, 0xFF, 0xFF)
        };
        let group_btn = square_icon_button(
            ICON_TAB_GROUP,
            glyph_fg,
            true,
            callbacks.on_create_group,
        );
        let new_group_pill = floating_glass_circle_frosted(group_btn, light, false);
        let mut header_right_btns: Vec<(Key, View)> =
            vec![(Key::from("sb-new-group"), new_group_pill)];
        if model.toolbar.is_visible(ToolbarItemId::Sidebar) {
            header_right_btns.push((Key::from("sb-toggle"), sidebar_toggle_pill()));
        }
        let header_right_group = StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(6.0)
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(1)
            .keyed_children(header_right_btns);
        let sidebar_header_slot = Border::new()
            .width(crate::ui::sidebar::SIDEBAR_WIDTH_DIPS)
            .padding(Thickness::new(10.0, 0.0, 10.0, 0.0))
            .border_thickness(Thickness::new(0.0, 0.0, 1.0, 0.0))
            .border_brush(Brush::from(sb_divider))
            .vertical_alignment(VerticalAlignment::Stretch)
            .content(
                Grid::new()
                    .columns([GridLength::Star(1.0), GridLength::Auto])
                    .children((drag_spacer(0), header_right_group)),
            );
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(0.0)
            .vertical_alignment(VerticalAlignment::Stretch)
            .grid_column(0)
            .children((sidebar_header_slot, content_left_stack))
            .into()
    } else {
        Border::new()
            .grid_column(0)
            .content(content_left_stack)
            .into()
    };

    let address_pill = build_address_pill(
        model,
        &callbacks.address_ref,
        callbacks.on_add_bookmark,
        callbacks.on_page_menu,
        callbacks.on_address_changed,
        callbacks.on_begin_address_edit,
        callbacks.on_submit,
        callbacks.on_reload,
        callbacks.on_suggest_up,
        callbacks.on_suggest_down,
    );

    let center_region: View = if model.tab_bar_mode == TabBarMode::Compact {
        let strip = build_compact_strip(
            address_pill,
            callbacks.compact_tabs,
            callbacks.on_new_tab.clone(),
            model.show_color_in_compact_tab_bar,
            model.always_show_website_titles,
            light,
        );
        Border::new()
            .grid_column(1)
            .vertical_alignment(VerticalAlignment::Center)
            .content(strip)
            .into()
    } else {
        let pill_wrap = Border::new()
            .width(SEPARATE_ADDRESS_PILL_W)
            .margin(Thickness::new(10.0, 4.0, 10.0, 4.0))
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(1)
            .content(address_pill);
        Grid::new()
            .columns([
                GridLength::Star(1.0),
                GridLength::Auto,
                GridLength::Star(1.0),
            ])
            .grid_column(1)
            .children((drag_spacer(0), pill_wrap, drag_spacer(2)))
            .into()
    };

    let mut right_items: Vec<View> = Vec::new();
    if model.downloads_visible {
        right_items.push(downloads_progress_button(
            model.downloads_active,
            model.downloads_progress,
            model.downloads_bounce,
            model.active_popover == PopoverKind::Downloads,
            light,
            callbacks.on_downloads,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::SplitView) {
        right_items.push(floating_glass_circle(
            square_icon_button(ICON_SPLIT_VIEW, glyph_fg, true, callbacks.on_split_view),
            light,
            model.split_active,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::ReaderMode) {
        right_items.push(floating_glass_circle(
            square_icon_button(ICON_READER, glyph_fg, true, callbacks.on_reader_mode),
            light,
            model.reader_active,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::Pip) {
        right_items.push(floating_glass_circle(
            square_icon_button(ICON_PIP, glyph_fg, true, callbacks.on_pip),
            light,
            model.pip_active,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::PasswordVault) {
        let vault_on = model.vault_unlocked || model.active_popover == PopoverKind::VaultQuick;
        right_items.push(floating_glass_circle(
            square_icon_button(ICON_KEY, glyph_fg, true, callbacks.on_vault),
            light,
            vault_on,
        ));
    }

    // Grouped Safari Liquid Glass Right Pill: Share | + (New Tab) | Tab Overview
    let mut grouped_right: Vec<(Key, View)> = Vec::new();
    if model.toolbar.is_visible(ToolbarItemId::Share) {
        grouped_right.push((
            Key::from("grp-share"),
            grouped_segment_button(
                ICON_SHARE,
                true,
                model.active_popover == PopoverKind::ShareHandoff,
                0.0,
                callbacks.on_share,
            ),
        ));
        grouped_right.push((Key::from("grp-div-1"), pill_divider(light)));
    }
    grouped_right.push((
        Key::from("grp-new-tab"),
        grouped_segment_button(ICON_PLUS, true, false, 0.0, callbacks.on_new_tab),
    ));
    if model.toolbar.is_visible(ToolbarItemId::TabOverview) {
        grouped_right.push((Key::from("grp-div-2"), pill_divider(light)));
        grouped_right.push((
            Key::from("grp-overview"),
            grouped_segment_button(
                ICON_TAB_OVERVIEW,
                true,
                model.active_popover == PopoverKind::TabOverview,
                0.0,
                callbacks.on_tab_overview,
            ),
        ));
    }
    right_items.push(floating_glass_grouped_pill(
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(0.0)
            .vertical_alignment(VerticalAlignment::Center)
            .keyed_children(grouped_right)
            .into(),
        light,
    ));

    right_items.push(floating_glass_circle(
        square_icon_button(ICON_MORE, glyph_fg, true, callbacks.on_menu),
        light,
        model.active_popover == PopoverKind::ActionsAndCustomize,
    ));

    let divider_color = if light {
        Color::argb(0xCC, 0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x28, 0xFF, 0xFF, 0xFF)
    };
    let divider: View = Border::new()
        .width(1.0)
        .height(16.0)
        .margin(Thickness::new(4.0, 0.0, 4.0, 0.0))
        .background(Brush::from(divider_color))
        .vertical_alignment(VerticalAlignment::Center)
        .into();
    right_items.push(divider);
    right_items.push(caption_path_button(
        ICON_MINIMIZE,
        false,
        callbacks.on_minimize,
    ));
    right_items.push(caption_path_button(
        if model.is_maximized {
            ICON_RESTORE
        } else {
            ICON_MAXIMIZE
        },
        false,
        callbacks.on_maximize_restore,
    ));
    right_items.push(caption_path_button(ICON_CLOSE, true, callbacks.on_close));

    let keyed_right: Vec<(Key, View)> = right_items
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    let right_controls = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(4.0)
        .margin(Thickness::new(4.0, 0.0, 6.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(2)
        .keyed_children(keyed_right);

    let bar_height = model.tab_bar_mode.top_bar_height();
    let tint = model.glass_tint.clamp(0.0, 1.0);
    // Maps 0.0 (Clear) -> 0x44, 0.75 (Golden Gate #CC1C1E24) -> 0xCC, 1.0 (Tinted) -> 0xEA.
    let alpha = (68.0 + tint * 182.0).round().clamp(48.0, 234.0) as u8;
    let bar_bg = if model.is_private {
        Brush::from(Color::argb(alpha, 0x24, 0x1A, 0x36))
    } else if light {
        let light_alpha = (196.0 + tint * 52.0).round().clamp(180.0, 248.0) as u8;
        Brush::from(Color::argb(light_alpha, 0xF5, 0xF5, 0xF7))
    } else {
        Brush::from(Color::argb(alpha, 0x1C, 0x1E, 0x24))
    };
    let bar_border = if light {
        Color::argb(0xEE, 0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x2E, 0xFF, 0xFF, 0xFF)
    };

    let bar_grid = Grid::new()
        .height(bar_height)
        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
        .children((left_controls, center_region, right_controls));

    Border::new()
        .height(bar_height)
        .background(bar_bg)
        .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
        .border_brush(Brush::from(bar_border))
        .grid_row(0)
        .grid_column(0)
        .content(bar_grid)
        .into()
}

#[allow(clippy::too_many_arguments)]
fn build_address_pill(
    model: &TopBarModel,
    address_ref: &ElementRef<TextBox>,
    on_add_bookmark: Callback<()>,
    on_page_menu: Callback<()>,
    on_address_changed: Callback<String>,
    on_begin_address_edit: Callback<()>,
    on_submit: Callback<()>,
    on_reload: Callback<()>,
    on_suggest_up: Callback<()>,
    on_suggest_down: Callback<()>,
) -> View {
    let _ = (on_suggest_up, on_suggest_down);
    let placeholder = if model.address_editing {
        ""
    } else if model.is_private {
        "Private Browsing — Search or enter website"
    } else {
        "Search or enter website name"
    };

    let light = model.is_light && !model.is_private;
    let capsule_fg = if light {
        Color::rgb(0x3A, 0x3A, 0x3C)
    } else {
        Color::rgb(0xE5, 0xE5, 0xEA)
    };
    let unfocused_domain = !model.show_full_url && !model.address_editing && model.has_active_url;
    let unfocused_start = !model.address_editing && !model.has_active_url;
    let mut leading_items: Vec<(Key, View)> = Vec::new();
    if model.has_active_url {
        leading_items.push((
            Key::from("add-bookmark"),
            Border::new()
                .margin(Thickness::new(4.0, 0.0, 0.0, 0.0))
                .vertical_alignment(VerticalAlignment::Center)
                .content(
                    compact_button(24.0, 24.0, true, on_add_bookmark)
                        .resource_overrides(zero_padding_fg_overrides(capsule_fg))
                        .content(
                            PathIcon::new()
                                .data(ICON_PLUS)
                                .width(13.0)
                                .height(13.0)
                                .horizontal_alignment(HorizontalAlignment::Center)
                                .vertical_alignment(VerticalAlignment::Center),
                        ),
                )
                .into(),
        ));
    } else {
        // Reserve fixed 28px space on the left so centered Start Page prompt balances trailing icons.
        leading_items.push((
            Key::from("add-bookmark-spacer"),
            Border::new().width(28.0).height(24.0).into(),
        ));
    }
    if model.has_active_url && !unfocused_domain {
        leading_items.push((
            Key::from("lock"),
            Border::new()
                .margin(Thickness::new(2.0, 0.0, 2.0, 0.0))
                .vertical_alignment(VerticalAlignment::Center)
                .content(vector_icon(ICON_LOCK))
                .into(),
        ));
    }
    if model.is_private {
        leading_items.push((
            Key::from("private-tag"),
            Border::new()
                .corner_radius(CornerRadius::uniform(6.0))
                .background(Brush::from(Color::argb(0x66, 0x8E, 0x62, 0xFF)))
                .padding(Thickness::new(6.0, 1.0, 6.0, 1.0))
                .vertical_alignment(VerticalAlignment::Center)
                .content(
                    TextBlock::new()
                        .text("Private")
                        .font_size(10.0)
                        .font_weight(FontWeight::SEMI_BOLD),
                )
                .into(),
        ));
    }

    let leading = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(4.0)
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(0)
        .keyed_children(leading_items);

    let primary_fg = if light {
        Color::rgb(0x1D, 0x1D, 0x1F)
    } else {
        Color::rgb(0xF5, 0xF5, 0xF7)
    };
    let muted_fg = if light {
        Color::rgb(0x6E, 0x6E, 0x73)
    } else {
        Color::rgb(0x98, 0x98, 0x9F)
    };
    let address_center: View = if unfocused_start {
        let start_prompt = StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(6.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                PathIcon::new()
                    .data(ICON_SEARCH)
                    .width(13.0)
                    .height(13.0)
                    .vertical_alignment(VerticalAlignment::Center),
                TextBlock::new()
                    .text(placeholder)
                    .font_size(13.0)
                    .foreground(Brush::from(muted_fg))
                    .max_lines(1)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .vertical_alignment(VerticalAlignment::Center),
            ));
        Button::new()
            .min_width(0.0)
            .min_height(0.0)
            .height(28.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .style(ButtonStyle::Subtle)
            .resource_overrides(zero_padding_overrides())
            .on_click(on_begin_address_edit)
            .grid_column(1)
            .content(start_prompt)
            .into()
    } else if unfocused_domain {
        let centered_label = StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(6.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                Border::new()
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(vector_icon(ICON_LOCK)),
                TextBlock::new()
                    .text(model.url.clone())
                    .font_size(13.0)
                    .foreground(Brush::from(primary_fg))
                    .max_lines(1)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .vertical_alignment(VerticalAlignment::Center),
            ));
        Button::new()
            .min_width(0.0)
            .min_height(0.0)
            .height(28.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .style(ButtonStyle::Subtle)
            .resource_overrides(zero_padding_overrides())
            .on_click(on_begin_address_edit)
            .grid_column(1)
            .content(centered_label)
            .into()
    } else {
        TextBox::new()
            .element_ref(address_ref)
            .text(model.url.clone())
            .placeholder_text(placeholder)
            .background(Brush::from(Color::argb(0, 0, 0, 0)))
            .border_thickness(Thickness::uniform(0.0))
            .vertical_alignment(VerticalAlignment::Center)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .on_text_changed(on_address_changed)
            .grid_column(1)
            .into()
    };

    let page_menu_btn = page_menu_button(
        model.active_popover == PopoverKind::PageMenu || model.reader_active,
        on_page_menu,
    );
    let reload_pulse = if model.nav_press_pulse.0 == 3 {
        model.nav_press_pulse.1
    } else {
        0.0
    };
    let reload_button = pulsed_path_button(
        if model.is_loading {
            ICON_CLOSE
        } else {
            ICON_RELOAD
        },
        34.0,
        28.0,
        true,
        reload_pulse,
        on_reload,
    );

    let trailing = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(2.0)
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(2)
        .children((page_menu_btn, reload_button));

    let address_grid = Grid::new()
        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
        .column_spacing(4.0)
        .key_accelerators(KeyAccelerators::new([KeyAccelerator::new(
            AcceleratorKey::Enter,
            AcceleratorModifiers::None,
            on_submit,
        )]))
        .children((leading, address_center, trailing));

    let pill_bg = if model.is_private {
        Color::argb(0x34, 0x5E, 0x45, 0x90)
    } else if light {
        Color::rgb(0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };
    let is_focused =
        model.address_editing || model.active_popover == PopoverKind::SearchSuggestions;
    let (pill_border, border_w) = if is_focused {
        (Color::rgb(0x00, 0x7A, 0xFF), 1.6)
    } else if model.is_private {
        (Color::argb(0x66, 0xA8, 0x82, 0xFF), 1.0)
    } else if light {
        (Color::argb(0xCC, 0xD2, 0xD2, 0xD7), 1.0)
    } else {
        (Color::argb(0x32, 0xFF, 0xFF, 0xFF), 1.0)
    };

    let address_wrap = Border::new()
        .padding(Thickness::new(8.0, 0.0, 4.0, 0.0))
        .content(address_grid);

    let progress_bar: View = if model.load_progress_opacity > 0.005 && model.load_progress > 0.0 {
        let track_w = if model.tab_bar_mode == TabBarMode::Compact {
            COMPACT_ADDRESS_PILL_W - 28.0
        } else {
            SEPARATE_ADDRESS_PILL_W - 28.0
        };
        let bar_w = (track_w * model.load_progress.clamp(0.0, 1.0)).max(4.0);
        Border::new()
            .width(bar_w)
            .height(2.5)
            .corner_radius(CornerRadius::uniform(1.25))
            .background(Brush::from(Color::rgb(0x00, 0x7A, 0xFF)))
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Bottom)
            .margin(Thickness::new(14.0, 0.0, 14.0, 0.0))
            .opacity(model.load_progress_opacity.clamp(0.0, 1.0))
            .into()
    } else {
        View::empty()
    };

    Border::new()
        .height(32.0)
        .corner_radius(CornerRadius::uniform(16.0))
        .background(Brush::from(pill_bg))
        .border_thickness(Thickness::uniform(border_w))
        .border_brush(Brush::from(pill_border))
        .vertical_alignment(VerticalAlignment::Center)
        .content(Grid::new().children((address_wrap, progress_bar)))
        .into()
}

fn build_compact_strip(
    address_pill: View,
    tabs: Vec<CompactTabEntry>,
    on_new_tab: Callback<()>,
    show_color: bool,
    always_show_titles: bool,
    light: bool,
) -> View {
    let address_wrap = Border::new()
        .width(COMPACT_ADDRESS_PILL_W)
        .margin(Thickness::new(2.0, 4.0, 2.0, 4.0))
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(0)
        .content(address_pill);
    let mut children: Vec<(Key, View)> = Vec::new();

    let _ = show_color;
    for tab in tabs {
        // In true Safari Compact mode, the active tab IS the URL capsule above;
        // render only inactive tabs as rounded pills beside it.
        if tab.is_active {
            continue;
        }
        let dot_view: View = if !tab.is_loading
            && let Some(path) = tab.favicon_path.as_ref()
            && let Ok(img) = Image::new().source_file(path)
        {
            img.width(13.0).height(13.0).into()
        } else if let Some((r, g, b)) = tab.group_rgb {
            Border::new()
                .width(7.0)
                .height(7.0)
                .corner_radius(CornerRadius::uniform(4.0))
                .background(Brush::from(Color::rgb(r, g, b)))
                .vertical_alignment(VerticalAlignment::Center)
                .into()
        } else {
            vector_icon(if tab.is_loading {
                ICON_RELOAD
            } else {
                ICON_GLOBE
            })
            .into()
        };

        let title_text = if always_show_titles || tab.is_active {
            tab.title
        } else {
            String::new()
        };
        let wf = tab.width_factor.clamp(0.05, 1.0);
        let tab_fg = if light {
            Color::rgb(0x1D, 0x1D, 0x1F)
        } else {
            Color::rgb(0xF5, 0xF5, 0xF7)
        };
        let label = TextBlock::new()
            .text(title_text)
            .font_size(11.5)
            .foreground(Brush::from(tab_fg))
            .max_lines(1)
            .text_trimming(TextTrimming::CharacterEllipsis)
            .vertical_alignment(VerticalAlignment::Center);

        let select_w = (104.0 * wf).max(8.0);
        let select_btn = compact_button(select_w, 28.0, true, tab.on_select)
            .horizontal_content_alignment(HorizontalAlignment::Left)
            .content(
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(5.0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((dot_view, label)),
            );

        let close_btn =
            compact_button(36.0, 26.0, true, tab.on_close).content(vector_icon(ICON_SMALL_CLOSE));

        let (pill_bg, pill_border) = if light {
            (
                Color::argb(0xCC, 0xE5, 0xE5, 0xEA),
                Color::argb(0xCC, 0xD2, 0xD2, 0xD7),
            )
        } else {
            (
                Color::argb(0x18, 0xFF, 0xFF, 0xFF),
                Color::argb(0x2A, 0xFF, 0xFF, 0xFF),
            )
        };

        let pill = Border::new()
            .width((COMPACT_TAB_PILL_W * wf).max(10.0))
            .height(32.0)
            .opacity(wf)
            .corner_radius(CornerRadius::uniform(8.0))
            .background(Brush::from(pill_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(pill_border))
            .margin(Thickness::new(2.0, 4.0, 2.0, 4.0))
            .padding(Thickness::new(2.0, 0.0, 2.0, 0.0))
            .vertical_alignment(VerticalAlignment::Center)
            .content(
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(0.0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((select_btn, close_btn)),
            );
        children.push((Key::from(format!("tab-{}", tab.id)), pill.into()));
    }

    let tabs_scroll = ScrollViewer::new()
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Hidden)
        .vertical_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(1)
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(4.0)
                .vertical_alignment(VerticalAlignment::Center)
                .keyed_children(children),
        );

    let add_btn_view = path_button(ICON_PLUS, COMPACT_ADD_BTN_W, 28.0, true, on_new_tab);
    let add_btn = Border::new()
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(2)
        .content(add_btn_view);

    Grid::new()
        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
        .column_spacing(4.0)
        .margin(Thickness::new(6.0, 0.0, 6.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .children((address_wrap, tabs_scroll, add_btn))
        .into()
}

fn page_menu_button(active: bool, on_click: Callback<()>) -> View {
    let btn: View = compact_button(38.0, 28.0, true, on_click)
        .vertical_alignment(VerticalAlignment::Center)
        .content(vector_icon(ICON_PAGE_MENU))
        .into();
    if active {
        Border::new()
            .corner_radius(CornerRadius::uniform(6.0))
            .background(Brush::from(Color::argb(0x36, 0x0A, 0x84, 0xFF)))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(Color::argb(0x66, 0x5A, 0xAD, 0xFF)))
            .vertical_alignment(VerticalAlignment::Center)
            .content(btn)
            .into()
    } else {
        btn
    }
}

fn privacy_shield_button(blocked: u64, light: bool, on_click: Callback<()>) -> View {
    let fg = if light {
        Color::rgb(0x1D, 0x1D, 0x1F)
    } else {
        Color::rgb(0xF5, 0xF5, 0xF7)
    };
    if blocked > 0 {
        let inner: View = StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(4.0)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                vector_icon(ICON_SHIELD),
                TextBlock::new()
                    .text(blocked.to_string())
                    .font_size(11.0)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(Brush::from(fg))
                    .vertical_alignment(VerticalAlignment::Center),
            ))
            .into();
        compact_button(58.0, 32.0, true, on_click)
            .min_width(58.0)
            .max_width(58.0)
            .min_height(32.0)
            .max_height(32.0)
            .content(inner)
            .into()
    } else {
        square_icon_button(ICON_SHIELD, fg, true, on_click)
    }
}

fn drag_spacer(col: i32) -> View {
    Border::new()
        .background(Brush::from(Color::argb(0, 0, 0, 0)))
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Stretch)
        .grid_column(col)
        .into()
}

fn vector_icon(data: &str) -> PathIcon {
    PathIcon::new()
        .data(data)
        .width(16.0)
        .height(16.0)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
}

fn zero_padding_overrides() -> ResourceOverrides {
    ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    )
}

fn zero_padding_fg_overrides(fg: Color) -> ResourceOverrides {
    ResourceOverrides::new()
        .set(
            "ButtonPadding",
            ResourceValue::Thickness(Thickness::uniform(0.0)),
        )
        .set("ButtonForeground", fg)
        .set("ButtonForegroundPointerOver", fg)
        .set("ButtonForegroundPressed", fg)
}

fn compact_button(width: f64, height: f64, enabled: bool, on_click: Callback<()>) -> Button {
    let overrides = ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    );
    Button::new()
        .min_width(0.0)
        .min_height(0.0)
        .width(width)
        .height(height)
        .style(ButtonStyle::Subtle)
        .resource_overrides(overrides)
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .is_enabled(enabled)
        .on_click(on_click)
}

fn path_button(data: &str, width: f64, height: f64, enabled: bool, on_click: Callback<()>) -> View {
    compact_button(width, height, enabled, on_click)
        .content(vector_icon(data))
        .into()
}

fn square_icon_button(data: &str, fg: Color, enabled: bool, on_click: Callback<()>) -> View {
    let btn = Button::new()
        .min_width(32.0)
        .min_height(32.0)
        .max_width(32.0)
        .max_height(32.0)
        .width(32.0)
        .height(32.0)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_fg_overrides(fg))
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .is_enabled(enabled)
        .on_click(on_click)
        .content(
            PathIcon::new()
                .data(data)
                .width(15.0)
                .height(15.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center),
        );
    Border::new()
        .width(32.0)
        .height(32.0)
        .corner_radius(CornerRadius::uniform(16.0))
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .content(btn)
        .into()
}

fn grouped_segment_button(
    data: &str,
    enabled: bool,
    active: bool,
    pulse: f64,
    on_click: Callback<()>,
) -> View {
    let p = pulse.clamp(0.0, 1.0);
    let btn = Button::new()
        .min_width(30.0)
        .min_height(28.0)
        .max_width(30.0)
        .max_height(28.0)
        .width(30.0)
        .height(28.0)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_overrides())
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .is_enabled(enabled)
        .on_click(on_click)
        .content(vector_icon(data));
    let mut wrap = Border::new()
        .width(30.0)
        .height(28.0)
        .corner_radius(CornerRadius::uniform(14.0))
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .opacity(1.0 - p * 0.22);
    if active {
        wrap = wrap
            .background(Brush::from(Color::argb(0x38, 0x0A, 0x84, 0xFF)))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(Color::argb(0x74, 0x5A, 0xAD, 0xFF)));
    }
    wrap.content(btn).into()
}

fn pulsed_path_button(
    data: &str,
    width: f64,
    height: f64,
    enabled: bool,
    pulse: f64,
    on_click: Callback<()>,
) -> View {
    let p = pulse.clamp(0.0, 1.0);
    let btn: View = compact_button(width, height, enabled, on_click)
        .content(vector_icon(data))
        .into();
    if p <= 0.01 {
        return btn;
    }
    Border::new()
        .opacity(1.0 - p * 0.22)
        .vertical_alignment(VerticalAlignment::Center)
        .content(btn)
        .into()
}

fn close_caption_overrides() -> ResourceOverrides {
    ResourceOverrides::new()
        .set(
            "ButtonPadding",
            ResourceValue::Thickness(Thickness::uniform(0.0)),
        )
        .set("ButtonBackground", Color::argb(0, 0, 0, 0))
        .set("ButtonBackgroundPointerOver", Color::rgb(0xE8, 0x11, 0x23))
        .set("ButtonBackgroundPressed", Color::rgb(0xC4, 0x2B, 0x1C))
        .set("ButtonForegroundPointerOver", Color::rgb(0xFF, 0xFF, 0xFF))
        .set("ButtonForegroundPressed", Color::rgb(0xFF, 0xFF, 0xFF))
}

fn caption_path_button(data: &str, is_close: bool, on_click: Callback<()>) -> View {
    if !is_close {
        return compact_button(40.0, TOOLBAR_BTN_H, true, on_click)
            .content(vector_icon(data))
            .into();
    }
    Button::new()
        .min_width(0.0)
        .min_height(0.0)
        .width(40.0)
        .height(TOOLBAR_BTN_H)
        .style(ButtonStyle::Subtle)
        .resource_overrides(close_caption_overrides())
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .on_click(on_click)
        .content(vector_icon(data))
        .into()
}

#[allow(dead_code)]
fn wrap_active_tint(child: View, active: bool) -> View {
    if !active {
        return child;
    }
    Border::new()
        .height(28.0)
        .min_width(28.0)
        .corner_radius(CornerRadius::uniform(14.0))
        .background(Brush::from(Color::argb(0x38, 0x0A, 0x84, 0xFF)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x74, 0x5A, 0xAD, 0xFF)))
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .content(child)
        .into()
}

/// Builds the top bar from the static XAML template and binds it to `actions`.
#[allow(dead_code)]
pub fn build<C, M>(model: &TopBarModel, context: &mut ViewContext<C>, actions: &Actions<M>) -> View
where
    C: Component<Message = M>,
    M: Clone,
{
    let mut tree = xaml_loader::parse(TEMPLATE).expect("TopBar.xaml is well formed");

    if let Some(node) = tree.find_mut(ADDRESS_FIELD_ID) {
        node.set_attr("Text", model.url.clone());
    }
    if let Some(node) = tree.find_mut(BACK_BUTTON_ID) {
        node.set_attr("IsEnabled", bool_text(model.can_go_back));
    }
    if let Some(node) = tree.find_mut(FORWARD_BUTTON_ID) {
        node.set_attr("IsEnabled", bool_text(model.can_go_forward));
    }
    if let Some(node) = tree.find_mut(RELOAD_BUTTON_ID) {
        let icon = if model.is_loading { "✕" } else { "↻" };
        node.set_attr("Content", icon);
    }
    if let Some(node) = tree.find_mut(VAULT_BUTTON_ID) {
        let icon = if model.vault_unlocked { "🔓" } else { "🔒" };
        node.set_attr("Content", icon);
    }

    render::render(&tree, context, actions)
}

fn bool_text(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses() {
        let tree = xaml_loader::parse(TEMPLATE).expect("TopBar.xaml parses");
        assert!(tree.find(ADDRESS_FIELD_ID).is_some());
        assert!(tree.find(SETTINGS_BUTTON_ID).is_some());
        assert!(tree.find(SIDEBAR_BUTTON_ID).is_some());
    }
}

fn downloads_progress_button(
    is_active: bool,
    progress: f64,
    bounce: f64,
    popover_open: bool,
    light: bool,
    on_click: Callback<()>,
) -> View {
    let pct = progress.clamp(0.0, 1.0);
    let ring_alpha = if is_active { 0xFF } else { 0x66 };
    let ring_color = if is_active || popover_open {
        Color::argb(ring_alpha, 0x0A, 0x84, 0xFF)
    } else if light {
        Color::rgb(0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x66, 0xFF, 0xFF, 0xFF)
    };

    let track_bg = if light {
        Color::argb(0x44, 0x6E, 0x6E, 0x73)
    } else {
        Color::argb(0x38, 0xFF, 0xFF, 0xFF)
    };
    let progress_bar_w = (22.0 * pct).clamp(2.0, 22.0);
    let inner: View = if is_active {
        StackPanel::new()
            .orientation(Orientation::Vertical)
            .spacing(1.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                PathIcon::new()
                    .data(ICON_DOWNLOAD_ARROW)
                    .width(14.0)
                    .height(14.0)
                    .horizontal_alignment(HorizontalAlignment::Center),
                Border::new()
                    .width(22.0)
                    .height(3.0)
                    .corner_radius(CornerRadius::uniform(1.5))
                    .background(Brush::from(track_bg))
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .content(
                        Border::new()
                            .width(progress_bar_w)
                            .height(3.0)
                            .corner_radius(CornerRadius::uniform(1.5))
                            .background(Brush::from(Color::rgb(0x0A, 0x84, 0xFF)))
                            .horizontal_alignment(HorizontalAlignment::Left),
                    ),
            ))
            .into()
    } else {
        vector_icon(ICON_DOWNLOAD_ARROW).into()
    };

    let bounce_pad = (bounce.clamp(0.0, 1.0) * 3.0).round();
    let ring_thickness = if is_active || bounce > 0.05 { 1.8 } else { 1.0 };
    let bg = if popover_open || bounce > 0.05 {
        Color::argb(0x3A, 0x0A, 0x84, 0xFF)
    } else if is_active {
        Color::argb(0x22, 0x0A, 0x84, 0xFF)
    } else if light {
        Color::rgb(0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x14, 0xFF, 0xFF, 0xFF)
    };

    Border::new()
        .width(34.0)
        .height(34.0)
        .corner_radius(CornerRadius::uniform(17.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(ring_thickness))
        .border_brush(Brush::from(ring_color))
        .margin(Thickness::new(0.0, 0.0, 0.0, bounce_pad))
        .vertical_alignment(VerticalAlignment::Center)
        .content(compact_button(32.0, 32.0, true, on_click).content(inner))
        .into()
}

fn floating_glass_circle_frosted(content: View, light: bool, active: bool) -> View {
    let bg = if active {
        if light {
            Color::argb(0x20, 0x00, 0x00, 0x00)
        } else {
            Color::argb(0x3A, 0xFF, 0xFF, 0xFF)
        }
    } else if light {
        Color::argb(0xF2, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };
    let border = if active {
        if light {
            Color::argb(0x38, 0x00, 0x00, 0x00)
        } else {
            Color::argb(0x4E, 0xFF, 0xFF, 0xFF)
        }
    } else if light {
        Color::argb(0xCC, 0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x30, 0xFF, 0xFF, 0xFF)
    };
    Border::new()
        .width(34.0)
        .height(34.0)
        .corner_radius(CornerRadius::uniform(17.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .content(content)
        .into()
}

fn floating_glass_circle(content: View, light: bool, active: bool) -> View {
    let bg = if active {
        if light {
            Color::argb(0x24, 0x00, 0x7A, 0xFF)
        } else {
            Color::argb(0x36, 0x0A, 0x84, 0xFF)
        }
    } else if light {
        Color::argb(0xF2, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };
    let border = if active {
        Color::argb(0x88, 0x00, 0x7A, 0xFF)
    } else if light {
        Color::argb(0xCC, 0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x30, 0xFF, 0xFF, 0xFF)
    };
    Border::new()
        .width(34.0)
        .height(34.0)
        .corner_radius(CornerRadius::uniform(17.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .content(content)
        .into()
}

fn floating_glass_grouped_pill(content: View, light: bool) -> View {
    let bg = if light {
        Color::argb(0xF2, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };
    let border = if light {
        Color::argb(0xCC, 0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x30, 0xFF, 0xFF, 0xFF)
    };
    Border::new()
        .height(34.0)
        .corner_radius(CornerRadius::uniform(17.0))
        .padding(Thickness::new(2.0, 0.0, 2.0, 0.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .vertical_alignment(VerticalAlignment::Center)
        .content(content)
        .into()
}

fn floating_glass_pill(content: View, light: bool, active: bool) -> View {
    let bg = if active {
        if light {
            Color::argb(0x24, 0x00, 0x7A, 0xFF)
        } else {
            Color::argb(0x36, 0x0A, 0x84, 0xFF)
        }
    } else if light {
        Color::argb(0xF2, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };
    let border = if active {
        Color::argb(0x88, 0x00, 0x7A, 0xFF)
    } else if light {
        Color::argb(0xCC, 0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x30, 0xFF, 0xFF, 0xFF)
    };
    Border::new()
        .height(34.0)
        .corner_radius(CornerRadius::uniform(17.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .vertical_alignment(VerticalAlignment::Center)
        .content(content)
        .into()
}

fn pill_divider(light: bool) -> View {
    let color = if light {
        Color::argb(0x99, 0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x28, 0xFF, 0xFF, 0xFF)
    };
    Border::new()
        .width(1.0)
        .height(14.0)
        .background(Brush::from(color))
        .vertical_alignment(VerticalAlignment::Center)
        .into()
}
