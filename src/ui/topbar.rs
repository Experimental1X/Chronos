//! Unified and Compact macOS Tahoe "Liquid Glass" Safari top bar.
//!
//! Renders either the 52 DIP Separate top bar above a floating TabStrip or the
//! 58 DIP Compact Liquid Glass strip with integrated tab pills beside the URL bar.

use windows_reactor::{
    AcceleratorKey, AcceleratorModifiers, Border, Brush, Button, ButtonStyle, Callback,
    ChildrenControl, Color, Component, ContentControl, CornerRadius, ElementRef, FontIcon,
    FontWeight, Grid, GridChildExt, GridLength, HorizontalAlignment, Key, KeyAccelerator,
    KeyAccelerators, LayoutControl, Orientation, ResourceOverrides, ResourceValue, StackPanel,
    TextBlock, TextBox, TextTrimming, Thickness, VerticalAlignment, View, ViewContext,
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

/// Toolbar icon button dimensions sized to clear WinUI 3's default `ButtonPadding`
/// (11, 5, 11, 6) cleanly while keeping `FontIcon` glyphs at 14 DIPs unclipped.
const TOOLBAR_BTN_W: f64 = 40.0;
const TOOLBAR_BTN_H: f64 = 30.0;
const TOOLBAR_ICON_SIZE: f64 = 14.0;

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
    pub on_new_tab: Callback<()>,
    pub on_menu: Callback<()>,
    pub on_minimize: Callback<()>,
    pub on_maximize_restore: Callback<()>,
    pub on_close: Callback<()>,
    pub compact_tabs: Vec<CompactTabEntry>,
}

