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

/// Button dimensions sized so 16x16 Segoe Fluent Icons render with zero
/// clipping under WinUI 3's default `ButtonPadding` (11, 5, 11, 6).
const TOOLBAR_BTN_H: f64 = 32.0;
const COMPACT_ADDRESS_PILL_W: f64 = 320.0;
const COMPACT_TAB_PILL_W: f64 = 148.0;
const COMPACT_ADD_BTN_W: f64 = 38.0;
const SEPARATE_ADDRESS_PILL_W: f64 = 520.0;

// Crisp Safari Golden Gate vector icons sized to exact 12.5-13px toolbar & 10px caption DIPs.
const GLYPH_SIDEBAR: &str = "M 1.4,2.0 H 11.6 A 1.0,1.0 0 0 1 12.6,3.0 V 10.0 A 1.0,1.0 0 0 1 11.6,11.0 H 1.4 A 1.0,1.0 0 0 1 0.4,10.0 V 3.0 A 1.0,1.0 0 0 1 1.4,2.0 Z M 1.6,3.2 V 9.8 H 4.4 V 3.2 Z M 5.5,3.2 V 9.8 H 11.4 V 3.2 Z";
const GLYPH_TAB_GROUP: &str = "M 1.6,2.0 H 8.8 V 9.2 H 1.6 Z M 2.7,3.1 V 8.1 H 7.7 V 3.1 Z M 9.9,4.2 H 11.4 V 11.4 H 4.2 V 9.9 H 9.9 Z";
const GLYPH_BACK: &str = "M 8.6,2.3 L 4.0,6.5 L 8.6,10.7 L 7.6,11.6 L 2.2,6.5 L 7.6,1.4 Z";
const GLYPH_FORWARD: &str = "M 4.4,2.3 L 9.0,6.5 L 4.4,10.7 L 5.4,11.6 L 10.8,6.5 L 5.4,1.4 Z";
const GLYPH_SHIELD: &str = "M 6.5,1.2 L 11.2,3.0 V 6.4 C 11.2,9.3 9.2,11.3 6.5,12.1 C 3.8,11.3 1.8,9.3 1.8,6.4 V 3.0 Z M 6.5,2.4 L 3.0,3.8 V 6.4 C 3.0,8.6 4.5,10.1 6.5,10.8 C 8.5,10.1 10.0,8.6 10.0,6.4 V 3.8 Z";
const GLYPH_LOCK: &str = "M 6.0,1.4 A 2.4,2.4 0 0 0 3.6,3.8 V 5.0 H 2.8 A 0.8,0.8 0 0 0 2.0,5.8 V 10.0 A 0.8,0.8 0 0 0 2.8,10.8 H 9.2 A 0.8,0.8 0 0 0 10.0,10.0 V 5.8 A 0.8,0.8 0 0 0 9.2,5.0 H 8.4 V 3.8 A 2.4,2.4 0 0 0 6.0,1.4 Z M 4.7,3.8 A 1.3,1.3 0 1 1 7.3,3.8 V 5.0 H 4.7 Z M 3.1,6.1 H 8.9 V 9.7 H 3.1 Z";
const GLYPH_SEARCH: &str = "M 5.4,1.4 A 4.0,4.0 0 1 0 8.1,8.3 L 10.6,10.8 L 11.4,10.0 L 8.9,7.5 A 4.0,4.0 0 0 0 5.4,1.4 Z M 5.4,2.5 A 2.9,2.9 0 1 1 5.4,8.3 A 2.9,2.9 0 1 1 5.4,2.5 Z";
const GLYPH_RELOAD: &str = "M 6.2,1.6 A 4.6,4.6 0 1 0 10.6,7.6 H 9.4 A 3.5,3.5 0 1 1 6.2,2.7 C 7.4,2.7 8.4,3.3 9.0,4.2 H 7.2 V 5.3 H 10.8 V 1.7 H 9.7 V 3.1 C 8.8,2.2 7.6,1.6 6.2,1.6 Z";
const GLYPH_PLUS: &str =
    "M 5.65,1.8 H 6.85 V 5.65 H 10.7 V 6.85 H 6.85 V 10.7 H 5.65 V 6.85 H 1.8 V 5.65 H 5.65 Z";
const GLYPH_QUICK_PLUS: &str =
    "M 5.2,2.0 H 6.3 V 5.2 H 9.5 V 6.3 H 6.3 V 9.5 H 5.2 V 6.3 H 2.0 V 5.2 H 5.2 Z";
