//! Binds a parsed layout tree to live WinUI controls.
//!
//! This is the only module in the UI layer that names WinUI types. Keeping
//! it isolated means the XAML loader and the layout templates stay portable,
//! and the surface that has to track `windows-reactor` stays small.

use crate::ui::{Actions, node::UiNode};

use windows_reactor::{
    Border, Brush, Button, ChildrenControl, Color, Component, ContentControl, CornerRadius,
    FontWeight, Grid, GridChildExt, GridLength, HorizontalAlignment, Key, LayoutControl,
    Orientation, StackPanel, TextBlock, Thickness, TitleBar, VerticalAlignment, View, ViewContext,
};

/// Renders `node` and its descendants into a WinUI view.
pub fn render<C, M>(node: &UiNode, context: &mut ViewContext<C>, actions: &Actions<M>) -> View
where
    C: Component<Message = M>,
    M: Clone,
{
    match node.element.as_str() {
        "Grid" => render_grid(node, context, actions),
        "StackPanel" => render_stack_panel(node, context, actions),
        "Border" => render_border(node, context, actions),
        "TextBlock" => render_text_block(node),
        "Button" => render_button(node, context, actions),
        "TitleBar" => render_title_bar(node),
        _ => View::empty(),
    }
}

/// Renders a `Grid`, including its row and column definitions.
fn render_grid<C, M>(node: &UiNode, context: &mut ViewContext<C>, actions: &Actions<M>) -> View
where
    C: Component<Message = M>,
    M: Clone,
{
    let mut grid = Grid::new();

    if let Some(rows) = tracks(node, "Grid.RowDefinitions", "RowDefinition", "Height") {
        grid = grid.rows(rows);
    }
    if let Some(columns) = tracks(node, "Grid.ColumnDefinitions", "ColumnDefinition", "Width") {
        grid = grid.columns(columns);
    }
    if let Some(spacing) = number(node, "RowSpacing") {
        grid = grid.row_spacing(spacing);
    }
    if let Some(spacing) = number(node, "ColumnSpacing") {
        grid = grid.column_spacing(spacing);
    }
    if let Some(brush) = brush(node, "Background") {
        grid = grid.background(brush);
    }

    let grid = with_layout(grid, node);
    grid.keyed_children(children(node, context, actions))
}

/// Renders a `StackPanel`.
fn render_stack_panel<C, M>(
    node: &UiNode,
    context: &mut ViewContext<C>,
    actions: &Actions<M>,
) -> View
where
    C: Component<Message = M>,
    M: Clone,
{
    let mut panel = StackPanel::new();

    if let Some(orientation) = orientation(node) {
        panel = panel.orientation(orientation);
    }
    if let Some(spacing) = number(node, "Spacing") {
        panel = panel.spacing(spacing);
    }

    let panel = with_layout(panel, node);
    panel.keyed_children(children(node, context, actions))
}

/// Renders a `Border` with at most one child.
fn render_border<C, M>(node: &UiNode, context: &mut ViewContext<C>, actions: &Actions<M>) -> View
where
    C: Component<Message = M>,
    M: Clone,
{
    let mut border = Border::new();

    if let Some(padding) = thickness(node, "Padding") {
        border = border.padding(padding);
    }
    if let Some(radius) = corner_radius(node, "CornerRadius") {
        border = border.corner_radius(radius);
    }
    if let Some(value) = thickness(node, "BorderThickness") {
        border = border.border_thickness(value);
    }
    if let Some(value) = brush(node, "BorderBrush") {
        border = border.border_brush(value);
    }
    if let Some(value) = brush(node, "Background") {
        border = border.background(value);
    }

    let border = with_layout(border, node);

    let content = match node.children.first() {
        Some(child) => render(child, context, actions),
        None => View::empty(),
    };

    border.content(content)
}

/// Renders a `TextBlock`.
fn render_text_block(node: &UiNode) -> View {
    let mut text = TextBlock::new();

    if let Some(value) = node.attr("Text").or_else(|| node.text()) {
        text = text.text(value);
    }
    if let Some(size) = number(node, "FontSize") {
        text = text.font_size(size);
    }
    if let Some(weight) = weight(node) {
        text = text.font_weight(weight);
    }
    if let Some(value) = brush(node, "Foreground") {
        text = text.foreground(value);
    }

    with_layout(text, node).into()
}

/// Renders a `Button`, wiring its click to the action map.
fn render_button<C, M>(node: &UiNode, context: &mut ViewContext<C>, actions: &Actions<M>) -> View
where
    C: Component<Message = M>,
    M: Clone,
{
    let mut button = Button::new();

    if let Some(enabled) = boolean(node, "IsEnabled") {
        button = button.is_enabled(enabled);
    }

    let button = with_layout(button, node);

    let content = match node.children.first() {
        Some(child) => render(child, context, actions),
        None => match node.text() {
            Some(label) => TextBlock::new().text(label).into(),
            None => View::empty(),
        },
    };

    match node.id().and_then(|id| actions.get(id)) {
        Some(message) => button
            .on_click(context.message(message.clone()))
            .content(content),
        None => button.content(content),
    }
}

