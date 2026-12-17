//! Edge-to-edge macOS 27.3 Golden Gate Safari sidebar hosting Vertical Tabs,
//! Tab Groups, Bookmarks/Favorites, Reading List, and live Vault / Privacy status.

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, Callback, ChildrenControl, Color, ContentControl,
    CornerRadius, FontWeight, Grid, GridChildExt, GridLength, HorizontalAlignment, Image, Key,
    LayoutControl, Orientation, PathIcon, ResourceOverrides, ResourceValue, ScrollBarVisibility,
    ScrollViewer, StackPanel, Symbol, SymbolIcon, TextBlock, TextTrimming, Thickness,
    VerticalAlignment, View,
};

use crate::tabs::{GroupId, TabId};

pub const SIDEBAR_WIDTH_DIPS: f64 = 240.0;

const ICON_SMALL_PLUS: &str =
    "M 7.3,2.5 H 8.7 V 7.3 H 13.5 V 8.7 H 8.7 V 13.5 H 7.3 V 8.7 H 2.5 V 7.3 H 7.3 Z";
const ICON_SMALL_CLOSE: &str = "M 4.6,3.8 L 7.5,6.7 L 10.4,3.8 L 11.2,4.6 L 8.3,7.5 L 11.2,10.4 L 10.4,11.2 L 7.5,8.3 L 4.6,11.2 L 3.8,10.4 L 6.7,7.5 L 3.8,4.6 Z";
const ICON_GLOBE: &str = "M 8,2 A 6,6 0 1 0 8,14 A 6,6 0 1 0 8,2 Z M 8,3.3 C 9.3,3.3 10.4,5.3 10.5,7.3 H 5.5 C 5.6,5.3 6.7,3.3 8,3.3 Z M 5.5,8.7 H 10.5 C 10.4,10.7 9.3,12.7 8,12.7 C 6.7,12.7 5.6,10.7 5.5,8.7 Z";
const ICON_BOOKMARK: &str = "M 4,2.2 H 12 A 1,1 0 0 1 13,3.2 V 14 L 8,11.2 L 3,14 V 3.2 A 1,1 0 0 1 4,2.2 Z M 4.4,3.6 V 11.6 L 8,9.6 L 11.6,11.6 V 3.6 Z";
const ICON_HISTORY: &str = "M 8,2.2 A 5.8,5.8 0 1 0 13.8,8 A 5.8,5.8 0 0 0 8,2.2 Z M 8,3.6 A 4.4,4.4 0 1 1 3.6,8 A 4.4,4.4 0 0 1 8,3.6 Z M 7.3,4.8 H 8.7 V 7.8 L 10.8,9.1 L 10.1,10.2 L 7.3,8.5 Z";
// Safari Golden Gate `sidebar.left`: rounded rectangle with left pane containing 3 tiny horizontal lines.
const ICON_SIDEBAR_TOGGLE: &str = "M 3.2,2.4 H 12.8 A 1.8,1.8 0 0 1 14.6,4.2 V 11.8 A 1.8,1.8 0 0 1 12.8,13.6 H 3.2 A 1.8,1.8 0 0 1 1.4,11.8 V 4.2 A 1.8,1.8 0 0 1 3.2,2.4 Z M 3.2,3.6 A 0.6,0.6 0 0 0 2.6,4.2 V 11.8 A 0.6,0.6 0 0 0 3.2,12.4 H 5.6 V 3.6 Z M 6.8,3.6 V 12.4 H 12.8 A 0.6,0.6 0 0 0 13.4,11.8 V 4.2 A 0.6,0.6 0 0 0 12.8,3.6 Z M 3.3,5.1 H 5.0 V 6.0 H 3.3 Z M 3.3,7.5 H 5.0 V 8.4 H 3.3 Z M 3.3,9.9 H 5.0 V 10.8 H 3.3 Z";
// Safari Golden Gate `plus.square.on.square`: overlapping rounded squares with a `+` inside.
const ICON_TAB_GROUP: &str = "M 3.2,1.6 H 9.2 A 1.6,1.6 0 0 1 10.8,3.2 V 4.4 H 9.5 V 3.2 A 0.3,0.3 0 0 0 9.2,2.9 H 3.2 A 0.3,0.3 0 0 0 2.9,3.2 V 9.2 A 0.3,0.3 0 0 0 3.2,9.5 H 4.4 V 10.8 H 3.2 A 1.6,1.6 0 0 1 1.6,9.2 V 3.2 A 1.6,1.6 0 0 1 3.2,1.6 Z M 6.8,5.2 H 12.8 A 1.6,1.6 0 0 1 14.4,6.8 V 12.8 A 1.6,1.6 0 0 1 12.8,14.4 H 6.8 A 1.6,1.6 0 0 1 5.2,12.8 V 6.8 A 1.6,1.6 0 0 1 6.8,5.2 Z M 6.8,6.5 A 0.3,0.3 0 0 0 6.5,6.8 V 12.8 A 0.3,0.3 0 0 0 6.8,13.1 H 12.8 A 0.3,0.3 0 0 0 13.1,12.8 V 6.8 A 0.3,0.3 0 0 0 12.8,6.5 Z M 9.25,7.6 H 10.35 V 9.25 H 12.0 V 10.35 H 10.35 V 12.0 H 9.25 V 10.35 H 7.6 V 9.25 H 9.25 Z";

