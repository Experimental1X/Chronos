//! Unified and Compact macOS Tahoe "Liquid Glass" top bar.
//!
//! Renders either the 48 DIP Compact single-row Liquid Glass bar (default,
//! merging the floating capsule address bar and floating tab pills on one row)
//! or the 48 DIP Separate top bar above the 38 DIP floating TabStrip.

use windows_reactor::{
    AcceleratorKey, AcceleratorModifiers, Border, Brush, Button, ButtonStyle, Callback,
    ChildrenControl, Color, Component, ContentControl, CornerRadius, ElementRef, FontWeight, Grid,
    GridChildExt, GridLength, HorizontalAlignment, Key, KeyAccelerator, KeyAccelerators,
    LayoutControl, Orientation, PathIcon, ResourceOverrides, ResourceValue, StackPanel, TextBlock,
    TextBox, TextTrimming, Thickness, VerticalAlignment, View, ViewContext,
};

use crate::tabs::{TabBarMode, TabId, ToolbarConfig, ToolbarItemId};
use crate::ui::popovers::PopoverKind;
use crate::ui::{Actions, render, xaml_loader};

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
const TOOLBAR_BTN_W: f64 = 40.0;
const TOOLBAR_BTN_H: f64 = 30.0;

// Crisp 16x16 vector icon paths (authored inside 0..16 x 0..16).
const ICON_SIDEBAR: &str =
    "M 2,3 H 14 V 13 H 2 Z M 3.4,4.4 V 11.6 H 6.2 V 4.4 Z M 7.6,4.4 V 11.6 H 12.6 V 4.4 Z";
const ICON_BACK: &str = "M 10.2,3.2 L 5.4,8 L 10.2,12.8 L 9.1,13.9 L 3.2,8 L 9.1,2.1 Z";
const ICON_FORWARD: &str = "M 5.8,3.2 L 10.6,8 L 5.8,12.8 L 6.9,13.9 L 12.8,8 L 6.9,2.1 Z";
const ICON_RELOAD: &str =
    "M 12.8,8 A 4.8,4.8 0 1 1 11.2,4.4 L 9.5,4.4 V 5.8 H 13.6 V 1.7 H 12.2 V 3.3 A 6.2,6.2 0 1 0 14.2,8 Z";
const ICON_CLOSE: &str =
    "M 3.9,2.8 L 8,6.9 L 12.1,2.8 L 13.2,3.9 L 9.1,8 L 13.2,12.1 L 12.1,13.2 L 8,9.1 L 3.9,13.2 L 2.8,12.1 L 6.9,8 L 2.8,3.9 Z";
const ICON_SMALL_CLOSE: &str =
    "M 4.6,3.8 L 7.5,6.7 L 10.4,3.8 L 11.2,4.6 L 8.3,7.5 L 11.2,10.4 L 10.4,11.2 L 7.5,8.3 L 4.6,11.2 L 3.8,10.4 L 6.7,7.5 L 3.8,4.6 Z";
const ICON_PLUS: &str =
    "M 7.3,2.5 H 8.7 V 7.3 H 13.5 V 8.7 H 8.7 V 13.5 H 7.3 V 8.7 H 2.5 V 7.3 H 7.3 Z";
const ICON_SHIELD: &str =
    "M 8,1.6 L 13.4,3.8 V 7.8 C 13.4,11.2 11.1,13.7 8,14.6 C 4.9,13.7 2.6,11.2 2.6,7.8 V 3.8 Z M 8,3.1 L 4,4.7 V 7.8 C 4,10.4 5.7,12.4 8,13.2 C 10.3,12.4 12,10.4 12,7.8 V 4.7 Z";