/// Renders a `TitleBar`.
fn render_title_bar(node: &UiNode) -> View {
    let mut title = TitleBar::new();

    if let Some(value) = node.attr("Title") {
        title = title.title(value);
    }
    if let Some(value) = node.attr("Subtitle") {
        title = title.subtitle(value);
    }
    if let Some(value) = boolean(node, "IsBackButtonVisible") {
        title = title.is_back_button_visible(value);
    }

    with_layout(title, node).into()
}

/// Renders every child of `node` into a keyed child list.
///
/// Keys come from `x:Name` when present, and from the child position
/// otherwise, which keeps reconciliation stable for static layouts.
fn children<C, M>(
    node: &UiNode,
    context: &mut ViewContext<C>,
    actions: &Actions<M>,
) -> Vec<(Key, View)>
where
    C: Component<Message = M>,
    M: Clone,
{
    let mut rendered = Vec::new();

    for (index, child) in node.children.iter().enumerate() {
        if is_track_definition(&child.element) {
            continue;
        }

        let key = match child.id() {
            Some(id) => Key::from(id),
            None => Key::from(index),
        };

        let mut view = render(child, context, actions);

        if let Some(row) = integer(child, "Grid.Row") {
            view = view.grid_row(row);
        }
        if let Some(column) = integer(child, "Grid.Column") {
            view = view.grid_column(column);
        }
        if let Some(span) = integer(child, "Grid.RowSpan") {
            view = view.grid_row_span(span);
        }
        if let Some(span) = integer(child, "Grid.ColumnSpan") {
            view = view.grid_column_span(span);
        }

        rendered.push((key, view));
    }

    rendered
}

/// Whether an element declares grid tracks rather than content.
fn is_track_definition(element: &str) -> bool {
    matches!(element, "Grid.RowDefinitions" | "Grid.ColumnDefinitions")
}

/// Applies the layout attributes shared by every control.
fn with_layout<T: LayoutControl>(element: T, node: &UiNode) -> T {
    let mut element = element;

    if let Some(value) = number(node, "Width") {
        element = element.width(value);
    }
    if let Some(value) = number(node, "Height") {
        element = element.height(value);
    }
    if let Some(value) = number(node, "Opacity") {
        element = element.opacity(value);
    }
    if let Some(value) = margin(node) {
        element = element.margin(value);
    }
    if let Some(value) = horizontal_alignment(node) {
        element = element.horizontal_alignment(value);
    }
    if let Some(value) = vertical_alignment(node) {
        element = element.vertical_alignment(value);
    }

    element
}

/// Reads the row or column tracks declared under `container`.
fn tracks(
    node: &UiNode,
    container: &str,
    definition: &str,
    size_attribute: &str,
) -> Option<Vec<GridLength>> {
    let definitions = node.children_named(container).next()?;
    let tracks: Vec<GridLength> = definitions
        .children_named(definition)
        .filter_map(|child| child.attr(size_attribute).map(grid_length))
        .collect();

    if tracks.is_empty() {
        None
    } else {
        Some(tracks)
    }
}

/// Parses a track size: `Auto`, a pixel count, `*`, or `2.5*`.
fn grid_length(value: &str) -> GridLength {
    let value = value.trim();
    if value.eq_ignore_ascii_case("auto") {
        return GridLength::Auto;
    }
    if let Some(stars) = value.strip_suffix('*') {
        let factor = stars.trim().parse::<f64>().unwrap_or(1.0);
        return GridLength::Star(factor);
    }
    GridLength::Pixel(value.parse::<f64>().unwrap_or(0.0))
}

/// Parses a numeric attribute.
fn number(node: &UiNode, name: &str) -> Option<f64> {
    node.attr(name)?.trim().parse::<f64>().ok()
}

/// Parses an integer attribute.
fn integer(node: &UiNode, name: &str) -> Option<i32> {
    node.attr(name)?.trim().parse::<i32>().ok()
}

