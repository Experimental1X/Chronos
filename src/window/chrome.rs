//! Geometry of the Chronos Navi Liquid Glass chrome.
//!
//! Chronos Navi draws its caption controls inside the top bar rather than in a
//! separate title bar. The metrics below describe the layout the shell
//! reproduces, and they are shared by the renderer and by the native
//! hit-testing that phase 2 adds.

/// Layout metrics for the unified chrome, in device independent pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChromeMetrics {
    /// Height of the unified top bar.
    pub top_bar_height: f64,
    /// Height of the tab strip.
    pub tab_strip_height: f64,
    /// Width of a caption button.
    pub caption_button_width: f64,
    /// Height of a caption button.
    pub caption_button_height: f64,
    /// Radius of the rounded window corners.
    pub corner_radius: f64,
}

impl Default for ChromeMetrics {
    fn default() -> Self {
        Self {
            top_bar_height: 52.0,
            tab_strip_height: 36.0,
            caption_button_width: 46.0,
            caption_button_height: 32.0,
            corner_radius: 10.0,
        }
    }
}

/// The metrics Chronos Navi uses for its Liquid Glass chrome.
pub const SAFARI_METRICS: ChromeMetrics = ChromeMetrics {
    top_bar_height: 52.0,
    tab_strip_height: 36.0,
    caption_button_width: 46.0,
    caption_button_height: 32.0,
    corner_radius: 10.0,
};

/// An axis aligned rectangle in device independent pixels.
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
    /// Minimise.
    Minimize,
    /// Maximise and restore.
    Maximize,
    /// Close.
    Close,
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
        let buttons = caption_buttons(1000.0, &SAFARI_METRICS);
        let close = buttons
            .iter()
            .find(|(button, _)| *button == CaptionButton::Close)
            .expect("close button");
        assert_eq!(close.1.x + close.1.width, 1000.0);
    }

    #[test]
    fn hit_testing_finds_the_close_button() {
        assert_eq!(
            caption_button_at(980.0, 10.0, 1000.0, &SAFARI_METRICS),
            Some(CaptionButton::Close)
        );
        assert_eq!(
            caption_button_at(400.0, 10.0, 1000.0, &SAFARI_METRICS),
            None
        );
    }
}
