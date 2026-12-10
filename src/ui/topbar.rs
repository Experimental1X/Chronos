//! The unified Safari 27 top bar.
//!
//! Merges Safari's navigation buttons, a translucent Liquid Glass address pill
//! with Enter-to-navigate support, and vault/settings controls into a 52 DIP
//! unified toolbar over the Mica Alt backdrop.

use windows_reactor::{
    AcceleratorKey, AcceleratorModifiers, Border, Brush, Button, ButtonStyle, Callback,
    ChildrenControl, Color, Component, ContentControl, CornerRadius, FontIcon, Grid, GridChildExt,
    GridLength, HorizontalAlignment, KeyAccelerator, KeyAccelerators, LayoutControl, Orientation,
    ResourceOverrides, ResourceValue, StackPanel, Symbol, SymbolIcon, TextBox, Thickness,
    VerticalAlignment, View, ViewContext,
};

use crate::ui::{Actions, node::UiNode, render, xaml_loader};

/// Identifier of the sidebar toggle.
pub const SIDEBAR_BUTTON_ID: &str = "TopBarSidebarButton";
/// Identifier of the back button.
pub const BACK_BUTTON_ID: &str = "TopBarBackButton";
/// Identifier of the forward button.
pub const FORWARD_BUTTON_ID: &str = "TopBarForwardButton";
/// Identifier of the reload button.
pub const RELOAD_BUTTON_ID: &str = "TopBarReloadButton";
/// Identifier of the vault button.
pub const VAULT_BUTTON_ID: &str = "TopBarVaultButton";
/// Identifier of the settings button.
pub const SETTINGS_BUTTON_ID: &str = "TopBarSettingsButton";
/// Identifier of the address text.
pub const ADDRESS_FIELD_ID: &str = "TopBarAddressText";

/// The markup template.
const TEMPLATE: &str = include_str!("xaml/TopBar.xaml");

/// State rendered by the top bar.
#[derive(Debug, Clone, Default)]
pub struct TopBarModel {
    /// Current editable draft in the address field.
    pub url: String,
    /// Security indicator glyph (`🔒`, `🛡`, or `⚠`).
    pub security_glyph: String,
    /// Whether the shell can navigate back.
    pub can_go_back: bool,
    /// Whether the shell can navigate forward.
    pub can_go_forward: bool,
    /// Whether the engine is loading.
    pub is_loading: bool,
    /// Whether the sidebar is visible.
    pub sidebar_visible: bool,
    /// Whether the settings dropdown is open.
    pub settings_open: bool,
    /// Whether the vault is unlocked.
    pub vault_unlocked: bool,
}

/// Callbacks wired into the interactive Safari top bar.
pub struct TopBarCallbacks {
    /// Toggle sidebar pressed.
    pub on_sidebar: Callback<()>,
    /// Back button pressed.
    pub on_back: Callback<()>,
    /// Forward button pressed.
    pub on_forward: Callback<()>,
    /// Reload / stop button pressed.
    pub on_reload: Callback<()>,
    /// Address field text changed.
    pub on_address_changed: Callback<String>,
    /// Enter pressed or Go clicked.
    pub on_submit: Callback<()>,
    /// Vault button pressed.
    pub on_vault: Callback<()>,
    /// Settings button pressed.
    pub on_settings: Callback<()>,
}