#[derive(Debug, Clone)]
pub struct SidebarTabEntry {
    pub id: TabId,
    pub title: String,
    pub is_active: bool,
    pub group_name: Option<String>,
    pub group_rgb: Option<(u8, u8, u8)>,
    pub favicon_path: Option<std::path::PathBuf>,
    pub on_select: Callback<()>,
    pub on_close: Callback<()>,
}

#[derive(Debug, Clone)]
pub struct SidebarFavorite {
    pub title: String,
    pub url: String,
    pub favicon_path: Option<std::path::PathBuf>,
    pub on_open: Callback<()>,
    pub on_open_new_tab: Option<Callback<()>>,
    pub on_delete: Option<Callback<()>>,
}

#[derive(Debug, Clone)]
pub struct SidebarHistoryEntry {
    pub title: String,
    pub url: String,
    pub favicon_path: Option<std::path::PathBuf>,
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
    pub anim_progress: f64,
    pub is_private: bool,
    pub is_light: bool,
    pub vertical_tabs_mode: bool,
    pub glass_tint: f64,
    pub vault_unlocked: bool,
    pub total_blocked: u64,
    pub tabs: Vec<SidebarTabEntry>,
    pub groups: Vec<SidebarGroupSummary>,
    pub favorites: Vec<SidebarFavorite>,
    pub history: Vec<SidebarHistoryEntry>,
    pub on_new_tab: Callback<()>,
    pub on_new_private_window: Callback<()>,
    pub on_create_group: Callback<()>,
    pub on_toggle_sidebar: Callback<()>,
    pub on_open_settings: Callback<()>,
}