/// Parses a boolean attribute.
fn boolean(node: &UiNode, name: &str) -> Option<bool> {
    let value = node.attr(name)?;
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// Parses a `Margin` attribute.
fn margin(node: &UiNode) -> Option<Thickness> {
    thickness(node, "Margin")
}

/// Parses a thickness expressed as `v` or `l,t,r,b`.
fn thickness(node: &UiNode, name: &str) -> Option<Thickness> {
    let raw = node.attr(name)?;
    let parts: Vec<f64> = raw
        .split(',')
        .filter_map(|part| part.trim().parse::<f64>().ok())
        .collect();

    match parts.len() {
        1 => Some(Thickness::uniform(parts[0])),
        4 => Some(Thickness::new(parts[0], parts[1], parts[2], parts[3])),
        _ => None,
    }
}

/// Parses a `CornerRadius` expressed as `v` or `tl,tr,br,bl`.
fn corner_radius(node: &UiNode, name: &str) -> Option<CornerRadius> {
    let raw = node.attr(name)?;
    let parts: Vec<f64> = raw
        .split(',')
        .filter_map(|part| part.trim().parse::<f64>().ok())
        .collect();

    match parts.len() {
        1 => Some(CornerRadius::uniform(parts[0])),
        4 => Some(CornerRadius::new(parts[0], parts[1], parts[2], parts[3])),
        _ => None,
    }
}

/// Parses a colour expressed as `#RRGGBB`, `#AARRGGBB` or a small set of
/// names.
fn color(node: &UiNode, name: &str) -> Option<Color> {
    let raw = node.attr(name)?.trim();

    if raw.eq_ignore_ascii_case("transparent") {
        return Some(Color::argb(0, 0, 0, 0));
    }
    if raw.eq_ignore_ascii_case("white") {
        return Some(Color::rgb(255, 255, 255));
    }
    if raw.eq_ignore_ascii_case("black") {
        return Some(Color::rgb(0, 0, 0));
    }

    let hex = raw.strip_prefix('#')?;
    match hex.len() {
        6 => {
            let red = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let green = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let blue = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color::rgb(red, green, blue))
        }
        8 => {
            let alpha = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let red = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let green = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let blue = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color::argb(alpha, red, green, blue))
        }
        _ => None,
    }
}

/// Parses a brush attribute.
fn brush(node: &UiNode, name: &str) -> Option<Brush> {
    color(node, name).map(Brush::from)
}

/// Parses a font weight attribute.
fn weight(node: &UiNode) -> Option<FontWeight> {
    let raw = node.attr("FontWeight")?.trim();
    let numeric = raw.parse::<u16>().ok();
    match numeric {
        Some(value) => FontWeight::new(value),
        None if raw.eq_ignore_ascii_case("normal") => FontWeight::new(400),
        None if raw.eq_ignore_ascii_case("bold") => FontWeight::new(700),
        None => None,
    }
}

/// Parses an orientation attribute.
fn orientation(node: &UiNode) -> Option<Orientation> {
    let value = node.attr("Orientation")?;
    match value.trim().to_ascii_lowercase().as_str() {
        "horizontal" => Some(Orientation::Horizontal),
        "vertical" => Some(Orientation::Vertical),
        _ => None,
    }
}

/// Parses a horizontal alignment attribute.
fn horizontal_alignment(node: &UiNode) -> Option<HorizontalAlignment> {
    let value = node.attr("HorizontalAlignment")?;
    match value.trim().to_ascii_lowercase().as_str() {
        "left" => Some(HorizontalAlignment::Left),
        "center" | "centre" => Some(HorizontalAlignment::Center),
        "right" => Some(HorizontalAlignment::Right),
        "stretch" => Some(HorizontalAlignment::Stretch),
        _ => None,
    }
}

/// Parses a vertical alignment attribute.
fn vertical_alignment(node: &UiNode) -> Option<VerticalAlignment> {
    let value = node.attr("VerticalAlignment")?;
    match value.trim().to_ascii_lowercase().as_str() {
        "top" => Some(VerticalAlignment::Top),
        "center" | "centre" => Some(VerticalAlignment::Center),
        "bottom" => Some(VerticalAlignment::Bottom),
        "stretch" => Some(VerticalAlignment::Stretch),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(source: &str) -> UiNode {
        crate::ui::xaml_loader::parse(source).expect("parse")
    }

    #[test]
    fn parses_track_sizes() {
        assert_eq!(grid_length("Auto"), GridLength::Auto);
        assert_eq!(grid_length("120"), GridLength::Pixel(120.0));
        assert_eq!(grid_length("*"), GridLength::Star(1.0));
        assert_eq!(grid_length("2.5*"), GridLength::Star(2.5));
    }

    #[test]
    fn parses_colours() {
        // NOTE: the colour literals use `r##"..."##` and not `r#"..."#`.
        // A raw string ends at the first `"#` sequence, and
        // `Background="#FF102030"` contains exactly that, so the single-`#`
        // form terminates the literal in the middle of the attribute and
        // leaves the colour as a bare integer token.
        let element = node(r##"<Border Background="#FF102030" />"##);
        assert_eq!(
            color(&element, "Background"),
            Some(Color::argb(255, 0x10, 0x20, 0x30))
        );
    }

    #[test]
    fn parses_six_digit_colours() {
        let element = node(r##"<Border Background="#102030" />"##);
        assert_eq!(
            color(&element, "Background"),
            Some(Color::rgb(0x10, 0x20, 0x30))
        );
    }

    #[test]
    fn parses_booleans() {
        let element = node(r#"<Button IsEnabled="False" />"#);
        assert_eq!(boolean(&element, "IsEnabled"), Some(false));
    }
}
