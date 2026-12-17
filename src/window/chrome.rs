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
    top_bar_height: 48.0,
    compact_top_bar_height: 48.0,
    tab_strip_height: 38.0,
    caption_button_width: 42.0,
    caption_button_height: 30.0,
    resize_border_thickness: 6.0,
    drag_handle_height: 9.0,
    corner_radius: 10.0,
};

/// Backwards-compatible alias for [`CHRONOS_METRICS`].
#[allow(dead_code)]
pub const SAFARI_METRICS: ChromeMetrics = CHRONOS_METRICS;

/// Live horizontal geometry of the top bar (in DIPs) used to compute exact
/// non-interactive drag rectangles for `WM_NCHITTEST` (`HTCAPTION`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopBarDragLayout {
    pub top_bar_height: f64,
    pub sidebar_width: f64,
    pub brand_width: f64,
    pub left_controls_width: f64,
    pub right_controls_width: f64,
    pub compact_mode: bool,
    pub compact_content_width: f64,
    pub separate_pill_width: f64,
}

impl Default for TopBarDragLayout {
    fn default() -> Self {
        Self {
            top_bar_height: CHRONOS_METRICS.top_bar_height,
            sidebar_width: 0.0,
            brand_width: 110.0,
            left_controls_width: 240.0,
            right_controls_width: 350.0,
            compact_mode: true,
            compact_content_width: 396.0,
            separate_pill_width: 520.0,
        }
    }
}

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

/// Computes the non-interactive top-bar drag rectangles (in client DIPs) so
/// every empty space in the Liquid Glass bar—the `Chronos Navi` brand pill,
/// the top/bottom glass margins, and the open bar area between the address
/// capsule/tabs and right toolbar buttons—drags the window natively while
/// keeping all interactive controls clickable.
pub fn compute_top_bar_drag_rects(
    layout: &TopBarDragLayout,
    client_width: f64,
    is_maximized: bool,
    metrics: &ChromeMetrics,
) -> Vec<Rect> {
    let mut rects = Vec::with_capacity(6);
    let top_y = if is_maximized {
        0.0
    } else {
        metrics.resize_border_thickness
    };
    let bar_h = layout.top_bar_height.max(top_y);
    let usable_h = (bar_h - top_y).max(0.0);
    if usable_h <= 0.0 || client_width <= 0.0 {
        return rects;
    }

    let bar_left = layout.sidebar_width.clamp(0.0, client_width);
    let caption_total_w = metrics.caption_button_width * 3.0 + 8.0;
    let right_limit = (client_width - caption_total_w).max(bar_left);

    // 1. Sidebar header title area (left of the sidebar '+' button) when open.
    if bar_left > 56.0 {
        let sb_drag_w = (bar_left - 52.0).max(0.0);
        if sb_drag_w > 0.0 {
            rects.push(Rect {
                x: if is_maximized {
                    0.0
                } else {
                    metrics.resize_border_thickness
                },
                y: top_y,
                width: sb_drag_w,
                height: (42.0 - top_y).max(0.0),
            });
        }
    }

    // 2. Non-interactive `Chronos Navi` brand pill on the left of the top bar.
    let brand_w = layout.brand_width.min((right_limit - bar_left).max(0.0));
    if brand_w > 0.0 {
        rects.push(Rect {
            x: bar_left,
            y: top_y,
            width: brand_w,
            height: usable_h,
        });
    }

    // 3. Top & bottom glass margin strips above/below the 32 DIP controls.
    let btn_top = ((bar_h - 32.0) * 0.5).max(top_y);
    let btn_bottom = (bar_h - ((bar_h - 32.0) * 0.5)).min(bar_h);
    let margin_w = (right_limit - bar_left).max(0.0);
    if margin_w > 0.0 && btn_top > top_y {
        rects.push(Rect {
            x: bar_left,
            y: top_y,
            width: margin_w,
            height: btn_top - top_y,
        });
    }
    if margin_w > 0.0 && bar_h > btn_bottom {
        rects.push(Rect {
            x: bar_left,
            y: btn_bottom,
            width: margin_w,
            height: bar_h - btn_bottom,
        });
    }

    // 4. Open glass areas in the center column between left/center/right controls.
    let center_left = (bar_left + layout.left_controls_width).min(right_limit);
    let center_right = (client_width - layout.right_controls_width)
        .min(right_limit)
        .max(center_left);
    let center_w = center_right - center_left;
    if center_w > 0.0 {
        if layout.compact_mode {
            let drag_start = (center_left + layout.compact_content_width + 12.0).min(center_right);
            let gap_w = center_right - drag_start;
            if gap_w > 4.0 {
                rects.push(Rect {
                    x: drag_start,
                    y: top_y,
                    width: gap_w,
                    height: usable_h,
                });
            }
        } else {
            // Reserve a 16 DIP safety buffer on each side of the URL capsule so
            // WM_NCHITTEST never intercepts clicks on the '+' or Lock buttons.
            let pill_w = (layout.separate_pill_width + 32.0).min(center_w);
            let side_gap = ((center_w - pill_w) * 0.5).max(0.0);
            if side_gap > 4.0 {
                rects.push(Rect {
                    x: center_left,
                    y: top_y,
                    width: side_gap,
                    height: usable_h,
                });
                rects.push(Rect {
                    x: center_right - side_gap,
                    y: top_y,
                    width: side_gap,
                    height: usable_h,
                });
            }
        }
    }

    rects
}

