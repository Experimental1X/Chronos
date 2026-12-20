//! The user interface layer.
//!
//! Layout is authored in XAML (see [`xaml`]), parsed by [`xaml_loader`] into a
//! platform-neutral [`node::UiNode`] tree, and then bound to live WinUI
//! controls by [`render`].
//!
//! Keeping the parse step separate from the render step means the markup can
//! be unit tested on any machine, and the renderer is the only module that
//! needs to know the WinUI control surface.
//!
//! ```text
//!  TopBar.xaml ──▶ xaml_loader ──▶ UiNode ──▶ render ──▶ windows_reactor::View
//!                       │                        ▲
//!                       └── pure, testable ───────┘
//!                                          actions (id ──▶ Message)
//! ```

pub mod dropdown;
pub mod floating;
pub mod motion;
pub mod node;
pub mod popovers;
pub mod render;
pub mod settings;
pub mod sidebar;
pub mod tabstrip;
pub mod topbar;
pub mod xaml_loader;

/// Action map: maps a control identifier to the message it dispatches.
///
/// The renderer looks an identifier up in this map when it encounters a
/// button, which keeps the XAML free of any code-behind.
#[derive(Debug, Clone)]
pub struct Actions<M> {
    entries: std::collections::HashMap<String, M>,
}

impl<M> Actions<M> {
    /// Creates an empty action map.
    pub fn new() -> Self {
        Self {
            entries: std::collections::HashMap::new(),
        }
    }

    /// Registers `message` for the control identified by `id`.
    #[must_use]
    pub fn with(mut self, id: impl Into<String>, message: M) -> Self {
        self.entries.insert(id.into(), message);
        self
    }

    /// Looks up the message registered for `id`.
    pub fn get(&self, id: &str) -> Option<&M> {
        self.entries.get(id)
    }
}

impl<M> Default for Actions<M> {
    fn default() -> Self {
        Self::new()
    }
}