const ICON_LOCK: &str =
    "M 5,6.8 V 5.2 A 3,3 0 0 1 11,5.2 V 6.8 H 12.2 A 1.2,1.2 0 0 1 13.4,8 V 12.8 A 1.2,1.2 0 0 1 12.2,14 H 3.8 A 1.2,1.2 0 0 1 2.6,12.8 V 8 A 1.2,1.2 0 0 1 3.8,6.8 Z M 6.4,5.2 V 6.8 H 9.6 V 5.2 A 1.6,1.6 0 0 0 6.4,5.2 Z M 4,8.2 V 12.6 H 12 V 8.2 Z";
const ICON_UNLOCK: &str =
    "M 5,6.8 V 5.2 A 3,3 0 0 1 10.8,4.1 L 9.5,4.6 A 1.6,1.6 0 0 0 6.4,5.2 V 6.8 H 12.2 A 1.2,1.2 0 0 1 13.4,8 V 12.8 A 1.2,1.2 0 0 1 12.2,14 H 3.8 A 1.2,1.2 0 0 1 2.6,12.8 V 8 A 1.2,1.2 0 0 1 3.8,6.8 Z M 4,8.2 V 12.6 H 12 V 8.2 Z";
const ICON_SPLIT: &str =
    "M 2,3 H 14 V 13 H 2 Z M 3.4,4.4 V 11.6 H 7.3 V 4.4 Z M 8.7,4.4 V 11.6 H 12.6 V 4.4 Z";
const ICON_READER: &str =
    "M 2.5,3.5 H 13.5 V 4.9 H 2.5 Z M 2.5,6.5 H 13.5 V 7.9 H 2.5 Z M 2.5,9.5 H 10.5 V 10.9 H 2.5 Z M 2.5,12.2 H 8.5 V 13.6 H 2.5 Z";
const ICON_PIP: &str =
    "M 2,3 H 14 V 13 H 2 Z M 3.4,4.4 V 11.6 H 12.6 V 4.4 Z M 7.6,7.6 H 11.6 V 10.6 H 7.6 Z";
const ICON_TAB_MODE: &str =
    "M 2,3 H 14 V 6.2 H 2 Z M 2,7.8 H 14 V 13 H 2 Z M 3.4,9.2 V 11.6 H 12.6 V 9.2 Z";
const ICON_MORE: &str =
    "M 3.5,8 A 1.3,1.3 0 1 1 6.1,8 A 1.3,1.3 0 1 1 3.5,8 Z M 6.7,8 A 1.3,1.3 0 1 1 9.3,8 A 1.3,1.3 0 1 1 6.7,8 Z M 9.9,8 A 1.3,1.3 0 1 1 12.5,8 A 1.3,1.3 0 1 1 9.9,8 Z";
const ICON_GLOBE: &str =
    "M 8,2 A 6,6 0 1 0 8,14 A 6,6 0 1 0 8,2 Z M 8,3.3 C 9.3,3.3 10.4,5.3 10.5,7.3 H 5.5 C 5.6,5.3 6.7,3.3 8,3.3 Z M 5.5,8.7 H 10.5 C 10.4,10.7 9.3,12.7 8,12.7 C 6.7,12.7 5.6,10.7 5.5,8.7 Z";
const ICON_MINIMIZE: &str = "M 3,7.4 H 13 V 8.6 H 3 Z";
const ICON_MAXIMIZE: &str = "M 3,3 H 13 V 13 H 3 Z M 4.3,4.3 V 11.7 H 11.7 V 4.3 Z";
const ICON_RESTORE: &str =
    "M 5,2.5 H 13.5 V 11 H 12.2 V 3.8 H 5 Z M 2.5,5 H 11 V 13.5 H 2.5 Z M 3.8,6.3 V 12.2 H 9.7 V 6.3 Z";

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
    pub toolbar: ToolbarConfig,
    pub blocked_site_count: u64,
    pub split_active: bool,
    pub reader_active: bool,
    pub pip_active: bool,
    pub vault_unlocked: bool,
    pub is_maximized: bool,
    pub active_popover: PopoverKind,
}