/// Renders the 240 DIP Golden Gate edge-to-edge sidebar spanning the full
/// left window height (`grid_row(0).grid_row_span(3).grid_column(0)`).
pub fn build(model: SidebarModel) -> View {
    let anim = model.anim_progress.clamp(0.0, 1.0);
    if !model.visible && anim <= 0.01 {
        return View::empty();
    }

    let light = model.is_light && !model.is_private;
    let primary_fg = if light {
        Color::rgb(0x1D, 0x1D, 0x1F)
    } else {
        Color::rgb(0xF5, 0xF5, 0xF7)
    };
    let secondary_fg = if light {
        Color::rgb(0x6E, 0x6E, 0x73)
    } else {
        Color::argb(0xA4, 0xFF, 0xFF, 0xFF)
    };

    let header_title = if model.is_private {
        "Chronos Navi Private"
    } else {
        "Chronos Navi"
    };

    let header_actions = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(0.0)
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(1)
        .children((
            Button::new()
                .min_width(0.0)
                .min_height(0.0)
                .width(38.0)
                .height(30.0)
                .style(ButtonStyle::Subtle)
                .resource_overrides(zero_padding())
                .horizontal_content_alignment(HorizontalAlignment::Center)
                .vertical_content_alignment(VerticalAlignment::Center)
                .on_click(model.on_create_group)
                .content(vector_icon(ICON_TAB_GROUP)),
            Button::new()
                .min_width(0.0)
                .min_height(0.0)
                .width(38.0)
                .height(30.0)
                .style(ButtonStyle::Subtle)
                .resource_overrides(zero_padding())
                .horizontal_content_alignment(HorizontalAlignment::Center)
                .vertical_content_alignment(VerticalAlignment::Center)
                .on_click(model.on_toggle_sidebar)
                .content(vector_icon(ICON_SIDEBAR_TOGGLE)),
        ));

    let header_row: View = Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .margin(Thickness::new(2.0, 4.0, 0.0, 4.0))
        .children((
            TextBlock::new()
                .text(header_title)
                .font_size(14.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .foreground(Brush::from(primary_fg))
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(0),
            header_actions,
        ))
        .into();

    let mut rows: Vec<View> = vec![
        header_row,
        sidebar_action_button("New Tab", primary_fg, model.on_new_tab),
        sidebar_action_button(
            "New Private Window",
            primary_fg,
            model.on_new_private_window,
        ),
    ];

    if model.vertical_tabs_mode {
        rows.push(section_header("Vertical Tabs", secondary_fg));
        for tab in model.tabs {
            let label = if tab.title.trim().is_empty() {
                "Start Page".to_owned()
            } else {
                tab.title
            };
            let bg = if light {
                if tab.is_active {
                    Color::rgb(0xFF, 0xFF, 0xFF)
                } else {
                    Color::argb(0x66, 0xFF, 0xFF, 0xFF)
                }
            } else if tab.is_active {
                Color::argb(0x34, 0xFF, 0xFF, 0xFF)
            } else {
                Color::argb(0x0C, 0xFF, 0xFF, 0xFF)
            };
            let border = if light {
                if tab.is_active {
                    Color::rgb(0xD2, 0xD2, 0xD7)
                } else {
                    Color::argb(0x00, 0x00, 0x00, 0x00)
                }
            } else if tab.is_active {
                Color::argb(0x3A, 0xFF, 0xFF, 0xFF)
            } else {
                Color::argb(0x00, 0x00, 0x00, 0x00)
            };
            let dot: View = if let Some(path) = tab.favicon_path.as_ref()
                && let Ok(img) = Image::new().source_file(path)
            {
                img.width(14.0).height(14.0).into()
            } else if let Some((r, g, b)) = tab.group_rgb {
                Border::new()
                    .width(8.0)
                    .height(8.0)
                    .corner_radius(CornerRadius::uniform(4.0))
                    .background(Brush::from(Color::rgb(r, g, b)))
                    .vertical_alignment(VerticalAlignment::Center)
                    .into()
            } else {
                vector_icon(ICON_GLOBE).into()
            };

            let select_btn = Button::new()
                .min_width(0.0)
                .min_height(0.0)
                .height(28.0)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .horizontal_content_alignment(HorizontalAlignment::Left)
                .vertical_content_alignment(VerticalAlignment::Center)
                .style(ButtonStyle::Subtle)
                .resource_overrides(zero_padding())
                .grid_column(0)
                .on_click(tab.on_select)
                .content(
                    StackPanel::new()
                        .orientation(Orientation::Horizontal)
                        .spacing(6.0)
                        .vertical_alignment(VerticalAlignment::Center)
                        .children((
                            dot,
                            TextBlock::new()
                                .text(label)
                                .font_size(12.0)
                                .foreground(Brush::from(primary_fg))
                                .max_lines(1)
                                .text_trimming(TextTrimming::CharacterEllipsis)
                                .vertical_alignment(VerticalAlignment::Center),
                        )),
                );

            let close_btn = Button::new()
                .min_width(0.0)
                .min_height(0.0)
                .width(34.0)
                .height(26.0)
                .style(ButtonStyle::Subtle)
                .resource_overrides(zero_padding())
                .horizontal_content_alignment(HorizontalAlignment::Center)
                .vertical_content_alignment(VerticalAlignment::Center)
                .grid_column(1)
                .on_click(tab.on_close)
                .content(vector_icon(ICON_SMALL_CLOSE));

            rows.push(
                Border::new()
                    .corner_radius(CornerRadius::uniform(8.0))
                    .background(Brush::from(bg))
                    .border_thickness(Thickness::uniform(1.0))
                    .border_brush(Brush::from(border))
                    .content(
                        Grid::new()
                            .columns([GridLength::Star(1.0), GridLength::Auto])
                            .children((select_btn, close_btn)),
                    )
                    .into(),
            );
        }
    }

    if !model.groups.is_empty() {
        rows.push(section_header("Tab Groups", secondary_fg));
        for group in model.groups {
            let (r, g, b) = group.rgb;
            let arrow = if group.collapsed { "▸" } else { "▾" };
            rows.push(sidebar_item_with_dot(
                &format!("{arrow} {}", group.name),
                Color::rgb(r, g, b),
                primary_fg,
                group.on_toggle,
            ));
        }
    }

    rows.push(section_header("Bookmarks & Reading List", secondary_fg));
    for fav in model.favorites {
        rows.push(sidebar_bookmark_button(
            &fav.title,
            fav.favicon_path.as_deref(),
            primary_fg,
            fav.on_open,
            fav.on_open_new_tab,
            fav.on_delete,
        ));
    }

    rows.push(section_header("History", secondary_fg));
    if model.history.is_empty() {
        rows.push(
            TextBlock::new()
                .text("No recent history")
                .font_size(11.0)
                .foreground(Brush::from(secondary_fg))
                .margin(Thickness::new(4.0, 2.0, 0.0, 4.0))
                .into(),
        );
    } else {
        for entry in model.history {
            let label = if entry.title.trim().is_empty() {
                entry.url
            } else {
                entry.title
            };
            rows.push(sidebar_history_button(
                &label,
                entry.favicon_path.as_deref(),
                primary_fg,
                entry.on_open,
            ));
        }
    }

    rows.push(section_header("Privacy & Vault", secondary_fg));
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
            .foreground(Brush::from(secondary_fg))
            .into(),
    );

    let keyed: Vec<(Key, View)> = rows
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();

    let scroll = ScrollViewer::new()
        .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .grid_row(0)
        .content(
            Border::new()
                .padding(Thickness::new(10.0, 10.0, 10.0, 10.0))
                .content(StackPanel::new().spacing(5.0).keyed_children(keyed)),
        );

    let footer_border = if light {
        Color::rgb(0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };
    let settings_footer = Border::new()
        .border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0))
        .border_brush(Brush::from(footer_border))
        .padding(Thickness::new(10.0, 8.0, 10.0, 10.0))
        .grid_row(1)
        .content(
            Button::new()
                .height(34.0)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .horizontal_content_alignment(HorizontalAlignment::Stretch)
                .style(ButtonStyle::Subtle)
                .on_click(model.on_open_settings)
                .content(
                    Grid::new()
                        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
                        .column_spacing(8.0)
                        .vertical_alignment(VerticalAlignment::Center)
                        .children((
                            Border::new()
                                .vertical_alignment(VerticalAlignment::Center)
                                .grid_column(0)
                                .content(SymbolIcon::new().symbol(Symbol::Setting)),
                            TextBlock::new()
                                .text("Navi Settings")
                                .font_size(12.0)
                                .font_weight(FontWeight::SEMI_BOLD)
                                .foreground(Brush::from(primary_fg))
                                .vertical_alignment(VerticalAlignment::Center)
                                .grid_column(1),
                            TextBlock::new()
                                .text("Ctrl+,")
                                .font_size(11.0)
                                .foreground(Brush::from(secondary_fg))
                                .vertical_alignment(VerticalAlignment::Center)
                                .grid_column(2),
                        )),
                ),
        );

    let sidebar_layout = Grid::new()
        .rows([GridLength::Star(1.0), GridLength::Auto])
        .children((scroll, settings_footer));

    let tint = model.glass_tint.clamp(0.0, 1.0);
    // Maps 0.0 (Clear) -> 0x58, 0.75 (Golden Gate default) -> 0xE0, 1.0 (Tinted) -> 0xF4.
    let alpha = (88.0 + tint * 156.0).round().clamp(64.0, 244.0) as u8;
    let sidebar_bg = if model.is_private {
        Color::argb(alpha, 0x1E, 0x15, 0x2E)
    } else if light {
        let light_alpha = (206.0 + tint * 44.0).round().clamp(192.0, 250.0) as u8;
        Color::argb(light_alpha, 0xEC, 0xEC, 0xEF)
    } else {
        Color::argb(alpha, 0x16, 0x18, 0x1D)
    };
    let sidebar_border = if light {
        Color::rgb(0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x2E, 0xFF, 0xFF, 0xFF)
    };

    let slide_offset = -SIDEBAR_WIDTH_DIPS * (1.0 - anim);
    let sliding_panel = Border::new()
        .width(SIDEBAR_WIDTH_DIPS)
        .margin(Thickness::new(slide_offset, 0.0, 0.0, 0.0))
        .opacity((anim * 1.15).clamp(0.0, 1.0))
        .horizontal_alignment(HorizontalAlignment::Left)
        .vertical_alignment(VerticalAlignment::Stretch)
        .background(Brush::from(sidebar_bg))
        .border_thickness(Thickness::new(0.0, 0.0, 1.0, 0.0))
        .border_brush(Brush::from(sidebar_border))
        .content(sidebar_layout);

    Border::new()
        .horizontal_alignment(HorizontalAlignment::Left)
        .vertical_alignment(VerticalAlignment::Stretch)
        .grid_row(0)
        .grid_row_span(3)
        .grid_column(0)
        .content(sliding_panel)
        .into()
}

