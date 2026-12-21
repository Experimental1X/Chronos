//! True floating borderless WinUI 3 overlay popups (`Downloads` and
//! `Search Suggestions`) that hover cleanly above native CEF child HWNDs
//! without resizing or shifting the browser webpage.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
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
use crate::privacy::blocker::SitePrivacyReport;
use crate::state::SettingsPane;
use crate::tabs::{TabBarMode, ToolbarConfig, ToolbarItemId};
use crate::ui::popovers;
use crate::vault::VaultStatus;
use crate::window::{NativeWindow, host};

pub const DOWNLOADS_POPUP_TITLE_PREFIX: &str = "ChronosNaviDownloadsPopup";
pub const SUGGESTIONS_POPUP_TITLE_PREFIX: &str = "ChronosNaviSuggestionsPopup";
pub const TOOLBAR_POPOVER_TITLE_PREFIX: &str = "ChronosNaviToolbarPopover";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloatingAnchor {
    pub owner_hwnd: Option<NativeWindow>,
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
            owner_hwnd: None,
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
    pub expected_seq: u64,
    pub should_close: bool,
    pub is_light: bool,
    pub glass_tint: f64,
    pub reduce_transparency: bool,
    pub reduce_motion: bool,
    pub owner_window: Option<NativeWindow>,
    pub top_bar_px: i32,
    pub anchor: FloatingAnchor,
    pub items: Vec<FloatingDownloadItem>,
}