/// Builds the live, interactive Liquid Glass top bar for Separate or Compact mode.
pub fn build_interactive(model: &TopBarModel, callbacks: TopBarCallbacks) -> View {
    let mut left_items: Vec<View> = Vec::new();
    left_items.push(brand_badge(model.is_private));
    if model.toolbar.is_visible(ToolbarItemId::Sidebar) {
        left_items.push(accent_glyph_button(
            "\u{E8A0}",
            TOOLBAR_ICON_SIZE,
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.sidebar_visible,
            callbacks.on_sidebar,
        ));
    }
    left_items.push(glyph_button(
        "\u{E72B}",
        TOOLBAR_ICON_SIZE,
        TOOLBAR_BTN_W,
        TOOLBAR_BTN_H,
        model.can_go_back,
        callbacks.on_back,
    ));
    left_items.push(glyph_button(
        "\u{E72A}",
        TOOLBAR_ICON_SIZE,
        TOOLBAR_BTN_W,
        TOOLBAR_BTN_H,
        model.can_go_forward,
        callbacks.on_forward,
    ));
    left_items.push(glyph_button(
        if model.is_loading {
            "\u{E711}"
        } else {
            "\u{E72C}"
        },
        TOOLBAR_ICON_SIZE,
        TOOLBAR_BTN_W,
        TOOLBAR_BTN_H,
        true,
        callbacks.on_reload,
    ));

    if model.toolbar.is_visible(ToolbarItemId::PrivacyShield) {
        left_items.push(privacy_shield_button(
            model.blocked_site_count,
            model.active_popover == PopoverKind::PrivacyReport,
            callbacks.on_privacy_shield,
        ));
    }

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
        callbacks.on_address_changed,
        callbacks.on_submit,
    );

    let center_region: View = if model.tab_bar_mode == TabBarMode::Compact {
        build_compact_strip(address_pill, callbacks.compact_tabs, callbacks.on_new_tab)
    } else {
        Border::new()
            .margin(Thickness::new(10.0, 0.0, 10.0, 0.0))
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(1)
            .content(address_pill)
            .into()
    };

    let mut right_items: Vec<View> = Vec::new();
    if model.toolbar.is_visible(ToolbarItemId::SplitView) {
        right_items.push(accent_glyph_button(
            "\u{E89A}",
            TOOLBAR_ICON_SIZE,
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.split_active,
            callbacks.on_split_view,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::ReaderMode) {
        right_items.push(accent_glyph_button(
            "\u{E736}",
            TOOLBAR_ICON_SIZE,
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.reader_active,
            callbacks.on_reader_mode,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::Pip) {
        right_items.push(accent_glyph_button(
            "\u{E8A7}",
            TOOLBAR_ICON_SIZE,
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.pip_active,
            callbacks.on_pip,
        ));
    }
    if model.toolbar.is_visible(ToolbarItemId::PasswordVault) {
        right_items.push(accent_glyph_button(
            if model.vault_unlocked {
                "\u{E785}"
            } else {
                "\u{E72E}"
            },
            TOOLBAR_ICON_SIZE,
            TOOLBAR_BTN_W,
            TOOLBAR_BTN_H,
            true,
            model.vault_unlocked || model.active_popover == PopoverKind::VaultQuick,
            callbacks.on_vault,
        ));
    }
    right_items.push(accent_glyph_button(
        if model.active_popover == PopoverKind::ActionsAndCustomize {
            "\u{E711}"
        } else {
            "\u{E712}"
        },
        TOOLBAR_ICON_SIZE,
        TOOLBAR_BTN_W,
        TOOLBAR_BTN_H,
        true,
        model.active_popover == PopoverKind::ActionsAndCustomize,
        callbacks.on_menu,
    ));

    let divider: View = Border::new()
        .width(1.0)
        .height(18.0)
        .margin(Thickness::new(4.0, 0.0, 4.0, 0.0))
        .background(Brush::from(Color::argb(0x28, 0xFF, 0xFF, 0xFF)))
        .vertical_alignment(VerticalAlignment::Center)
        .into();
    right_items.push(divider);
    right_items.push(caption_glyph_button(
        "\u{E921}",
        false,
        callbacks.on_minimize,
    ));
    right_items.push(caption_glyph_button(
        if model.is_maximized {
            "\u{E923}"
        } else {
            "\u{E922}"
        },
        false,
        callbacks.on_maximize_restore,
    ));
    right_items.push(caption_glyph_button("\u{E8BB}", true, callbacks.on_close));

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
    let bar_bg = if model.is_private {
        Brush::from(Color::argb(0x46, 0x26, 0x1B, 0x3A))
    } else {
        Brush::from(Color::argb(0x10, 0xFF, 0xFF, 0xFF))
    };
    let bar_border = if model.is_private {
        Brush::from(Color::argb(0x44, 0x9E, 0x7A, 0xFF))
    } else {
        Brush::from(Color::argb(0x22, 0xFF, 0xFF, 0xFF))
    };

    let bar_grid = Grid::new()
        .height(bar_height)
        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
        .children((left_controls, center_region, right_controls));

    Border::new()
        .height(bar_height)
        .background(bar_bg)
        .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
        .border_brush(bar_border)
        .grid_row(0)
        .content(bar_grid)
        .into()
}

fn build_address_pill(
    model: &TopBarModel,
    address_ref: &ElementRef<TextBox>,
    on_address_changed: Callback<String>,
    on_submit: Callback<()>,
) -> View {
    let glyph = if model.security_glyph.is_empty() {
        "\u{E72E}"
    } else {
        model.security_glyph.as_str()
    };

    let placeholder = if model.is_private {
        "Private Browsing — Search or enter website"
    } else {
        "Search or enter website name"
    };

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

    let go_button = compact_button(38.0, 28.0, true, on_submit.clone())
        .grid_column(2)
        .content(sized_icon("\u{E72A}", 12.0, 14.0));

    let leading: View = if model.is_private {
        StackPanel::new()
            .orientation(Orientation::Horizontal)
            .spacing(6.0)
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(0)
            .children((
                FontIcon::new().glyph(glyph).font_size(13.0),
                Border::new()
                    .corner_radius(CornerRadius::uniform(6.0))
                    .background(Brush::from(Color::argb(0x66, 0x8E, 0x62, 0xFF)))
                    .padding(Thickness::new(6.0, 1.0, 6.0, 1.0))
                    .content(
                        TextBlock::new()
                            .text("Private")
                            .font_size(10.0)
                            .font_weight(FontWeight::SEMI_BOLD),
                    ),
            ))
            .into()
    } else {
        FontIcon::new()
            .glyph(glyph)
            .font_size(13.0)
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(0)
            .into()
    };

    let address_grid = Grid::new()
        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
        .column_spacing(6.0)
        .key_accelerators(KeyAccelerators::new([KeyAccelerator::new(
            AcceleratorKey::Enter,
            AcceleratorModifiers::None,
            on_submit,
        )]))
        .children((leading, address_input, go_button));

    let pill_bg = if model.is_private {
        Color::argb(0x2E, 0x5E, 0x45, 0x90)
    } else {
        Color::argb(0x1E, 0xFF, 0xFF, 0xFF)
    };
    let pill_border = if model.is_private {
        Color::argb(0x5A, 0xA8, 0x82, 0xFF)
    } else {
        Color::argb(0x30, 0xFF, 0xFF, 0xFF)
    };

    Border::new()
        .height(34.0)
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(pill_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(pill_border))
        .padding(Thickness::new(12.0, 0.0, 2.0, 0.0))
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
            children.push((Key::from(format!("active-{}", tab.id)), active_pill.clone()));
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
            FontIcon::new()
                .glyph(if tab.is_loading {
                    "\u{E72C}"
                } else {
                    "\u{E774}"
                })
                .font_size(12.0)
                .into()
        };

        let label = TextBlock::new()
            .text(tab.title)
            .font_size(11.0)
            .max_lines(1)
            .text_trimming(TextTrimming::CharacterEllipsis)
            .vertical_alignment(VerticalAlignment::Center);

        let select_btn = compact_button(96.0, 28.0, true, tab.on_select)
            .horizontal_content_alignment(HorizontalAlignment::Left)
            .content(
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(5.0)
                    .margin(Thickness::new(2.0, 0.0, 2.0, 0.0))
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((dot_view, label)),
            );

        let close_btn = compact_button(36.0, 26.0, true, tab.on_close)
            .content(sized_icon("\u{E711}", 10.0, 12.0));

        let pill = Border::new()
            .height(32.0)
            .corner_radius(CornerRadius::uniform(10.0))
            .background(Brush::from(Color::argb(0x16, 0xFF, 0xFF, 0xFF)))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(Color::argb(0x26, 0xFF, 0xFF, 0xFF)))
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

    let add_btn = glyph_button("\u{E710}", 13.0, 38.0, 28.0, true, on_new_tab);
    children.push((Key::from("compact-add"), add_btn));

    StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(6.0)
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
                sized_icon("\u{EA18}", TOOLBAR_ICON_SIZE, 16.0),
                TextBlock::new()
                    .text(blocked.to_string())
                    .font_size(11.0)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .vertical_alignment(VerticalAlignment::Center),
            ))
            .into()
    } else {
        sized_icon("\u{EA18}", TOOLBAR_ICON_SIZE, 16.0).into()
    };

    let width = if blocked > 0 { 60.0 } else { TOOLBAR_BTN_W };
    let btn: View = compact_button(width, TOOLBAR_BTN_H, true, on_click)
        .content(inner)
        .into();
    wrap_active_tint(btn, active)
}