fn vector_icon(data: &str) -> PathIcon {
    PathIcon::new()
        .data(data)
        .width(14.0)
        .height(14.0)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
}

fn section_header(text: &str, fg: Color) -> View {
    TextBlock::new()
        .text(text)
        .font_size(11.0)
        .font_weight(FontWeight::SEMI_BOLD)
        .foreground(Brush::from(fg))
        .margin(Thickness::new(2.0, 8.0, 0.0, 2.0))
        .into()
}

fn sidebar_action_button(label: &str, fg: Color, on_click: Callback<()>) -> View {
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
                .foreground(Brush::from(fg))
                .margin(Thickness::new(4.0, 0.0, 4.0, 0.0)),
        )
        .into()
}

fn sidebar_bookmark_button(
    label: &str,
    favicon_path: Option<&std::path::Path>,
    fg: Color,
    on_click: Callback<()>,
    on_open_new_tab: Option<Callback<()>>,
    on_delete: Option<Callback<()>>,
) -> View {
    let leading: View = if let Some(path) = favicon_path
        && let Ok(img) = Image::new().source_file(path)
    {
        img.width(14.0).height(14.0).into()
    } else {
        vector_icon(ICON_BOOKMARK).into()
    };

    let open_btn = Button::new()
        .height(28.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .style(ButtonStyle::Subtle)
        .grid_column(0)
        .on_click(on_click)
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(7.0)
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    leading,
                    TextBlock::new()
                        .text(label)
                        .font_size(12.0)
                        .foreground(Brush::from(fg))
                        .max_lines(1)
                        .text_trimming(TextTrimming::CharacterEllipsis),
                )),
        );

    let new_tab_btn: View = if let Some(cb) = on_open_new_tab {
        Button::new()
            .min_width(0.0)
            .min_height(0.0)
            .width(24.0)
            .height(24.0)
            .style(ButtonStyle::Subtle)
            .resource_overrides(zero_padding())
            .horizontal_content_alignment(HorizontalAlignment::Center)
            .vertical_content_alignment(VerticalAlignment::Center)
            .grid_column(1)
            .on_click(cb)
            .content(
                PathIcon::new()
                    .data(ICON_SMALL_PLUS)
                    .width(10.0)
                    .height(10.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center),
            )
            .into()
    } else {
        View::empty()
    };

    let delete_btn: View = if let Some(cb) = on_delete {
        Button::new()
            .min_width(0.0)
            .min_height(0.0)
            .width(24.0)
            .height(24.0)
            .style(ButtonStyle::Subtle)
            .resource_overrides(zero_padding())
            .horizontal_content_alignment(HorizontalAlignment::Center)
            .vertical_content_alignment(VerticalAlignment::Center)
            .grid_column(2)
            .on_click(cb)
            .content(
                PathIcon::new()
                    .data(ICON_SMALL_CLOSE)
                    .width(10.0)
                    .height(10.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center),
            )
            .into()
    } else {
        View::empty()
    };

    Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Auto, GridLength::Auto])
        .column_spacing(1.0)
        .vertical_alignment(VerticalAlignment::Center)
        .children((open_btn, new_tab_btn, delete_btn))
        .into()
}

