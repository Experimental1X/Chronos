//! True floating borderless WinUI 3 overlay popups (`Downloads` and
//! `Search Suggestions`) that hover cleanly above native CEF child HWNDs
//! without resizing or shifting the browser webpage.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, ChildrenControl, Color, Component, ComponentContext,
    ContentControl, CornerRadius, FontWeight, Grid, GridChildExt, GridLength, HorizontalAlignment,
    Image, Key, LayoutControl, Orientation, PathIcon, ResourceOverrides, ResourceValue,
    ScrollBarVisibility, ScrollViewer, StackPanel, TextBlock, TextTrimming, Thickness,
    VerticalAlignment, View, ViewContext, WindowBackdrop, WindowTheme, WindowVisuals,
};

use crate::app::SuggestionTarget;
use crate::window::{NativeWindow, host};

pub const DOWNLOADS_POPUP_TITLE_PREFIX: &str = "ChronosNaviDownloadsPopup";
pub const SUGGESTIONS_POPUP_TITLE_PREFIX: &str = "ChronosNaviSuggestionsPopup";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatingAnchor {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub width_dips: f64,
    pub height_dips: f64,
    pub caret_right_margin_dips: f64,
}

impl Default for FloatingAnchor {
    fn default() -> Self {
        Self {
            x: 100,
            y: 100,
            width: 368,
            height: 280,
            width_dips: 368.0,
            height_dips: 280.0,
            caret_right_margin_dips: 28.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloatingDownloadItem {
    pub id: u32,
    pub file_name: String,
    pub status_line: String,
    pub progress_fraction: f64,
    pub in_progress: bool,
    pub is_paused: bool,
    pub is_complete: bool,
    pub full_path: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloatingDownloadsState {
    pub version: u64,
    pub should_close: bool,
    pub is_light: bool,
    pub anchor: FloatingAnchor,
    pub items: Vec<FloatingDownloadItem>,
}

impl Default for FloatingDownloadsState {
    fn default() -> Self {
        Self {
            version: 0,
            should_close: false,
            is_light: false,
            anchor: FloatingAnchor::default(),
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FloatingDownloadsAction {
    PauseResume(u32),
    Cancel(u32),
    Reveal(String),
    ClearCompleted,
    Dismiss,
}

#[derive(Clone)]
pub struct FloatingDownloadsInput {
    pub window_title: String,
    pub state: Arc<Mutex<FloatingDownloadsState>>,
    pub on_action: Arc<dyn Fn(FloatingDownloadsAction) + Send + Sync>,
}

impl PartialEq for FloatingDownloadsInput {
    fn eq(&self, other: &Self) -> bool {
        self.window_title == other.window_title && Arc::ptr_eq(&self.state, &other.state)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FloatingDownloadsMsg {
    Poll,
    Action(FloatingDownloadsAction),
}

pub struct FloatingDownloadsWindow {
    window_title: String,
    state: Arc<Mutex<FloatingDownloadsState>>,
    on_action: Arc<dyn Fn(FloatingDownloadsAction) + Send + Sync>,
    snapshot: FloatingDownloadsState,
    popup_hwnd: Option<NativeWindow>,
    opened_at: Instant,
    closed: bool,
}

impl Component for FloatingDownloadsWindow {
    type Input = FloatingDownloadsInput;
    type Message = FloatingDownloadsMsg;

    fn create(input: &Self::Input, context: &ComponentContext<Self>) -> Self {
        let snapshot = input.state.lock().map(|g| g.clone()).unwrap_or_default();
        schedule_downloads_poll(context);
        Self {
            window_title: input.window_title.clone(),
            state: Arc::clone(&input.state),
            on_action: Arc::clone(&input.on_action),
            snapshot,
            popup_hwnd: None,
            opened_at: Instant::now(),
            closed: false,
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let is_light = self.snapshot.is_light;
        context.window_title(self.window_title.clone());
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(WindowBackdrop::Acrylic)
                .client_size(
                    self.snapshot.anchor.width_dips,
                    self.snapshot.anchor.height_dips,
                )
                .theme(if is_light {
                    WindowTheme::Light
                } else {
                    WindowTheme::Dark
                }),
        );

        let card_bg = if is_light {
            Color::argb(0xF6, 0xF5, 0xF5, 0xF7)
        } else {
            Color::argb(0xF2, 0x1E, 0x20, 0x28)
        };
        let card_border = if is_light {
            Color::rgb(0xD2, 0xD2, 0xD7)
        } else {
            Color::argb(0x3C, 0xFF, 0xFF, 0xFF)
        };
        let row_bg = if is_light {
            Color::rgb(0xFF, 0xFF, 0xFF)
        } else {
            Color::argb(0x18, 0xFF, 0xFF, 0xFF)
        };
        let primary_fg = if is_light {
            Color::rgb(0x1D, 0x1D, 0x1F)
        } else {
            Color::rgb(0xF5, 0xF5, 0xF7)
        };
        let secondary_fg = if is_light {
            Color::rgb(0x6E, 0x6E, 0x73)
        } else {
            Color::rgb(0x98, 0x98, 0x9F)
        };
        let track_bg = if is_light {
            Color::argb(0x20, 0x00, 0x00, 0x00)
        } else {
            Color::argb(0x28, 0xFF, 0xFF, 0xFF)
        };

        let count_text = match self.snapshot.items.len() {
            0 => "No recent downloads".to_owned(),
            1 => "1 download".to_owned(),
            n => format!("{n} downloads"),
        };

        let header = Grid::new()
            .columns([GridLength::Star(1.0), GridLength::Auto])
            .grid_row(0)
            .children((
                StackPanel::new().grid_column(0).children((
                    TextBlock::new()
                        .text("Downloads")
                        .font_size(14.5)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(Brush::from(primary_fg)),
                    TextBlock::new()
                        .text(count_text)
                        .font_size(11.0)
                        .foreground(Brush::from(secondary_fg)),
                )),
                Button::new()
                    .min_width(0.0)
                    .min_height(0.0)
                    .width(30.0)
                    .height(26.0)
                    .style(ButtonStyle::Subtle)
                    .resource_overrides(zero_padding())
                    .horizontal_content_alignment(HorizontalAlignment::Center)
                    .vertical_content_alignment(VerticalAlignment::Center)
                    .grid_column(1)
                    .on_click(context.message(FloatingDownloadsMsg::Action(
                        FloatingDownloadsAction::Dismiss,
                    )))
                    .content(
                        PathIcon::new()
                            .data("M 3.9,2.8 L 8,6.9 L 12.1,2.8 L 13.2,3.9 L 9.1,8 L 13.2,12.1 L 12.1,13.2 L 8,9.1 L 3.9,13.2 L 2.8,12.1 L 6.9,8 L 2.8,3.9 Z")
                            .width(12.0)
                            .height(12.0),
                    ),
            ));

        let mut list_rows: Vec<(Key, View)> = Vec::new();
        if self.snapshot.items.is_empty() {
            list_rows.push((
                Key::from("empty"),
                Border::new()
                    .corner_radius(CornerRadius::uniform(10.0))
                    .background(Brush::from(row_bg))
                    .padding(Thickness::new(12.0, 14.0, 12.0, 14.0))
                    .content(
                        TextBlock::new()
                            .text("Downloaded files will appear here with live progress and quick controls.")
                            .font_size(11.5)
                            .foreground(Brush::from(secondary_fg)),
                    )
                    .into(),
            ));
        } else {
            for item in &self.snapshot.items {
                let mut detail_children: Vec<(Key, View)> = vec![
                    (
                        Key::from("name"),
                        TextBlock::new()
                            .text(item.file_name.clone())
                            .font_size(12.5)
                            .font_weight(FontWeight::SEMI_BOLD)
                            .foreground(Brush::from(primary_fg))
                            .max_lines(1)
                            .text_trimming(TextTrimming::CharacterEllipsis)
                            .into(),
                    ),
                    (
                        Key::from("status"),
                        TextBlock::new()
                            .text(item.status_line.clone())
                            .font_size(10.5)
                            .foreground(Brush::from(secondary_fg))
                            .max_lines(1)
                            .text_trimming(TextTrimming::CharacterEllipsis)
                            .into(),
                    ),
                ];

                if item.in_progress {
                    let bar_w = (item.progress_fraction.clamp(0.05, 1.0) * 192.0).round();
                    detail_children.push((
                        Key::from("bar"),
                        Border::new()
                            .width(192.0)
                            .height(4.0)
                            .corner_radius(CornerRadius::uniform(2.0))
                            .background(Brush::from(track_bg))
                            .margin(Thickness::new(0.0, 3.0, 0.0, 0.0))
                            .horizontal_alignment(HorizontalAlignment::Left)
                            .content(
                                Border::new()
                                    .width(bar_w)
                                    .height(4.0)
                                    .corner_radius(CornerRadius::uniform(2.0))
                                    .background(Brush::from(Color::rgb(0x0A, 0x84, 0xFF)))
                                    .horizontal_alignment(HorizontalAlignment::Left),
                            )
                            .into(),
                    ));
                }

                let mut action_btns: Vec<(Key, View)> = Vec::new();
                if item.in_progress {
                    let pause_glyph = if item.is_paused {
                        "M 4,2.5 L 12.5,8 L 4,13.5 Z"
                    } else {
                        "M 4,2.5 H 6.5 V 13.5 H 4 Z M 9.5,2.5 H 12 V 13.5 H 9.5 Z"
                    };
                    action_btns.push((
                        Key::from("pause"),
                        Button::new()
                            .min_width(0.0)
                            .min_height(0.0)
                            .width(28.0)
                            .height(26.0)
                            .style(ButtonStyle::Subtle)
                            .resource_overrides(zero_padding())
                            .horizontal_content_alignment(HorizontalAlignment::Center)
                            .vertical_content_alignment(VerticalAlignment::Center)
                            .on_click(context.message(FloatingDownloadsMsg::Action(
                                FloatingDownloadsAction::PauseResume(item.id),
                            )))
                            .content(PathIcon::new().data(pause_glyph).width(12.0).height(12.0))
                            .into(),
                    ));
                    action_btns.push((
                        Key::from("cancel"),
                        Button::new()
                            .min_width(0.0)
                            .min_height(0.0)
                            .width(28.0)
                            .height(26.0)
                            .style(ButtonStyle::Subtle)
                            .resource_overrides(zero_padding())
                            .horizontal_content_alignment(HorizontalAlignment::Center)
                            .vertical_content_alignment(VerticalAlignment::Center)
                            .on_click(context.message(FloatingDownloadsMsg::Action(
                                FloatingDownloadsAction::Cancel(item.id),
                            )))
                            .content(
                                PathIcon::new()
                                    .data("M 3.9,2.8 L 8,6.9 L 12.1,2.8 L 13.2,3.9 L 9.1,8 L 13.2,12.1 L 12.1,13.2 L 8,9.1 L 3.9,13.2 L 2.8,12.1 L 6.9,8 L 2.8,3.9 Z")
                                    .width(11.0)
                                    .height(11.0),
                            )
                            .into(),
                    ));
                }
                if !item.full_path.is_empty() {
                    action_btns.push((
                        Key::from("reveal"),
                        Button::new()
                            .min_width(0.0)
                            .min_height(0.0)
                            .width(28.0)
                            .height(26.0)
                            .style(ButtonStyle::Subtle)
                            .resource_overrides(zero_padding())
                            .horizontal_content_alignment(HorizontalAlignment::Center)
                            .vertical_content_alignment(VerticalAlignment::Center)
                            .on_click(context.message(FloatingDownloadsMsg::Action(
                                FloatingDownloadsAction::Reveal(item.full_path.clone()),
                            )))
                            .content(
                                PathIcon::new()
                                    .data("M 2,4 A 1,1 0 0 1 3,3 H 6.6 L 8,4.6 H 13 A 1,1 0 0 1 14,5.6 V 12 A 1,1 0 0 1 13,13 H 3 A 1,1 0 0 1 2,12 Z M 3.2,5.8 V 11.8 H 12.8 V 5.8 Z")
                                    .width(13.0)
                                    .height(13.0),
                            )
                            .into(),
                    ));
                }

                let file_badge = Border::new()
                    .width(28.0)
                    .height(28.0)
                    .corner_radius(CornerRadius::uniform(7.0))
                    .background(Brush::from(Color::argb(0x24, 0x0A, 0x84, 0xFF)))
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(0)
                    .content(
                        PathIcon::new()
                            .data("M 4,2 H 9.5 L 13,5.5 V 13.5 A 1,1 0 0 1 12,14.5 H 4 A 1,1 0 0 1 3,13.5 V 3 A 1,1 0 0 1 4,2 Z M 4.4,3.4 V 13.1 H 11.6 V 6.2 H 8.8 V 3.4 Z")
                            .width(14.0)
                            .height(14.0),
                    );

                let row_card = Border::new()
                    .corner_radius(CornerRadius::uniform(10.0))
                    .background(Brush::from(row_bg))
                    .border_thickness(Thickness::uniform(1.0))
                    .border_brush(Brush::from(if is_light {
                        Color::argb(0x16, 0x00, 0x00, 0x00)
                    } else {
                        Color::argb(0x18, 0xFF, 0xFF, 0xFF)
                    }))
                    .padding(Thickness::new(10.0, 8.0, 8.0, 8.0))
                    .content(
                        Grid::new()
                            .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
                            .column_spacing(10.0)
                            .children((
                                file_badge,
                                StackPanel::new()
                                    .spacing(2.0)
                                    .vertical_alignment(VerticalAlignment::Center)
                                    .grid_column(1)
                                    .keyed_children(detail_children),
                                StackPanel::new()
                                    .orientation(Orientation::Horizontal)
                                    .spacing(2.0)
                                    .vertical_alignment(VerticalAlignment::Center)
                                    .grid_column(2)
                                    .keyed_children(action_btns),
                            )),
                    );

                list_rows.push((Key::from(format!("dl-{}", item.id)), row_card.into()));
            }
        }

        let scroll = ScrollViewer::new()
            .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .grid_row(1)
            .content(StackPanel::new().spacing(6.0).keyed_children(list_rows));

        let clear_btn = Button::new()
            .height(32.0)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Center)
            .grid_row(2)
            .on_click(context.message(FloatingDownloadsMsg::Action(
                FloatingDownloadsAction::ClearCompleted,
            )))
            .content(
                TextBlock::new()
                    .text("Clear Completed Downloads")
                    .font_size(12.0)
                    .foreground(Brush::from(primary_fg)),
            );

        // Subtle Safari top caret arrow aligned under the toolbar Downloads button.
        let caret = Border::new()
            .horizontal_alignment(HorizontalAlignment::Right)
            .margin(Thickness::new(
                0.0,
                0.0,
                self.snapshot.anchor.caret_right_margin_dips,
                0.0,
            ))
            .grid_row(0)
            .content(
                PathIcon::new()
                    .data("M 0,7 L 7,0 L 14,7 Z")
                    .width(14.0)
                    .height(7.0),
            );

        let card = Border::new()
            .corner_radius(CornerRadius::uniform(14.0))
            .background(Brush::from(card_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(card_border))
            .padding(Thickness::new(14.0, 12.0, 14.0, 12.0))
            .grid_row(1)
            .content(
                Grid::new()
                    .rows([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
                    .row_spacing(10.0)
                    .children((header, scroll, clear_btn)),
            );

        Grid::new()
            .rows([GridLength::Auto, GridLength::Star(1.0)])
            .children((caret, card))
            .into()
    }

    fn update(&mut self, message: Self::Message, context: &ComponentContext<Self>) {
        match message {
            FloatingDownloadsMsg::Action(action) => {
                let is_dismiss = matches!(action, FloatingDownloadsAction::Dismiss);
                (self.on_action)(action);
                if is_dismiss && !self.closed {
                    self.closed = true;
                    let _ = context.window().request_close();
                }
            }
            FloatingDownloadsMsg::Poll => {
                if self.closed {
                    return;
                }
                let latest = self
                    .state
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| self.snapshot.clone());
                if latest.should_close {
                    self.closed = true;
                    let _ = context.window().request_close();
                    return;
                }

                let anchor_changed = latest.anchor != self.snapshot.anchor;
                let theme_changed = latest.is_light != self.snapshot.is_light;
                if latest.version != self.snapshot.version {
                    self.snapshot = latest;
                }

                if self.popup_hwnd.is_none()
                    && let Some(win) = host::find_window_by_title(&self.window_title)
                {
                    let a = self.snapshot.anchor;
                    host::configure_floating_popup_window(
                        win,
                        a.x,
                        a.y,
                        a.width,
                        a.height,
                        false,
                        !self.snapshot.is_light,
                    );
                    self.popup_hwnd = Some(win);
                } else if let Some(win) = self.popup_hwnd {
                    if anchor_changed {
                        let a = self.snapshot.anchor;
                        host::reposition_floating_popup_window(
                            win, a.x, a.y, a.width, a.height, false,
                        );
                    }
                    if theme_changed {
                        host::set_window_dark_titlebar(win, !self.snapshot.is_light);
                    }
                    if self.opened_at.elapsed() >= Duration::from_millis(280)
                        && !host::is_window_foreground(win)
                    {
                        self.closed = true;
                        (self.on_action)(FloatingDownloadsAction::Dismiss);
                        let _ = context.window().request_close();
                        return;
                    }
                }

                schedule_downloads_poll(context);
            }
        }
    }
}

fn schedule_downloads_poll(context: &ComponentContext<FloatingDownloadsWindow>) {
    let _task = context.spawn_background(move |token| {
        if !token.is_cancelled() {
            std::thread::sleep(Duration::from_millis(40));
        }
        FloatingDownloadsMsg::Poll
    });
}

// =============================================================================
// Floating Smart Search Suggestions Popup (Non-Activating)
// =============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct FloatingSuggestionItem {
    pub section: &'static str,
    pub title: String,
    pub subtitle: String,
    pub is_selected: bool,
    pub favicon_path: Option<PathBuf>,
    pub target: SuggestionTarget,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloatingSuggestionsState {
    pub version: u64,
    pub should_close: bool,
    pub is_light: bool,
    pub owner_window: Option<NativeWindow>,
    pub top_bar_px: i32,
    pub anchor: FloatingAnchor,
    pub items: Vec<FloatingSuggestionItem>,
}

impl Default for FloatingSuggestionsState {
    fn default() -> Self {
        Self {
            version: 0,
            should_close: false,
            is_light: false,
            owner_window: None,
            top_bar_px: 52,
            anchor: FloatingAnchor::default(),
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FloatingSuggestionsAction {
    Activate(SuggestionTarget),
    Dismiss,
}

#[derive(Clone)]
pub struct FloatingSuggestionsInput {
    pub window_title: String,
    pub state: Arc<Mutex<FloatingSuggestionsState>>,
    pub on_action: Arc<dyn Fn(FloatingSuggestionsAction) + Send + Sync>,
}

impl PartialEq for FloatingSuggestionsInput {
    fn eq(&self, other: &Self) -> bool {
        self.window_title == other.window_title && Arc::ptr_eq(&self.state, &other.state)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FloatingSuggestionsMsg {
    Poll,
    Activate(SuggestionTarget),
}

pub struct FloatingSuggestionsWindow {
    window_title: String,
    state: Arc<Mutex<FloatingSuggestionsState>>,
    on_action: Arc<dyn Fn(FloatingSuggestionsAction) + Send + Sync>,
    snapshot: FloatingSuggestionsState,
    popup_hwnd: Option<NativeWindow>,
    opened_at: Instant,
    closed: bool,
}

impl Component for FloatingSuggestionsWindow {
    type Input = FloatingSuggestionsInput;
    type Message = FloatingSuggestionsMsg;

    fn create(input: &Self::Input, context: &ComponentContext<Self>) -> Self {
        let snapshot = input.state.lock().map(|g| g.clone()).unwrap_or_default();
        schedule_suggestions_poll(context);
        Self {
            window_title: input.window_title.clone(),
            state: Arc::clone(&input.state),
            on_action: Arc::clone(&input.on_action),
            snapshot,
            popup_hwnd: None,
            opened_at: Instant::now(),
            closed: false,
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let is_light = self.snapshot.is_light;
        context.window_title(self.window_title.clone());
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(WindowBackdrop::Acrylic)
                .client_size(
                    self.snapshot.anchor.width_dips,
                    self.snapshot.anchor.height_dips,
                )
                .theme(if is_light {
                    WindowTheme::Light
                } else {
                    WindowTheme::Dark
                }),
        );

        let card_bg = if is_light {
            Color::argb(0xF8, 0xF5, 0xF5, 0xF7)
        } else {
            Color::argb(0xF4, 0x1D, 0x1F, 0x27)
        };
        let card_border = if is_light {
            Color::rgb(0xD2, 0xD2, 0xD7)
        } else {
            Color::argb(0x3C, 0xFF, 0xFF, 0xFF)
        };
        let primary_fg = if is_light {
            Color::rgb(0x1D, 0x1D, 0x1F)
        } else {
            Color::rgb(0xF5, 0xF5, 0xF7)
        };
        let secondary_fg = if is_light {
            Color::rgb(0x6E, 0x6E, 0x73)
        } else {
            Color::rgb(0x98, 0x98, 0x9F)
        };

        let mut rows: Vec<(Key, View)> = Vec::new();
        let mut last_section = "";

        for (idx, item) in self.snapshot.items.iter().enumerate() {
            if item.section != last_section {
                last_section = item.section;
                rows.push((
                    Key::from(format!("sec-{idx}")),
                    TextBlock::new()
                        .text(item.section)
                        .font_size(10.5)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(Brush::from(secondary_fg))
                        .margin(Thickness::new(
                            10.0,
                            if idx == 0 { 2.0 } else { 8.0 },
                            10.0,
                            2.0,
                        ))
                        .into(),
                ));
            }

            let leading: View = if let Some(path) = item.favicon_path.as_ref()
                && let Ok(img) = Image::new().source_file(path)
            {
                img.width(15.0)
                    .height(15.0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(0)
                    .into()
            } else {
                let glyph = if item.section == "Search Suggestions" {
                    "M 7,2 A 5,5 0 1 0 10.2,10.8 L 13.5,14.1 L 14.5,13.1 L 11.2,9.8 A 5,5 0 0 0 7,2 Z M 7,3.4 A 3.6,3.6 0 1 1 7,10.6 A 3.6,3.6 0 1 1 7,3.4 Z"
                } else {
                    "M 8,2 A 6,6 0 1 0 8,14 A 6,6 0 1 0 8,2 Z M 8,3.3 C 9.3,3.3 10.4,5.3 10.5,7.3 H 5.5 C 5.6,5.3 6.7,3.3 8,3.3 Z M 5.5,8.7 H 10.5 C 10.4,10.7 9.3,12.7 8,12.7 C 6.7,12.7 5.6,10.7 5.5,8.7 Z"
                };
                PathIcon::new()
                    .data(glyph)
                    .width(14.0)
                    .height(14.0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(0)
                    .into()
            };

            let title_fg = if item.is_selected && !is_light {
                Color::rgb(0xFF, 0xFF, 0xFF)
            } else {
                primary_fg
            };

            let text_col: View = if item.subtitle.is_empty() {
                TextBlock::new()
                    .text(item.title.clone())
                    .font_size(12.5)
                    .foreground(Brush::from(title_fg))
                    .max_lines(1)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(1)
                    .into()
            } else {
                StackPanel::new()
                    .spacing(1.0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(1)
                    .children((
                        TextBlock::new()
                            .text(item.title.clone())
                            .font_size(12.5)
                            .font_weight(FontWeight::SEMI_BOLD)
                            .foreground(Brush::from(title_fg))
                            .max_lines(1)
                            .text_trimming(TextTrimming::CharacterEllipsis),
                        TextBlock::new()
                            .text(item.subtitle.clone())
                            .font_size(10.5)
                            .foreground(Brush::from(secondary_fg))
                            .max_lines(1)
                            .text_trimming(TextTrimming::CharacterEllipsis),
                    ))
                    .into()
            };

            let row_bg = if item.is_selected {
                if is_light {
                    Color::argb(0x2A, 0x0A, 0x84, 0xFF)
                } else {
                    Color::argb(0x52, 0x0A, 0x84, 0xFF)
                }
            } else {
                Color::argb(0x00, 0x00, 0x00, 0x00)
            };

            rows.push((
                Key::from(format!("row-{idx}")),
                Border::new()
                    .corner_radius(CornerRadius::uniform(8.0))
                    .background(Brush::from(row_bg))
                    .content(
                        Button::new()
                            .min_height(32.0)
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .horizontal_content_alignment(HorizontalAlignment::Stretch)
                            .style(ButtonStyle::Subtle)
                            .resource_overrides(zero_padding())
                            .on_click(
                                context
                                    .message(FloatingSuggestionsMsg::Activate(item.target.clone())),
                            )
                            .content(
                                Border::new()
                                    .padding(Thickness::new(10.0, 5.0, 10.0, 5.0))
                                    .content(
                                        Grid::new()
                                            .columns([GridLength::Auto, GridLength::Star(1.0)])
                                            .column_spacing(10.0)
                                            .children((leading, text_col)),
                                    ),
                            ),
                    )
                    .into(),
            ));
        }

        Border::new()
            .corner_radius(CornerRadius::uniform(14.0))
            .background(Brush::from(card_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(card_border))
            .padding(Thickness::new(8.0, 8.0, 8.0, 8.0))
            .content(
                ScrollViewer::new()
                    .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
                    .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                    .content(StackPanel::new().spacing(2.0).keyed_children(rows)),
            )
            .into()
    }

    fn update(&mut self, message: Self::Message, context: &ComponentContext<Self>) {
        match message {
            FloatingSuggestionsMsg::Activate(target) => {
                if !self.closed {
                    self.closed = true;
                    (self.on_action)(FloatingSuggestionsAction::Activate(target));
                    let _ = context.window().request_close();
                }
            }
            FloatingSuggestionsMsg::Poll => {
                if self.closed {
                    return;
                }
                let latest = self
                    .state
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| self.snapshot.clone());
                if latest.should_close || latest.items.is_empty() {
                    self.closed = true;
                    let _ = context.window().request_close();
                    return;
                }

                let anchor_changed = latest.anchor != self.snapshot.anchor;
                let theme_changed = latest.is_light != self.snapshot.is_light;
                if latest.version != self.snapshot.version {
                    self.snapshot = latest;
                }

                if self.popup_hwnd.is_none()
                    && let Some(win) = host::find_window_by_title(&self.window_title)
                {
                    let a = self.snapshot.anchor;
                    host::configure_floating_popup_window(
                        win,
                        a.x,
                        a.y,
                        a.width,
                        a.height,
                        true,
                        !self.snapshot.is_light,
                    );
                    self.popup_hwnd = Some(win);
                } else if let Some(win) = self.popup_hwnd {
                    if anchor_changed {
                        let a = self.snapshot.anchor;
                        host::reposition_floating_popup_window(
                            win, a.x, a.y, a.width, a.height, true,
                        );
                    }
                    if theme_changed {
                        host::set_window_dark_titlebar(win, !self.snapshot.is_light);
                    }
                    if self.opened_at.elapsed() >= Duration::from_millis(220)
                        && let Some(owner) = self.snapshot.owner_window
                    {
                        let owner_lost_focus =
                            !host::is_window_foreground(owner) && !host::is_window_foreground(win);
                        let clicked_outside = host::is_click_outside_popup_and_topbar(
                            win,
                            owner,
                            self.snapshot.top_bar_px,
                        );
                        if owner_lost_focus || clicked_outside {
                            self.closed = true;
                            (self.on_action)(FloatingSuggestionsAction::Dismiss);
                            let _ = context.window().request_close();
                            return;
                        }
                    }
                }

                schedule_suggestions_poll(context);
            }
        }
    }
}

fn schedule_suggestions_poll(context: &ComponentContext<FloatingSuggestionsWindow>) {
    let _task = context.spawn_background(move |token| {
        if !token.is_cancelled() {
            std::thread::sleep(Duration::from_millis(40));
        }
        FloatingSuggestionsMsg::Poll
    });
}

fn zero_padding() -> ResourceOverrides {
    ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    )
}
