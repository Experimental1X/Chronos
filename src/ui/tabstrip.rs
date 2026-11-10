//! The tab strip.
//!
//! Safari 27 renders tabs inside the unified top bar. This module keeps the
//! strip as its own layout so that the pinned / unpinned presentation can
//! diverge later without touching the toolbar markup.

use windows_reactor::{Component, View, ViewContext};

use crate::ui::{render, xaml_loader, Actions};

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
    /// Number of open tabs.
    pub tab_count: usize,
}

/// Builds the tab strip and binds it to `actions`.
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