fn sidebar_item_with_dot(label: &str, color: Color, fg: Color, on_click: Callback<()>) -> View {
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
                .margin(Thickness::new(4.0, 0.0, 4.0, 0.0))
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    Border::new()
                        .width(8.0)
                        .height(8.0)
                        .corner_radius(CornerRadius::uniform(4.0))
                        .background(Brush::from(color)),
                    TextBlock::new()
                        .text(label)
                        .font_size(12.0)
                        .foreground(Brush::from(fg)),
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

fn sidebar_history_button(
    label: &str,
    favicon_path: Option<&std::path::Path>,
    fg: Color,
    on_click: Callback<()>,
) -> View {
    let leading: View = if let Some(path) = favicon_path
        && let Ok(img) = Image::new().source_file(path)
    {
        img.width(14.0).height(14.0).into()
    } else {
        vector_icon(ICON_HISTORY).into()
    };

    Button::new()
        .height(28.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .style(ButtonStyle::Subtle)
        .on_click(on_click)
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(7.0)
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    leading,
                    TextBlock::new()
                        .text(label)
                        .font_size(12.0)
                        .foreground(Brush::from(fg))
                        .max_lines(1)
                        .text_trimming(TextTrimming::CharacterEllipsis),
                )),
        )
        .into()
}
