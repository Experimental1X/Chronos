//! The settings dropdown.
//!
//! The dropdown is rendered as a popover panel that is composed into the
//! visual tree when it is open. Phase 1 renders it inline; wiring it to a
//! `Flyout` anchor (so that it dismisses on outside click) is a phase 2 item
//! tracked in the roadmap.

use windows_reactor::{Component, View, ViewContext};

use crate::ui::{render, xaml_loader, Actions};

/// Identifier of the vault status text.
pub const VAULT_STATUS_ID: &str = "SettingsVaultStatusText";
/// Identifier of the unlock button.
pub const UNLOCK_BUTTON_ID: &str = "SettingsVaultButton";

/// The markup template.
const TEMPLATE: &str = include_str!("xaml/SettingsDropdown.xaml");

/// State rendered by the dropdown.
#[derive(Debug, Clone, Default)]
pub struct DropdownModel {
    /// Whether the dropdown is open.
    pub is_open: bool,
    /// Whether the vault is unlocked.
    pub vault_unlocked: bool,
    /// Whether the engine is connected to its native surface.
    pub engine_connected: bool,
}

/// Builds the dropdown. Returns an empty view while it is closed.
pub fn build<C, M>(
    model: &DropdownModel,
    context: &mut ViewContext<C>,
    actions: &Actions<M>,
) -> View
where
    C: Component<Message = M>,
    M: Clone,
{
    if !model.is_open {
        return View::empty();
    }

    let mut tree = xaml_loader::parse(TEMPLATE).expect("SettingsDropdown.xaml is well formed");

    if let Some(node) = tree.find_mut(VAULT_STATUS_ID) {
        let status = if model.vault_unlocked {
            "Vault unlocked"
        } else {
            "Vault locked"
        };
        node.set_attr("Text", status);
    }
    if let Some(node) = tree.find_mut(UNLOCK_BUTTON_ID) {
        let label = if model.vault_unlocked {
            "Lock vault"
        } else {
            "Unlock vault"
        };
        node.set_attr("Text", label);
    }

    render::render(&tree, context, actions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses() {
        let tree = xaml_loader::parse(TEMPLATE).expect("SettingsDropdown.xaml parses");
        assert!(tree.find(UNLOCK_BUTTON_ID).is_some());
    }
}