impl Default for FloatingDownloadsState {
    fn default() -> Self {
        Self {
            version: 0,
            expected_seq: 0,
            should_close: false,
            is_light: false,
            glass_tint: 0.50,
            reduce_transparency: false,
            reduce_motion: false,
            owner_window: None,
            top_bar_px: 52,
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
    FocusLost(u64),
    Dismiss,
}

#[derive(Clone)]
pub struct FloatingDownloadsInput {
    pub popover_seq: Arc<AtomicU64>,
    pub expected_seq: u64,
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
    popover_seq: Arc<AtomicU64>,
    expected_seq: u64,
    window_title: String,
    state: Arc<Mutex<FloatingDownloadsState>>,
    on_action: Arc<dyn Fn(FloatingDownloadsAction) + Send + Sync>,
    snapshot: FloatingDownloadsState,
    popup_hwnd: Option<NativeWindow>,
    popup_shown: bool,
    paint_wait_ticks: u8,
    enter_anim: f64,
    opacity_anim: f64,
    anim_started: bool,
    anim_start_instant: Instant,
    opened_at: Instant,
    closed: bool,
}

impl Component for FloatingDownloadsWindow {
    type Input = FloatingDownloadsInput;
    type Message = FloatingDownloadsMsg;

    fn create(input: &Self::Input, context: &ComponentContext<Self>) -> Self {
        let snapshot = input.state.lock().map(|g| g.clone()).unwrap_or_default();
        schedule_downloads_poll(context, 0);
        Self {
            popover_seq: Arc::clone(&input.popover_seq),
            expected_seq: input.expected_seq,
            window_title: input.window_title.clone(),
            state: Arc::clone(&input.state),
            on_action: Arc::clone(&input.on_action),
            snapshot,
            popup_hwnd: None,
            popup_shown: false,
            paint_wait_ticks: 0,
            enter_anim: 0.0,
            opacity_anim: 0.0,
            anim_started: false,
            anim_start_instant: Instant::now(),
            opened_at: Instant::now(),
            closed: false,
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let is_light = self.snapshot.is_light;
        context.window_title(self.window_title.clone());
        let theme = if is_light {
            WindowTheme::Light
        } else {
            WindowTheme::Dark
        };
        let backdrop = if self.snapshot.reduce_transparency {
            WindowBackdrop::None
        } else {
            WindowBackdrop::Acrylic
        };
        if self.popup_hwnd.is_none() {
            context.window_visuals(
                WindowVisuals::new()
                    .backdrop(backdrop)
                    .client_size(
                        self.snapshot.anchor.width_dips,
                        self.snapshot.anchor.height_dips,
                    )
                    .theme(theme),
            );
        } else {
            context.window_visuals(WindowVisuals::new().backdrop(backdrop).theme(theme));
        }

        let alpha = popup_glass_alpha(
            self.snapshot.glass_tint,
            is_light,
            self.snapshot.reduce_transparency,
        );
        let card_bg = if is_light {
            Color::argb(alpha, 0xFF, 0xFF, 0xFF)
        } else {
            Color::argb(alpha, 0x1C, 0x1C, 0x22)
        };
        let card_border = if is_light {
            Color::argb(0xA8, 0xFF, 0xFF, 0xFF)
        } else {
            Color::argb(0x46, 0xFF, 0xFF, 0xFF)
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
                    .width(36.0)
                    .height(30.0)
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
                            .width(14.0)
                            .height(14.0)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center),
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
                    let bar_w = (item.progress_fraction.clamp(0.05, 1.0) * 168.0).round();
                    detail_children.push((
                        Key::from("bar"),
                        Border::new()
                            .width(168.0)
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
                            .width(36.0)
                            .height(30.0)
                            .style(ButtonStyle::Subtle)
                            .resource_overrides(zero_padding())
                            .horizontal_content_alignment(HorizontalAlignment::Center)
                            .vertical_content_alignment(VerticalAlignment::Center)
                            .on_click(context.message(FloatingDownloadsMsg::Action(
                                FloatingDownloadsAction::PauseResume(item.id),
                            )))
                            .content(
                                PathIcon::new()
                                    .data(pause_glyph)
                                    .width(14.0)
                                    .height(14.0)
                                    .horizontal_alignment(HorizontalAlignment::Center)
                                    .vertical_alignment(VerticalAlignment::Center),
                            )
                            .into(),
                    ));
                    action_btns.push((
                        Key::from("cancel"),
                        Button::new()
                            .min_width(0.0)
                            .min_height(0.0)
                            .width(36.0)
                            .height(30.0)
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
                                    .width(14.0)
                                    .height(14.0)
                                    .horizontal_alignment(HorizontalAlignment::Center)
                                    .vertical_alignment(VerticalAlignment::Center),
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
                            .width(36.0)
                            .height(30.0)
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
                                    .width(14.0)
                                    .height(14.0)
                                    .horizontal_alignment(HorizontalAlignment::Center)
                                    .vertical_alignment(VerticalAlignment::Center),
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

        let anim_p = if self.popup_shown {
            self.enter_anim.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let content_opacity = if self.popup_shown {
            self.opacity_anim.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let glide_top = (10.0 * (1.0 - anim_p)).max(0.0);
        let card = Border::new()
            .corner_radius(CornerRadius::uniform(12.0))
            .background(Brush::from(card_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(card_border))
            .padding(Thickness::new(14.0, 12.0, 14.0, 12.0))
            .grid_row(1)
            .content(
                Border::new()
                    .opacity(content_opacity)
                    .margin(Thickness::new(0.0, glide_top, 0.0, 0.0))
                    .content(
                        Grid::new()
                            .rows([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
                            .row_spacing(10.0)
                            .children((header, scroll, clear_btn)),
                    ),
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
                    if let Some(win) = self.popup_hwnd {
                        host::hide_floating_popup_window(win);
                    }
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
                if latest.version != self.snapshot.version && latest.expected_seq != 0 {
                    self.expected_seq = latest.expected_seq;
                }
                if latest.should_close
                    || self.popover_seq.load(Ordering::SeqCst) != self.expected_seq
                {
                    self.closed = true;
                    if let Some(win) = self.popup_hwnd {
                        host::hide_floating_popup_window(win);
                    }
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
                        a.owner_hwnd,
                        a.x,
                        a.y - 8,
                        a.width,
                        a.height,
                        true,
                        !self.snapshot.is_light,
                    );
                    self.popup_hwnd = Some(win);
                    self.popup_shown = false;
                    self.paint_wait_ticks = 0;
                    self.enter_anim = 0.0;
                    self.opacity_anim = 0.0;
                    self.anim_started = false;
                } else if let Some(win) = self.popup_hwnd {
                    if theme_changed {
                        host::set_window_dark_titlebar(win, !self.snapshot.is_light);
                    }
                    if anchor_changed {
                        let a = self.snapshot.anchor;
                        let start_y = a.y - 8;
                        host::hide_floating_popup_window(win);
                        host::reposition_floating_popup_window(
                            win, a.x, start_y, a.width, a.height, true,
                        );
                        self.popup_shown = false;
                        self.paint_wait_ticks = 0;
                        self.enter_anim = 0.0;
                        self.opacity_anim = 0.0;
                        self.anim_started = false;
                    } else if !self.popup_shown {
                        self.paint_wait_ticks = self.paint_wait_ticks.saturating_add(1);
                        if self.paint_wait_ticks >= 1 {
                            if self.popover_seq.load(Ordering::SeqCst) != self.expected_seq {
                                self.closed = true;
                                host::hide_floating_popup_window(win);
                                let _ = context.window().request_close();
                                return;
                            }
                            let a = self.snapshot.anchor;
                            self.enter_anim = 0.0;
                            self.opacity_anim = 0.0;
                            self.anim_started = false;
                            host::apply_live_acrylic_backdrop(
                                win,
                                self.snapshot.glass_tint,
                                self.snapshot.is_light,
                                self.snapshot.reduce_transparency,
                            );
                            host::move_floating_popup_pos(win, a.x, a.y - 14);
                            host::show_floating_popup_window(win, true);
                            self.popup_shown = true;
                            self.opened_at = Instant::now();
                        }
                    } else if self.opened_at.elapsed() >= Duration::from_millis(200) {
                        let should_dismiss = if let Some(owner) = self.snapshot.owner_window {
                            let app_lost_focus = !host::is_window_foreground(owner)
                                && !host::is_window_foreground(win);
                            app_lost_focus
                                || host::is_click_outside_popup_and_topbar(
                                    win,
                                    owner,
                                    self.snapshot.top_bar_px,
                                )
                                || host::is_escape_key_down()
                        } else {
                            host::is_escape_key_down()
                        };
                        if should_dismiss {
                            self.closed = true;
                            if let Ok(mut g) = self.state.lock() {
                                g.should_close = true;
                            }
                            host::hide_floating_popup_window(win);
                            (self.on_action)(FloatingDownloadsAction::FocusLost(self.expected_seq));
                            let _ = context.window().request_close();
                            return;
                        }
                    }
                }

                if self.popup_shown
                    && self.popover_seq.load(Ordering::SeqCst) == self.expected_seq
                    && (self.enter_anim < 1.0 || self.opacity_anim < 1.0)
                {
                    if !self.anim_started {
                        self.anim_started = true;
                        self.anim_start_instant = Instant::now();
                        self.enter_anim = 0.02;
                        self.opacity_anim = 0.06;
                    } else {
                        let elapsed = self.anim_start_instant.elapsed().as_secs_f64();
                        let a = self.snapshot.anchor;
                        if let Some(win) = self.popup_hwnd {
                            let slide_t = cubic_bezier_ease_out((elapsed / 0.16).clamp(0.0, 1.0));
                            let cur_y = a.y - 8 + (8.0 * slide_t).round() as i32;
                            host::move_floating_popup_pos(win, a.x, cur_y);
                        }
                        self.opacity_anim = cubic_bezier_ease_out((elapsed / 0.18).clamp(0.0, 1.0));
                        if elapsed >= 0.22 {
                            self.enter_anim = 1.0;
                            self.opacity_anim = 1.0;
                        } else {
                            self.enter_anim =
                                crate::platform::composition::apple_spring_progress_params(
                                    elapsed, 0.22, 0.84, 0.095,
                                );
                        }
                    }
                }

                let delay_ms = if !self.popup_shown {
                    12
                } else if self.enter_anim < 1.0 || self.opacity_anim < 1.0 {
                    16
                } else {
                    32
                };
                schedule_downloads_poll(context, delay_ms);
            }
        }
    }
}

fn schedule_downloads_poll(context: &ComponentContext<FloatingDownloadsWindow>, delay_ms: u64) {
    let _task = context.spawn_background(move |token| {
        if !token.is_cancelled() {
            std::thread::sleep(Duration::from_millis(delay_ms));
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
    pub glass_tint: f64,
    pub reduce_transparency: bool,
    pub reduce_motion: bool,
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
            glass_tint: 0.50,
            reduce_transparency: false,
            reduce_motion: false,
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
    RefocusAddressBar,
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
    popup_shown: bool,
    paint_wait_ticks: u8,
    opened_at: Instant,
    closed: bool,
}

impl Component for FloatingSuggestionsWindow {
    type Input = FloatingSuggestionsInput;
    type Message = FloatingSuggestionsMsg;

    fn create(input: &Self::Input, context: &ComponentContext<Self>) -> Self {
        let snapshot = input.state.lock().map(|g| g.clone()).unwrap_or_default();
        schedule_suggestions_poll(context, 0);
        Self {
            window_title: input.window_title.clone(),
            state: Arc::clone(&input.state),
            on_action: Arc::clone(&input.on_action),
            snapshot,
            popup_hwnd: None,
            popup_shown: false,
            paint_wait_ticks: 0,
            opened_at: Instant::now(),
            closed: false,
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let is_light = self.snapshot.is_light;
        context.window_title(self.window_title.clone());
        let theme = if is_light {
            WindowTheme::Light
        } else {
            WindowTheme::Dark
        };
        let backdrop = if self.snapshot.reduce_transparency {
            WindowBackdrop::None
        } else {
            WindowBackdrop::Acrylic
        };
        if self.popup_hwnd.is_none() {
            context.window_visuals(
                WindowVisuals::new()
                    .backdrop(backdrop)
                    .client_size(
                        self.snapshot.anchor.width_dips,
                        self.snapshot.anchor.height_dips,
                    )
                    .theme(theme),
            );
        } else {
            context.window_visuals(WindowVisuals::new().backdrop(backdrop).theme(theme));
        }

        let alpha = popup_glass_alpha(
            self.snapshot.glass_tint,
            is_light,
            self.snapshot.reduce_transparency,
        );
        let card_bg = if is_light {
            Color::argb(alpha, 0xFF, 0xFF, 0xFF)
        } else {
            Color::argb(alpha, 0x1C, 0x1C, 0x22)
        };
        let card_border = if is_light {
            Color::argb(0xA8, 0xFF, 0xFF, 0xFF)
        } else {
            Color::argb(0x46, 0xFF, 0xFF, 0xFF)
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
                            if idx == 0 { 1.0 } else { 6.0 },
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
                            .min_height(30.0)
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
                                    .padding(Thickness::new(10.0, 4.0, 10.0, 4.0))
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
            .width(self.snapshot.anchor.width_dips)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .vertical_alignment(VerticalAlignment::Stretch)
            .corner_radius(CornerRadius::uniform(14.0))
            .background(Brush::from(card_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(card_border))
            .padding(Thickness::new(6.0, 6.0, 6.0, 6.0))
            .content(
                ScrollViewer::new()
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
                    .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                    .content(
                        StackPanel::new()
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .spacing(2.0)
                            .keyed_children(rows),
                    ),
            )
            .into()
    }

    fn update(&mut self, message: Self::Message, context: &ComponentContext<Self>) {
        match message {
            FloatingSuggestionsMsg::Activate(target) => {
                if !self.closed {
                    self.closed = true;
                    if let Some(win) = self.popup_hwnd {
                        host::hide_floating_popup_window(win);
                    }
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
                    if let Some(win) = self.popup_hwnd {
                        host::hide_floating_popup_window(win);
                    }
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
                        a.owner_hwnd,
                        a.x,
                        a.y,
                        a.width,
                        a.height,
                        true,
                        !self.snapshot.is_light,
                    );
                    self.popup_hwnd = Some(win);
                    self.popup_shown = false;
                    self.paint_wait_ticks = 0;
                } else if let Some(win) = self.popup_hwnd {
                    if anchor_changed {
                        let a = self.snapshot.anchor;
                        host::hide_floating_popup_window(win);
                        host::reposition_floating_popup_window(
                            win, a.x, a.y, a.width, a.height, true,
                        );
                        self.popup_shown = false;
                        self.paint_wait_ticks = 0;
                    }
                    if theme_changed {
                        host::set_window_dark_titlebar(win, !self.snapshot.is_light);
                    }
                    if !self.popup_shown {
                        self.paint_wait_ticks = self.paint_wait_ticks.saturating_add(1);
                        if self.paint_wait_ticks >= 2 {
                            host::apply_live_acrylic_backdrop(
                                win,
                                self.snapshot.glass_tint,
                                self.snapshot.is_light,
                                self.snapshot.reduce_transparency,
                            );
                            host::set_floating_popup_alpha(win, 255);
                            host::show_floating_popup_window(win, true);
                            self.popup_shown = true;
                            self.opened_at = Instant::now();
                            if let Some(owner) = self.snapshot.owner_window {
                                host::set_foreground_window(owner);
                                (self.on_action)(FloatingSuggestionsAction::RefocusAddressBar);
                            }
                        }
                    } else if let Some(owner) = self.snapshot.owner_window {
                        if host::is_window_foreground(win) {
                            host::set_foreground_window(owner);
                            (self.on_action)(FloatingSuggestionsAction::RefocusAddressBar);
                        } else if self.opened_at.elapsed() >= Duration::from_millis(320) {
                            let owner_lost_focus = !host::is_window_foreground(owner);
                            let clicked_outside = host::is_click_outside_popup_and_topbar(
                                win,
                                owner,
                                self.snapshot.top_bar_px,
                            );
                            if owner_lost_focus || clicked_outside || host::is_escape_key_down() {
                                self.closed = true;
                                host::hide_floating_popup_window(win);
                                (self.on_action)(FloatingSuggestionsAction::Dismiss);
                                let _ = context.window().request_close();
                                return;
                            }
                        }
                    }
                }

                let delay_ms = if self.popup_hwnd.is_none() || !self.popup_shown {
                    16
                } else {
                    40
                };
                schedule_suggestions_poll(context, delay_ms);
            }
        }
    }
}

fn schedule_suggestions_poll(context: &ComponentContext<FloatingSuggestionsWindow>, delay_ms: u64) {
    let _task = context.spawn_background(move |token| {
        if !token.is_cancelled() {
            std::thread::sleep(Duration::from_millis(delay_ms));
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

// =============================================================================
// Unified Floating Toolbar Popover (Page Menu, Browser Menu, Share, Vault, Privacy)
// =============================================================================

#[derive(Debug, Clone, PartialEq)]
pub struct FloatingVaultCred {
    pub origin: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FloatingVaultCard {
    pub label: String,
    pub masked: String,
    pub expiry: String,
    pub cardholder: String,
    pub number: String,
    pub exp_month: String,
    pub exp_year: String,
    pub cvc: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FloatingToolbarContent {
    PageMenu {
        site_host: String,
        reader_active: bool,
        zoom_percent: u32,
        zapper_active: bool,
        translation_target_label: String,
    },
    BrowserMenu {
        engine_connected: bool,
        tab_bar_mode: TabBarMode,
        toolbar: ToolbarConfig,
        policy_notice: Option<String>,
    },
    ShareHandoff {
        title: String,
        url: String,
        status_notice: Option<String>,
    },
    VaultQuick {
        status: VaultStatus,
        current_origin: String,
        password_draft: String,
        new_username_draft: String,
        new_password_draft: String,
        setup_enroll_hello: bool,
        hello_busy: bool,
        error_banner: Option<String>,
        matches: Vec<FloatingVaultCred>,
        cards: Vec<FloatingVaultCard>,
    },
    PrivacyReport {
        site_host: String,
        is_private: bool,
        blocker_enabled: bool,
        https_only_enabled: bool,
        rule_count: usize,
        report: SitePrivacyReport,
    },
    AddBookmark {
        title_draft: String,
        url: String,
        folder_index: usize,
    },
    StartPageEdit {
        show_favorites: bool,
        show_suggestions: bool,
        show_privacy: bool,
        show_reading_list: bool,
        show_recently_closed: bool,
        show_background: bool,
        selected_background: String,
    },
}

impl Default for FloatingToolbarContent {
    fn default() -> Self {
        Self::PageMenu {
            site_host: String::new(),
            reader_active: false,
            zoom_percent: 100,
            zapper_active: false,
            translation_target_label: "English (en)".to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct FloatingToolbarPopoverState {
    pub version: u64,
    pub expected_seq: u64,
    pub visible: bool,
    pub should_close: bool,
    pub is_light: bool,
    pub glass_tint: f64,
    pub reduce_transparency: bool,
    pub reduce_motion: bool,
    pub owner_window: Option<NativeWindow>,
    pub top_bar_px: i32,
    pub no_activate: bool,
    pub needs_scroll: bool,
    pub anchor: FloatingAnchor,
    pub content: FloatingToolbarContent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FloatingToolbarAction {
    ToggleReader,
    ZoomOut,
    ZoomReset,
    ZoomIn,
    ToggleZapper,
    TranslatePage,
    FindOnPage,
    RestoreHidden,
    OpenSettings(SettingsPane),
    NewTab,
    DuplicateTab,
    NewPrivateWindow,
    OpenHistory,
    OpenBookmarks,
    OpenDownloads,
    ToggleTabMode,
    ToggleSplitView,
    OpenDevTools,
    OpenStartPage,
    ToggleToolbarItem(ToolbarItemId, bool),
    ResetToolbar,
    ShareNative,
    ShareCopyLink,
    ShareAddBookmark,
    ShareAddReadingList,
    ShareSaveShortcut,
    BookmarkTitleChanged(String),
    BookmarkFolderChanged(usize),
    BookmarkConfirm(String),
    VaultMasterPasswordDraft(String),
    VaultToggleSetupHello(bool),
    VaultSetup,
    VaultUnlockPassword,
    VaultUnlockHello,
    VaultNewUserDraft(String),
    VaultNewPassDraft(String),
    VaultSaveCredential,
    VaultLock,
    AutofillCredential {
        username: String,
        password: String,
    },
    AutofillPaymentCard {
        cardholder: String,
        number: String,
        exp_month: String,
        exp_year: String,
        cvc: String,
    },
    TogglePrivacyBlocker(bool),
    ToggleHttpsOnly(bool),
    ClearPrivacyStats,
    ToggleStartFavorites(bool),
    ToggleStartSuggestions(bool),
    ToggleStartPrivacy(bool),
    ToggleStartReadingList(bool),
    ToggleStartRecentlyClosed(bool),
    ToggleStartBackground(bool),
    SelectStartBackground(String),
    FocusLost(u64),
    Dismiss,
}

#[derive(Clone)]
pub struct FloatingToolbarPopoverInput {
    pub popover_seq: Arc<AtomicU64>,
    pub seq: u64,
    pub window_title: String,
    pub state: Arc<Mutex<FloatingToolbarPopoverState>>,
    pub on_action: Arc<dyn Fn(FloatingToolbarAction) + Send + Sync>,
}

impl PartialEq for FloatingToolbarPopoverInput {
    fn eq(&self, other: &Self) -> bool {
        self.window_title == other.window_title && Arc::ptr_eq(&self.state, &other.state)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FloatingToolbarPopoverMsg {
    Poll,
    Action(FloatingToolbarAction),
    BookmarkTitleLocal(String),
    BookmarkConfirmLocal,
}

pub struct FloatingToolbarPopoverWindow {
    popover_seq: Arc<AtomicU64>,
    seq: u64,
    window_title: String,
    state: Arc<Mutex<FloatingToolbarPopoverState>>,
    on_action: Arc<dyn Fn(FloatingToolbarAction) + Send + Sync>,
    snapshot: FloatingToolbarPopoverState,
    popup_hwnd: Option<NativeWindow>,
    popup_shown: bool,
    is_fresh_spawn: bool,
    paint_wait_ticks: u8,
    pending_content_swap: bool,
    enter_anim: f64,
    opacity_anim: f64,
    anim_started: bool,
    anim_start_instant: Instant,
    dismissing_since: Option<Instant>,
    local_bookmark_title: String,
    opened_at: Instant,
    closed: bool,
}

impl Component for FloatingToolbarPopoverWindow {
    type Input = FloatingToolbarPopoverInput;
    type Message = FloatingToolbarPopoverMsg;

    fn create(input: &Self::Input, context: &ComponentContext<Self>) -> Self {
        let snapshot = input.state.lock().map(|g| g.clone()).unwrap_or_default();
        let initial_bm = match &snapshot.content {
            FloatingToolbarContent::AddBookmark { title_draft, .. } => title_draft.clone(),
            _ => String::new(),
        };
        schedule_toolbar_popover_poll(context, 0);
        Self {
            popover_seq: Arc::clone(&input.popover_seq),
            seq: input.seq,
            window_title: input.window_title.clone(),
            state: Arc::clone(&input.state),
            on_action: Arc::clone(&input.on_action),
            snapshot,
            popup_hwnd: None,
            popup_shown: false,
            is_fresh_spawn: true,
            paint_wait_ticks: 0,
            pending_content_swap: false,
            enter_anim: 0.0,
            opacity_anim: 0.0,
            anim_started: false,
            anim_start_instant: Instant::now(),
            dismissing_since: None,
            local_bookmark_title: initial_bm,
            opened_at: Instant::now(),
            closed: false,
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let is_light = self.snapshot.is_light;
        context.window_title(self.window_title.clone());
        let theme = if is_light {
            WindowTheme::Light
        } else {
            WindowTheme::Dark
        };
        let backdrop = if self.snapshot.reduce_transparency {
            WindowBackdrop::None
        } else {
            WindowBackdrop::Acrylic
        };
        if self.popup_hwnd.is_none() {
            context.window_visuals(
                WindowVisuals::new()
                    .backdrop(backdrop)
                    .client_size(
                        self.snapshot.anchor.width_dips,
                        self.snapshot.anchor.height_dips,
                    )
                    .theme(theme),
            );
        } else {
            context.window_visuals(WindowVisuals::new().backdrop(backdrop).theme(theme));
        }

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

        let body_view: View = match &self.snapshot.content {
            FloatingToolbarContent::PageMenu {
                site_host,
                reader_active,
                zoom_percent,
                zapper_active,
                translation_target_label,
            } => popovers::build_page_menu(popovers::PageMenuPopoverModel {
                anim_progress: 1.0,
                is_light,
                needs_scroll: self.snapshot.needs_scroll,
                site_host: site_host.clone(),
                reader_active: *reader_active,
                zoom_percent: *zoom_percent,
                zapper_active: *zapper_active,
                on_toggle_reader: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ToggleReader,
                )),
                on_zoom_out: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ZoomOut,
                )),
                on_zoom_reset: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ZoomReset,
                )),
                on_zoom_in: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ZoomIn,
                )),
                on_toggle_zapper: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ToggleZapper,
                )),
                translation_target_label: translation_target_label.clone(),
                on_translate_page: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::TranslatePage,
                )),
                on_find_on_page: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::FindOnPage,
                )),
                on_restore_hidden: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::RestoreHidden,
                )),
                on_website_settings: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::OpenSettings(SettingsPane::Websites),
                )),
                on_close: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::Dismiss,
                )),
            }),
            FloatingToolbarContent::BrowserMenu {
                engine_connected,
                tab_bar_mode,
                toolbar,
                policy_notice,
            } => {
                let toolbar_toggles = [
                    (ToolbarItemId::Sidebar, "Show Sidebar Button"),
                    (ToolbarItemId::PrivacyShield, "Show Privacy Shield"),
                    (ToolbarItemId::Share, "Show Share Button"),
                    (ToolbarItemId::SplitView, "Show Split View Button"),
                    (ToolbarItemId::TabOverview, "Show Tab Overview Button"),
                    (ToolbarItemId::ReaderMode, "Show Reader Mode Button"),
                    (ToolbarItemId::Pip, "Show Picture-in-Picture Button"),
                    (ToolbarItemId::PasswordVault, "Show Passwords Vault Button"),
                ]
                .into_iter()
                .map(|(id, label)| {
                    (
                        id,
                        label,
                        context.message(FloatingToolbarPopoverMsg::Action(
                            FloatingToolbarAction::ToggleToolbarItem(id, !toolbar.is_visible(id)),
                        )),
                    )
                })
                .collect();
                popovers::build_actions_customize(popovers::ActionsPopoverModel {
                    anim_progress: 1.0,
                    is_light,
                    needs_scroll: self.snapshot.needs_scroll,
                    engine_connected: *engine_connected,
                    tab_bar_mode: *tab_bar_mode,
                    toolbar: *toolbar,
                    policy_notice: policy_notice.clone(),
                    on_new_tab: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::NewTab,
                    )),
                    on_duplicate_tab: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::DuplicateTab,
                    )),
                    on_new_private_window: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::NewPrivateWindow,
                    )),
                    on_open_history: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::OpenHistory,
                    )),
                    on_open_bookmarks: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::OpenBookmarks,
                    )),
                    on_open_downloads: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::OpenDownloads,
                    )),
                    on_toggle_tab_mode: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::ToggleTabMode,
                    )),
                    on_toggle_split_view: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::ToggleSplitView,
                    )),
                    on_open_settings: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::OpenSettings(SettingsPane::General),
                    )),
                    on_open_devtools: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::OpenDevTools,
                    )),
                    on_open_start_page: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::OpenStartPage,
                    )),
                    toolbar_toggles,
                    on_reset_toolbar: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::ResetToolbar,
                    )),
                    on_close: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::Dismiss,
                    )),
                })
            }
            FloatingToolbarContent::ShareHandoff {
                title,
                url,
                status_notice,
            } => popovers::build_share_handoff(popovers::ShareHandoffPopoverModel {
                anim_progress: 1.0,
                is_light,
                needs_scroll: self.snapshot.needs_scroll,
                title: title.clone(),
                url: url.clone(),
                status_notice: status_notice.clone(),
                on_native_share: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ShareNative,
                )),
                on_copy_link: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ShareCopyLink,
                )),
                on_add_bookmark: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ShareAddBookmark,
                )),
                on_add_reading_list: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ShareAddReadingList,
                )),
                on_save_shortcut: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ShareSaveShortcut,
                )),
                on_close: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::Dismiss,
                )),
            }),
            FloatingToolbarContent::VaultQuick {
                status,
                current_origin,
                password_draft,
                new_username_draft,
                new_password_draft,
                setup_enroll_hello,
                error_banner,
                matches,
                cards,
                ..
            } => {
                let cred_views = matches
                    .iter()
                    .map(|c| popovers::VaultQuickCredential {
                        origin: c.origin.clone(),
                        username: c.username.clone(),
                        on_autofill: context.message(FloatingToolbarPopoverMsg::Action(
                            FloatingToolbarAction::AutofillCredential {
                                username: c.username.clone(),
                                password: c.password.clone(),
                            },
                        )),
                    })
                    .collect();
                let card_views = cards
                    .iter()
                    .map(|c| popovers::VaultQuickCard {
                        label: c.label.clone(),
                        masked: c.masked.clone(),
                        expiry: c.expiry.clone(),
                        on_autofill: context.message(FloatingToolbarPopoverMsg::Action(
                            FloatingToolbarAction::AutofillPaymentCard {
                                cardholder: c.cardholder.clone(),
                                number: c.number.clone(),
                                exp_month: c.exp_month.clone(),
                                exp_year: c.exp_year.clone(),
                                cvc: c.cvc.clone(),
                            },
                        )),
                    })
                    .collect();
                popovers::build_vault_quick(popovers::VaultPopoverModel {
                    anim_progress: 1.0,
                    is_light,
                    needs_scroll: self.snapshot.needs_scroll,
                    status: status.clone(),
                    current_origin: current_origin.clone(),
                    password_draft: password_draft.clone(),
                    new_username_draft: new_username_draft.clone(),
                    new_password_draft: new_password_draft.clone(),
                    setup_enroll_hello: *setup_enroll_hello,
                    error_banner: error_banner.clone(),
                    matches: cred_views,
                    cards: card_views,
                    on_password_changed: context.callback(|v| {
                        FloatingToolbarPopoverMsg::Action(
                            FloatingToolbarAction::VaultMasterPasswordDraft(v),
                        )
                    }),
                    on_toggle_setup_hello: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::VaultToggleSetupHello(!*setup_enroll_hello),
                    )),
                    on_setup_vault: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::VaultSetup,
                    )),
                    on_unlock_password: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::VaultUnlockPassword,
                    )),
                    on_unlock_hello: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::VaultUnlockHello,
                    )),
                    on_new_username_changed: context.callback(|v| {
                        FloatingToolbarPopoverMsg::Action(FloatingToolbarAction::VaultNewUserDraft(
                            v,
                        ))
                    }),
                    on_new_password_changed: context.callback(|v| {
                        FloatingToolbarPopoverMsg::Action(FloatingToolbarAction::VaultNewPassDraft(
                            v,
                        ))
                    }),
                    on_save_credential: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::VaultSaveCredential,
                    )),
                    on_lock: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::VaultLock,
                    )),
                    on_open_passwords_settings: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::OpenSettings(SettingsPane::Passwords),
                    )),
                    on_close: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::Dismiss,
                    )),
                })
            }
            FloatingToolbarContent::PrivacyReport {
                site_host,
                is_private,
                blocker_enabled,
                https_only_enabled,
                rule_count,
                report,
            } => popovers::build_privacy_report(popovers::PrivacyPopoverModel {
                anim_progress: 1.0,
                is_light,
                needs_scroll: self.snapshot.needs_scroll,
                site_host: site_host.clone(),
                is_private: *is_private,
                blocker_enabled: *blocker_enabled,
                https_only_enabled: *https_only_enabled,
                rule_count: *rule_count,
                report: report.clone(),
                on_toggle_blocker: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::TogglePrivacyBlocker(!*blocker_enabled),
                )),
                on_toggle_https_only: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ToggleHttpsOnly(!*https_only_enabled),
                )),
                on_clear_stats: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::ClearPrivacyStats,
                )),
                on_close: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::Dismiss,
                )),
            }),
            FloatingToolbarContent::AddBookmark {
                url, folder_index, ..
            } => popovers::build_add_bookmark(popovers::AddBookmarkPopoverModel {
                anim_progress: 1.0,
                is_light,
                needs_scroll: self.snapshot.needs_scroll,
                title_draft: self.local_bookmark_title.clone(),
                url: url.clone(),
                folder_index: *folder_index,
                on_title_changed: context.callback(FloatingToolbarPopoverMsg::BookmarkTitleLocal),
                on_folder_changed: context.callback(|opt: Option<usize>| {
                    FloatingToolbarPopoverMsg::Action(FloatingToolbarAction::BookmarkFolderChanged(
                        opt.unwrap_or(0),
                    ))
                }),
                on_cancel: context.message(FloatingToolbarPopoverMsg::Action(
                    FloatingToolbarAction::Dismiss,
                )),
                on_add: context.message(FloatingToolbarPopoverMsg::BookmarkConfirmLocal),
            }),
            FloatingToolbarContent::StartPageEdit {
                show_favorites,
                show_suggestions,
                show_privacy,
                show_reading_list,
                show_recently_closed,
                show_background,
                selected_background,
            } => {
                let presets: [(&str, Color); 6] = [
                    ("", Color::rgb(0x2C, 0x2C, 0x30)),
                    (
                        "linear-gradient(145deg,#dbeafe,#ede9fe,#fce7f3)",
                        Color::rgb(0xDB, 0xEA, 0xFE),
                    ),
                    (
                        "linear-gradient(145deg,#ffedd5,#fed7aa,#fecaca)",
                        Color::rgb(0xFE, 0xD7, 0xAA),
                    ),
                    (
                        "linear-gradient(145deg,#cffafe,#bfdbfe,#c7d2fe)",
                        Color::rgb(0xBF, 0xDB, 0xFE),
                    ),
                    (
                        "linear-gradient(145deg,#1e293b,#0f172a)",
                        Color::rgb(0x1E, 0x29, 0x3B),
                    ),
                    (
                        "linear-gradient(145deg,#3b0764,#1e1b4b,#0f172a)",
                        Color::rgb(0x3B, 0x07, 0x64),
                    ),
                ];
                let swatches = presets
                    .into_iter()
                    .map(|(css, col)| {
                        let active = selected_background == css;
                        let cb = context.message(FloatingToolbarPopoverMsg::Action(
                            FloatingToolbarAction::SelectStartBackground(css.to_owned()),
                        ));
                        (col, active, cb)
                    })
                    .collect();
                popovers::build_start_page_edit(popovers::StartPageEditPopoverModel {
                    anim_progress: 1.0,
                    is_light,
                    needs_scroll: self.snapshot.needs_scroll,
                    show_favorites: *show_favorites,
                    show_suggestions: *show_suggestions,
                    show_privacy: *show_privacy,
                    show_reading_list: *show_reading_list,
                    show_recently_closed: *show_recently_closed,
                    show_background: *show_background,
                    on_toggle_favorites: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::ToggleStartFavorites(!*show_favorites),
                    )),
                    on_toggle_suggestions: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::ToggleStartSuggestions(!*show_suggestions),
                    )),
                    on_toggle_privacy: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::ToggleStartPrivacy(!*show_privacy),
                    )),
                    on_toggle_reading_list: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::ToggleStartReadingList(!*show_reading_list),
                    )),
                    on_toggle_recently_closed: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::ToggleStartRecentlyClosed(!*show_recently_closed),
                    )),
                    on_toggle_background: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::ToggleStartBackground(!*show_background),
                    )),
                    background_swatches: swatches,
                    on_close: context.message(FloatingToolbarPopoverMsg::Action(
                        FloatingToolbarAction::Dismiss,
                    )),
                })
            }
        };

        let is_bottom_caret = matches!(
            self.snapshot.content,
            FloatingToolbarContent::StartPageEdit { .. }
        );
        let layout = if is_bottom_caret {
            let bottom_caret = Border::new()
                .horizontal_alignment(HorizontalAlignment::Right)
                .margin(Thickness::new(
                    0.0,
                    0.0,
                    self.snapshot.anchor.caret_right_margin_dips,
                    0.0,
                ))
                .grid_row(1)
                .content(
                    PathIcon::new()
                        .data("M 0,0 L 7,7 L 14,0 Z")
                        .width(14.0)
                        .height(7.0),
                );
            let body_slot = Border::new().grid_row(0).content(body_view);
            Grid::new()
                .rows([GridLength::Star(1.0), GridLength::Auto])
                .children((body_slot, bottom_caret))
        } else {
            let body_slot = Border::new().grid_row(1).content(body_view);
            Grid::new()
                .rows([GridLength::Auto, GridLength::Star(1.0)])
                .children((caret, body_slot))
        };

        let anim_p = if self.popup_shown {
            self.enter_anim.clamp(0.0, 1.0)
        } else {
            1.0
        };
        // Keep populated XAML visible (>= 0.88) while the Acrylic HWND is on screen
        // so closing never hides the menu text into an empty grey/frosted slab.
        let content_opacity = if self.popup_shown {
            self.opacity_anim.clamp(0.88, 1.0)
        } else {
            1.0
        };
        let glide = (6.0 * (1.0 - anim_p)).max(0.0);
        let (pad_top, pad_bottom) = if is_bottom_caret {
            (0.0, glide)
        } else {
            (glide, 0.0)
        };

        Border::new()
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .vertical_alignment(VerticalAlignment::Stretch)
            .opacity(content_opacity)
            .margin(Thickness::new(0.0, pad_top, 0.0, pad_bottom))
            .content(layout)
            .into()
    }

    fn update(&mut self, message: Self::Message, context: &ComponentContext<Self>) {
        match message {
            FloatingToolbarPopoverMsg::BookmarkTitleLocal(v) => {
                self.local_bookmark_title = v;
            }
            FloatingToolbarPopoverMsg::BookmarkConfirmLocal => {
                let live_title = self.local_bookmark_title.clone();
                self.snapshot.visible = false;
                if let Ok(mut g) = self.state.lock() {
                    g.visible = false;
                }
                if self.snapshot.reduce_motion {
                    self.popup_shown = false;
                    self.anim_started = false;
                    self.dismissing_since = None;
                    if let Some(win) = self.popup_hwnd {
                        host::hide_floating_popup_window(win);
                    }
                } else {
                    self.dismissing_since = Some(Instant::now());
                    schedule_toolbar_popover_poll(context, 12);
                }
                (self.on_action)(FloatingToolbarAction::BookmarkConfirm(live_title));
            }
            FloatingToolbarPopoverMsg::Action(action) => {
                let hides_immediately = matches!(
                    action,
                    FloatingToolbarAction::Dismiss
                        | FloatingToolbarAction::OpenSettings(_)
                        | FloatingToolbarAction::NewTab
                        | FloatingToolbarAction::DuplicateTab
                        | FloatingToolbarAction::NewPrivateWindow
                        | FloatingToolbarAction::OpenHistory
                        | FloatingToolbarAction::OpenBookmarks
                        | FloatingToolbarAction::OpenDownloads
                        | FloatingToolbarAction::OpenDevTools
                        | FloatingToolbarAction::OpenStartPage
                        | FloatingToolbarAction::FindOnPage
                        | FloatingToolbarAction::AutofillCredential { .. }
                        | FloatingToolbarAction::AutofillPaymentCard { .. }
                        | FloatingToolbarAction::BookmarkConfirm(_)
                );
                if matches!(action, FloatingToolbarAction::VaultUnlockHello) {
                    self.opened_at = Instant::now();
                }
                if hides_immediately {
                    self.snapshot.visible = false;
                    if let Ok(mut g) = self.state.lock() {
                        g.visible = false;
                    }
                    if self.snapshot.reduce_motion {
                        self.popup_shown = false;
                        self.anim_started = false;
                        self.dismissing_since = None;
                        if let Some(win) = self.popup_hwnd {
                            host::hide_floating_popup_window(win);
                        }
                    } else {
                        self.dismissing_since = Some(Instant::now());
                        schedule_toolbar_popover_poll(context, 12);
                    }
                }
                (self.on_action)(action);
            }
            FloatingToolbarPopoverMsg::Poll => {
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
                    if let Some(win) = self.popup_hwnd {
                        host::hide_floating_popup_window(win);
                    }
                    let _ = context.window().request_close();
                    return;
                }

                let version_changed = latest.version != self.snapshot.version;
                let anchor_changed = latest.anchor != self.snapshot.anchor;
                let content_changed = std::mem::discriminant(&latest.content)
                    != std::mem::discriminant(&self.snapshot.content);
                let no_activate_changed = latest.no_activate != self.snapshot.no_activate;
                let theme_changed = latest.is_light != self.snapshot.is_light;
                let became_visible = latest.visible && !self.snapshot.visible;
                if version_changed {
                    if latest.expected_seq != 0 {
                        self.seq = latest.expected_seq;
                    }
                    if became_visible || content_changed {
                        if let FloatingToolbarContent::AddBookmark {
                            ref title_draft, ..
                        } = latest.content
                        {
                            self.local_bookmark_title = title_draft.clone();
                        }
                        self.opened_at = Instant::now();
                    }
                    self.snapshot = latest;
                }

                let is_bottom_caret = matches!(
                    self.snapshot.content,
                    FloatingToolbarContent::StartPageEdit { .. }
                );
                let slide_offset_px = if self.snapshot.reduce_motion {
                    0
                } else if is_bottom_caret {
                    12
                } else {
                    10
                };
                let hello_busy = matches!(
                    self.snapshot.content,
                    FloatingToolbarContent::VaultQuick {
                        hello_busy: true,
                        ..
                    }
                );

                if self.popup_hwnd.is_none()
                    && let Some(win) = host::find_window_by_title(&self.window_title)
                {
                    let a = self.snapshot.anchor;
                    host::configure_floating_popup_window(
                        win,
                        a.owner_hwnd,
                        a.x,
                        a.y + slide_offset_px,
                        a.width,
                        a.height,
                        self.snapshot.no_activate,
                        !self.snapshot.is_light,
                    );
                    self.popup_hwnd = Some(win);
                    self.popup_shown = false;
                    self.paint_wait_ticks = 0;
                    self.enter_anim = 0.0;
                    self.opacity_anim = 0.0;
                    self.anim_started = false;
                } else if let Some(win) = self.popup_hwnd {
                    if theme_changed {
                        host::set_window_dark_titlebar(win, !self.snapshot.is_light);
                    }
                    let seq_mismatch = self.popover_seq.load(Ordering::SeqCst) != self.seq;
                    if seq_mismatch {
                        if self.popup_shown || self.dismissing_since.is_some() {
                            host::hide_floating_popup_window(win);
                            self.popup_shown = false;
                            self.anim_started = false;
                            self.dismissing_since = None;
                            self.enter_anim = 0.0;
                            self.opacity_anim = 0.0;
                        }
                        schedule_toolbar_popover_poll(context, 28);
                        return;
                    }
                    if !self.snapshot.visible {
                        if self.popup_shown {
                            if self.snapshot.reduce_motion {
                                host::hide_floating_popup_window(win);
                                self.popup_shown = false;
                                self.anim_started = false;
                                self.dismissing_since = None;
                                self.enter_anim = 0.0;
                                self.opacity_anim = 0.0;
                            } else {
                                let started =
                                    *self.dismissing_since.get_or_insert_with(Instant::now);
                                let elapsed = started.elapsed().as_secs_f64();
                                let close_dur = 0.150_f64;
                                let t = (elapsed / close_dur).clamp(0.0, 1.0);
                                let close_p =
                                    crate::ui::motion::cubic_bezier(0.22, 1.0, 0.36, 1.0, t);
                                let a = self.snapshot.anchor;
                                let close_dy = 8.0_f64;
                                let cur_y = a.y + (close_dy * close_p).round() as i32;
                                host::move_floating_popup_pos(win, a.x, cur_y);
                                self.opacity_anim = (1.0 - 0.12 * close_p).clamp(0.88, 1.0);
                                self.enter_anim = (1.0 - close_p).clamp(0.0, 1.0);
                                if elapsed >= close_dur {
                                    host::hide_floating_popup_window(win);
                                    self.popup_shown = false;
                                    self.anim_started = false;
                                    self.dismissing_since = None;
                                    self.enter_anim = 0.0;
                                    self.opacity_anim = 0.0;
                                    schedule_toolbar_popover_poll(context, 28);
                                    return;
                                }
                                schedule_toolbar_popover_poll(context, 12);
                                return;
                            }
                        }
                        schedule_toolbar_popover_poll(context, 28);
                        return;
                    }
                    self.dismissing_since = None;

                    let needs_reopen = became_visible || content_changed || no_activate_changed;
                    if needs_reopen {
                        let a = self.snapshot.anchor;
                        // Pre-paint the populated XAML tree off-screen so WinUI commits
                        // the layout to DirectComposition BEFORE entering the viewport
                        // (zero 250ms empty dark/frosted slab flash).
                        host::move_floating_popup_offscreen(win, a.width, a.height);
                        host::log_perf_event(&format!(
                            "t_measured seq={} {}x{}",
                            self.seq, a.width, a.height
                        ));
                        self.popup_shown = false;
                        self.paint_wait_ticks = 0;
                        self.pending_content_swap = content_changed;
                        self.enter_anim = 0.0;
                        self.opacity_anim = 0.20;
                        self.anim_started = false;
                    } else if anchor_changed && self.popup_shown {
                        // Reposition in-place without hiding/re-animating (prevents
                        // Passwords Vault or Share from bouncing open twice).
                        let a = self.snapshot.anchor;
                        host::reposition_floating_popup_window(
                            win,
                            a.x,
                            a.y,
                            a.width,
                            a.height,
                            self.snapshot.no_activate,
                        );
                    } else if !self.popup_shown {
                        self.paint_wait_ticks = self.paint_wait_ticks.saturating_add(1);
                        // Wait 4 layout ticks on menu swaps (e.g. Privacy Report -> Passwords)
                        // so WinUI commits the new XAML tree to DirectComposition before reveal.
                        let required_ticks = if self.pending_content_swap { 4 } else { 2 };
                        if self.paint_wait_ticks >= required_ticks {
                            if self.popover_seq.load(Ordering::SeqCst) != self.seq
                                || !self.snapshot.visible
                            {
                                host::hide_floating_popup_window(win);
                                schedule_toolbar_popover_poll(context, 28);
                                return;
                            }
                            let a = self.snapshot.anchor;
                            self.pending_content_swap = false;
                            if self.snapshot.reduce_motion {
                                self.enter_anim = 1.0;
                                self.opacity_anim = 1.0;
                                self.anim_started = true;
                            } else {
                                self.enter_anim = 0.0;
                                self.opacity_anim = 0.20;
                                self.anim_started = false;
                            }
                            host::apply_live_acrylic_backdrop(
                                win,
                                self.snapshot.glass_tint,
                                self.snapshot.is_light,
                                self.snapshot.reduce_transparency,
                            );
                            host::move_floating_popup_pos(win, a.x, a.y + slide_offset_px);
                            host::show_floating_popup_window(win, self.snapshot.no_activate);
                            if !self.snapshot.no_activate {
                                host::focus_popup_xaml_island(win);
                            }
                            host::log_perf_event(&format!(
                                "t_shown seq={} no_activate={}",
                                self.seq, self.snapshot.no_activate
                            ));
                            self.popup_shown = true;
                            self.is_fresh_spawn = false;
                            self.opened_at = Instant::now();
                        }
                    } else if !hello_busy {
                        let should_dismiss = if self.snapshot.no_activate {
                            if let Some(owner) = self.snapshot.owner_window {
                                let app_lost_focus = !host::is_window_foreground(owner)
                                    && !host::is_window_foreground(win);
                                self.opened_at.elapsed() >= Duration::from_millis(200)
                                    && (app_lost_focus
                                        || host::is_click_outside_popup_and_topbar(
                                            win,
                                            owner,
                                            self.snapshot.top_bar_px,
                                        )
                                        || host::is_escape_key_down())
                            } else {
                                self.opened_at.elapsed() >= Duration::from_millis(200)
                                    && host::is_escape_key_down()
                            }
                        } else {
                            self.opened_at.elapsed() >= Duration::from_millis(240)
                                && (!host::is_window_foreground(win) || host::is_escape_key_down())
                        };
                        if should_dismiss {
                            self.snapshot.visible = false;
                            if let Ok(mut g) = self.state.lock() {
                                g.visible = false;
                            }
                            if self.snapshot.reduce_motion {
                                self.popup_shown = false;
                                self.anim_started = false;
                                self.dismissing_since = None;
                                host::hide_floating_popup_window(win);
                                (self.on_action)(FloatingToolbarAction::FocusLost(self.seq));
                                schedule_toolbar_popover_poll(context, 28);
                            } else {
                                self.dismissing_since = Some(Instant::now());
                                (self.on_action)(FloatingToolbarAction::FocusLost(self.seq));
                                schedule_toolbar_popover_poll(context, 12);
                            }
                            return;
                        }
                    }
                }

                if self.popup_shown
                    && self.snapshot.visible
                    && self.popover_seq.load(Ordering::SeqCst) == self.seq
                    && (self.enter_anim < 1.0 || self.opacity_anim < 1.0)
                {
                    if !self.anim_started {
                        self.anim_started = true;
                        self.anim_start_instant = Instant::now();
                        self.enter_anim = 0.05;
                        self.opacity_anim = 0.25;
                        host::log_perf_event(&format!("t_anim_started seq={}", self.seq));
                    } else {
                        let elapsed = self.anim_start_instant.elapsed().as_secs_f64();
                        let a = self.snapshot.anchor;
                        let p = crate::ui::motion::damped_spring(
                            elapsed,
                            0.78,
                            0.075,
                            self.snapshot.reduce_motion,
                        );
                        if let Some(win) = self.popup_hwnd {
                            let raw_y = a.y
                                + slide_offset_px
                                + ((-slide_offset_px) as f64 * p).round() as i32;
                            let cur_y = if is_bottom_caret {
                                raw_y
                            } else {
                                raw_y.max(a.y - 2)
                            };
                            host::move_floating_popup_pos(win, a.x, cur_y);
                        }
                        self.opacity_anim = (0.88 + 0.12 * p.clamp(0.0, 1.0)).clamp(0.88, 1.0);
                        self.enter_anim = p.clamp(0.0, 1.0);
                        let target_secs = if self.snapshot.reduce_motion {
                            crate::ui::motion::REDUCE_MOTION_SECS
                        } else {
                            crate::ui::motion::SPRING_POPOVER_OPEN_SECS
                        };
                        if elapsed >= target_secs {
                            self.enter_anim = 1.0;
                            self.opacity_anim = 1.0;
                        }
                    }
                }
                let delay_ms = if !self.popup_shown {
                    12
                } else if self.enter_anim < 1.0
                    || self.opacity_anim < 1.0
                    || self.opened_at.elapsed() < Duration::from_millis(240)
                {
                    8
                } else {
                    28
                };
                schedule_toolbar_popover_poll(context, delay_ms);
            }
        }
    }
}

