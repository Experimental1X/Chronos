//! The viewport that hosts the engine's native surface.
//!
//! The WinUI tree reserves a rectangle for the engine. Once the engine is
//! attached, its child window is parented into that rectangle and the
//! compositor takes over the region; the placeholder below is what the shell
//! renders until that happens.

use windows_reactor::{Border, Brush, Color, View};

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

/// The clean theme-matched backdrop rendered while a tab's native surface is
/// initializing so there is never a placeholder text flash.
pub fn placeholder_view(is_light: bool) -> View {
    let bg = if is_light {
        Color::rgb(0xF5, 0xF5, 0xF7)
    } else {
        Color::rgb(0x14, 0x16, 0x1C)
    };
    Border::new().background(Brush::from(bg)).into()
}
