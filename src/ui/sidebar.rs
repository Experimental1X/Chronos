//! Translucent macOS Tahoe Safari sidebar hosting Tab Groups, Favorites,
//! Private Window launcher, and live Vault / Privacy summary.

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, Callback, ChildrenControl, Color, ContentControl,
    CornerRadius, FontWeight, HorizontalAlignment, Key, LayoutControl, Orientation,
    ResourceOverrides, ResourceValue, ScrollBarVisibility, ScrollViewer, StackPanel, TextBlock,
    TextTrimming, Thickness, VerticalAlignment, View,
};

use crate::tabs::{GroupId, TabId};

pub const SIDEBAR_WIDTH_DIPS: f64 = 240.0;

#[derive(Debug, Clone)]
pub struct SidebarTabEntry {
    pub id: TabId,
    pub title: String,
    pub is_active: bool,
    pub group_name: Option<String>,
    pub group_rgb: Option<(u8, u8, u8)>,
    pub on_select: Callback<()>,
}

#[derive(Debug, Clone)]
pub struct SidebarFavorite {
    pub title: &'static str,
    pub url: &'static str,
    pub on_open: Callback<()>,
}

#[derive(Debug, Clone)]
pub struct SidebarGroupSummary {
    pub id: GroupId,
    pub name: String,
    pub rgb: (u8, u8, u8),
    pub collapsed: bool,
    pub on_toggle: Callback<()>,
}

pub struct SidebarModel {
    pub visible: bool,
    pub is_private: bool,
    pub vault_unlocked: bool,
    pub total_blocked: u64,
    pub tabs: Vec<SidebarTabEntry>,
    pub groups: Vec<SidebarGroupSummary>,
    pub favorites: Vec<SidebarFavorite>,
    pub on_new_private_window: Callback<()>,
    pub on_create_group: Callback<()>,
    pub on_open_settings: Callback<()>,
}

/// Renders the 240 DIP Tahoe Liquid Glass sidebar docked at column 0 beside CEF.
pub fn build(model: SidebarModel) -> View {
    if !model.visible {
        return View::empty();
    }

    let mut rows: Vec<View> = vec![
        TextBlock::new()
            .text(if model.is_private {
                "Chronos Navi Private"
            } else {
                "Chronos Navi"
            })
            .font_size(14.0)
            .font_weight(FontWeight::SEMI_BOLD)
            .into(),
        sidebar_action_button("New Private Window", model.on_new_private_window),
        sidebar_action_button("Save Tab to Group", model.on_create_group),
        section_header("Open Tabs"),
    ];

    for tab in model.tabs {
        let label = if tab.title.trim().is_empty() {
            "Start Page".to_owned()
        } else {
            tab.title
        };
        let bg = if tab.is_active {
            Color::argb(0x2C, 0x0A, 0x84, 0xFF)
        } else {
            Color::argb(0x0A, 0xFF, 0xFF, 0xFF)
        };
        let dot: View = if let Some((r, g, b)) = tab.group_rgb {
            Border::new()
                .width(7.0)
                .height(7.0)
                .corner_radius(CornerRadius::uniform(4.0))
                .background(Brush::from(Color::rgb(r, g, b)))
                .vertical_alignment(VerticalAlignment::Center)
                .into()
        } else {
            TextBlock::new().text("•").font_size(12.0).into()
        };

        let btn = Button::new()
            .height(28.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Left)
            .style(ButtonStyle::Subtle)
            .resource_overrides(zero_padding())
            .on_click(tab.on_select)
            .content(
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(6.0)
                    .margin(Thickness::new(8.0, 0.0, 8.0, 0.0))
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((
                        dot,
                        TextBlock::new()
                            .text(label)
                            .font_size(12.0)
                            .max_lines(1)
                            .text_trimming(TextTrimming::CharacterEllipsis),
                    )),
            );

        rows.push(
            Border::new()
                .corner_radius(CornerRadius::uniform(7.0))
                .background(Brush::from(bg))
                .content(btn)
                .into(),
        );
    }

    if !model.groups.is_empty() {
        rows.push(section_header("Tab Groups"));
        for group in model.groups {
            let (r, g, b) = group.rgb;
            let arrow = if group.collapsed { "▸" } else { "▾" };
            rows.push(
                sidebar_item_with_dot(
                    &format!("{arrow} {}", group.name),
                    Color::rgb(r, g, b),
                    group.on_toggle,
                ),
            );
        }
    }

    rows.push(section_header("Favorites"));
    for fav in model.favorites {
        rows.push(sidebar_action_button(fav.title, fav.on_open));
    }

    rows.push(section_header("Privacy & Vault"));
    rows.push(
        TextBlock::new()
            .text(format!(
                "Trackers blocked: {}\nVault: {}",
                model.total_blocked,
                if model.vault_unlocked {
                    "Unlocked"
                } else {
                    "Locked"
                }
            ))
            .font_size(11.0)
            .foreground(Brush::from(Color::argb(0xBB, 0xFF, 0xFF, 0xFF)))
            .into(),
    );
    rows.push(sidebar_action_button("Settings... (Ctrl+,)", model.on_open_settings));

    let keyed: Vec<(Key, View)> = rows
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();

    let scroll = ScrollViewer::new()
        .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .content(StackPanel::new().spacing(6.0).keyed_children(keyed));

    Border::new()
        .width(SIDEBAR_WIDTH_DIPS)
        .horizontal_alignment(HorizontalAlignment::Left)
        .vertical_alignment(VerticalAlignment::Stretch)
        .background(Brush::from(Color::argb(0xCC, 0x1E, 0x1E, 0x24)))
        .border_thickness(Thickness::new(0.0, 0.0, 1.0, 0.0))
        .border_brush(Brush::from(Color::argb(0x28, 0xFF, 0xFF, 0xFF)))
        .padding(Thickness::new(12.0, 12.0, 12.0, 12.0))
        .grid_column(0)
        .content(scroll)
        .into()
}

fn section_header(text: &str) -> View {
    TextBlock::new()
        .text(text)
        .font_size(11.0)
        .font_weight(FontWeight::SEMI_BOLD)
        .foreground(Brush::from(Color::argb(0x99, 0xFF, 0xFF, 0xFF)))
        .margin(Thickness::new(0.0, 8.0, 0.0, 2.0))
        .into()
}

fn sidebar_action_button(label: &str, on_click: Callback<()>) -> View {
    Button::new()
        .height(28.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .style(ButtonStyle::Subtle)
        .on_click(on_click)
        .content(
            TextBlock::new()
                .text(label)
                .font_size(12.0)
                .margin(Thickness::new(6.0, 0.0, 6.0, 0.0)),
        )
        .into()
}

fn sidebar_item_with_dot(label: &str, color: Color, on_click: Callback<()>) -> View {
    Button::new()
        .height(26.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .style(ButtonStyle::Subtle)
        .on_click(on_click)
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(8.0)
                .margin(Thickness::new(6.0, 0.0, 6.0, 0.0))
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    Border::new()
                        .width(8.0)
                        .height(8.0)
                        .corner_radius(CornerRadius::uniform(4.0))
                        .background(Brush::from(color)),
                    TextBlock::new().text(label).font_size(12.0),
                )),
        )
        .into()
}

fn zero_padding() -> ResourceOverrides {
    ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    )
}
