//! The tab strip.
//!
//! Safari 27 renders floating tab segments above or inside the unified chrome.

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, Callback, ChildrenControl, Color, Component,
    ContentControl, CornerRadius, FontIcon, Grid, GridChildExt, GridLength, HorizontalAlignment,
    LayoutControl, Orientation, ResourceOverrides, ResourceValue, StackPanel, Symbol, SymbolIcon,
    TextBlock, TextTrimming, Thickness, VerticalAlignment, View, ViewContext,
};

use crate::ui::{Actions, render, xaml_loader};

/// Identifier of the new tab button.
pub const NEW_TAB_BUTTON_ID: &str = "TabStripNewTabButton";
/// Identifier of the tab title text.
pub const TAB_TITLE_ID: &str = "TabStripTitleText";

/// The markup template.
const TEMPLATE: &str = include_str!("xaml/TabStrip.xaml");

/// State rendered by the tab strip.
#[derive(Debug, Clone, Default)]
pub struct TabStripModel {
    /// Title of the active tab.
    pub active_title: String,
    /// Whether the active tab is currently loading.
    pub is_loading: bool,
    /// Number of open tabs.
    pub tab_count: usize,
}

/// Builds the live interactive tab strip.
pub fn build_interactive(model: &TabStripModel, on_new_tab: Callback<()>) -> View {
    let icon = if model.is_loading {
        "\u{E72C}"
    } else {
        "\u{E774}"
    };
    let title = if model.active_title.is_empty() {
        "Start Page".to_string()
    } else {
        model.active_title.clone()
    };

    let tab_inner = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(6.0)
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            FontIcon::new().glyph(icon),
            TextBlock::new()
                .text(title)
                .font_size(12.0)
                .max_lines(1)
                .text_trimming(TextTrimming::CharacterEllipsis),
        ));

    let active_tab = Border::new()
        .min_width(180.0)
        .max_width(240.0)
        .height(28.0)
        .corner_radius(CornerRadius::uniform(8.0))
        .background(Brush::from(Color::argb(0x1A, 0xFF, 0xFF, 0xFF)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x26, 0xFF, 0xFF, 0xFF)))
        .padding(Thickness::new(10.0, 0.0, 10.0, 0.0))
        .horizontal_alignment(HorizontalAlignment::Left)
        .vertical_alignment(VerticalAlignment::Center)
        .content(tab_inner);

    let tabs_row = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(6.0)
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(0)
        .children((active_tab,));

    let add_icon = SymbolIcon::new().symbol(Symbol::Add);
    let overrides = ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    );
    let new_tab_btn = Button::new()
        .width(32.0)
        .height(28.0)
        .style(ButtonStyle::Subtle)
        .resource_overrides(overrides)
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .on_click(on_new_tab)
        .grid_column(1)
        .content(add_icon);

    Grid::new()
        .height(36.0)
        .margin(Thickness::new(12.0, 0.0, 12.0, 0.0))
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .background(Brush::from(Color::argb(0, 0, 0, 0)))
        .grid_row(1)
        .children((tabs_row, new_tab_btn))
}

/// Builds the tab strip from the static XAML template and binds it to `actions`.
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
        node.set_attr("Text", model.active_title.clone());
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
    }
}
