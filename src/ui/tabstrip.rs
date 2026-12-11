//! Multi-tab floating Liquid Glass tab strip with collapsible colored Tab Groups
//! and Split View controls.

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, Callback, ChildrenControl, Color, Component,
    ContentControl, CornerRadius, FontWeight, Grid, GridChildExt, GridLength, HorizontalAlignment,
    Image, Key, LayoutControl, Orientation, PathIcon, ResourceOverrides, ResourceValue,
    ScrollBarVisibility, ScrollViewer, StackPanel, TextBlock, TextTrimming, Thickness,
    VerticalAlignment, View, ViewContext,
};

use crate::tabs::{GroupId, TabBarMode, TabId};
use crate::ui::{Actions, render, xaml_loader};

pub const NEW_TAB_BUTTON_ID: &str = "TabStripNewTabButton";
pub const TAB_TITLE_ID: &str = "TabStripTitleText";

const TEMPLATE: &str = include_str!("xaml/TabStrip.xaml");

const ICON_PLUS: &str =
    "M 7.3,2.5 H 8.7 V 7.3 H 13.5 V 8.7 H 8.7 V 13.5 H 7.3 V 8.7 H 2.5 V 7.3 H 7.3 Z";
const ICON_SMALL_CLOSE: &str = "M 4.6,3.8 L 7.5,6.7 L 10.4,3.8 L 11.2,4.6 L 8.3,7.5 L 11.2,10.4 L 10.4,11.2 L 7.5,8.3 L 4.6,11.2 L 3.8,10.4 L 6.7,7.5 L 3.8,4.6 Z";
const ICON_RELOAD: &str = "M 12.8,8 A 4.8,4.8 0 1 1 11.2,4.4 L 9.5,4.4 V 5.8 H 13.6 V 1.7 H 12.2 V 3.3 A 6.2,6.2 0 1 0 14.2,8 Z";
const ICON_GLOBE: &str = "M 8,2 A 6,6 0 1 0 8,14 A 6,6 0 1 0 8,2 Z M 8,3.3 C 9.3,3.3 10.4,5.3 10.5,7.3 H 5.5 C 5.6,5.3 6.7,3.3 8,3.3 Z M 5.5,8.7 H 10.5 C 10.4,10.7 9.3,12.7 8,12.7 C 6.7,12.7 5.6,10.7 5.5,8.7 Z";
const ICON_PRIVATE: &str = "M 8,1.6 L 13.4,3.8 V 7.8 C 13.4,11.2 11.1,13.7 8,14.6 C 4.9,13.7 2.6,11.2 2.6,7.8 V 3.8 Z M 8,3.1 L 4,4.7 V 7.8 C 4,10.4 5.7,12.4 8,13.2 C 10.3,12.4 12,10.4 12,7.8 V 4.7 Z";
const ICON_SPLIT_MINI: &str = "M 2.5,3 H 6.8 A 1,1 0 0 1 7.8,4 V 12 A 1,1 0 0 1 6.8,13 H 2.5 A 1,1 0 0 1 1.5,12 V 4 A 1,1 0 0 1 2.5,3 Z M 2.8,4.3 V 11.7 H 6.5 V 4.3 Z M 9.2,3 H 13.5 A 1,1 0 0 1 14.5,4 V 12 A 1,1 0 0 1 13.5,13 H 9.2 A 1,1 0 0 1 8.2,12 V 4 A 1,1 0 0 1 9.2,3 Z M 9.5,4.3 V 11.7 H 13.2 V 4.3 Z";

/// Visual representation of one Tab Group pill on the strip.
#[derive(Debug, Clone)]
pub struct TabGroupItem {
    pub id: GroupId,
    pub name: String,
    pub rgb: (u8, u8, u8),
    pub collapsed: bool,
    pub tab_count: usize,
    pub on_toggle_collapse: Callback<()>,
    pub on_cycle_color: Callback<()>,
}

