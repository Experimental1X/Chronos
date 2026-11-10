//! The viewport that hosts the engine's native surface.
//!
//! The WinUI tree reserves a rectangle for the engine. Once the engine is
//! attached, its child window is parented into that rectangle and the
//! compositor takes over the region; the placeholder below is what the shell
//! renders until that happens.

use windows_reactor::{Border, Brush, Color, ContentControl, TextBlock, View};

use crate::engine::bindings::NativeSurface;

/// The state of the viewport.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ViewportState {
    /// Whether an engine surface is attached.
    pub attached: bool,
    /// The URL currently displayed.
    pub url: String,
}

/// The region reserved for the engine.
pub struct ViewportHost {
    surface: Option<NativeSurface>,
    state: ViewportState,
}

impl Default for ViewportHost {
    fn default() -> Self {
        Self::new()
    }
}

impl ViewportHost {
    /// Creates an empty viewport.
    pub fn new() -> Self {
        Self {
            surface: None,
            state: ViewportState::default(),
        }
    }

    /// Attaches an engine surface.
    ///
    /// The surface is inspected before it is stored: storing it moves it, and
    /// the state has to be read from it first.
    pub fn attach(&mut self, surface: NativeSurface) {
        self.state.attached = surface.is_attached();
        self.surface = Some(surface);
    }

    /// Detaches the engine surface.
    pub fn detach(&mut self) {
        self.surface = None;
        self.state.attached = false;
    }

    /// Navigates the attached engine.
    pub fn navigate(&mut self, url: &str) {
        if let Some(surface) = &self.surface {
            self.state.url = url.to_string();
            surface.navigate(url);
        }
    }

    /// The current viewport state.
    pub fn state(&self) -> &ViewportState {
        &self.state
    }

    /// The attached surface, if any.
    ///
    /// The surface is shared, so a clone of it can be handed to another
    /// component without transferring ownership away from the viewport.
    pub fn surface(&self) -> Option<&NativeSurface> {
        self.surface.as_ref()
    }
}

/// The placeholder rendered while no engine is attached.
///
/// It is deliberately neutral: a flat panel with a single line of text, so
/// that the Mica backdrop does not leak through the content area.
pub fn placeholder_view() -> View {
    let label = TextBlock::new()
        .text("Engine surface not attached")
        .font_size(13.0)
        .foreground(Brush::from(Color::rgb(0x8e, 0x8e, 0x93)));

    Border::new()
        .background(Brush::from(Color::rgb(0x1c, 0x1c, 0x1e)))
        .content(label)
}