fn schedule_toolbar_popover_poll(
    context: &ComponentContext<FloatingToolbarPopoverWindow>,
    delay_ms: u64,
) {
    let _task = context.spawn_background(move |token| {
        if !token.is_cancelled() {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        FloatingToolbarPopoverMsg::Poll
    });
}

fn cubic_bezier_ease_out(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    const X1: f64 = 0.16;
    const Y1: f64 = 1.0;
    const X2: f64 = 0.30;
    const Y2: f64 = 1.0;
    let sample = |u: f64, p1: f64, p2: f64| -> f64 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * p1 + 3.0 * inv * u * u * p2 + u * u * u
    };
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..10 {
        let mid = (lo + hi) * 0.5;
        if sample(mid, X1, X2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    sample((lo + hi) * 0.5, Y1, Y2).clamp(0.0, 1.0)
}

fn popup_glass_alpha(tint: f64, is_light: bool, reduce_transparency: bool) -> u8 {
    if reduce_transparency {
        return 0xFF;
    }
    let t = tint.clamp(0.0, 1.0);
    let frac = if is_light {
        0.10 + 0.26 * t
    } else {
        0.08 + 0.24 * t
    };
    (frac * 255.0).round().clamp(20.0, 104.0) as u8
}

// ============================================================================
// Floating Liquid Glass Sidebar Overlay (keeps CEF permanently at full width)
// ============================================================================

pub const SIDEBAR_POPUP_TITLE_PREFIX: &str = "ChronosSidebarOverlay";

#[derive(Debug, Clone)]
pub struct FloatingSidebarTabEntry {
    pub id: crate::tabs::TabId,
    pub title: String,
    pub is_active: bool,
    pub group_name: Option<String>,
    pub group_rgb: Option<(u8, u8, u8)>,
    pub favicon_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct FloatingSidebarGroupEntry {
    pub id: crate::tabs::GroupId,
    pub name: String,
    pub rgb: (u8, u8, u8),
    pub collapsed: bool,
}

#[derive(Debug, Clone)]
pub struct FloatingSidebarFavoriteEntry {
    pub title: String,
    pub url: String,
    pub favicon_path: Option<PathBuf>,
    pub delete_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FloatingSidebarHistoryEntry {
    pub title: String,
    pub url: String,
    pub favicon_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct FloatingSidebarState {
    pub version: u64,
    pub visible: bool,
    pub should_close: bool,
    pub owner_window: Option<NativeWindow>,
    pub top_chrome_dips: f64,
    pub is_private: bool,
    pub is_light: bool,
    pub vertical_tabs_mode: bool,
    pub glass_tint: f64,
    pub reduce_transparency: bool,
    pub reduce_motion: bool,
    pub vault_unlocked: bool,
    pub total_blocked: u64,
    pub tabs: Vec<FloatingSidebarTabEntry>,
    pub groups: Vec<FloatingSidebarGroupEntry>,
    pub favorites: Vec<FloatingSidebarFavoriteEntry>,
    pub history: Vec<FloatingSidebarHistoryEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FloatingSidebarAction {
    NewTab,
    NewPrivateWindow,
    CreateGroup,
    ToggleSidebar,
    OpenSettings,
    SelectTab(crate::tabs::TabId),
    CloseTab(crate::tabs::TabId),
    ToggleGroup(crate::tabs::GroupId),
    Navigate(String),
    OpenNewTab(String),
    DeleteBookmark(String),
}

#[derive(Clone)]
pub struct FloatingSidebarInput {
    pub window_title: String,
    pub state: Arc<Mutex<FloatingSidebarState>>,
    pub on_action: Arc<dyn Fn(FloatingSidebarAction) + Send + Sync>,
}

impl PartialEq for FloatingSidebarInput {
    fn eq(&self, other: &Self) -> bool {
        self.window_title == other.window_title && Arc::ptr_eq(&self.state, &other.state)
    }
}

pub struct FloatingSidebarWindow {
    window_title: String,
    state: Arc<Mutex<FloatingSidebarState>>,
    on_action: Arc<dyn Fn(FloatingSidebarAction) + Send + Sync>,
    snapshot: FloatingSidebarState,
    popup_hwnd: Option<NativeWindow>,
    popup_shown: bool,
    paint_wait_ticks: u8,
    anim_progress: f64,
    anim_from: f64,
    anim_started: Option<Instant>,
    last_bounds: (i32, i32, i32, i32),
    closed: bool,
}

#[derive(Debug, Clone)]
pub enum FloatingSidebarMsg {
    Poll,
    Action(FloatingSidebarAction),
}

impl FloatingSidebarWindow {
    fn compute_owner_bounds(&self) -> Option<(i32, i32, i32, i32)> {
        let owner = self.snapshot.owner_window?;
        if !host::is_window_visible_on_screen(owner) {
            return None;
        }
        let scale = host::window_scale_factor(owner).max(1.0);
        let top_px = (self.snapshot.top_chrome_dips * scale).round() as i32;
        let (cw, ch) = host::client_rect_pixels(owner)?;
        if cw <= 0 || ch <= top_px {
            return None;
        }
        let inset_l = (8.0 * scale).round() as i32;
        let inset_t = (6.0 * scale).round() as i32;
        let inset_b = (8.0 * scale).round() as i32;
        let (sx, sy) = host::client_to_screen_point(owner, inset_l, top_px + inset_t)?;
        let sb_w = (crate::ui::sidebar::SIDEBAR_WIDTH_DIPS * scale).round() as i32;
        let sb_h = (ch - top_px - inset_t - inset_b).max(120);
        Some((sx, sy, sb_w.min((cw - inset_l).max(120)), sb_h))
    }
}

impl Component for FloatingSidebarWindow {
    type Input = FloatingSidebarInput;
    type Message = FloatingSidebarMsg;

    fn create(input: &Self::Input, context: &ComponentContext<Self>) -> Self {
        let snapshot =
            input
                .state
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| FloatingSidebarState {
                    version: 0,
                    visible: false,
                    should_close: false,
                    owner_window: None,
                    top_chrome_dips: 52.0,
                    is_private: false,
                    is_light: false,
                    vertical_tabs_mode: false,
                    glass_tint: 0.40,
                    reduce_transparency: false,
                    reduce_motion: false,
                    vault_unlocked: false,
                    total_blocked: 0,
                    tabs: Vec::new(),
                    groups: Vec::new(),
                    favorites: Vec::new(),
                    history: Vec::new(),
                });
        schedule_sidebar_poll(context, 16);
        Self {
            window_title: input.window_title.clone(),
            state: Arc::clone(&input.state),
            on_action: Arc::clone(&input.on_action),
            snapshot,
            popup_hwnd: None,
            popup_shown: false,
            paint_wait_ticks: 0,
            anim_progress: 0.0,
            anim_from: 0.0,
            anim_started: None,
            last_bounds: (0, 0, 0, 0),
            closed: false,
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let is_light = self.snapshot.is_light && !self.snapshot.is_private;
        context.window_title(self.window_title.clone());
        let theme = if is_light {
            WindowTheme::Light
        } else {
            WindowTheme::Dark
        };
        let backdrop = if self.snapshot.reduce_transparency {
            WindowBackdrop::None
        } else {
            WindowBackdrop::Acrylic
        };
        if self.popup_hwnd.is_none() {
            context.window_visuals(
                WindowVisuals::new()
                    .backdrop(backdrop)
                    .client_size(crate::ui::sidebar::SIDEBAR_WIDTH_DIPS, 640.0)
                    .theme(theme),
            );
        } else {
            context.window_visuals(WindowVisuals::new().backdrop(backdrop).theme(theme));
        }
        let tabs: Vec<crate::ui::sidebar::SidebarTabEntry> = self
            .snapshot
            .tabs
            .iter()
            .map(|t| crate::ui::sidebar::SidebarTabEntry {
                id: t.id,
                title: t.title.clone(),
                is_active: t.is_active,
                group_name: t.group_name.clone(),
                group_rgb: t.group_rgb,
                favicon_path: t.favicon_path.clone(),
                on_select: context.message(FloatingSidebarMsg::Action(
                    FloatingSidebarAction::SelectTab(t.id),
                )),
                on_close: context.message(FloatingSidebarMsg::Action(
                    FloatingSidebarAction::CloseTab(t.id),
                )),
            })
            .collect();
        let groups: Vec<crate::ui::sidebar::SidebarGroupSummary> = self
            .snapshot
            .groups
            .iter()
            .map(|g| crate::ui::sidebar::SidebarGroupSummary {
                id: g.id,
                name: g.name.clone(),
                rgb: g.rgb,
                collapsed: g.collapsed,
                on_toggle: context.message(FloatingSidebarMsg::Action(
                    FloatingSidebarAction::ToggleGroup(g.id),
                )),
            })
            .collect();
        let favorites: Vec<crate::ui::sidebar::SidebarFavorite> = self
            .snapshot
            .favorites
            .iter()
            .map(|f| crate::ui::sidebar::SidebarFavorite {
                title: f.title.clone(),
                url: f.url.clone(),
                favicon_path: f.favicon_path.clone(),
                on_open: context.message(FloatingSidebarMsg::Action(
                    FloatingSidebarAction::Navigate(f.url.clone()),
                )),
                on_open_new_tab: Some(context.message(FloatingSidebarMsg::Action(
                    FloatingSidebarAction::OpenNewTab(f.url.clone()),
                ))),
                on_delete: f.delete_url.as_ref().map(|url| {
                    context.message(FloatingSidebarMsg::Action(
                        FloatingSidebarAction::DeleteBookmark(url.clone()),
                    ))
                }),
            })
            .collect();
        let history: Vec<crate::ui::sidebar::SidebarHistoryEntry> = self
            .snapshot
            .history
            .iter()
            .map(|h| crate::ui::sidebar::SidebarHistoryEntry {
                title: h.title.clone(),
                url: h.url.clone(),
                favicon_path: h.favicon_path.clone(),
                on_open: context.message(FloatingSidebarMsg::Action(
                    FloatingSidebarAction::Navigate(h.url.clone()),
                )),
            })
            .collect();

        let body = crate::ui::sidebar::build(crate::ui::sidebar::SidebarModel {
            visible: true,
            anim_progress: 1.0,
            is_private: self.snapshot.is_private,
            is_light: self.snapshot.is_light,
            vertical_tabs_mode: self.snapshot.vertical_tabs_mode,
            glass_tint: self.snapshot.glass_tint,
            reduce_transparency: self.snapshot.reduce_transparency,
            vault_unlocked: self.snapshot.vault_unlocked,
            total_blocked: self.snapshot.total_blocked,
            tabs,
            groups,
            favorites,
            history,
            on_new_tab: context.message(FloatingSidebarMsg::Action(FloatingSidebarAction::NewTab)),
            on_new_private_window: context.message(FloatingSidebarMsg::Action(
                FloatingSidebarAction::NewPrivateWindow,
            )),
            on_create_group: context.message(FloatingSidebarMsg::Action(
                FloatingSidebarAction::CreateGroup,
            )),
            on_toggle_sidebar: context.message(FloatingSidebarMsg::Action(
                FloatingSidebarAction::ToggleSidebar,
            )),
            on_open_settings: context.message(FloatingSidebarMsg::Action(
                FloatingSidebarAction::OpenSettings,
            )),
        });

        let p = if self.popup_shown {
            self.anim_progress.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let slide_x = if self.snapshot.reduce_motion || !self.popup_shown {
            0.0
        } else {
            -24.0 * (1.0 - p)
        };
        // Keep sidebar content >= 0.88 while the Acrylic HWND is visible so closing
        // never flashes an empty solid-charcoal box.
        let opacity = if self.popup_shown {
            (0.88 + 0.12 * p).clamp(0.88, 1.0)
        } else {
            1.0
        };
        Border::new()
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .vertical_alignment(VerticalAlignment::Stretch)
            .opacity(opacity)
            .margin(Thickness::new(slide_x, 0.0, 0.0, 0.0))
            .content(body)
            .into()
    }

    fn update(&mut self, message: Self::Message, context: &ComponentContext<Self>) {
        match message {
            FloatingSidebarMsg::Action(action) => {
                (self.on_action)(action);
            }
            FloatingSidebarMsg::Poll => {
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
                    if let Some(win) = self.popup_hwnd {
                        host::hide_floating_popup_window(win);
                    }
                    let _ = context.window().request_close();
                    return;
                }

                let version_changed = latest.version != self.snapshot.version;
                let visibility_changed = latest.visible != self.snapshot.visible;
                let theme_changed = latest.is_light != self.snapshot.is_light
                    || latest.glass_tint != self.snapshot.glass_tint
                    || latest.reduce_transparency != self.snapshot.reduce_transparency;
                if version_changed {
                    self.snapshot = latest;
                }

                if self.popup_hwnd.is_none()
                    && let Some(win) = host::find_window_by_title(&self.window_title)
                {
                    let (x, y, w, h) = self
                        .compute_owner_bounds()
                        .unwrap_or((-32000, -32000, 240, 600));
                    host::configure_floating_popup_window(
                        win,
                        self.snapshot.owner_window,
                        x,
                        y,
                        w,
                        h,
                        true,
                        !self.snapshot.is_light,
                    );
                    self.popup_hwnd = Some(win);
                    self.popup_shown = false;
                    self.paint_wait_ticks = 0;
                    self.last_bounds = (x, y, w, h);
                }

                let Some(win) = self.popup_hwnd else {
                    schedule_sidebar_poll(context, 20);
                    return;
                };

                if theme_changed {
                    host::set_window_dark_titlebar(win, !self.snapshot.is_light);
                    host::apply_live_acrylic_backdrop(
                        win,
                        self.snapshot.glass_tint,
                        self.snapshot.is_light && !self.snapshot.is_private,
                        self.snapshot.reduce_transparency,
                    );
                }

                let owner_bounds = self.compute_owner_bounds();
                if owner_bounds.is_none() {
                    if self.popup_shown {
                        host::hide_floating_popup_window(win);
                        self.popup_shown = false;
                        self.anim_started = None;
                    }
                    schedule_sidebar_poll(context, 40);
                    return;
                }
                let (bx, by, bw, bh) = owner_bounds.unwrap();

                if visibility_changed {
                    if self.snapshot.visible {
                        if self.snapshot.reduce_motion {
                            host::reposition_floating_popup_window(win, bx, by, bw, bh, true);
                            host::apply_live_acrylic_backdrop(
                                win,
                                self.snapshot.glass_tint,
                                self.snapshot.is_light && !self.snapshot.is_private,
                                self.snapshot.reduce_transparency,
                            );
                            host::show_floating_popup_window(win, true);
                            self.popup_shown = true;
                            self.anim_progress = 1.0;
                            self.anim_from = 1.0;
                            self.anim_started = None;
                            self.last_bounds = (bx, by, bw, bh);
                        } else if !self.popup_shown {
                            host::move_floating_popup_offscreen(win, bw, bh);
                            self.paint_wait_ticks = 0;
                            self.anim_progress = 0.0;
                            self.anim_from = 0.0;
                            self.anim_started = None;
                        } else {
                            self.anim_from = self.anim_progress;
                            self.anim_started = Some(Instant::now());
                        }
                    } else if self.popup_shown {
                        if self.snapshot.reduce_motion {
                            host::hide_floating_popup_window(win);
                            self.popup_shown = false;
                            self.anim_progress = 0.0;
                            self.anim_from = 0.0;
                            self.anim_started = None;
                        } else {
                            self.anim_from = self.anim_progress;
                            self.anim_started = Some(Instant::now());
                        }
                    }
                } else if self.snapshot.visible && !self.popup_shown {
                    self.paint_wait_ticks = self.paint_wait_ticks.saturating_add(1);
                    if self.paint_wait_ticks >= 2 {
                        host::apply_live_acrylic_backdrop(
                            win,
                            self.snapshot.glass_tint,
                            self.snapshot.is_light && !self.snapshot.is_private,
                            self.snapshot.reduce_transparency,
                        );
                        host::reposition_floating_popup_window(win, bx, by, bw, bh, true);
                        host::show_floating_popup_window(win, true);
                        self.popup_shown = true;
                        self.last_bounds = (bx, by, bw, bh);
                        if self.snapshot.reduce_motion {
                            self.anim_progress = 1.0;
                            self.anim_started = None;
                        } else {
                            self.anim_from = 0.0;
                            self.anim_progress = 0.05;
                            self.anim_started = Some(Instant::now());
                        }
                    }
                }

                if self.popup_shown {
                    if (bx, by, bw, bh) != self.last_bounds {
                        if bw == self.last_bounds.2 && bh == self.last_bounds.3 {
                            host::move_floating_popup_pos(win, bx, by);
                        } else {
                            host::reposition_floating_popup_window(win, bx, by, bw, bh, true);
                            host::bring_window_to_top_no_activate(win);
                        }
                        self.last_bounds = (bx, by, bw, bh);
                    }
                    if let Some(started) = self.anim_started {
                        let dur = 0.260_f64;
                        let elapsed = started.elapsed().as_secs_f64();
                        let eased = crate::ui::motion::damped_spring(
                            elapsed,
                            0.82,
                            0.075,
                            self.snapshot.reduce_motion,
                        );
                        let target = if self.snapshot.visible { 1.0 } else { 0.0 };
                        self.anim_progress =
                            (self.anim_from + (target - self.anim_from) * eased).clamp(0.0, 1.0);
                        if !self.snapshot.reduce_motion {
                            let dx = (-24.0 * (1.0 - self.anim_progress)).round() as i32;
                            host::move_floating_popup_pos(win, bx + dx, by);
                        }
                        if elapsed >= dur {
                            self.anim_progress = target;
                            self.anim_from = target;
                            self.anim_started = None;
                            if !self.snapshot.visible {
                                host::hide_floating_popup_window(win);
                                self.popup_shown = false;
                            } else {
                                host::move_floating_popup_pos(win, bx, by);
                            }
                        }
                    }
                }

                let delay_ms = if self.anim_started.is_some()
                    || (self.snapshot.visible && !self.popup_shown)
                {
                    12
                } else if self.popup_shown {
                    24
                } else {
                    40
                };
                schedule_sidebar_poll(context, delay_ms);
            }
        }
    }
}

fn schedule_sidebar_poll(context: &ComponentContext<FloatingSidebarWindow>, delay_ms: u64) {
    let _task = context.spawn_background(move |token| {
        if !token.is_cancelled() {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        FloatingSidebarMsg::Poll
    });
}