fn brand_badge(is_private: bool) -> View {
    let bg = if is_private {
        Color::argb(0x36, 0x8E, 0x62, 0xFF)
    } else {
        Color::argb(0x18, 0xFF, 0xFF, 0xFF)
    };
    let border = if is_private {
        Color::argb(0x66, 0xB8, 0x96, 0xFF)
    } else {
        Color::argb(0x28, 0xFF, 0xFF, 0xFF)
    };
    Border::new()
        .height(26.0)
        .corner_radius(CornerRadius::uniform(8.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .padding(Thickness::new(8.0, 0.0, 8.0, 0.0))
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

fn sized_icon(glyph: &str, font_size: f64, box_size: f64) -> FontIcon {
    FontIcon::new()
        .glyph(glyph)
        .font_size(font_size)
        .width(box_size)
        .height(box_size)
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

fn glyph_button(
    glyph: &str,
    font_size: f64,
    width: f64,
    height: f64,
    enabled: bool,
    on_click: Callback<()>,
) -> View {
    compact_button(width, height, enabled, on_click)
        .content(sized_icon(glyph, font_size, 16.0))
        .into()
}

fn accent_glyph_button(
    glyph: &str,
    font_size: f64,
    width: f64,
    height: f64,
    enabled: bool,
    active: bool,
    on_click: Callback<()>,
) -> View {
    let view: View = compact_button(width, height, enabled, on_click)
        .content(sized_icon(glyph, font_size, 16.0))
        .into();
    wrap_active_tint(view, active)
}

fn caption_glyph_button(glyph: &str, is_close: bool, on_click: Callback<()>) -> View {
    let btn: View = compact_button(40.0, TOOLBAR_BTN_H, true, on_click)
        .content(sized_icon(glyph, 12.0, 14.0))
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
