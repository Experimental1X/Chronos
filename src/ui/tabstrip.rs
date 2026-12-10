//! Multi-tab floating Liquid Glass tab strip with collapsible colored Tab Groups
//! and Split View controls.

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, Callback, ChildrenControl, Color, Component,
    ContentControl, CornerRadius, FontIcon, FontWeight, Grid, GridChildExt, GridLength,
    HorizontalAlignment, Key, LayoutControl, Orientation, ResourceOverrides, ResourceValue,
    ScrollBarVisibility, ScrollViewer, StackPanel, TextBlock, TextTrimming, Thickness,
    VerticalAlignment, View, ViewContext,
};

use crate::tabs::{GroupId, TabBarMode, TabId};
use crate::ui::{Actions, render, xaml_loader};

pub const NEW_TAB_BUTTON_ID: &str = "TabStripNewTabButton";
pub const TAB_TITLE_ID: &str = "TabStripTitleText";

const TEMPLATE: &str = include_str!("xaml/TabStrip.xaml");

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
    pub on_select: Callback<()>,
    pub on_close: Callback<()>,
}

/// Complete live model for [`build_interactive`].
#[derive(Debug, Clone, Default)]
pub struct TabStripModel {
    pub active_title: String,
    pub is_loading: bool,
    pub tab_count: usize,
    pub mode: TabBarMode,
    pub is_private: bool,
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
    if model.mode == TabBarMode::Compact {
        return View::empty();
    }

    let mut strip_children: Vec<(Key, View)> = Vec::new();

    for group in &model.groups {
        strip_children.push((
            Key::from(format!("group-{}", group.id)),
            build_group_pill(group),
        ));
    }

    for tab in &model.tabs {
        strip_children.push((Key::from(format!("tab-{}", tab.id)), build_tab_pill(tab)));
    }

    let add_icon = sized_icon("\u{E710}", 13.0, 14.0);
    let new_tab_btn = zero_pad_button(38.0, 28.0, callbacks.on_new_tab)
        .vertical_alignment(VerticalAlignment::Center)
        .content(add_icon);
    strip_children.push((Key::from("add-tab"), new_tab_btn.into()));

    let tabs_scroll = ScrollViewer::new()
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Auto)
        .vertical_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .grid_column(0)
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(6.0)
                .vertical_alignment(VerticalAlignment::Center)
                .keyed_children(strip_children),
        );

    let mut right_actions: Vec<(Key, View)> = Vec::new();
    if model.split_active {
        let swap_pill = Border::new()
            .height(28.0)
            .corner_radius(CornerRadius::uniform(10.0))
            .background(Brush::from(Color::argb(0x2E, 0x0A, 0x84, 0xFF)))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(Color::argb(0x66, 0x5A, 0xAD, 0xFF)))
            .content(
                zero_pad_button(92.0, 26.0, callbacks.on_swap_split).content(
                    TextBlock::new()
                        .text("⇄ Swap Split")
                        .font_size(11.0)
                        .font_weight(FontWeight::SEMI_BOLD),
                ),
            );
        right_actions.push((Key::from("swap-split"), swap_pill.into()));
    }

    let new_group_pill = Border::new()
        .height(28.0)
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(Color::argb(0x16, 0xFF, 0xFF, 0xFF)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x26, 0xFF, 0xFF, 0xFF)))
        .content(
            zero_pad_button(80.0, 26.0, callbacks.on_new_group)
                .content(TextBlock::new().text("+ Group").font_size(11.0)),
        );
    right_actions.push((Key::from("new-group"), new_group_pill.into()));

    let right_row = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(6.0)
        .vertical_alignment(VerticalAlignment::Center)
        .margin(Thickness::new(8.0, 0.0, 0.0, 0.0))
        .grid_column(1)
        .keyed_children(right_actions);

    let strip_bg = if model.is_private {
        Brush::from(Color::argb(0x32, 0x26, 0x1B, 0x3A))
    } else {
        Brush::from(Color::argb(0, 0, 0, 0))
    };

    Grid::new()
        .height(36.0)
        .margin(Thickness::new(12.0, 0.0, 12.0, 0.0))
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .background(strip_bg)
        .grid_row(1)
        .children((tabs_scroll, right_row))
}

fn build_group_pill(group: &TabGroupItem) -> View {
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
                .font_weight(FontWeight::SEMI_BOLD),
        );

    Border::new()
        .height(28.0)
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(Color::argb(0x28, r, g, b)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x70, r, g, b)))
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

fn build_tab_pill(tab: &TabPillItem) -> View {
    let icon = if tab.is_loading {
        "\u{E72C}"
    } else if tab.is_private {
        "\u{E727}"
    } else {
        "\u{E774}"
    };

    let leading: View = if let Some((r, g, b)) = tab.group_rgb {
        Border::new()
            .width(7.0)
            .height(7.0)
            .corner_radius(CornerRadius::uniform(4.0))
            .background(Brush::from(Color::rgb(r, g, b)))
            .vertical_alignment(VerticalAlignment::Center)
            .into()
    } else {
        sized_icon(icon, 13.0, 14.0).into()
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

    let select_btn = Button::new()
        .min_width(110.0)
        .max_width(196.0)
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

    let close_btn = zero_pad_button(36.0, 26.0, tab.on_close.clone())
        .content(sized_icon("\u{E711}", 10.0, 12.0));

    let bg = if tab.is_active {
        Color::argb(0x2A, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x12, 0xFF, 0xFF, 0xFF)
    };
    let border = if tab.is_active {
        Color::argb(0x4A, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x1E, 0xFF, 0xFF, 0xFF)
    };

    Border::new()
        .height(28.0)
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .padding(Thickness::new(2.0, 0.0, 2.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(0.0)
                .vertical_alignment(VerticalAlignment::Center)
                .children((select_btn, close_btn)),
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