const GLYPH_SHARE: &str = "M 6.5,1.0 L 3.8,3.7 L 4.6,4.5 L 5.9,3.2 V 8.2 H 7.1 V 3.2 L 8.4,4.5 L 9.2,3.7 Z M 2.4,5.4 H 4.4 V 6.5 H 3.5 V 10.9 H 9.5 V 6.5 H 8.6 V 5.4 H 10.6 V 12.0 H 2.4 Z";
const GLYPH_SPLIT_VIEW: &str = "M 1.4,2.2 H 11.6 A 1.0,1.0 0 0 1 12.6,3.2 V 9.8 A 1.0,1.0 0 0 1 11.6,10.8 H 1.4 A 1.0,1.0 0 0 1 0.4,9.8 V 3.2 A 1.0,1.0 0 0 1 1.4,2.2 Z M 1.6,3.4 V 9.6 H 5.9 V 3.4 Z M 7.1,3.4 V 9.6 H 11.4 V 3.4 Z";
const GLYPH_TAB_OVERVIEW: &str = "M 1.6,1.6 H 7.8 V 7.8 H 1.6 Z M 2.7,2.7 V 6.7 H 6.7 V 2.7 Z M 5.2,5.2 H 11.4 V 11.4 H 5.2 Z M 6.3,6.3 V 10.3 H 10.3 V 6.3 Z";
const GLYPH_KEY: &str = "M 4.0,3.5 A 3.0,3.0 0 1 0 6.8,7.6 H 9.0 V 9.2 H 10.2 V 7.6 H 11.2 V 9.0 H 12.3 V 6.4 H 6.8 A 3.0,3.0 0 0 0 4.0,3.5 Z M 4.0,4.7 A 1.8,1.8 0 1 1 4.0,8.3 A 1.8,1.8 0 1 1 4.0,4.7 Z";
const GLYPH_MORE: &str = "M 2.3,5.6 A 1.1,1.1 0 1 0 2.3,7.8 A 1.1,1.1 0 1 0 2.3,5.6 Z M 6.5,5.6 A 1.1,1.1 0 1 0 6.5,7.8 A 1.1,1.1 0 1 0 6.5,5.6 Z M 10.7,5.6 A 1.1,1.1 0 1 0 10.7,7.8 A 1.1,1.1 0 1 0 10.7,5.6 Z";
const GLYPH_DOWNLOAD: &str = "M 5.9,1.5 H 7.1 V 7.4 L 9.1,5.4 L 9.9,6.2 L 6.5,9.6 L 3.1,6.2 L 3.9,5.4 L 5.9,7.4 Z M 2.0,10.5 H 11.0 V 11.7 H 2.0 Z";
const GLYPH_READER: &str = "M 2.0,2.5 H 11.0 V 3.7 H 2.0 Z M 2.0,5.2 H 11.0 V 6.4 H 2.0 Z M 2.0,7.9 H 11.0 V 9.1 H 2.0 Z M 2.0,10.6 H 7.6 V 11.8 H 2.0 Z";
const GLYPH_PIP: &str =
    "M 1.4,2.2 H 11.6 V 10.8 H 1.4 Z M 2.5,3.3 V 9.7 H 10.5 V 3.3 Z M 6.4,6.2 H 9.7 V 8.9 H 6.4 Z";
