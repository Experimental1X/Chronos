//! The settings dropdown.
//!
//! Displays engine codec/hardening status, vault status, and quick test actions
//! when opened.

use windows_reactor::{
    Border, Brush, Button, Callback, ChildrenControl, Color, Component, ContentControl,
    CornerRadius, FontWeight, HorizontalAlignment, Key, LayoutControl, StackPanel, TextBlock,
    TextWrapping, Thickness, VerticalAlignment, View, ViewContext,
};

use crate::ui::{Actions, node::UiNode, render, xaml_loader};

/// Identifier of the vault status text.
pub const VAULT_STATUS_ID: &str = "SettingsVaultStatusText";
/// Identifier of the unlock button.
pub const UNLOCK_BUTTON_ID: &str = "SettingsVaultButton";
/// Identifier of the engine status text.
pub const ENGINE_STATUS_ID: &str = "SettingsEngineStatusText";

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
    /// Optional policy interception notice.
    pub policy_notice: Option<String>,
}

/// Callbacks for the interactive settings popover.
pub struct DropdownCallbacks {
    /// Toggle vault lock/unlock.
    pub on_toggle_vault: Callback<()>,
    /// Open the Start Page.
    pub on_open_start_page: Callback<()>,
    /// Open YouTube to validate 4K/8K codecs & hardware decode.
    pub on_open_youtube: Callback<()>,
    /// Dismiss the settings panel.
    pub on_close: Callback<()>,
}

/// Builds the interactive settings panel, or an empty view while closed.
pub fn build_interactive(model: &DropdownModel, callbacks: DropdownCallbacks) -> View {
    if !model.is_open {
        return View::empty();
    }

    let vault_status = if model.vault_unlocked {
        "Vault: Unlocked (Argon2id + AES-256-GCM)"
    } else {
        "Vault: Locked"
    };
    let engine_status = if model.engine_connected {
        "Engine: CEF 150 (Proprietary codecs + Ungoogled flags)"
    } else {
        "Engine: Initializing CEF surface..."
    };
    let vault_btn_label = if model.vault_unlocked {
        "Lock vault"
    } else {
        "Unlock vault"
    };

    let mut items = vec![
        TextBlock::new()
            .text("Chronos Navi Quick Actions")
            .font_size(14.0)
            .font_weight(FontWeight::SEMI_BOLD)
            .into(),
        TextBlock::new()
            .text(vault_status)
            .font_size(12.0)
            .text_wrapping(TextWrapping::Wrap)
            .into(),
        TextBlock::new()
            .text(engine_status)
            .font_size(12.0)
            .text_wrapping(TextWrapping::Wrap)
            .into(),
    ];

    if let Some(notice) = &model.policy_notice {
        items.push(
            TextBlock::new()
                .text(notice.clone())
                .font_size(11.0)
                .foreground(Brush::from(Color::rgb(0xFF, 0x9F, 0x0A)))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        );
    }

    items.push(
        Button::new()
            .height(30.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .on_click(callbacks.on_open_start_page)
            .content(TextBlock::new().text("Open Start Page").font_size(12.0)),
    );
    items.push(
        Button::new()
            .height(30.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .on_click(callbacks.on_open_youtube)
            .content(
                TextBlock::new()
                    .text("Open YouTube (4K/8K Codec Test)")
                    .font_size(12.0),
            ),
    );
    items.push(
        Button::new()
            .height(30.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .on_click(callbacks.on_toggle_vault)
            .content(TextBlock::new().text(vault_btn_label).font_size(12.0)),
    );
    items.push(
        Button::new()
            .height(30.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .on_click(callbacks.on_close)
            .content(TextBlock::new().text("Resume Browser").font_size(12.0)),
    );

    let keyed: Vec<(Key, View)> = items
        .into_iter()
        .enumerate()
        .map(|(index, view)| (Key::from(index), view))
        .collect();
    let panel = StackPanel::new().spacing(8.0).keyed_children(keyed);

    Border::new()
        .width(320.0)
        .corner_radius(CornerRadius::uniform(14.0))
        .background(Brush::from(Color::argb(0xEA, 0x24, 0x24, 0x28)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x30, 0xFF, 0xFF, 0xFF)))
        .margin(Thickness::uniform(16.0))
        .padding(Thickness::uniform(16.0))
        .horizontal_alignment(HorizontalAlignment::Right)
        .vertical_alignment(VerticalAlignment::Top)
        .content(panel)
}

/// Builds the dropdown from XAML. Returns an empty view while it is closed.
#[allow(dead_code)]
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
    if let Some(node) = tree.find_mut(ENGINE_STATUS_ID) {
        let status = if model.engine_connected {
            "Engine connected"
        } else {
            "Engine not attached"
        };
        node.set_attr("Text", status);
    }
    set_button_label(
        &mut tree,
        UNLOCK_BUTTON_ID,
        if model.vault_unlocked {
            "Lock vault"
        } else {
            "Unlock vault"
        },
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses() {
        let tree = xaml_loader::parse(TEMPLATE).expect("SettingsDropdown.xaml parses");
        assert!(tree.find(UNLOCK_BUTTON_ID).is_some());
    }
}
