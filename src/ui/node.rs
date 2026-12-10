//! The platform-neutral layout tree produced by the XAML loader.

/// A single element of a parsed layout.
///
/// The tree is deliberately dumb: it carries names, attributes and children,
/// and nothing else. Interpretation lives in [`crate::ui::render`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UiNode {
    /// Tag name, for example `Grid` or `TextBlock`.
    pub element: String,
    /// Attributes in document order.
    pub attributes: Vec<(String, String)>,
    /// Child elements.
    pub children: Vec<UiNode>,
    /// Concatenated text content, if any.
    pub text: Option<String>,
}

impl UiNode {
    /// Creates an empty element.
    pub fn new(element: impl Into<String>) -> Self {
        Self {
            element: element.into(),
            ..Self::default()
        }
    }

    /// Returns the value of `name`, if present.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Sets `name` to `value`, replacing any existing value.
    ///
    /// Returns `true` when an existing attribute was replaced.
    pub fn set_attr(&mut self, name: &str, value: impl Into<String>) -> bool {
        let value = value.into();
        for entry in &mut self.attributes {
            if entry.0 == name {
                entry.1 = value;
                return true;
            }
        }
        self.attributes.push((name.to_string(), value));
        false
    }

    /// Returns the text content of this element.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }

    /// Replaces the text content.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = Some(text.into());
    }

    /// The `x:Name` of this element, if it has one.
    pub fn id(&self) -> Option<&str> {
        self.attr("x:Name")
    }

    /// Iterates over the direct children with the given tag name.
    pub fn children_named<'a>(&'a self, element: &'a str) -> impl Iterator<Item = &'a UiNode> {
        self.children
            .iter()
            .filter(move |child| child.element == element)
    }

    /// Finds the first descendant (or self) carrying `x:Name` equal to `id`.
    pub fn find(&self, id: &str) -> Option<&UiNode> {
        if self.id() == Some(id) {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }

    /// Mutable counterpart of [`UiNode::find`].
    pub fn find_mut(&mut self, id: &str) -> Option<&mut UiNode> {
        if self.id() == Some(id) {
            return Some(self);
        }
        self.children
            .iter_mut()
            .find_map(|child| child.find_mut(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_round_trip() {
        let mut node = UiNode::new("TextBlock");
        assert!(!node.set_attr("Text", "hello"));
        assert_eq!(node.attr("Text"), Some("hello"));
        assert!(node.set_attr("Text", "world"));
        assert_eq!(node.attr("Text"), Some("world"));
        assert_eq!(node.attributes.len(), 1);
    }

    #[test]
    fn find_walks_the_whole_tree() {
        let mut root = UiNode::new("Grid");
        let mut child = UiNode::new("Button");
        child.set_attr("x:Name", "Go");
        root.children.push(child);
        assert!(root.find("Go").is_some());
        assert!(root.find("Missing").is_none());
    }
}