/// Interactive callbacks bound into the Chronos Navi toolbar.
pub struct TopBarCallbacks {
    pub address_ref: ElementRef<TextBox>,
    pub on_sidebar: Callback<()>,
    pub on_back: Callback<()>,
    pub on_forward: Callback<()>,
    pub on_reload: Callback<()>,
    pub on_privacy_shield: Callback<()>,
    pub on_address_changed: Callback<String>,
    pub on_submit: Callback<()>,
    pub on_split_view: Callback<()>,
    pub on_reader_mode: Callback<()>,
    pub on_pip: Callback<()>,
    pub on_vault: Callback<()>,
    pub on_toggle_tab_mode: Callback<()>,
    pub on_new_tab: Callback<()>,
    pub on_menu: Callback<()>,
    pub on_minimize: Callback<()>,
    pub on_maximize_restore: Callback<()>,
    pub on_close: Callback<()>,
    pub compact_tabs: Vec<CompactTabEntry>,
}

/// Builds the live, interactive Liquid Glass top bar for Compact or Separate mode.
pub fn build_interactive(model: &TopBarModel, callbacks: TopBarCallbacks) -> View {
    let mut left_items: Vec<View> = Vec::new();
    left_items.push(brand_badge(model.is_private));
    if model.toolbar.is_visible(ToolbarItemId::Sidebar) {
        left_items.push(accent_path_button(
            ICON_SIDEBAR,
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.sidebar_visible,
            callbacks.on_sidebar,
        ));
    }
    left_items.push(path_button(
        ICON_BACK,
        TOOLBAR_BTN_W,
        TOOLBAR_BTN_H,
        model.can_go_back,
        callbacks.on_back,
    ));
    left_items.push(path_button(
        ICON_FORWARD,
        TOOLBAR_BTN_W,
        TOOLBAR_BTN_H,
        model.can_go_forward,
        callbacks.on_forward,
    ));

    let keyed_left: Vec<(Key, View)> = left_items
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    let left_controls = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(2.0)
        .margin(Thickness::new(10.0, 0.0, 4.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(0)
        .keyed_children(keyed_left);

    let address_pill = build_address_pill(
        model,
        &callbacks.address_ref,
        callbacks.on_privacy_shield,
        callbacks.on_address_changed,
        callbacks.on_submit,
        callbacks.on_reload,
    );

    let center_region: View = if model.tab_bar_mode == TabBarMode::Compact {
        build_compact_strip(address_pill, callbacks.compact_tabs, callbacks.on_new_tab)
    } else {
        Border::new()
            .margin(Thickness::new(10.0, 4.0, 10.0, 4.0))
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(1)
            .content(address_pill)
            .into()
    };

    let mut right_items: Vec<View> = Vec::new();
    if model.toolbar.is_visible(ToolbarItemId::SplitView) {
        right_items.push(accent_path_button(
            ICON_SPLIT,
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.split_active,
            callbacks.on_split_view,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::ReaderMode) {
        right_items.push(accent_path_button(
            ICON_READER,
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.reader_active,
            callbacks.on_reader_mode,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::Pip) {
        right_items.push(accent_path_button(
            ICON_PIP,
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.pip_active,
            callbacks.on_pip,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::PasswordVault) {
        right_items.push(accent_path_button(
            if model.vault_unlocked {
                ICON_UNLOCK
            } else {
                ICON_LOCK
            },
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.vault_unlocked || model.active_popover == PopoverKind::VaultQuick,
            callbacks.on_vault,
        ));
    }
    right_items.push(accent_path_button(
        ICON_TAB_MODE,
        TOOLBAR_BTN_W,
        TOOLBAR_BTN_H,
        true,
        model.tab_bar_mode != TabBarMode::Compact,
        callbacks.on_toggle_tab_mode,
    ));
    right_items.push(accent_path_button(
        if model.active_popover == PopoverKind::ActionsAndCustomize {
            ICON_CLOSE
        } else {
            ICON_MORE
        },
        TOOLBAR_BTN_W,
        TOOLBAR_BTN_H,
        true,
        model.active_popover == PopoverKind::ActionsAndCustomize,
        callbacks.on_menu,
    ));

    let divider: View = Border::new()
        .width(1.0)
        .height(16.0)
        .margin(Thickness::new(4.0, 0.0, 4.0, 0.0))
        .background(Brush::from(Color::argb(0x28, 0xFF, 0xFF, 0xFF)))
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
        .spacing(2.0)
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
    } else {
        Brush::from(Color::argb(alpha, 0x1C, 0x1E, 0x24))
    };

    let bar_grid = Grid::new()
        .height(bar_height)
        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
        .children((left_controls, center_region, right_controls));

    Border::new()
        .height(bar_height)
        .background(bar_bg)
        .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
        .border_brush(Brush::from(Color::argb(0x2E, 0xFF, 0xFF, 0xFF)))
        .grid_row(0)
        .grid_column(1)
        .content(bar_grid)
        .into()
}

fn build_address_pill(
    model: &TopBarModel,
    address_ref: &ElementRef<TextBox>,
    on_privacy_shield: Callback<()>,
    on_address_changed: Callback<String>,
    on_submit: Callback<()>,
    on_reload: Callback<()>,
) -> View {
    let placeholder = if model.is_private {
        "Private Browsing — Search or enter website"
    } else {
        "Search or enter website name"
    };

    let mut leading_items: Vec<(Key, View)> = Vec::new();
    if model.toolbar.is_visible(ToolbarItemId::PrivacyShield) {
        leading_items.push((
            Key::from("shield"),
            privacy_shield_button(
                model.blocked_site_count,
                model.active_popover == PopoverKind::PrivacyReport,
                on_privacy_shield,
            ),
        ));
    }
    leading_items.push((Key::from("lock"), vector_icon(ICON_LOCK).into()));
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

    let address_input = TextBox::new()
        .element_ref(address_ref)
        .text(model.url.clone())
        .placeholder_text(placeholder)
        .background(Brush::from(Color::argb(0, 0, 0, 0)))
        .border_thickness(Thickness::uniform(0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .on_text_changed(on_address_changed)
        .grid_column(1);

    let reload_button = compact_button(38.0, 28.0, true, on_reload)
        .grid_column(2)
        .content(vector_icon(if model.is_loading {
            ICON_CLOSE
        } else {
            ICON_RELOAD
        }));

    let address_grid = Grid::new()
        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
        .column_spacing(4.0)
        .key_accelerators(KeyAccelerators::new([KeyAccelerator::new(
            AcceleratorKey::Enter,
            AcceleratorModifiers::None,
            on_submit,
        )]))
        .children((leading, address_input, reload_button));

    let pill_bg = if model.is_private {
        Color::argb(0x34, 0x5E, 0x45, 0x90)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };
    let pill_border = if model.is_private {
        Color::argb(0x66, 0xA8, 0x82, 0xFF)
    } else {
        Color::argb(0x2E, 0xFF, 0xFF, 0xFF)
    };

    Border::new()
        .height(32.0)
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(pill_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(pill_border))
        .padding(Thickness::new(4.0, 0.0, 2.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .content(address_grid)
        .into()
}

fn build_compact_strip(
    active_pill: View,
    tabs: Vec<CompactTabEntry>,
    on_new_tab: Callback<()>,
) -> View {
    let mut children: Vec<(Key, View)> = Vec::new();
    for tab in tabs {
        if tab.is_active {
            let active_wrap: View = Border::new()
                .min_width(240.0)
                .margin(Thickness::new(2.0, 4.0, 2.0, 4.0))
                .vertical_alignment(VerticalAlignment::Center)
                .content(active_pill.clone())
                .into();
            children.push((Key::from(format!("active-{}", tab.id)), active_wrap));
            continue;
        }
        let dot_view: View = if let Some((r, g, b)) = tab.group_rgb {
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

        let label = TextBlock::new()
            .text(tab.title)
            .font_size(11.5)
            .max_lines(1)
            .text_trimming(TextTrimming::CharacterEllipsis)
            .vertical_alignment(VerticalAlignment::Center);

        let select_btn = compact_button(108.0, 28.0, true, tab.on_select)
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

        let pill = Border::new()
            .height(32.0)
            .corner_radius(CornerRadius::uniform(8.0))
            .background(Brush::from(Color::argb(0x1C, 0xFF, 0xFF, 0xFF)))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(Color::argb(0x2C, 0xFF, 0xFF, 0xFF)))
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

    let add_btn = path_button(ICON_PLUS, 38.0, 28.0, true, on_new_tab);
    children.push((Key::from("compact-add"), add_btn));

    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(4.0)
        .margin(Thickness::new(6.0, 0.0, 6.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(1)
        .keyed_children(children)
        .into()
}

fn privacy_shield_button(blocked: u64, active: bool, on_click: Callback<()>) -> View {
    let inner: View = if blocked > 0 {
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(4.0)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                vector_icon(ICON_SHIELD),
                TextBlock::new()
                    .text(blocked.to_string())
                    .font_size(11.0)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .vertical_alignment(VerticalAlignment::Center),
            ))
            .into()
    } else {
        vector_icon(ICON_SHIELD).into()
    };

    let width = if blocked > 0 { 60.0 } else { 38.0 };
    let btn: View = compact_button(width, 28.0, true, on_click)
        .content(inner)
        .into();
    wrap_active_tint(btn, active)
}

fn brand_badge(is_private: bool) -> View {
    let bg = if is_private {
        Color::argb(0x36, 0x8E, 0x62, 0xFF)
    } else {
        Color::argb(0x1C, 0xFF, 0xFF, 0xFF)
    };
    let border = if is_private {
        Color::argb(0x66, 0xB8, 0x96, 0xFF)
    } else {
        Color::argb(0x30, 0xFF, 0xFF, 0xFF)
    };
    Border::new()
        .height(26.0)
        .corner_radius(CornerRadius::uniform(8.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .padding(Thickness::new(9.0, 0.0, 9.0, 0.0))
        .margin(Thickness::new(0.0, 0.0, 4.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            TextBlock::new()
                .text("Chronos Navi")
                .font_size(11.5)
                .font_weight(FontWeight::SEMI_BOLD)
                .vertical_alignment(VerticalAlignment::Center),
        )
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

fn path_button(
    data: &str,
    width: f64,
    height: f64,
    enabled: bool,
    on_click: Callback<()>,
) -> View {
    compact_button(width, height, enabled, on_click)
        .content(vector_icon(data))
        .into()
}

fn accent_path_button(
    data: &str,
    width: f64,
    height: f64,
    enabled: bool,
    active: bool,
    on_click: Callback<()>,
) -> View {
    let view: View = compact_button(width, height, enabled, on_click)
        .content(vector_icon(data))
        .into();
    wrap_active_tint(view, active)
}

fn caption_path_button(data: &str, is_close: bool, on_click: Callback<()>) -> View {
    let btn: View = compact_button(40.0, TOOLBAR_BTN_H, true, on_click)
        .content(vector_icon(data))
        .into();
    if !is_close {
        return btn;
    }
    Border::new()
        .corner_radius(CornerRadius::uniform(8.0))
        .background(Brush::from(Color::argb(0x22, 0xE8, 0x11, 0x23)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x44, 0xE8, 0x11, 0x23)))
        .vertical_alignment(VerticalAlignment::Center)
        .content(btn)
        .into()
}

fn wrap_active_tint(child: View, active: bool) -> View {
    if !active {
        return child;
    }
    Border::new()
        .corner_radius(CornerRadius::uniform(8.0))
        .background(Brush::from(Color::argb(0x30, 0x0A, 0x84, 0xFF)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x66, 0x5A, 0xAD, 0xFF)))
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