const GLYPH_CLOSE: &str = "M 1.7,1.0 L 5.0,4.3 L 8.3,1.0 L 9.0,1.7 L 5.7,5.0 L 9.0,8.3 L 8.3,9.0 L 5.0,5.7 L 1.7,9.0 L 1.0,8.3 L 4.3,5.0 L 1.0,1.7 Z";
const GLYPH_SMALL_CLOSE: &str = "M 2.2,1.4 L 5.0,4.2 L 7.8,1.4 L 8.6,2.2 L 5.8,5.0 L 8.6,7.8 L 7.8,8.6 L 5.0,5.8 L 2.2,8.6 L 1.4,7.8 L 4.2,5.0 L 1.4,2.2 Z";
const GLYPH_GLOBE: &str = "M 6.2,1.2 A 5.0,5.0 0 1 0 6.2,11.2 A 5.0,5.0 0 1 0 6.2,1.2 Z M 6.2,2.3 C 7.3,2.3 8.2,4.0 8.3,5.6 H 4.1 C 4.2,4.0 5.1,2.3 6.2,2.3 Z M 4.1,6.8 H 8.3 C 8.2,8.4 7.3,10.1 6.2,10.1 C 5.1,10.1 4.2,8.4 4.1,6.8 Z";
const GLYPH_MINIMIZE: &str = "M 1.0,4.5 H 9.0 V 5.5 H 1.0 Z";
const GLYPH_MAXIMIZE: &str = "M 1.0,1.0 H 9.0 V 9.0 H 1.0 Z M 2.0,2.0 V 8.0 H 8.0 V 2.0 Z";
const GLYPH_RESTORE: &str = "M 3.0,1.0 H 9.0 V 7.0 H 8.0 V 2.0 H 3.0 Z M 1.0,3.0 H 7.0 V 9.0 H 1.0 Z M 2.0,4.0 V 8.0 H 6.0 V 4.0 Z";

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
    pub reduce_transparency: bool,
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
    pub is_web_url: bool,
    pub downloads_visible: bool,
    pub downloads_active: bool,
    pub downloads_progress: f64,
    pub downloads_bounce: f64,
    pub is_light: bool,
    pub is_start_page: bool,
    pub chrome_tint_rgb: Option<(u8, u8, u8)>,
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
    // Margins (10+4) + nav pill (2 border + 4 padding + 32 + 1 + 32 = 71).
    let mut left_controls_width = sidebar_width + 14.0 + 71.0;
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
    let mut grouped_w = 32.0 + 6.0; // always-present New Tab (32) + pill border/padding (6)
    if toolbar.is_visible(ToolbarItemId::Share) {
        grouped_w += 33.0; // Share (32) + divider (1)
    }
    if toolbar.is_visible(ToolbarItemId::TabOverview) {
        grouped_w += 33.0; // divider (1) + Tab Overview (32)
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
    let base_light = model.is_light && !model.is_private;
    let tinted_rgb = if model.is_private {
        None
    } else {
        model
            .chrome_tint_rgb
            .map(|rgb| blend_chrome_tint_rgb(rgb, base_light, model.is_start_page))
    };
    let light = if let Some((r, g, b)) = tinted_rgb {
        relative_luma(r, g, b) > 0.54
    } else {
        base_light
    };
    let glyph_fg = if light {
        Color::rgb(0x1D, 0x1D, 0x1F)
    } else {
        Color::rgb(0xE5, 0xE5, 0xEA)
    };
    let (pulse_kind, pulse_amt) = model.nav_press_pulse;
    let back_pulse = if pulse_kind == 1 { pulse_amt } else { 0.0 };
    let fwd_pulse = if pulse_kind == 2 { pulse_amt } else { 0.0 };

    let sidebar_toggle_pill = || -> View {
        let on_sb = callbacks.on_sidebar.clone();
        let sb_btn = square_icon_button(GLYPH_SIDEBAR, glyph_fg, true, on_sb);
        floating_glass_circle_frosted(sb_btn, light, model.sidebar_visible)
    };

    let nav_pill = floating_glass_grouped_pill(
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(0.0)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                grouped_segment_button(
                    GLYPH_BACK,
                    glyph_fg,
                    model.can_go_back,
                    false,
                    back_pulse,
                    callbacks.on_back,
                ),
                pill_divider(light),
                grouped_segment_button(
                    GLYPH_FORWARD,
                    glyph_fg,
                    model.can_go_forward,
                    false,
                    fwd_pulse,
                    callbacks.on_forward,
                ),
            ))
            .into(),
        light,
    );

    let pulse_for = |id: u8| -> f64 {
        if model.nav_press_pulse.0 == id {
            model.nav_press_pulse.1
        } else {
            0.0
        }
    };
    let mut keyed_content_left: Vec<(Key, View)> = Vec::new();
    if !model.sidebar_visible && model.toolbar.is_visible(ToolbarItemId::Sidebar) {
        keyed_content_left.push((Key::from("lt-sidebar"), sidebar_toggle_pill()));
    }
    keyed_content_left.push((Key::from("lt-nav"), nav_pill));
    if model.toolbar.is_visible(ToolbarItemId::PrivacyShield) {
        let shield_active = model.active_popover == PopoverKind::PrivacyReport;
        let shield_btn = privacy_shield_button(
            model.blocked_site_count,
            light,
            pulse_for(6),
            callbacks.on_privacy_shield,
        );
        let shield_pill = if model.blocked_site_count > 0 {
            floating_glass_pill(shield_btn, light, shield_active)
        } else {
            floating_glass_circle(shield_btn, light, shield_active)
        };
        keyed_content_left.push((Key::from("lt-shield"), shield_pill));
    }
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
        let group_btn =
            square_icon_button(GLYPH_TAB_GROUP, glyph_fg, true, callbacks.on_create_group);
        let new_group_pill = floating_glass_circle_frosted(group_btn, light, false);
        let sb_toggle_view: View = if model.toolbar.is_visible(ToolbarItemId::Sidebar) {
            Border::new()
                .grid_column(0)
                .vertical_alignment(VerticalAlignment::Center)
                .content(sidebar_toggle_pill())
                .into()
        } else {
            Border::new().grid_column(0).into()
        };
        let sb_title_text = if model.is_private {
            "Chronos Navi Private"
        } else {
            "Chronos Navi"
        };
        let sb_title = TextBlock::new()
            .text(sb_title_text)
            .font_size(13.0)
            .font_weight(FontWeight::SEMI_BOLD)
            .foreground(Brush::from(glyph_fg))
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(1);
        let new_group_wrap = Border::new()
            .grid_column(2)
            .vertical_alignment(VerticalAlignment::Center)
            .content(new_group_pill);
        let sidebar_header_slot = Border::new()
            .width(crate::ui::sidebar::SIDEBAR_WIDTH_DIPS)
            .padding(Thickness::new(10.0, 0.0, 10.0, 0.0))
            .border_thickness(Thickness::new(0.0, 0.0, 1.0, 0.0))
            .border_brush(Brush::from(sb_divider))
            .vertical_alignment(VerticalAlignment::Stretch)
            .content(
                Grid::new()
                    .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
                    .column_spacing(8.0)
                    .children((sb_toggle_view, sb_title, new_group_wrap)),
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
        light,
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

    let mut keyed_right: Vec<(Key, View)> = Vec::new();
    if model.downloads_visible {
        keyed_right.push((
            Key::from("rt-downloads"),
            downloads_progress_button(
                model.downloads_active,
                model.downloads_progress,
                model.downloads_bounce,
                model.active_popover == PopoverKind::Downloads,
                light,
                callbacks.on_downloads,
            ),
        ));
    }
    let active_fg = Color::rgb(0x0A, 0x84, 0xFF);
    if model.toolbar.is_visible(ToolbarItemId::SplitView) {
        let fg = if model.split_active {
            active_fg
        } else {
            glyph_fg
        };
        keyed_right.push((
            Key::from("rt-split"),
            floating_glass_circle(
                pulsed_square_icon_button(
                    GLYPH_SPLIT_VIEW,
                    fg,
                    true,
                    pulse_for(10),
                    callbacks.on_split_view,
                ),
                light,
                model.split_active,
            ),
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::ReaderMode) {
        let fg = if model.reader_active {
            active_fg
        } else {
            glyph_fg
        };
        keyed_right.push((
            Key::from("rt-reader"),
            floating_glass_circle(
                square_icon_button(GLYPH_READER, fg, true, callbacks.on_reader_mode),
                light,
                model.reader_active,
            ),
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::Pip) {
        let fg = if model.pip_active {
            active_fg
        } else {
            glyph_fg
        };
        keyed_right.push((
            Key::from("rt-pip"),
            floating_glass_circle(
                square_icon_button(GLYPH_PIP, fg, true, callbacks.on_pip),
                light,
                model.pip_active,
            ),
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::PasswordVault) {
        let vault_on = model.vault_unlocked || model.active_popover == PopoverKind::VaultQuick;
        let fg = if vault_on { active_fg } else { glyph_fg };
        keyed_right.push((
            Key::from("rt-vault"),
            floating_glass_circle(
                pulsed_square_icon_button(GLYPH_KEY, fg, true, pulse_for(11), callbacks.on_vault),
                light,
                vault_on,
            ),
        ));
    }

    // Grouped Safari Liquid Glass Right Pill: Share | + (New Tab) | Tab Overview
    let mut grouped_right: Vec<(Key, View)> = Vec::new();
    if model.toolbar.is_visible(ToolbarItemId::Share) {
        grouped_right.push((
            Key::from("grp-share"),
            grouped_segment_button(
                GLYPH_SHARE,
                glyph_fg,
                true,
                model.active_popover == PopoverKind::ShareHandoff,
                pulse_for(12),
                callbacks.on_share,
            ),
        ));
        grouped_right.push((Key::from("grp-div-1"), pill_divider(light)));
    }
    grouped_right.push((
        Key::from("grp-new-tab"),
        grouped_segment_button(
            GLYPH_PLUS,
            glyph_fg,
            true,
            false,
            pulse_for(13),
            callbacks.on_new_tab,
        ),
    ));
    if model.toolbar.is_visible(ToolbarItemId::TabOverview) {
        grouped_right.push((Key::from("grp-div-2"), pill_divider(light)));
        grouped_right.push((
            Key::from("grp-overview"),
            grouped_segment_button(
                GLYPH_TAB_OVERVIEW,
                glyph_fg,
                true,
                model.active_popover == PopoverKind::TabOverview,
                pulse_for(14),
                callbacks.on_tab_overview,
            ),
        ));
    }
    keyed_right.push((
        Key::from("rt-group"),
        floating_glass_grouped_pill(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(0.0)
                .vertical_alignment(VerticalAlignment::Center)
                .keyed_children(grouped_right)
                .into(),
            light,
        ),
    ));

    let menu_active = model.active_popover == PopoverKind::ActionsAndCustomize;
    let menu_fg = if menu_active { active_fg } else { glyph_fg };
    keyed_right.push((
        Key::from("rt-menu"),
        floating_glass_circle(
            pulsed_square_icon_button(GLYPH_MORE, menu_fg, true, pulse_for(15), callbacks.on_menu),
            light,
            menu_active,
        ),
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
    keyed_right.push((Key::from("rt-div"), divider));
    keyed_right.push((
        Key::from("rt-min"),
        caption_path_button(GLYPH_MINIMIZE, glyph_fg, false, callbacks.on_minimize),
    ));
    keyed_right.push((
        Key::from("rt-max"),
        caption_path_button(
            if model.is_maximized {
                GLYPH_RESTORE
            } else {
                GLYPH_MAXIMIZE
            },
            glyph_fg,
            false,
            callbacks.on_maximize_restore,
        ),
    ));
    keyed_right.push((
        Key::from("rt-close"),
        caption_path_button(GLYPH_CLOSE, glyph_fg, true, callbacks.on_close),
    ));
    let right_controls = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(4.0)
        .margin(Thickness::new(4.0, 0.0, 6.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(2)
        .keyed_children(keyed_right);

    let bar_height = model.tab_bar_mode.top_bar_height();
    let tint = model.glass_tint.clamp(0.0, 1.0);
    let alpha = glass_surface_alpha(tint, light, model.reduce_transparency);
    let bar_bg = if model.is_private {
        Brush::from(Color::argb(alpha, 0x24, 0x1A, 0x36))
    } else if let Some((r, g, b)) = tinted_rgb {
        let tint_alpha = if model.reduce_transparency {
            0xFF
        } else {
            alpha.max(0x36)
        };
        Brush::from(Color::argb(tint_alpha, r, g, b))
    } else if light {
        Brush::from(Color::argb(alpha, 0xFF, 0xFF, 0xFF))
    } else {
        Brush::from(Color::argb(alpha, 0x1C, 0x1C, 0x22))
    };
    let rim_alpha = if model.reduce_transparency {
        if light { 0x34 } else { 0x28 }
    } else if light {
        (128.0 * (1.0 - 0.35 * tint)).round().clamp(48.0, 128.0) as u8
    } else {
        (72.0 * (1.0 - 0.40 * tint)).round().clamp(24.0, 72.0) as u8
    };
    let bar_border = Color::argb(rim_alpha, 0xFF, 0xFF, 0xFF);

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
    light: bool,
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

    let capsule_fg = if light {
        Color::rgb(0x1D, 0x1D, 0x1F)
    } else {
        Color::rgb(0xE5, 0xE5, 0xEA)
    };
    let unfocused_domain = !model.show_full_url && !model.address_editing && model.has_active_url;
    let unfocused_start = !model.address_editing && !model.has_active_url;
    let mut leading_items: Vec<(Key, View)> = Vec::new();
    if model.is_web_url {
        let muted_plus_fg = if light {
            Color::argb(0x8C, 0x3A, 0x3A, 0x3C)
        } else {
            Color::argb(0x8C, 0xE5, 0xE5, 0xEA)
        };
        let hover_plus_bg = if light {
            Color::argb(0x18, 0x00, 0x00, 0x00)
        } else {
            Color::argb(0x28, 0xFF, 0xFF, 0xFF)
        };
        let plus_overrides = ResourceOverrides::new()
            .set(
                "ButtonPadding",
                ResourceValue::Thickness(Thickness::uniform(0.0)),
            )
            .set("ButtonForeground", muted_plus_fg)
            .set("ButtonForegroundPointerOver", capsule_fg)
            .set("ButtonForegroundPressed", capsule_fg)
            .set("ButtonBackground", Color::argb(0x00, 0x00, 0x00, 0x00))
            .set("ButtonBackgroundPointerOver", hover_plus_bg)
            .set("ButtonBackgroundPressed", hover_plus_bg);
        // Compensate for WinUI 3's default ButtonPadding (11,5,11,6 = 22x11) so the 11.5px '+'
        // icon renders 100% unclipped inside a fixed 24x24 slot with zero horizontal jitter.
        leading_items.push((
            Key::from("add-bookmark"),
            Border::new()
                .width(24.0)
                .height(24.0)
                .corner_radius(CornerRadius::uniform(12.0))
                .margin(Thickness::new(2.0, 0.0, 0.0, 0.0))
                .vertical_alignment(VerticalAlignment::Center)
                .content(
                    Button::new()
                        .min_width(0.0)
                        .min_height(0.0)
                        .width(38.0)
                        .height(28.0)
                        .margin(Thickness::new(-7.0, -2.0, -7.0, -2.0))
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(plus_overrides)
                        .horizontal_content_alignment(HorizontalAlignment::Center)
                        .vertical_content_alignment(VerticalAlignment::Center)
                        .on_click(on_add_bookmark)
                        .content(fluent_icon(GLYPH_QUICK_PLUS, 11.5)),
                )
                .into(),
        ));
    } else {
        // Reserve fixed 52px space on the left so centered Start Page prompt balances trailing icons.
        leading_items.push((
            Key::from("add-bookmark-spacer"),
            Border::new().width(52.0).height(24.0).into(),
        ));
    }
    if model.has_active_url && !unfocused_domain {
        leading_items.push((
            Key::from("lock"),
            Border::new()
                .margin(Thickness::new(2.0, 0.0, 2.0, 0.0))
                .vertical_alignment(VerticalAlignment::Center)
                .content(fluent_icon(GLYPH_LOCK, 12.0))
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
    let start_placeholder_fg = if light {
        Color::argb(0x99, 0x1D, 0x1D, 0x1F)
    } else {
        Color::argb(0xB0, 0xFF, 0xFF, 0xFF)
    };
    let address_center: View = if unfocused_start {
        let start_prompt = StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(6.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                Border::new()
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(fluent_icon(GLYPH_SEARCH, 12.5)),
                TextBlock::new()
                    .text(placeholder)
                    .font_size(13.0)
                    .foreground(Brush::from(start_placeholder_fg))
                    .max_lines(1)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .vertical_alignment(VerticalAlignment::Center),
            ));
        Grid::new()
            .height(28.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(1)
            .children((
                start_prompt,
                Button::new()
                    .min_width(0.0)
                    .min_height(0.0)
                    .height(28.0)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .vertical_alignment(VerticalAlignment::Center)
                    .style(ButtonStyle::Subtle)
                    .resource_overrides(zero_padding_overrides())
                    .on_click(on_begin_address_edit)
                    .content(View::empty()),
            ))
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
                    .content(fluent_icon(GLYPH_LOCK, 12.0)),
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
            GLYPH_CLOSE
        } else {
            GLYPH_RELOAD
        },
        34.0,
        28.0,
        true,
        reload_pulse,
        on_reload,
    );

    let trailing: View = if model.has_active_url {
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(2.0)
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(2)
            .children((page_menu_btn, reload_button))
            .into()
    } else {
        Border::new().width(28.0).height(24.0).grid_column(2).into()
    };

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
        Color::argb(0x8A, 0x3A, 0x29, 0x5A)
    } else if light {
        Color::argb(0x12, 0x00, 0x00, 0x00)
    } else {
        Color::argb(0xA8, 0x2A, 0x2C, 0x32)
    };
    let is_focused =
        model.address_editing || model.active_popover == PopoverKind::SearchSuggestions;
    let (pill_border, border_w) = if is_focused {
        (Color::rgb(0x00, 0x7A, 0xFF), 1.6)
    } else if model.is_private {
        (Color::argb(0x66, 0xA8, 0x82, 0xFF), 1.0)
    } else if light {
        (Color::argb(0x90, 0xFF, 0xFF, 0xFF), 1.0)
    } else {
        (Color::argb(0x42, 0xFF, 0xFF, 0xFF), 1.0)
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
                GLYPH_RELOAD
            } else {
                GLYPH_GLOBE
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
            compact_button(36.0, 26.0, true, tab.on_close).content(vector_icon(GLYPH_SMALL_CLOSE));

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

    let add_btn_view = path_button(GLYPH_PLUS, COMPACT_ADD_BTN_W, 28.0, true, on_new_tab);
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
        .margin(Thickness::new(-3.0, -2.0, -3.0, -2.0))
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            TextBlock::new()
                .text("aA")
                .font_size(12.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center),
        )
        .into();
    let mut wrap = Border::new()
        .width(32.0)
        .height(22.0)
        .corner_radius(CornerRadius::uniform(11.0))
        .vertical_alignment(VerticalAlignment::Center);
    if active {
        wrap = wrap
            .background(Brush::from(Color::argb(0x33, 0x00, 0x7A, 0xFF)))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(Color::argb(0x52, 0x0A, 0x84, 0xFF)));
    }
    wrap.content(btn).into()
}

fn privacy_shield_button(blocked: u64, light: bool, pulse: f64, on_click: Callback<()>) -> View {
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
                vector_icon(GLYPH_SHIELD),
                TextBlock::new()
                    .text(blocked.to_string())
                    .font_size(11.0)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(Brush::from(fg))
                    .vertical_alignment(VerticalAlignment::Center),
            ))
            .into();
        Border::new()
            .width(58.0)
            .height(32.0)
            .vertical_alignment(VerticalAlignment::Center)
            .content(
                compact_button(66.0, 34.0, true, on_click)
                    .margin(Thickness::new(-4.0, -1.0, -4.0, -1.0))
                    .content(inner),
            )
            .into()
    } else {
        pulsed_square_icon_button(GLYPH_SHIELD, fg, true, pulse, on_click)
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

fn fluent_icon(data: &str, size: f64) -> PathIcon {
    PathIcon::new()
        .data(data)
        .width(size)
        .height(size)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
}

fn vector_icon(data: &str) -> PathIcon {
    fluent_icon(data, 13.0)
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
        .set(
            "ButtonBackgroundPointerOver",
            Color::argb(0x22, 0x8E, 0x8E, 0x93),
        )
        .set(
            "ButtonBackgroundPressed",
            Color::argb(0x38, 0x8E, 0x8E, 0x93),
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

/// Reusable zero-clipping icon button that absorbs WinUI 3's default `ButtonPadding`
/// (`11,5,11,6` = `22x11` DIPs) using symmetric negative margins inside a fixed `slot_w x slot_h` frame.
fn make_icon_pill_button(
    content: View,
    slot_w: f64,
    slot_h: f64,
    fg: Color,
    enabled: bool,
    on_click: Callback<()>,
) -> View {
    let btn_w = (slot_w + 10.0).max(40.0);
    let btn_h = (slot_h + 4.0).max(32.0);
    let hm = -((btn_w - slot_w) * 0.5);
    let vm = -((btn_h - slot_h) * 0.5);
    Border::new()
        .width(slot_w)
        .height(slot_h)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            Button::new()
                .min_width(0.0)
                .min_height(0.0)
                .width(btn_w)
                .height(btn_h)
                .margin(Thickness::new(hm, vm, hm, vm))
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center)
                .style(ButtonStyle::Subtle)
                .resource_overrides(zero_padding_fg_overrides(fg))
                .horizontal_content_alignment(HorizontalAlignment::Center)
                .vertical_content_alignment(VerticalAlignment::Center)
                .is_enabled(enabled)
                .on_click(on_click)
                .content(content),
        )
        .into()
}

fn square_view_button(content: View, fg: Color, enabled: bool, on_click: Callback<()>) -> View {
    make_icon_pill_button(content, 30.0, 30.0, fg, enabled, on_click)
}

fn square_icon_button(glyph: &str, fg: Color, enabled: bool, on_click: Callback<()>) -> View {
    square_view_button(vector_icon(glyph).into(), fg, enabled, on_click)
}

fn pulsed_square_icon_button(
    glyph: &str,
    fg: Color,
    enabled: bool,
    pulse: f64,
    on_click: Callback<()>,
) -> View {
    let p = pulse.clamp(0.0, 1.0);
    let btn = square_view_button(vector_icon(glyph).into(), fg, enabled, on_click);
    if p <= 0.01 {
        return btn;
    }
    let inset = p * 1.5;
    Border::new()
        .opacity(1.0 - p * 0.18)
        .margin(Thickness::uniform(inset))
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .content(btn)
        .into()
}

fn grouped_segment_button(
    data: &str,
    fg: Color,
    enabled: bool,
    active: bool,
    pulse: f64,
    on_click: Callback<()>,
) -> View {
    let p = pulse.clamp(0.0, 1.0);
    let icon_fg = if active {
        Color::rgb(0x0A, 0x84, 0xFF)
    } else {
        fg
    };
    let icon_opacity = if enabled { 0.92 } else { 0.35 };
    let icon_view: View = Border::new()
        .opacity(icon_opacity)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .content(vector_icon(data))
        .into();
    let slot_w = if active { 28.0 } else { 32.0 };
    let slot_h = if active { 26.0 } else { 30.0 };
    let btn = make_icon_pill_button(icon_view, slot_w, slot_h, icon_fg, enabled, on_click);
    let mut wrap = Border::new()
        .width(slot_w)
        .height(slot_h)
        .corner_radius(CornerRadius::uniform(14.0))
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .opacity(1.0 - p * 0.22);
    if active {
        wrap = wrap
            .margin(Thickness::uniform(2.0))
            .background(Brush::from(Color::argb(0x33, 0x00, 0x7A, 0xFF)));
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
    let btn: View = Border::new()
        .width(width)
        .height(height)
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            compact_button(width + 10.0, height + 4.0, enabled, on_click)
                .margin(Thickness::new(-5.0, -2.0, -5.0, -2.0))
                .content(vector_icon(data)),
        )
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

fn close_caption_overrides(fg: Color) -> ResourceOverrides {
    ResourceOverrides::new()
        .set(
            "ButtonPadding",
            ResourceValue::Thickness(Thickness::uniform(0.0)),
        )
        .set("ButtonBackground", Color::argb(0, 0, 0, 0))
        .set("ButtonBackgroundPointerOver", Color::rgb(0xE8, 0x11, 0x23))
        .set("ButtonBackgroundPressed", Color::rgb(0xC4, 0x2B, 0x1C))
        .set("ButtonForeground", fg)
        .set("ButtonForegroundPointerOver", Color::rgb(0xFF, 0xFF, 0xFF))
        .set("ButtonForegroundPressed", Color::rgb(0xFF, 0xFF, 0xFF))
}

fn caption_path_button(data: &str, fg: Color, is_close: bool, on_click: Callback<()>) -> View {
    let inner_btn = if !is_close {
        compact_button(44.0, TOOLBAR_BTN_H + 2.0, true, on_click)
            .resource_overrides(zero_padding_fg_overrides(fg))
            .margin(Thickness::new(-2.0, -1.0, -2.0, -1.0))
            .content(fluent_icon(data, 10.0))
    } else {
        Button::new()
            .min_width(0.0)
            .min_height(0.0)
            .width(44.0)
            .height(TOOLBAR_BTN_H + 2.0)
            .margin(Thickness::new(-2.0, -1.0, -2.0, -1.0))
            .style(ButtonStyle::Subtle)
            .resource_overrides(close_caption_overrides(fg))
            .horizontal_content_alignment(HorizontalAlignment::Center)
            .vertical_content_alignment(VerticalAlignment::Center)
            .on_click(on_click)
            .content(fluent_icon(data, 10.0))
    };
    Border::new()
        .width(40.0)
        .height(TOOLBAR_BTN_H)
        .vertical_alignment(VerticalAlignment::Center)
        .content(inner_btn)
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
        .background(Brush::from(Color::argb(0x2A, 0x0A, 0x84, 0xFF)))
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
                vector_icon(GLYPH_DOWNLOAD),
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
        vector_icon(GLYPH_DOWNLOAD).into()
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
        .content(
            compact_button(46.0, 34.0, true, on_click)
                .margin(Thickness::new(-7.0, -1.0, -7.0, -1.0))
                .content(inner),
        )
        .into()
}

fn floating_glass_circle_frosted(content: View, light: bool, active: bool) -> View {
    let bg = if light {
        Color::argb(0x14, 0x00, 0x00, 0x00)
    } else {
        Color::argb(0xA8, 0x2A, 0x2C, 0x32)
    };
    let border = if light {
        Color::argb(0x90, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x42, 0xFF, 0xFF, 0xFF)
    };
    let inner: View = if active {
        let active_bg = if light {
            Color::argb(0x1E, 0x00, 0x00, 0x00)
        } else {
            Color::argb(0x2A, 0xFF, 0xFF, 0xFF)
        };
        Border::new()
            .margin(Thickness::uniform(2.0))
            .corner_radius(CornerRadius::uniform(14.0))
            .background(Brush::from(active_bg))
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .vertical_alignment(VerticalAlignment::Stretch)
            .content(content)
            .into()
    } else {
        content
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
        .content(inner)
        .into()
}

fn floating_glass_circle(content: View, light: bool, active: bool) -> View {
    let bg = if light {
        Color::argb(0x14, 0x00, 0x00, 0x00)
    } else {
        Color::argb(0xA8, 0x2A, 0x2C, 0x32)
    };
    let border = if active {
        Color::argb(0x66, 0x0A, 0x84, 0xFF)
    } else if light {
        Color::argb(0x90, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x42, 0xFF, 0xFF, 0xFF)
    };
    let inner: View = if active {
        Border::new()
            .margin(Thickness::uniform(2.0))
            .corner_radius(CornerRadius::uniform(14.0))
            .background(Brush::from(Color::argb(0x33, 0x00, 0x7A, 0xFF)))
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .vertical_alignment(VerticalAlignment::Stretch)
            .content(content)
            .into()
    } else {
        content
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
        .content(inner)
        .into()
}

fn floating_glass_grouped_pill(content: View, light: bool) -> View {
    let bg = if light {
        Color::argb(0x14, 0x00, 0x00, 0x00)
    } else {
        Color::argb(0xA8, 0x2A, 0x2C, 0x32)
    };
    let border = if light {
        Color::argb(0x90, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x42, 0xFF, 0xFF, 0xFF)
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
    let bg = if light {
        Color::argb(0x14, 0x00, 0x00, 0x00)
    } else {
        Color::argb(0xA8, 0x2A, 0x2C, 0x32)
    };
    let border = if active {
        Color::argb(0x66, 0x0A, 0x84, 0xFF)
    } else if light {
        Color::argb(0x90, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x42, 0xFF, 0xFF, 0xFF)
    };
    let inner: View = if active {
        Border::new()
            .margin(Thickness::uniform(2.0))
            .corner_radius(CornerRadius::uniform(14.0))
            .background(Brush::from(Color::argb(0x33, 0x00, 0x7A, 0xFF)))
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .vertical_alignment(VerticalAlignment::Stretch)
            .content(content)
            .into()
    } else {
        content
    };
    Border::new()
        .height(34.0)
        .corner_radius(CornerRadius::uniform(17.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .vertical_alignment(VerticalAlignment::Center)
        .content(inner)
        .into()
}

fn pill_divider(light: bool) -> View {
    let color = if light {
        Color::rgb(0x1D, 0x1D, 0x1F)
    } else {
        Color::rgb(0xFF, 0xFF, 0xFF)
    };
    Border::new()
        .width(1.0)
        .height(14.0)
        .opacity(0.16)
        .background(Brush::from(color))
        .vertical_alignment(VerticalAlignment::Center)
        .into()
}

fn glass_surface_alpha(tint: f64, is_light: bool, reduce_transparency: bool) -> u8 {
    if reduce_transparency {
        return 0xFF;
    }
    let t = tint.clamp(0.0, 1.0);
    // Continuous Golden Gate translucency layered over DWM Acrylic:
    // Clear (0%) lets the live desktop/wallpaper blur shine through cleanly;
    // Medium (50%) balances frost and legibility; Tinted (100%) is rich glass.
    let frac = if is_light {
        0.08 + 0.77 * t
    } else {
        0.06 + 0.79 * t
    };
    (frac * 255.0).round().clamp(14.0, 224.0) as u8
}

fn relative_luma(r: u8, g: u8, b: u8) -> f64 {
    (0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)) / 255.0
}

fn blend_chrome_tint_rgb(
    sample: (u8, u8, u8),
    base_light: bool,
    is_start_page: bool,
) -> (u8, u8, u8) {
    let luma = relative_luma(sample.0, sample.1, sample.2);
    if !base_light {
        // In Dark Appearance, allow light Start Page wallpapers (L > 0.60) to tint
        // softly with atomic light polarity, but NEVER let bright/white websites
        // (L > 0.45) wash the dark toolbar or pills white.
        if is_start_page && luma > 0.60 {
            let weight = 0.55;
            let r = (242.0 * (1.0 - weight) + f64::from(sample.0) * weight)
                .round()
                .clamp(0.0, 255.0) as u8;
            let g = (242.0 * (1.0 - weight) + f64::from(sample.1) * weight)
                .round()
                .clamp(0.0, 255.0) as u8;
            let b = (245.0 * (1.0 - weight) + f64::from(sample.2) * weight)
                .round()
                .clamp(0.0, 255.0) as u8;
            return (r, g, b);
        }
        let scale = if luma > 0.45 {
            (0.22 / luma).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let sr = f64::from(sample.0) * scale;
        let sg = f64::from(sample.1) * scale;
        let sb = f64::from(sample.2) * scale;
        let weight = 0.22;
        let r = (28.0 * (1.0 - weight) + sr * weight)
            .round()
            .clamp(0.0, 255.0) as u8;
        let g = (28.0 * (1.0 - weight) + sg * weight)
            .round()
            .clamp(0.0, 255.0) as u8;
        let b = (30.0 * (1.0 - weight) + sb * weight)
            .round()
            .clamp(0.0, 255.0) as u8;
        return (r, g, b);
    }

    // In Light Mode, softly refract dark sites (e.g., Netflix) and saturated
    // wallpapers onto the chrome instead of washing to flat grey.
    let weight = if luma < 0.28 {
        0.52
    } else if is_start_page {
        0.58
    } else {
        0.42
    };
    let r = (248.0 * (1.0 - weight) + f64::from(sample.0) * weight)
        .round()
        .clamp(0.0, 255.0) as u8;
    let g = (248.0 * (1.0 - weight) + f64::from(sample.1) * weight)
        .round()
        .clamp(0.0, 255.0) as u8;
    let b = (250.0 * (1.0 - weight) + f64::from(sample.2) * weight)
        .round()
        .clamp(0.0, 255.0) as u8;
    (r, g, b)
}