/// Visual representation of one tab pill on the strip.
#[derive(Debug, Clone)]
pub struct TabPillItem {
    pub id: TabId,
    pub title: String,
    pub is_active: bool,
    pub is_loading: bool,
    pub is_private: bool,
    pub split_role: Option<&'static str>,
    pub group_rgb: Option<(u8, u8, u8)>,
    pub favicon_path: Option<std::path::PathBuf>,
    pub width_factor: f64,
    pub on_select: Callback<()>,
    pub on_open_in_split: Callback<()>,
    pub on_close: Callback<()>,
}

/// Complete live model for [`build_interactive`].
#[derive(Debug, Clone, Default)]
pub struct TabStripModel {
    pub active_title: String,
    pub is_loading: bool,
    pub tab_count: usize,
    pub mode: TabBarMode,
    pub glass_tint: f64,
    pub is_private: bool,
    pub is_light: bool,
    pub split_active: bool,
    pub groups: Vec<TabGroupItem>,
    pub tabs: Vec<TabPillItem>,
}

/// Callbacks triggered from the Separate tab strip.
pub struct TabStripCallbacks {
    pub on_new_tab: Callback<()>,
    pub on_new_group: Callback<()>,
    pub on_swap_split: Callback<()>,
}

/// Builds the live floating tab strip, or [`View::empty`] in Compact mode.
pub fn build_interactive(model: &TabStripModel, callbacks: TabStripCallbacks) -> View {
    if model.mode != TabBarMode::Separate {
        return View::empty();
    }

    let light = model.is_light && !model.is_private;
    let primary_fg = if light {
        Color::rgb(0x1D, 0x1D, 0x1F)
    } else {
        Color::rgb(0xF5, 0xF5, 0xF7)
    };
    let mut strip_children: Vec<(Key, View)> = Vec::new();

    for group in &model.groups {
        strip_children.push((
            Key::from(format!("group-{}", group.id)),
            build_group_pill(group, primary_fg),
        ));
    }

    for tab in &model.tabs {
        strip_children.push((
            Key::from(format!("tab-{}", tab.id)),
            build_tab_pill(tab, light, primary_fg),
        ));
    }

    let new_tab_btn = zero_pad_button(38.0, 28.0, callbacks.on_new_tab)
        .vertical_alignment(VerticalAlignment::Center)
        .content(vector_icon(ICON_PLUS));
    strip_children.push((Key::from("add-tab"), new_tab_btn.into()));

    let tabs_scroll = ScrollViewer::new()
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Auto)
        .vertical_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .grid_column(0)
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(4.0)
                .vertical_alignment(VerticalAlignment::Center)
                .keyed_children(strip_children),
        );

    let mut right_actions: Vec<(Key, View)> = Vec::new();
    if model.split_active {
        let swap_pill = Border::new()
            .height(26.0)
            .corner_radius(CornerRadius::uniform(13.0))
            .background(Brush::from(Color::argb(0x2E, 0x0A, 0x84, 0xFF)))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(Color::argb(0x66, 0x5A, 0xAD, 0xFF)))
            .vertical_alignment(VerticalAlignment::Center)
            .content(
                zero_pad_button(96.0, 26.0, callbacks.on_swap_split).content(
                    TextBlock::new()
                        .text("⇄ Swap Split")
                        .font_size(11.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .vertical_alignment(VerticalAlignment::Center),
                ),
            );
        right_actions.push((Key::from("swap-split"), swap_pill.into()));
    }

    let (group_bg, group_border) = if light {
        (Color::rgb(0xFF, 0xFF, 0xFF), Color::rgb(0xD2, 0xD2, 0xD7))
    } else {
        (
            Color::argb(0x20, 0xFF, 0xFF, 0xFF),
            Color::argb(0x34, 0xFF, 0xFF, 0xFF),
        )
    };
    let new_group_pill = Border::new()
        .height(26.0)
        .corner_radius(CornerRadius::uniform(13.0))
        .background(Brush::from(group_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(group_border))
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            zero_pad_button(92.0, 26.0, callbacks.on_new_group).content(
                TextBlock::new()
                    .text("+ Group")
                    .font_size(11.0)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(Brush::from(primary_fg))
                    .vertical_alignment(VerticalAlignment::Center),
            ),
        );
    right_actions.push((Key::from("new-group"), new_group_pill.into()));

    let right_row = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(6.0)
        .vertical_alignment(VerticalAlignment::Center)
        .margin(Thickness::new(8.0, 0.0, 0.0, 0.0))
        .grid_column(1)
        .keyed_children(right_actions);

    let tint = model.glass_tint.clamp(0.0, 1.0);
    let alpha = (56.0 + tint * 168.0).round().clamp(40.0, 224.0) as u8;
    let strip_bg = if model.is_private {
        Brush::from(Color::argb(alpha, 0x20, 0x17, 0x31))
    } else if light {
        let light_alpha = (190.0 + tint * 54.0).round().clamp(176.0, 244.0) as u8;
        Brush::from(Color::argb(light_alpha, 0xEC, 0xEC, 0xEF))
    } else {
        Brush::from(Color::argb(alpha, 0x18, 0x1A, 0x20))
    };
    let strip_border = if light {
        Color::argb(0xEE, 0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x2E, 0xFF, 0xFF, 0xFF)
    };

    let strip_grid = Grid::new()
        .height(38.0)
        .margin(Thickness::new(10.0, 0.0, 10.0, 0.0))
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .children((tabs_scroll, right_row));

    Border::new()
        .height(38.0)
        .background(strip_bg)
        .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
        .border_brush(Brush::from(strip_border))
        .grid_row(1)
        .grid_column(1)
        .content(strip_grid)
        .into()
}