/// Classifies a client-relative DIP coordinate for borderless `WM_NCHITTEST`
/// using the live [`TopBarDragLayout`].
pub fn hit_test_window_with_layout(
    input: HitTestInput,
    metrics: &ChromeMetrics,
    layout: &TopBarDragLayout,
) -> HitTestRegion {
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
        let mut effective = *layout;
        effective.top_bar_height = input.top_bar_height;
        let drag_rects =
            compute_top_bar_drag_rects(&effective, input.client_width, input.is_maximized, metrics);
        if drag_rects.iter().any(|r| r.contains(input.x, input.y)) {
            return HitTestRegion::Caption;
        }
    }

    HitTestRegion::Client
}

/// Classifies a client-relative DIP coordinate using default top-bar layout.
pub fn hit_test_window(input: HitTestInput, metrics: &ChromeMetrics) -> HitTestRegion {
    let layout = TopBarDragLayout {
        top_bar_height: input.top_bar_height,
        ..TopBarDragLayout::default()
    };
    hit_test_window_with_layout(input, metrics, &layout)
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
    fn hit_test_window_identifies_resize_edges_and_drag_regions() {
        let base = HitTestInput {
            x: 2.0,
            y: 2.0,
            client_width: 1440.0,
            client_height: 900.0,
            top_bar_height: 48.0,
            is_maximized: false,
        };
        assert_eq!(
            hit_test_window(base, &CHRONOS_METRICS),
            HitTestRegion::ResizeTopLeft
        );

        // Top glass strip above buttons drags the window.
        let drag = HitTestInput {
            x: 500.0,
            y: 7.0,
            ..base
        };
        assert_eq!(
            hit_test_window(drag, &CHRONOS_METRICS),
            HitTestRegion::Caption
        );

        // Brand badge on the left drags the window.
        let brand_drag = HitTestInput {
            x: 45.0,
            y: 24.0,
            ..base
        };
        assert_eq!(
            hit_test_window(brand_drag, &CHRONOS_METRICS),
            HitTestRegion::Caption
        );

        // Open space between compact strip and right controls drags the window.
        let empty_gap = HitTestInput {
            x: 820.0,
            y: 24.0,
            ..base
        };
        assert_eq!(
            hit_test_window(empty_gap, &CHRONOS_METRICS),
            HitTestRegion::Caption
        );

        // Interactive address pill remains Client so TextBox typing works.
        let address_bar = HitTestInput {
            x: 380.0,
            y: 24.0,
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
