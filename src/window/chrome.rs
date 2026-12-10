//! Geometry and `WM_NCHITTEST` hit-testing for the Chronos Navi borderless
//! Liquid Glass chrome.
//!
//! Chronos Navi draws its caption controls and drag regions inside the unified
//! top bar rather than using the legacy Win32 title bar. The metrics and
//! hit-test classifier below are shared by the WinUI top bar and the native
//! `WM_NCHITTEST` subclass in [`crate::window::host`].

/// Layout metrics for the unified borderless chrome, in device independent pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChromeMetrics {
    /// Height of the unified top bar in Separate mode.
    pub top_bar_height: f64,
    /// Height of the unified top bar in Compact mode.
    pub compact_top_bar_height: f64,
    /// Height of the floating tab strip in Separate mode.
    pub tab_strip_height: f64,
    /// Width of a caption button.
    pub caption_button_width: f64,
    /// Height of a caption button.
    pub caption_button_height: f64,
    /// Width of the outer resize grip along window edges, in DIPs.
    pub resize_border_thickness: f64,
    /// Height of the top grab handle above toolbar controls, in DIPs.
    pub drag_handle_height: f64,
    /// Radius of the rounded window corners.
    pub corner_radius: f64,
}

impl Default for ChromeMetrics {
    fn default() -> Self {
        CHRONOS_METRICS
    }
}

/// The metrics Chronos Navi uses for its Liquid Glass borderless chrome.
pub const CHRONOS_METRICS: ChromeMetrics = ChromeMetrics {
    top_bar_height: 52.0,
    compact_top_bar_height: 58.0,
    tab_strip_height: 36.0,
    caption_button_width: 42.0,
    caption_button_height: 30.0,
    resize_border_thickness: 6.0,
    drag_handle_height: 8.0,
    corner_radius: 10.0,
};

/// Backwards-compatible alias for [`CHRONOS_METRICS`].
#[allow(dead_code)]
pub const SAFARI_METRICS: ChromeMetrics = CHRONOS_METRICS;

/// An axis-aligned rectangle in device independent pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Distance from the left edge.
    pub x: f64,
    /// Distance from the top edge.
    pub y: f64,
    /// Width of the rectangle.
    pub width: f64,
    /// Height of the rectangle.
    pub height: f64,
}

impl Rect {
    /// Whether `(x, y)` lies inside the rectangle.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// The caption buttons, laid out right to left like Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionButton {
    /// Minimize.
    Minimize,
    /// Maximize and restore.
    Maximize,
    /// Close.
    Close,
}

/// Win32 `WM_NCHITTEST` regions returned by [`hit_test_window`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTestRegion {
    Client,
    Caption,
    ResizeLeft,
    ResizeRight,
    ResizeTop,
    ResizeTopLeft,
    ResizeTopRight,
    ResizeBottom,
    ResizeBottomLeft,
    ResizeBottomRight,
}

impl HitTestRegion {
    /// Converts this region into its Win32 `HT*` return code.
    pub fn to_win32_ht(self) -> isize {
        match self {
            Self::Client => 1,             // HTCLIENT
            Self::Caption => 2,            // HTCAPTION
            Self::ResizeLeft => 10,        // HTLEFT
            Self::ResizeRight => 11,       // HTRIGHT
            Self::ResizeTop => 12,         // HTTOP
            Self::ResizeTopLeft => 13,     // HTTOPLEFT
            Self::ResizeTopRight => 14,    // HTTOPRIGHT
            Self::ResizeBottom => 15,      // HTBOTTOM
            Self::ResizeBottomLeft => 16,  // HTBOTTOMLEFT
            Self::ResizeBottomRight => 17, // HTBOTTOMRIGHT
        }
    }

    /// Whether the WinUI child bridge should return `HTTRANSPARENT` so the
    /// parent top-level window handles native resizing or caption dragging.
    pub fn is_non_client_passthrough(self) -> bool {
        !matches!(self, Self::Client)
    }
}

/// Input parameters for [`hit_test_window`], all in device independent pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitTestInput {
    pub x: f64,
    pub y: f64,
    pub client_width: f64,
    pub client_height: f64,
    pub top_bar_height: f64,
    pub is_maximized: bool,
}