fn build_group_pill(group: &TabGroupItem, primary_fg: Color) -> View {
    let (r, g, b) = group.rgb;
    let swatch_btn = zero_pad_button(32.0, 24.0, group.on_cycle_color.clone()).content(
        Border::new()
            .width(9.0)
            .height(9.0)
            .corner_radius(CornerRadius::uniform(5.0))
            .background(Brush::from(Color::rgb(r, g, b))),
    );

    let chevron = if group.collapsed { "▸" } else { "▾" };
    let label = format!("{} {} ({})", chevron, group.name, group.tab_count);
    let label_btn = Button::new()
        .min_width(0.0)
        .min_height(0.0)
        .height(26.0)
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_overrides())
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .on_click(group.on_toggle_collapse.clone())
        .content(
            TextBlock::new()
                .text(label)
                .font_size(11.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .foreground(Brush::from(primary_fg)),
        );

    Border::new()
        .height(28.0)
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(Color::argb(0x28, r, g, b)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x70, r, g, b)))
        .margin(Thickness::new(4.0, 4.0, 4.0, 4.0))
        .padding(Thickness::new(2.0, 0.0, 2.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(0.0)
                .vertical_alignment(VerticalAlignment::Center)
                .children((swatch_btn, label_btn)),
        )
        .into()
}

