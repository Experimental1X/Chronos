//! The unified Safari 27 top bar.
//!
//! The bar merges Safari's toolbar, tab strip affordances and the address
//! field into a single translucent strip that sits on top of the Mica Alt
//! backdrop.

use windows_reactor::{Component, View, ViewContext};

use crate::ui::{render, xaml_loader, Actions};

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
    /// Current address bar contents.
    pub url: String,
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

/// Builds the top bar and binds it to `actions`.
pub fn build<C, M>(
    model: &TopBarModel,
    context: &mut ViewContext<C>,
    actions: &Actions<M>,
) -> View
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
        node.set_attr("Text", if model.is_loading { "×" } else { "⟳" });
    }
    if let Some(node) = tree.find_mut(VAULT_BUTTON_ID) {
        node.set_attr("Text", if model.vault_unlocked { "🔓" } else { "🔒" });
    }
    if let Some(node) = tree.find_mut(SIDEBAR_BUTTON_ID) {
        node.set_attr("Text", if model.sidebar_visible { "◧" } else { "☰" });
    }
    if let Some(node) = tree.find_mut(SETTINGS_BUTTON_ID) {
        node.set_attr("Text", if model.settings_open { "×" } else { "⋯" });
    }

    render::render(&tree, context, actions)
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