/// Classifies a client-relative DIP coordinate for borderless `WM_NCHITTEST`.
///
/// Interactive controls inside the top bar (navigation buttons, address pill,
/// toolbar actions, and integrated caption buttons) return [`HitTestRegion::Client`]
/// so WinUI handles pointer hover and clicks natively. The outer 6 DIP border
/// returns resize edges (when not maximized), and the top 8 DIP grab strip
/// above the toolbar returns [`HitTestRegion::Caption`] for native Windows 11
/// dragging, Aero Snap, and double-click maximize/restore.
pub fn hit_test_window(input: HitTestInput, metrics: &ChromeMetrics) -> HitTestRegion {
    if !input.is_maximized {
        let border = metrics.resize_border_thickness;
        let on_left = input.x < border;
        let on_right = input.x >= input.client_width - border;
        let on_top = input.y < border;
        let on_bottom = input.y >= input.client_height - border;

        match (on_left, on_right, on_top, on_bottom) {
            (true, _, true, _) => return HitTestRegion::ResizeTopLeft,
            (_, true, true, _) => return HitTestRegion::ResizeTopRight,
            (true, _, _, true) => return HitTestRegion::ResizeBottomLeft,
            (_, true, _, true) => return HitTestRegion::ResizeBottomRight,
            (true, _, _, _) => return HitTestRegion::ResizeLeft,
            (_, true, _, _) => return HitTestRegion::ResizeRight,
            (_, _, true, _) => return HitTestRegion::ResizeTop,
            (_, _, _, true) => return HitTestRegion::ResizeBottom,
            _ => {}
        }
    }

    if input.y >= 0.0 && input.y < input.top_bar_height {
        // Leave integrated caption buttons interactive for WinUI hover/click.
        if caption_button_at(input.x, input.y, input.client_width, metrics).is_some() {
            return HitTestRegion::Client;
        }
        // Top grab strip above controls allows effortless window dragging and
        // Aero Snap without intercepting clicks on buttons or the URL bar.
        if input.y < metrics.drag_handle_height {
            return HitTestRegion::Caption;
        }
    }

    HitTestRegion::Client
}

/// Computes the on-screen rectangles of the caption buttons.
///
/// `client_width` is the width of the window's client area in device
/// independent pixels. The buttons are anchored to the top right corner,
/// which is where the unified top bar places them.
pub fn caption_buttons(client_width: f64, metrics: &ChromeMetrics) -> Vec<(CaptionButton, Rect)> {
    let width = metrics.caption_button_width;
    let height = metrics.caption_button_height;
    let right = client_width;

    let close = Rect {
        x: right - width,
        y: 0.0,
        width,
        height,
    };
    let maximize = Rect {
        x: right - width * 2.0,
        y: 0.0,
        width,
        height,
    };
    let minimize = Rect {
        x: right - width * 3.0,
        y: 0.0,
        width,
        height,
    };

    vec![
        (CaptionButton::Minimize, minimize),
        (CaptionButton::Maximize, maximize),
        (CaptionButton::Close, close),
    ]
}

/// Returns the caption button under the given client area coordinates.
pub fn caption_button_at(
    x: f64,
    y: f64,
    client_width: f64,
    metrics: &ChromeMetrics,
) -> Option<CaptionButton> {
    caption_buttons(client_width, metrics)
        .into_iter()
        .find(|(_, rect)| rect.contains(x, y))
        .map(|(button, _)| button)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caption_buttons_are_anchored_to_the_right_edge() {
        let buttons = caption_buttons(1000.0, &CHRONOS_METRICS);
        let close = buttons
            .iter()
            .find(|(button, _)| *button == CaptionButton::Close)
            .expect("close button");
        assert_eq!(close.1.x + close.1.width, 1000.0);
    }

    #[test]
    fn hit_testing_finds_the_close_button() {
        assert_eq!(
            caption_button_at(980.0, 10.0, 1000.0, &CHRONOS_METRICS),
            Some(CaptionButton::Close)
        );
        assert_eq!(
            caption_button_at(400.0, 10.0, 1000.0, &CHRONOS_METRICS),
            None
        );
    }

    #[test]
    fn hit_test_window_identifies_resize_edges_and_drag_strip() {
        let base = HitTestInput {
            x: 2.0,
            y: 2.0,
            client_width: 1440.0,
            client_height: 900.0,
            top_bar_height: 52.0,
            is_maximized: false,
        };
        assert_eq!(
            hit_test_window(base, &CHRONOS_METRICS),
            HitTestRegion::ResizeTopLeft
        );

        let drag = HitTestInput {
            x: 500.0,
            y: 7.0,
            ..base
        };
        assert_eq!(
            hit_test_window(drag, &CHRONOS_METRICS),
            HitTestRegion::Caption
        );

        let address_bar = HitTestInput {
            x: 500.0,
            y: 26.0,
            ..base
        };
        assert_eq!(
            hit_test_window(address_bar, &CHRONOS_METRICS),
            HitTestRegion::Client
        );

        let maximized_top_edge = HitTestInput {
            x: 500.0,
            y: 2.0,
            is_maximized: true,
            ..base
        };
        assert_eq!(
            hit_test_window(maximized_top_edge, &CHRONOS_METRICS),
            HitTestRegion::Caption
        );
    }
}