fn build_tab_pill(tab: &TabPillItem, light: bool, primary_fg: Color) -> View {
    let icon = if tab.is_loading {
        ICON_RELOAD
    } else if tab.is_private {
        ICON_PRIVATE
    } else {
        ICON_GLOBE
    };

    let leading: View = if !tab.is_loading
        && let Some(path) = tab.favicon_path.as_ref()
        && let Ok(img) = Image::new().source_file(path)
    {
        img.width(14.0).height(14.0).into()
    } else if let Some((r, g, b)) = tab.group_rgb {
        Border::new()
            .width(7.0)
            .height(7.0)
            .corner_radius(CornerRadius::uniform(4.0))
            .background(Brush::from(Color::rgb(r, g, b)))
            .vertical_alignment(VerticalAlignment::Center)
            .into()
    } else {
        vector_icon(icon).into()
    };

    let title = if tab.title.trim().is_empty() {
        "Start Page".to_string()
    } else {
        tab.title.clone()
    };

    let mut label_parts: Vec<(Key, View)> = vec![
        (Key::from("icon"), leading),
        (
            Key::from("title"),
            TextBlock::new()
                .text(title)
                .font_size(12.0)
                .foreground(Brush::from(primary_fg))
                .max_lines(1)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .vertical_alignment(VerticalAlignment::Center)
                .into(),
        ),
    ];

    if let Some(role) = tab.split_role {
        label_parts.push((
            Key::from("split"),
            Border::new()
                .corner_radius(CornerRadius::uniform(4.0))
                .background(Brush::from(Color::argb(0x44, 0x0A, 0x84, 0xFF)))
                .padding(Thickness::new(4.0, 0.0, 4.0, 0.0))
                .content(
                    TextBlock::new()
                        .text(role)
                        .font_size(9.0)
                        .font_weight(FontWeight::SEMI_BOLD),
                )
                .into(),
        ));
    }

    let wf = tab.width_factor.clamp(0.05, 1.0);
    let select_btn = Button::new()
        .min_width((116.0 * wf).max(8.0))
        .max_width((204.0 * wf).max(12.0))
        .min_height(0.0)
        .height(26.0)
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_overrides())
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .vertical_content_alignment(VerticalAlignment::Center)
        .on_click(tab.on_select.clone())
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(6.0)
                .vertical_alignment(VerticalAlignment::Center)
                .keyed_children(label_parts),
        );

    let split_btn = zero_pad_button(22.0, 24.0, tab.on_open_in_split.clone()).content(
        PathIcon::new()
            .data(ICON_SPLIT_MINI)
            .width(12.0)
            .height(12.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center),
    );
    let close_btn =
        zero_pad_button(30.0, 26.0, tab.on_close.clone()).content(vector_icon(ICON_SMALL_CLOSE));

    let bg = if light {
        if tab.is_active {
            Color::rgb(0xFF, 0xFF, 0xFF)
        } else {
            Color::argb(0xB8, 0xE2, 0xE2, 0xE7)
        }
    } else if tab.is_active {
        Color::argb(0x2E, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x16, 0xFF, 0xFF, 0xFF)
    };
    let border = if light {
        if tab.is_active {
            Color::rgb(0xD2, 0xD2, 0xD7)
        } else {
            Color::argb(0x99, 0xD2, 0xD2, 0xD7)
        }
    } else if tab.is_active {
        Color::argb(0x40, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x24, 0xFF, 0xFF, 0xFF)
    };

    Border::new()
        .height(28.0)
        .opacity(wf)
        .corner_radius(CornerRadius::uniform(8.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .margin(Thickness::new(4.0, 4.0, 4.0, 4.0))
        .padding(Thickness::new(2.0, 0.0, 2.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(0.0)
                .vertical_alignment(VerticalAlignment::Center)
                .children((select_btn, split_btn, close_btn)),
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

fn zero_padding_overrides() -> ResourceOverrides {
    ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    )
}

fn zero_pad_button(width: f64, height: f64, on_click: Callback<()>) -> Button {
    Button::new()
        .min_width(0.0)
        .min_height(0.0)
        .width(width)
        .height(height)
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_overrides())
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .on_click(on_click)
}

/// Builds the tab strip from XAML.
#[allow(dead_code)]
pub fn build<C, M>(
    model: &TabStripModel,
    context: &mut ViewContext<C>,
    actions: &Actions<M>,
) -> View
where
    C: Component<Message = M>,
    M: Clone,
{
    let mut tree = xaml_loader::parse(TEMPLATE).expect("TabStrip.xaml is well formed");

    if let Some(node) = tree.find_mut(TAB_TITLE_ID) {
        let prefix = if model.is_loading { "◌ " } else { "" };
        let title = if model.active_title.is_empty() {
            "Start Page"
        } else {
            &model.active_title
        };
        node.set_attr("Text", format!("{prefix}{title}"));
    }

    render::render(&tree, context, actions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses() {
        let tree = xaml_loader::parse(TEMPLATE).expect("TabStrip.xaml parses");
        assert!(tree.find(NEW_TAB_BUTTON_ID).is_some());
        assert!(tree.find(TAB_TITLE_ID).is_some());
    }
}