/// Builds the live, interactive WinUI top bar with an editable Liquid Glass
/// address pill.
pub fn build_interactive(model: &TopBarModel, callbacks: TopBarCallbacks) -> View {
    let left_controls = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(4.0)
        .margin(Thickness::new(12.0, 0.0, 0.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(0)
        .children((
            symbol_button(
                if model.sidebar_visible {
                    Symbol::DockLeft
                } else {
                    Symbol::OpenPane
                },
                34.0,
                32.0,
                true,
                callbacks.on_sidebar,
            ),
            symbol_button(
                Symbol::Back,
                34.0,
                32.0,
                model.can_go_back,
                callbacks.on_back,
            ),
            symbol_button(
                Symbol::Forward,
                34.0,
                32.0,
                model.can_go_forward,
                callbacks.on_forward,
            ),
            symbol_button(
                if model.is_loading {
                    Symbol::Cancel
                } else {
                    Symbol::Refresh
                },
                34.0,
                32.0,
                true,
                callbacks.on_reload,
            ),
        ));

    let glyph = if model.security_glyph.is_empty() {
        "\u{E72E}"
    } else {
        model.security_glyph.as_str()
    };

    let address_input = TextBox::new()
        .text(model.url.clone())
        .placeholder_text("Search or enter website name")
        .background(Brush::from(Color::argb(0, 0, 0, 0)))
        .border_thickness(Thickness::uniform(0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .on_text_changed(callbacks.on_address_changed)
        .grid_column(1);

    let go_button = compact_button(30.0, 30.0, true, callbacks.on_submit.clone())
        .grid_column(2)
        .content(SymbolIcon::new().symbol(Symbol::Go));

    let address_grid = Grid::new()
        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
        .column_spacing(6.0)
        .key_accelerators(KeyAccelerators::new([KeyAccelerator::new(
            AcceleratorKey::Enter,
            AcceleratorModifiers::None,
            callbacks.on_submit,
        )]))
        .children((
            FontIcon::new()
                .glyph(glyph)
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(0),
            address_input,
            go_button,
        ));

    let address_pill = Border::new()
        .height(36.0)
        .corner_radius(CornerRadius::uniform(18.0))
        .background(Brush::from(Color::argb(0x1C, 0xFF, 0xFF, 0xFF)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x28, 0xFF, 0xFF, 0xFF)))
        .margin(Thickness::new(16.0, 0.0, 16.0, 0.0))
        .padding(Thickness::new(12.0, 0.0, 4.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(1)
        .content(address_grid);

    let right_controls = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(4.0)
        .margin(Thickness::new(0.0, 0.0, 12.0, 0.0))
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(2)
        .children((
            glyph_button(
                if model.vault_unlocked {
                    "\u{E785}"
                } else {
                    "\u{E72E}"
                },
                34.0,
                32.0,
                true,
                callbacks.on_vault,
            ),
            symbol_button(
                if model.settings_open {
                    Symbol::Cancel
                } else {
                    Symbol::More
                },
                34.0,
                32.0,
                true,
                callbacks.on_settings,
            ),
        ));

    Grid::new()
        .height(52.0)
        .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
        .background(Brush::from(Color::argb(0, 0, 0, 0)))
        .grid_row(0)
        .children((left_controls, address_pill, right_controls))
}

fn compact_button(width: f64, height: f64, enabled: bool, on_click: Callback<()>) -> Button {
    let overrides = ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    );
    Button::new()
        .width(width)
        .height(height)
        .style(ButtonStyle::Subtle)
        .resource_overrides(overrides)
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .is_enabled(enabled)
        .on_click(on_click)
}

fn symbol_button(
    symbol: Symbol,
    width: f64,
    height: f64,
    enabled: bool,
    on_click: Callback<()>,
) -> View {
    compact_button(width, height, enabled, on_click).content(SymbolIcon::new().symbol(symbol))
}

fn glyph_button(
    glyph: &str,
    width: f64,
    height: f64,
    enabled: bool,
    on_click: Callback<()>,
) -> View {
    compact_button(width, height, enabled, on_click).content(FontIcon::new().glyph(glyph))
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
    set_button_label(
        &mut tree,
        RELOAD_BUTTON_ID,
        if model.is_loading { "×" } else { "⟳" },
    );
    set_button_label(
        &mut tree,
        VAULT_BUTTON_ID,
        if model.vault_unlocked { "🔓" } else { "🔒" },
    );
    set_button_label(
        &mut tree,
        SIDEBAR_BUTTON_ID,
        if model.sidebar_visible { "◧" } else { "☰" },
    );
    set_button_label(
        &mut tree,
        SETTINGS_BUTTON_ID,
        if model.settings_open { "×" } else { "⋯" },
    );

    render::render(&tree, context, actions)
}

fn set_button_label(tree: &mut UiNode, button_id: &str, label: &str) {
    if let Some(node) = tree.find_mut(button_id) {
        if let Some(child) = node.children.first_mut() {
            child.set_attr("Text", label);
        } else {
            node.set_attr("Text", label);
        }
    }
}

/// Renders a boolean as the XAML spelling of `true` and `false`.
fn bool_text(value: bool) -> &'static str {
    if value { "True" } else { "False" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses() {
        let tree = xaml_loader::parse(TEMPLATE).expect("TopBar.xaml parses");
        assert_eq!(tree.element, "Grid");
    }

    #[test]
    fn template_contains_the_expected_controls() {
        let tree = xaml_loader::parse(TEMPLATE).expect("TopBar.xaml parses");
        assert!(tree.find(BACK_BUTTON_ID).is_some());
        assert!(tree.find(FORWARD_BUTTON_ID).is_some());
        assert!(tree.find(ADDRESS_FIELD_ID).is_some());
        assert!(tree.find(SETTINGS_BUTTON_ID).is_some());
    }
}
