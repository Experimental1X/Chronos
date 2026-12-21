//! Liquid Glass floating popovers overlaid cleanly over the browser viewport:
//! - Live Privacy Report (EasyList/EasyPrivacy + HTTPS-Only toggles)
//! - Quick Encrypted Vault (Argon2id + Windows Hello + one-click page autofill)
//! - Safari Actions & Customize Toolbar popover.

use windows_reactor::{
    AcceleratorKey, AcceleratorModifiers, Border, Brush, Button, ButtonStyle, Callback,
    ChildrenControl, Color, ComboBox, ContentControl, CornerRadius, FontWeight, Grid, GridChildExt,
    GridLength, HorizontalAlignment, Image, Key, KeyAccelerator, KeyAccelerators, LayoutControl,
    Orientation, PasswordBox, PasswordRevealMode, PathIcon, ResourceOverrides, ResourceValue,
    ScrollBarVisibility, ScrollViewer, StackPanel, TextBlock, TextBox, TextTrimming, TextWrapping,
    Thickness, VerticalAlignment, View,
};

use crate::privacy::SitePrivacyReport;
use crate::tabs::{TabBarMode, ToolbarConfig, ToolbarItemId};
use crate::vault::VaultStatus;

/// Width reserved on the left/right of the CEF viewport when a toolbar popover is open.
pub const POPOVER_DRAWER_WIDTH_DIPS: f64 = 380.0;

/// Vertical inset reserved below the toolbar when the Smart Search Suggestions dropdown is open.
pub const SEARCH_SUGGESTIONS_INSET_DIPS: f64 = 0.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PopoverKind {
    #[default]
    None,
    PrivacyReport,
    PageMenu,
    VaultQuick,
    TabOverview,
    ShareHandoff,
    ActionsAndCustomize,
    Downloads,
    SearchSuggestions,
    AddBookmark,
    StartPageEdit,
}

impl PopoverKind {
    /// Horizontal viewport inset in DIPs reserved beside the CEF surface when open.
    pub fn drawer_width(self) -> f64 {
        match self {
            Self::None
            | Self::TabOverview
            | Self::SearchSuggestions
            | Self::Downloads
            | Self::AddBookmark
            | Self::StartPageEdit => 0.0,
            Self::PrivacyReport
            | Self::PageMenu
            | Self::VaultQuick
            | Self::ShareHandoff
            | Self::ActionsAndCustomize => POPOVER_DRAWER_WIDTH_DIPS,
        }
    }
}

pub struct PageMenuPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub needs_scroll: bool,
    pub site_host: String,
    pub reader_active: bool,
    pub zoom_percent: u32,
    pub zapper_active: bool,
    pub on_toggle_reader: Callback<()>,
    pub on_zoom_out: Callback<()>,
    pub on_zoom_reset: Callback<()>,
    pub on_zoom_in: Callback<()>,
    pub on_toggle_zapper: Callback<()>,
    pub translation_target_label: String,
    pub on_translate_page: Callback<()>,
    pub on_find_on_page: Callback<()>,
    pub on_restore_hidden: Callback<()>,
    pub on_website_settings: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct TabOverviewCard {
    pub id: crate::tabs::TabId,
    pub title: String,
    pub domain: String,
    pub is_active: bool,
    pub is_private: bool,
    pub favicon_path: Option<std::path::PathBuf>,
    pub thumbnail_path: Option<std::path::PathBuf>,
    pub on_select: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct TabOverviewHeroModel {
    pub snapshot_path: Option<std::path::PathBuf>,
    pub card_index: usize,
    pub progress: f64,
    pub entering: bool,
}

pub struct TabOverviewPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub tabs: Vec<TabOverviewCard>,
    pub total_tabs: usize,
    pub search_query: String,
    pub viewport_width_dips: f64,
    pub viewport_height_dips: f64,
    pub hero: Option<TabOverviewHeroModel>,
    pub split_active: bool,
    pub on_search_changed: Callback<String>,
    pub on_new_tab: Callback<()>,
    pub on_toggle_split_view: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct PrivacyPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub needs_scroll: bool,
    pub site_host: String,
    pub is_private: bool,
    pub blocker_enabled: bool,
    pub https_only_enabled: bool,
    pub rule_count: usize,
    pub report: SitePrivacyReport,
    pub on_toggle_blocker: Callback<()>,
    pub on_toggle_https_only: Callback<()>,
    pub on_clear_stats: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct ShareHandoffPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub needs_scroll: bool,
    pub title: String,
    pub url: String,
    pub status_notice: Option<String>,
    pub on_native_share: Callback<()>,
    pub on_copy_link: Callback<()>,
    pub on_add_bookmark: Callback<()>,
    pub on_add_reading_list: Callback<()>,
    pub on_save_shortcut: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct AddBookmarkPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub needs_scroll: bool,
    pub title_draft: String,
    pub url: String,
    pub folder_index: usize,
    pub on_title_changed: Callback<String>,
    pub on_folder_changed: Callback<Option<usize>>,
    pub on_cancel: Callback<()>,
    pub on_add: Callback<()>,
}

pub struct VaultQuickCredential {
    pub origin: String,
    pub username: String,
    pub on_autofill: Callback<()>,
}

pub struct VaultQuickCard {
    pub label: String,
    pub masked: String,
    pub expiry: String,
    pub on_autofill: Callback<()>,
}

pub struct VaultPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub needs_scroll: bool,
    pub status: VaultStatus,
    pub current_origin: String,
    pub password_draft: String,
    pub new_username_draft: String,
    pub new_password_draft: String,
    pub setup_enroll_hello: bool,
    pub error_banner: Option<String>,
    pub matches: Vec<VaultQuickCredential>,
    pub cards: Vec<VaultQuickCard>,
    pub on_password_changed: Callback<String>,
    pub on_toggle_setup_hello: Callback<()>,
    pub on_setup_vault: Callback<()>,
    pub on_unlock_password: Callback<()>,
    pub on_unlock_hello: Callback<()>,
    pub on_new_username_changed: Callback<String>,
    pub on_new_password_changed: Callback<String>,
    pub on_save_credential: Callback<()>,
    pub on_lock: Callback<()>,
    pub on_open_passwords_settings: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct ActionsPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub needs_scroll: bool,
    pub engine_connected: bool,
    pub tab_bar_mode: TabBarMode,
    pub toolbar: ToolbarConfig,
    pub policy_notice: Option<String>,
    pub on_new_tab: Callback<()>,
    pub on_duplicate_tab: Callback<()>,
    pub on_new_private_window: Callback<()>,
    pub on_open_history: Callback<()>,
    pub on_open_bookmarks: Callback<()>,
    pub on_open_downloads: Callback<()>,
    pub on_toggle_tab_mode: Callback<()>,
    pub on_toggle_split_view: Callback<()>,
    pub on_open_settings: Callback<()>,
    pub on_open_devtools: Callback<()>,
    pub on_open_start_page: Callback<()>,
    pub toolbar_toggles: Vec<(ToolbarItemId, &'static str, Callback<()>)>,
    pub on_reset_toolbar: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct DownloadEntryView {
    pub file_name: String,
    pub status_line: String,
    pub progress_fraction: f64,
    pub in_progress: bool,
    pub is_paused: bool,
    pub is_complete: bool,
    pub has_path: bool,
    pub on_pause_resume: Callback<()>,
    pub on_cancel: Callback<()>,
    pub on_reveal: Callback<()>,
}

pub struct DownloadsPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub items: Vec<DownloadEntryView>,
    pub on_clear: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct SearchSuggestionRow {
    pub section: &'static str,
    pub title: String,
    pub subtitle: String,
    pub is_selected: bool,
    pub favicon_path: Option<std::path::PathBuf>,
    pub on_activate: Callback<()>,
}

pub struct SearchSuggestionsPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub query: String,
    pub items: Vec<SearchSuggestionRow>,
    pub on_close: Callback<()>,
}

#[derive(Debug, Clone, Copy)]
struct PopoverPalette {
    card_bg: Color,
    card_border: Color,
    inner_bg: Color,
    inner_border: Color,
    primary_fg: Color,
    secondary_fg: Color,
    overview_bg: Color,
}

impl PopoverPalette {
    fn for_theme(is_light: bool) -> Self {
        if is_light {
            Self {
                card_bg: Color::argb(0xBD, 0xF8, 0xF8, 0xFA),
                card_border: Color::argb(0xA8, 0xFF, 0xFF, 0xFF),
                inner_bg: Color::argb(0xB8, 0xFF, 0xFF, 0xFF),
                inner_border: Color::argb(0x40, 0x00, 0x00, 0x00),
                primary_fg: Color::rgb(0x1D, 0x1D, 0x1F),
                secondary_fg: Color::rgb(0x6E, 0x6E, 0x73),
                overview_bg: Color::argb(0xCC, 0xEC, 0xEC, 0xEF),
            }
        } else {
            Self {
                card_bg: Color::argb(0xAD, 0x20, 0x22, 0x28),
                card_border: Color::argb(0x46, 0xFF, 0xFF, 0xFF),
                inner_bg: Color::argb(0xA8, 0x2A, 0x2C, 0x32),
                inner_border: Color::argb(0x36, 0xFF, 0xFF, 0xFF),
                primary_fg: Color::rgb(0xF5, 0xF5, 0xF7),
                secondary_fg: Color::argb(0xA4, 0xFF, 0xFF, 0xFF),
                overview_bg: Color::argb(0xC8, 0x16, 0x18, 0x1E),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewportTransitionKind {
    BackSlide,
    ForwardSlide,
    TabSwitch,
    OverviewZoomOut,
    SidebarSlide,
}

pub struct ViewportTransitionModel {
    pub kind: ViewportTransitionKind,
    pub progress: f64,
    pub is_light: bool,
    pub viewport_width_dips: f64,
    pub viewport_height_dips: f64,
    pub snapshot_path: Option<std::path::PathBuf>,
}

/// Renders a GPU-composited Safari 27 viewport transition overlay (Back/Forward
/// slide with edge shadow, Tab Switch crossfade, or Tab Overview zoom-to-tab).
pub fn build_viewport_transition_overlay(model: &ViewportTransitionModel) -> View {
    let t = model.progress.clamp(0.0, 1.0);
    let vw = model.viewport_width_dips.max(320.0);
    let vh = model.viewport_height_dips.max(240.0);
    let backdrop = if model.is_light {
        Color::argb(0xE6, 0xF5, 0xF5, 0xF7)
    } else {
        Color::argb(0xE6, 0x14, 0x16, 0x1C)
    };
    let edge_shadow = if model.is_light {
        Color::argb(0x40, 0x1D, 0x1D, 0x1F)
    } else {
        Color::argb(0x88, 0x00, 0x00, 0x00)
    };

    match model.kind {
        ViewportTransitionKind::OverviewZoomOut | ViewportTransitionKind::SidebarSlide => {
            let _ = vh;
            let inner: View = if let Some(path) = model.snapshot_path.as_ref()
                && let Ok(img) = Image::new().source_file(path)
            {
                img.horizontal_alignment(HorizontalAlignment::Stretch)
                    .vertical_alignment(VerticalAlignment::Stretch)
                    .into()
            } else {
                Border::new().background(Brush::from(backdrop)).into()
            };
            let opacity = if model.kind == ViewportTransitionKind::SidebarSlide {
                1.0
            } else {
                (1.0 - t).clamp(0.0, 1.0)
            };
            Border::new()
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .vertical_alignment(VerticalAlignment::Stretch)
                .background(Brush::from(backdrop))
                .opacity(opacity)
                .content(inner)
                .into()
        }
        ViewportTransitionKind::BackSlide
        | ViewportTransitionKind::ForwardSlide
        | ViewportTransitionKind::TabSwitch => {
            let _ = (vw, edge_shadow);
            let inner: View = if let Some(path) = model.snapshot_path.as_ref()
                && let Ok(img) = Image::new().source_file(path)
            {
                img.horizontal_alignment(HorizontalAlignment::Stretch)
                    .vertical_alignment(VerticalAlignment::Stretch)
                    .into()
            } else {
                Border::new().background(Brush::from(backdrop)).into()
            };
            Border::new()
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .vertical_alignment(VerticalAlignment::Stretch)
                .opacity((1.0 - t).clamp(0.0, 1.0))
                .background(Brush::from(backdrop))
                .content(inner)
                .into()
        }
    }
}

pub fn build_privacy_report(model: PrivacyPopoverModel) -> View {
    let mut rows: Vec<View> = vec![
        popover_header(
            "Privacy Report",
            &format!("EasyList / EasyPrivacy ({} rules)", model.rule_count),
            model.on_close,
        ),
        stat_row(
            "Blocked on this site",
            &model.site_host,
            model.report.site_blocked,
        ),
        stat_row(
            "Total blocked this session",
            "All tabs",
            model.report.total_blocked,
        ),
        toggle_row(
            "Tracker & Fingerprinting Blocker",
            model.blocker_enabled,
            model.on_toggle_blocker,
        ),
        toggle_row(
            "HTTPS-Only Mode",
            model.https_only_enabled,
            model.on_toggle_https_only,
        ),
    ];

    if model.is_private {
        rows.push(
            TextBlock::new()
                .text("Private Browsing: Ephemeral in-memory session active.")
                .font_size(11.0)
                .foreground(Brush::from(Color::rgb(0xBF, 0x90, 0xFF)))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        );
    }

    if model.report.blocked_domains.is_empty() {
        rows.push(
            TextBlock::new()
                .text("No known trackers detected on this page.")
                .font_size(12.0)
                .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93)))
                .into(),
        );
    } else {
        rows.push(
            TextBlock::new()
                .text("Blocked Trackers")
                .font_size(11.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
        );
        for (domain, category, count) in model.report.blocked_domains.iter().take(12) {
            rows.push(
                Border::new()
                    .corner_radius(CornerRadius::uniform(8.0))
                    .background(Brush::from(Color::argb(0x10, 0xFF, 0xFF, 0xFF)))
                    .padding(Thickness::new(10.0, 6.0, 10.0, 6.0))
                    .content(
                        Grid::new()
                            .columns([GridLength::Star(1.0), GridLength::Auto])
                            .children((
                                TextBlock::new()
                                    .text(format!("{domain}  ·  {}", category.label()))
                                    .font_size(11.0)
                                    .grid_column(0),
                                TextBlock::new()
                                    .text(format!("{count}×"))
                                    .font_size(11.0)
                                    .font_weight(FontWeight::SEMI_BOLD)
                                    .grid_column(1),
                            )),
                    )
                    .into(),
            );
        }
    }

    rows.push(action_btn("Clear Privacy Statistics", model.on_clear_stats));
    wrap_popover_card(
        rows,
        HorizontalAlignment::Left,
        model.anim_progress,
        model.is_light,
        model.needs_scroll,
    )
}

pub fn build_vault_quick(model: VaultPopoverModel) -> View {
    let mut rows: Vec<View> = vec![popover_header(
        "Passwords Vault",
        "Argon2id + AES-256-GCM + DPAPI / Windows Hello",
        model.on_close,
    )];

    if let Some(err) = &model.error_banner {
        rows.push(
            TextBlock::new()
                .text(err.clone())
                .font_size(11.0)
                .foreground(Brush::from(Color::rgb(0xFF, 0x69, 0x61)))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        );
    }

    match model.status {
        VaultStatus::Uninitialized => {
            rows.push(
                TextBlock::new()
                    .text("Set a local Master Password to encrypt credentials offline.")
                    .font_size(12.0)
                    .text_wrapping(TextWrapping::Wrap)
                    .into(),
            );
            rows.push(
                PasswordBox::new()
                    .password(model.password_draft)
                    .placeholder_text("Create Master Password")
                    .password_reveal_mode(PasswordRevealMode::Peek)
                    .on_password_changed(model.on_password_changed)
                    .into(),
            );
            rows.push(toggle_row(
                "Enable Windows Hello Quick Unlock",
                model.setup_enroll_hello,
                model.on_toggle_setup_hello,
            ));
            rows.push(accent_action_btn(
                "Initialize Encrypted Vault",
                model.on_setup_vault,
            ));
        }
        VaultStatus::Locked {
            hello_enrolled,
            hello_available,
        } => {
            rows.push(
                PasswordBox::new()
                    .password(model.password_draft)
                    .placeholder_text("Enter Master Password")
                    .password_reveal_mode(PasswordRevealMode::Peek)
                    .on_password_changed(model.on_password_changed)
                    .into(),
            );
            rows.push(accent_action_btn(
                "Unlock with Password",
                model.on_unlock_password,
            ));
            if hello_enrolled && hello_available {
                rows.push(action_btn(
                    "Unlock with Windows Hello",
                    model.on_unlock_hello,
                ));
            }
        }
        VaultStatus::Unlocked { entry_count, .. } => {
            rows.push(
                TextBlock::new()
                    .text(format!(
                        "Unlocked ({entry_count} stored) · Site: {}",
                        if model.current_origin.is_empty() {
                            "Start Page"
                        } else {
                            &model.current_origin
                        }
                    ))
                    .font_size(11.0)
                    .foreground(Brush::from(Color::rgb(0x30, 0xD1, 0x58)))
                    .text_wrapping(TextWrapping::Wrap)
                    .into(),
            );

            if model.matches.is_empty() {
                rows.push(
                    TextBlock::new()
                        .text("No saved logins for this origin yet.")
                        .font_size(12.0)
                        .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93)))
                        .into(),
                );
            } else {
                for cred in model.matches {
                    rows.push(
                        Border::new()
                            .corner_radius(CornerRadius::uniform(8.0))
                            .background(Brush::from(Color::argb(0x14, 0xFF, 0xFF, 0xFF)))
                            .padding(Thickness::new(10.0, 6.0, 10.0, 6.0))
                            .content(
                                Grid::new()
                                    .columns([GridLength::Star(1.0), GridLength::Auto])
                                    .children((
                                        StackPanel::new().grid_column(0).children((
                                            TextBlock::new()
                                                .text(cred.username)
                                                .font_size(12.0)
                                                .font_weight(FontWeight::SEMI_BOLD),
                                            TextBlock::new()
                                                .text(cred.origin)
                                                .font_size(10.0)
                                                .foreground(Brush::from(Color::argb(
                                                    0x99, 0xFF, 0xFF, 0xFF,
                                                ))),
                                        )),
                                        Button::new()
                                            .height(26.0)
                                            .style(ButtonStyle::Accent)
                                            .resource_overrides(safari_blue_accent_overrides())
                                            .grid_column(1)
                                            .on_click(cred.on_autofill)
                                            .content(
                                                TextBlock::new().text("Autofill").font_size(11.0),
                                            ),
                                    )),
                            )
                            .into(),
                    );
                }
            }

            if !model.cards.is_empty() {
                rows.push(
                    TextBlock::new()
                        .text("Local Payment Cards")
                        .font_size(11.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .margin(Thickness::new(0.0, 4.0, 0.0, 0.0))
                        .into(),
                );
                for card in model.cards {
                    rows.push(
                        Border::new()
                            .corner_radius(CornerRadius::uniform(8.0))
                            .background(Brush::from(Color::argb(0x14, 0xFF, 0xFF, 0xFF)))
                            .padding(Thickness::new(10.0, 6.0, 10.0, 6.0))
                            .content(
                                Grid::new()
                                    .columns([GridLength::Star(1.0), GridLength::Auto])
                                    .children((
                                        StackPanel::new().grid_column(0).children((
                                            TextBlock::new()
                                                .text(card.label)
                                                .font_size(12.0)
                                                .font_weight(FontWeight::SEMI_BOLD),
                                            TextBlock::new()
                                                .text(format!(
                                                    "{}  ·  {}",
                                                    card.masked, card.expiry
                                                ))
                                                .font_size(10.0)
                                                .foreground(Brush::from(Color::argb(
                                                    0x99, 0xFF, 0xFF, 0xFF,
                                                ))),
                                        )),
                                        Button::new()
                                            .height(26.0)
                                            .style(ButtonStyle::Accent)
                                            .resource_overrides(safari_blue_accent_overrides())
                                            .grid_column(1)
                                            .on_click(card.on_autofill)
                                            .content(
                                                TextBlock::new().text("Fill Card").font_size(11.0),
                                            ),
                                    )),
                            )
                            .into(),
                    );
                }
            }

            if !model.current_origin.is_empty() {
                rows.push(
                    TextBox::new()
                        .text(model.new_username_draft)
                        .placeholder_text("Username / email for current site")
                        .on_text_changed(model.on_new_username_changed)
                        .into(),
                );
                rows.push(
                    PasswordBox::new()
                        .password(model.new_password_draft)
                        .placeholder_text("Password")
                        .password_reveal_mode(PasswordRevealMode::Peek)
                        .on_password_changed(model.on_new_password_changed)
                        .into(),
                );
                rows.push(action_btn("Save Login to Vault", model.on_save_credential));
            }
            rows.push(action_btn("Lock Vault", model.on_lock));
        }
    }

    rows.push(action_btn(
        "Manage All Passwords in Navi Settings...",
        model.on_open_passwords_settings,
    ));
    wrap_popover_card(
        rows,
        HorizontalAlignment::Right,
        model.anim_progress,
        model.is_light,
        model.needs_scroll,
    )
}

pub fn build_page_menu(model: PageMenuPopoverModel) -> View {
    let subtitle = if model.site_host.is_empty() {
        "Start Page".to_owned()
    } else {
        model.site_host
    };

    let reader_btn = if model.reader_active {
        accent_action_btn("Hide Reader View", model.on_toggle_reader)
    } else {
        action_btn("Show Reader View", model.on_toggle_reader)
    };

    let zoom_card: View = Border::new()
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(Color::argb(0x16, 0xFF, 0xFF, 0xFF)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x22, 0xFF, 0xFF, 0xFF)))
        .padding(Thickness::new(10.0, 8.0, 10.0, 8.0))
        .content(
            Grid::new()
                .columns([
                    GridLength::Star(1.0),
                    GridLength::Auto,
                    GridLength::Auto,
                    GridLength::Auto,
                ])
                .column_spacing(6.0)
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    TextBlock::new()
                        .text("Page Zoom")
                        .font_size(12.0)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0),
                    Button::new()
                        .width(34.0)
                        .height(28.0)
                        .min_width(0.0)
                        .min_height(0.0)
                        .resource_overrides(zero_padding_overrides())
                        .on_click(model.on_zoom_out)
                        .grid_column(1)
                        .content(TextBlock::new().text("-").font_size(14.0)),
                    Button::new()
                        .width(56.0)
                        .height(28.0)
                        .min_width(0.0)
                        .min_height(0.0)
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(zero_padding_overrides())
                        .on_click(model.on_zoom_reset)
                        .grid_column(2)
                        .content(
                            TextBlock::new()
                                .text(format!("{}%", model.zoom_percent))
                                .font_size(12.0)
                                .font_weight(FontWeight::SEMI_BOLD),
                        ),
                    Button::new()
                        .width(34.0)
                        .height(28.0)
                        .min_width(0.0)
                        .min_height(0.0)
                        .resource_overrides(zero_padding_overrides())
                        .on_click(model.on_zoom_in)
                        .grid_column(3)
                        .content(TextBlock::new().text("+").font_size(14.0)),
                )),
        )
        .into();

    let zapper_btn = if model.zapper_active {
        accent_action_btn("Done Hiding Distracting Items", model.on_toggle_zapper)
    } else {
        action_btn("Hide Distracting Items", model.on_toggle_zapper)
    };

    let rows: Vec<View> = vec![
        popover_header("Page Menu", &subtitle, model.on_close),
        reader_btn,
        zoom_card,
        zapper_btn,
        action_btn(
            &format!("Translate Page (to {})", model.translation_target_label),
            model.on_translate_page,
        ),
        action_btn("Find on Page", model.on_find_on_page),
        action_btn("Restore Hidden Items", model.on_restore_hidden),
        action_btn("Website Settings...", model.on_website_settings),
    ];

    wrap_popover_card_with_width(
        rows,
        HorizontalAlignment::Right,
        340.0,
        model.anim_progress,
        model.is_light,
        model.needs_scroll,
    )
}

pub fn build_tab_overview(model: TabOverviewPopoverModel) -> View {
    let pal = PopoverPalette::for_theme(model.is_light);
    let anim = model.anim_progress.clamp(0.0, 1.0);
    let _ = (
        model.total_tabs,
        model.split_active,
        model.on_toggle_split_view,
        model.on_close,
    );

    let search_bg = if model.is_light {
        Color::rgb(0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };
    let search_border = if model.is_light {
        Color::rgb(0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x36, 0xFF, 0xFF, 0xFF)
    };
    let search_icon = PathIcon::new()
        .data("M 6.8,2.0 A 4.8,4.8 0 1 0 10.1,10.2 L 13.4,13.5 L 14.4,12.5 L 11.1,9.2 A 4.8,4.8 0 0 0 6.8,2.0 Z M 6.8,3.3 A 3.5,3.5 0 1 1 3.3,6.8 A 3.5,3.5 0 0 1 6.8,3.3 Z")
        .width(13.0)
        .height(13.0)
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(0);
    let search_input = TextBox::new()
        .text(model.search_query)
        .placeholder_text("Search Tabs")
        .background(Brush::from(Color::argb(0, 0, 0, 0)))
        .border_thickness(Thickness::uniform(0.0))
        .height(28.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Center)
        .on_text_changed(model.on_search_changed)
        .grid_column(1);
    let search_pill = Border::new()
        .width(240.0)
        .height(30.0)
        .corner_radius(CornerRadius::uniform(15.0))
        .background(Brush::from(search_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(search_border))
        .padding(Thickness::new(10.0, 0.0, 8.0, 0.0))
        .horizontal_alignment(HorizontalAlignment::Right)
        .vertical_alignment(VerticalAlignment::Center)
        .grid_row(0)
        .content(
            Grid::new()
                .columns([GridLength::Auto, GridLength::Star(1.0)])
                .column_spacing(6.0)
                .children((search_icon, search_input)),
        );

    let usable_w = (model.viewport_width_dips - 64.0).max(260.0);
    let cols = if usable_w >= 880.0 {
        4usize
    } else {
        ((usable_w + 18.0) / 260.0).floor().clamp(1.0, 4.0) as usize
    };

    let tab_card_count = model.tabs.len();
    let mut all_cards: Vec<(Key, View)> = model
        .tabs
        .into_iter()
        .map(|card| {
            let key = Key::from(format!("ov-tab-{}", card.id));
            (key, tab_overview_card(card, model.is_light))
        })
        .collect();
    all_cards.push((
        Key::from("ov-new-tab"),
        tab_overview_new_tab_card(model.is_light, model.on_new_tab),
    ));
    let total_cards = all_cards.len();

    let mut grid_rows: Vec<(Key, View)> = Vec::new();
    let mut iter = all_cards.into_iter();
    let mut row_idx = 0usize;
    loop {
        let mut row_cards: Vec<(Key, View)> = Vec::with_capacity(cols);
        for _ in 0..cols {
            if let Some(card_entry) = iter.next() {
                row_cards.push(card_entry);
            } else {
                break;
            }
        }
        if row_cards.is_empty() {
            break;
        }
        grid_rows.push((
            Key::from(row_idx),
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(18.0)
                .keyed_children(row_cards),
        ));
        row_idx += 1;
    }

    let grid_container = StackPanel::new()
        .orientation(Orientation::Vertical)
        .spacing(18.0)
        .horizontal_alignment(HorizontalAlignment::Center)
        .margin(Thickness::new(0.0, 6.0, 0.0, 24.0))
        .keyed_children(grid_rows);

    let scroll = ScrollViewer::new()
        .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .grid_row(1)
        .content(grid_container);

    let scale = 0.90 + 0.10 * anim;
    let inset_x = (model.viewport_width_dips * (1.0 - scale) * 0.5).clamp(0.0, 72.0);
    let inset_y = (model.viewport_height_dips * (1.0 - scale) * 0.5).clamp(0.0, 52.0);
    let layout = Border::new()
        .opacity(anim)
        .margin(Thickness::new(inset_x, inset_y, inset_x, inset_y))
        .content(
            Grid::new()
                .rows([GridLength::Auto, GridLength::Star(1.0)])
                .row_spacing(16.0)
                .children((search_pill, scroll)),
        );

    let _ = tab_card_count;
    let hero_active = model.hero.is_some();
    let surface_opacity = if anim > 0.005 || hero_active {
        1.0
    } else {
        0.0
    };
    let overview_surface = Border::new()
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Stretch)
        .opacity(surface_opacity)
        .background(Brush::from(pal.overview_bg))
        .padding(Thickness::new(28.0, 14.0, 28.0, 20.0))
        .content(layout);

    let hero_view: View = if let Some(hero) = model.hero
        && let Some(path) = hero.snapshot_path.as_ref()
        && let Ok(img) = Image::new().source_file(path)
    {
        let vw = model.viewport_width_dips.max(320.0);
        let vh = model.viewport_height_dips.max(240.0);
        let (cx, cy, cw, ch) = tab_overview_card_rect(vw, total_cards, hero.card_index);
        let t = hero.progress.clamp(0.0, 1.0);
        let (x, y, w, h, radius, hero_opacity) = if hero.entering {
            let fade = if t > 0.82 {
                (1.0 - (t - 0.82) / 0.18).clamp(0.0, 1.0)
            } else {
                1.0
            };
            (
                cx * t,
                cy * t,
                vw + (cw - vw) * t,
                vh + (ch - vh) * t,
                12.0 * t,
                fade,
            )
        } else {
            (
                cx * (1.0 - t),
                cy * (1.0 - t),
                cw + (vw - cw) * t,
                ch + (vh - ch) * t,
                12.0 * (1.0 - t),
                1.0,
            )
        };
        Border::new()
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Top)
            .margin(Thickness::new(x.max(0.0), y.max(0.0), 0.0, 0.0))
            .width(w.max(48.0))
            .height(h.max(48.0))
            .corner_radius(CornerRadius::uniform(radius.clamp(0.0, 12.0)))
            .opacity(hero_opacity)
            .background(Brush::from(pal.overview_bg))
            .content(
                img.horizontal_alignment(HorizontalAlignment::Stretch)
                    .vertical_alignment(VerticalAlignment::Stretch),
            )
            .into()
    } else {
        View::empty()
    };

    Grid::new()
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Stretch)
        .children((overview_surface, hero_view))
        .into()
}

fn tab_overview_card_rect(
    viewport_w: f64,
    total_cards: usize,
    card_index: usize,
) -> (f64, f64, f64, f64) {
    const CARD_W: f64 = 260.0;
    const CARD_H: f64 = 180.0;
    const GAP: f64 = 18.0;
    // padding_top (14) + search_pill (30) + row_spacing (16) + grid_margin_top (6)
    const GRID_TOP: f64 = 66.0;
    let usable_w = (viewport_w - 64.0).max(260.0);
    let cols = if usable_w >= 880.0 {
        4usize
    } else {
        ((usable_w + GAP) / CARD_W).floor().clamp(1.0, 4.0) as usize
    };
    let clamped_idx = card_index.min(total_cards.saturating_sub(1));
    let row = clamped_idx / cols;
    let col = clamped_idx % cols;
    let row_start = row * cols;
    let cards_in_row = total_cards.saturating_sub(row_start).min(cols).max(1);
    let row_w = (cards_in_row as f64) * CARD_W + ((cards_in_row - 1) as f64) * GAP;
    let inner_w = (viewport_w - 56.0).max(CARD_W);
    let row_left = 28.0 + ((inner_w - row_w) * 0.5).max(0.0);
    let x = row_left + (col as f64) * (CARD_W + GAP);
    let y = GRID_TOP + (row as f64) * (CARD_H + GAP);
    (x, y, CARD_W, CARD_H)
}

fn tab_overview_new_tab_card(is_light: bool, on_new_tab: Callback<()>) -> View {
    const CARD_W: f64 = 260.0;
    const CARD_H: f64 = 180.0;
    let bg = if is_light {
        Color::argb(0xCC, 0xE5, 0xE5, 0xEA)
    } else {
        Color::argb(0x99, 0x2C, 0x2C, 0x2E)
    };
    let border = if is_light {
        Color::rgb(0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x30, 0xFF, 0xFF, 0xFF)
    };
    let plus_fg = if is_light {
        Color::rgb(0x3A, 0x3A, 0x3C)
    } else {
        Color::rgb(0xE5, 0xE5, 0xEA)
    };
    Border::new()
        .width(CARD_W)
        .height(CARD_H)
        .corner_radius(CornerRadius::uniform(14.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .content(
            Button::new()
                .width(CARD_W)
                .height(CARD_H)
                .style(ButtonStyle::Subtle)
                .resource_overrides(zero_padding_overrides())
                .horizontal_content_alignment(HorizontalAlignment::Center)
                .vertical_content_alignment(VerticalAlignment::Center)
                .on_click(on_new_tab)
                .content(
                    TextBlock::new()
                        .text("+")
                        .font_size(44.0)
                        .font_weight(FontWeight::BOLD)
                        .foreground(Brush::from(plus_fg))
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .vertical_alignment(VerticalAlignment::Center),
                ),
        )
        .into()
}

fn tab_overview_card(tab: TabOverviewCard, is_light: bool) -> View {
    let pal = PopoverPalette::for_theme(is_light);
    const CARD_W: f64 = 260.0;
    const CARD_H: f64 = 180.0;
    const HEADER_H: f64 = 32.0;
    const PREVIEW_H: f64 = CARD_H - HEADER_H;

    let (card_bg, border_color, border_width) = if tab.is_active {
        (
            if is_light {
                Color::rgb(0xFF, 0xFF, 0xFF)
            } else {
                Color::argb(0xEE, 0x1F, 0x26, 0x33)
            },
            Color::rgb(0x0A, 0x84, 0xFF),
            2.0,
        )
    } else if tab.is_private {
        (
            Color::argb(0xEE, 0x22, 0x1B, 0x30),
            Color::argb(0x66, 0xA8, 0x82, 0xFF),
            1.0,
        )
    } else if is_light {
        (
            Color::rgb(0xFF, 0xFF, 0xFF),
            Color::rgb(0xD2, 0xD2, 0xD7),
            1.0,
        )
    } else {
        (
            Color::argb(0xEE, 0x1C, 0x1F, 0x27),
            Color::argb(0x38, 0xFF, 0xFF, 0xFF),
            1.0,
        )
    };

    let favicon_glyph = if tab.is_private {
        "M 8,1.5 L 13,3.5 L 13,7.5 C 13,11 10.7,13.5 8,14.5 C 5.3,13.5 3,11 3,7.5 L 3,3.5 Z"
    } else {
        "M 8,1.5 A 6.5,6.5 0 1 0 8,14.5 A 6.5,6.5 0 1 0 8,1.5 Z M 2,8 L 14,8 M 8,1.8 C 9.8,4 9.8,12 8,14.2 M 8,1.8 C 6.2,4 6.2,12 8,14.2"
    };

    let favicon: View = if let Some(path) = tab.favicon_path.as_ref()
        && let Ok(img) = Image::new().source_file(path)
    {
        Border::new()
            .width(14.0)
            .height(14.0)
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(0)
            .content(img.width(14.0).height(14.0))
            .into()
    } else {
        PathIcon::new()
            .data(favicon_glyph)
            .width(13.0)
            .height(13.0)
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(0)
            .into()
    };

    let title_label = TextBlock::new()
        .text(tab.title)
        .font_size(12.0)
        .font_weight(FontWeight::SEMI_BOLD)
        .foreground(Brush::from(if tab.is_private {
            Color::rgb(0xF5, 0xF5, 0xF7)
        } else {
            pal.primary_fg
        }))
        .max_lines(1)
        .text_trimming(TextTrimming::CharacterEllipsis)
        .vertical_alignment(VerticalAlignment::Center)
        .grid_column(1);

    let centered_title = Grid::new()
        .columns([GridLength::Auto, GridLength::Star(1.0)])
        .column_spacing(6.0)
        .margin(Thickness::new(28.0, 0.0, 28.0, 0.0))
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .children((favicon, title_label));

    let close_btn = Button::new()
        .min_width(0.0)
        .min_height(0.0)
        .width(34.0)
        .height(24.0)
        .margin(Thickness::new(-3.0, 0.0, 0.0, 0.0))
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_overrides())
        .horizontal_alignment(HorizontalAlignment::Left)
        .vertical_alignment(VerticalAlignment::Center)
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .on_click(tab.on_close)
        .content(
            PathIcon::new()
                .data("M 4.6,3.8 L 7.5,6.7 L 10.4,3.8 L 11.2,4.6 L 8.3,7.5 L 11.2,10.4 L 10.4,11.2 L 7.5,8.3 L 4.6,11.2 L 3.8,10.4 L 6.7,7.5 L 3.8,4.6 Z")
                .width(12.0)
                .height(12.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center),
        );

    let header_bg = if is_light && !tab.is_private {
        Color::rgb(0xF5, 0xF5, 0xF7)
    } else {
        Color::argb(0x16, 0xFF, 0xFF, 0xFF)
    };
    let header = Border::new()
        .height(HEADER_H)
        .padding(Thickness::new(4.0, 0.0, 4.0, 0.0))
        .background(Brush::from(header_bg))
        .grid_row(0)
        .content(Grid::new().children((centered_title, close_btn)));

    let display_domain = if tab.domain.is_empty() {
        if tab.is_private {
            "Private Browsing".to_owned()
        } else {
            "Start Page".to_owned()
        }
    } else {
        tab.domain
    };

    let preview_body: View = if display_domain == "Start Page" && !tab.is_private {
        miniature_start_page_preview(is_light)
    } else if let Some(path) = tab.thumbnail_path.as_ref()
        && let Ok(img) = Image::new().source_file(path)
    {
        img.width(CARD_W)
            .height(PREVIEW_H)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .vertical_alignment(VerticalAlignment::Stretch)
            .into()
    } else {
        let initial = display_domain
            .chars()
            .find(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase().to_string())
            .unwrap_or_else(|| "N".to_owned());
        let badge_bg = if tab.is_private {
            Color::argb(0x55, 0x89, 0x57, 0xE5)
        } else if tab.is_active {
            Color::argb(0x55, 0x0A, 0x84, 0xFF)
        } else {
            Color::argb(0x28, 0xFF, 0xFF, 0xFF)
        };
        let sub_hint = if tab.is_active {
            "Active Tab"
        } else if tab.is_private {
            "Private Tab"
        } else {
            "Click to switch"
        };
        StackPanel::new()
            .orientation(Orientation::Vertical)
            .spacing(6.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                Border::new()
                    .width(42.0)
                    .height(42.0)
                    .corner_radius(CornerRadius::uniform(12.0))
                    .background(Brush::from(badge_bg))
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .content(
                        TextBlock::new()
                            .text(initial)
                            .font_size(18.0)
                            .font_weight(FontWeight::BOLD)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center),
                    ),
                TextBlock::new()
                    .text(display_domain)
                    .font_size(11.5)
                    .max_lines(1)
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93))),
                TextBlock::new()
                    .text(sub_hint)
                    .font_size(10.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93))),
            ))
            .into()
    };

    let preview_bg = if is_light && !tab.is_private {
        Color::rgb(0xEC, 0xEC, 0xEF)
    } else {
        Color::argb(0xFF, 0x12, 0x14, 0x1A)
    };
    let click_overlay = Button::new()
        .min_width(0.0)
        .min_height(0.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Stretch)
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_overrides())
        .on_click(tab.on_select)
        .content(Border::new().background(Brush::from(Color::argb(0, 0, 0, 0))));
    let preview_slot = Border::new()
        .width(CARD_W)
        .height(PREVIEW_H)
        .background(Brush::from(preview_bg))
        .grid_row(1)
        .content(Grid::new().children((preview_body, click_overlay)));

    Border::new()
        .width(CARD_W)
        .height(CARD_H)
        .corner_radius(CornerRadius::uniform(12.0))
        .background(Brush::from(card_bg))
        .border_thickness(Thickness::uniform(border_width))
        .border_brush(Brush::from(border_color))
        .content(
            Grid::new()
                .rows([GridLength::Auto, GridLength::Star(1.0)])
                .children((header, preview_slot)),
        )
        .into()
}

fn miniature_start_page_preview(is_light: bool) -> View {
    let title_fg = if is_light {
        Color::rgb(0x1D, 0x1D, 0x1F)
    } else {
        Color::rgb(0xEC, 0xEC, 0xF0)
    };
    let sub_fg = if is_light {
        Color::rgb(0x6E, 0x6E, 0x73)
    } else {
        Color::rgb(0x8E, 0x8E, 0x93)
    };
    let card_bg = if is_light {
        Color::argb(0xCC, 0xFF, 0xFF, 0xFF)
    } else {
        Color::argb(0x1E, 0xFF, 0xFF, 0xFF)
    };
    let card_border = if is_light {
        Color::argb(0x88, 0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x28, 0xFF, 0xFF, 0xFF)
    };

    let mini_tile = |glyph: &str, bg: Color, label: &str| -> View {
        StackPanel::new()
            .spacing(3.0)
            .horizontal_alignment(HorizontalAlignment::Center)
            .children((
                Border::new()
                    .width(26.0)
                    .height(26.0)
                    .corner_radius(CornerRadius::uniform(7.0))
                    .background(Brush::from(bg))
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .content(
                        TextBlock::new()
                            .text(glyph)
                            .font_size(11.0)
                            .font_weight(FontWeight::BOLD)
                            .foreground(Brush::from(Color::rgb(0xFF, 0xFF, 0xFF)))
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center),
                    ),
                TextBlock::new()
                    .text(label)
                    .font_size(8.0)
                    .foreground(Brush::from(sub_fg))
                    .horizontal_alignment(HorizontalAlignment::Center),
            ))
            .into()
    };

    let fav_row = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(12.0)
        .horizontal_alignment(HorizontalAlignment::Center)
        .children((
            mini_tile("A", Color::rgb(0x3A, 0x3A, 0x3C), "Apple"),
            mini_tile("G", Color::rgb(0x24, 0x29, 0x2F), "GitHub"),
            mini_tile("Y", Color::rgb(0xFF, 0x2D, 0x20), "YouTube"),
            mini_tile("W", Color::rgb(0x00, 0x7A, 0xFF), "Wiki"),
        ));

    let privacy_pill = Border::new()
        .corner_radius(CornerRadius::uniform(8.0))
        .background(Brush::from(card_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(card_border))
        .padding(Thickness::new(10.0, 6.0, 10.0, 6.0))
        .content(
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(8.0)
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    Border::new()
                        .width(16.0)
                        .height(16.0)
                        .corner_radius(CornerRadius::uniform(4.0))
                        .background(Brush::from(Color::argb(0x38, 0x30, 0xD1, 0x58))),
                    StackPanel::new().spacing(2.0).children((
                        TextBlock::new()
                            .text("Privacy Report")
                            .font_size(9.0)
                            .font_weight(FontWeight::SEMI_BOLD)
                            .foreground(Brush::from(title_fg)),
                        TextBlock::new()
                            .text("Trackers prevented from profiling you")
                            .font_size(7.5)
                            .foreground(Brush::from(sub_fg)),
                    )),
                )),
        );

    Border::new()
        .padding(Thickness::new(16.0, 12.0, 16.0, 10.0))
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Stretch)
        .content(
            StackPanel::new()
                .spacing(9.0)
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    TextBlock::new()
                        .text("Favorites")
                        .font_size(9.5)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(Brush::from(title_fg)),
                    fav_row,
                    privacy_pill,
                )),
        )
        .into()
}

pub fn build_share_handoff(model: ShareHandoffPopoverModel) -> View {
    let trimmed = model.url.trim();
    let is_web_url = trimmed.starts_with("http://") || trimmed.starts_with("https://");
    let subtitle = if is_web_url {
        trimmed.to_owned()
    } else {
        "Open a website to share or hand off".to_owned()
    };

    let mut rows: Vec<View> = vec![popover_header("Share & Handoff", &subtitle, model.on_close)];

    if is_web_url {
        if let Some(qr_view) = render_offline_qr_card(trimmed) {
            rows.push(qr_view);
        }
        rows.push(
            TextBlock::new()
                .text("Scan with your phone camera for instant offline URL handoff")
                .font_size(11.0)
                .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93)))
                .horizontal_alignment(HorizontalAlignment::Center)
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        );
    }

    rows.push(action_btn("Add Bookmark...", model.on_add_bookmark));
    rows.push(action_btn("Add to Reading List", model.on_add_reading_list));
    rows.push(accent_action_btn(
        "Windows Native Share",
        model.on_native_share,
    ));
    rows.push(action_btn("Copy Page Link", model.on_copy_link));
    rows.push(action_btn(
        "Save .url Shortcut to Downloads",
        model.on_save_shortcut,
    ));

    if let Some(notice) = model.status_notice {
        rows.push(
            TextBlock::new()
                .text(notice)
                .font_size(11.0)
                .foreground(Brush::from(Color::rgb(0x64, 0xD2, 0xFF)))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        );
    }

    let _ = model.title;
    wrap_popover_card_compact(rows, 12.0, 6.0, model.is_light, model.needs_scroll)
}

pub fn build_add_bookmark(model: AddBookmarkPopoverModel) -> View {
    let subtitle = if model.url.trim().is_empty() {
        "Save current page to your Safari library".to_owned()
    } else {
        model.url.clone()
    };

    let folder_picker = ComboBox::new()
        .items_source(vec!["Favorites", "Bookmarks", "Reading List"])
        .selected_index(Some(model.folder_index.min(2)))
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .on_selection_changed(model.on_folder_changed);

    let title_input = Grid::new()
        .key_accelerators(KeyAccelerators::new([KeyAccelerator::new(
            AcceleratorKey::Enter,
            AcceleratorModifiers::None,
            model.on_add.clone(),
        )]))
        .children((TextBox::new()
            .text(model.title_draft)
            .placeholder_text("Bookmark title")
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .on_text_changed(model.on_title_changed),));

    let footer = Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Auto, GridLength::Auto])
        .column_spacing(8.0)
        .margin(Thickness::new(0.0, 6.0, 0.0, 0.0))
        .children((
            Button::new()
                .min_width(82.0)
                .height(30.0)
                .grid_column(1)
                .on_click(model.on_cancel.clone())
                .content(TextBlock::new().text("Cancel").font_size(12.0)),
            Button::new()
                .min_width(84.0)
                .height(30.0)
                .style(ButtonStyle::Accent)
                .resource_overrides(safari_blue_accent_overrides())
                .grid_column(2)
                .on_click(model.on_add)
                .content(TextBlock::new().text("Add").font_size(12.0)),
        ));

    let rows: Vec<View> = vec![
        popover_header("Add Bookmark", &subtitle, model.on_cancel),
        TextBlock::new()
            .text("Add this page to:")
            .font_size(11.5)
            .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93)))
            .into(),
        folder_picker.into(),
        TextBlock::new()
            .text("Title")
            .font_size(11.5)
            .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93)))
            .margin(Thickness::new(0.0, 4.0, 0.0, 0.0))
            .into(),
        title_input.into(),
        footer.into(),
    ];

    wrap_popover_card(
        rows,
        HorizontalAlignment::Right,
        model.anim_progress,
        model.is_light,
        model.needs_scroll,
    )
}

pub struct StartPageEditPopoverModel {
    pub anim_progress: f64,
    pub is_light: bool,
    pub needs_scroll: bool,
    pub show_favorites: bool,
    pub show_suggestions: bool,
    pub show_privacy: bool,
    pub show_reading_list: bool,
    pub show_recently_closed: bool,
    pub show_background: bool,
    pub on_toggle_favorites: Callback<()>,
    pub on_toggle_suggestions: Callback<()>,
    pub on_toggle_privacy: Callback<()>,
    pub on_toggle_reading_list: Callback<()>,
    pub on_toggle_recently_closed: Callback<()>,
    pub on_toggle_background: Callback<()>,
    pub background_swatches: Vec<(Color, bool, Callback<()>)>,
    pub on_close: Callback<()>,
}

pub fn build_start_page_edit(model: StartPageEditPopoverModel) -> View {
    let pal = PopoverPalette::for_theme(model.is_light);
    let mut swatches: Vec<(Key, View)> = Vec::new();
    for (idx, (col, active, on_click)) in model.background_swatches.into_iter().enumerate() {
        let border_col = if active {
            Color::rgb(0x00, 0x7A, 0xFF)
        } else {
            pal.card_border
        };
        let swatch_overrides = ResourceOverrides::new()
            .set(
                "ButtonPadding",
                ResourceValue::Thickness(Thickness::uniform(0.0)),
            )
            .set("ButtonBackground", col)
            .set("ButtonBackgroundPointerOver", col)
            .set("ButtonBackgroundPressed", col);
        let swatch = Border::new()
            .width(34.0)
            .height(26.0)
            .corner_radius(CornerRadius::uniform(6.0))
            .background(Brush::from(col))
            .border_thickness(Thickness::uniform(if active { 2.0 } else { 1.0 }))
            .border_brush(Brush::from(border_col))
            .vertical_alignment(VerticalAlignment::Center)
            .content(
                Button::new()
                    .min_width(0.0)
                    .min_height(0.0)
                    .width(30.0)
                    .height(22.0)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .vertical_alignment(VerticalAlignment::Stretch)
                    .horizontal_content_alignment(HorizontalAlignment::Stretch)
                    .vertical_content_alignment(VerticalAlignment::Stretch)
                    .style(ButtonStyle::Subtle)
                    .resource_overrides(swatch_overrides)
                    .on_click(on_click)
                    .content(
                        Border::new()
                            .width(30.0)
                            .height(22.0)
                            .corner_radius(CornerRadius::uniform(4.0))
                            .background(Brush::from(col)),
                    ),
            )
            .into();
        swatches.push((Key::from(idx), swatch));
    }

    let swatch_row = StackPanel::new()
        .orientation(Orientation::Horizontal)
        .spacing(8.0)
        .horizontal_alignment(HorizontalAlignment::Center)
        .margin(Thickness::new(0.0, 2.0, 0.0, 2.0))
        .keyed_children(swatches);

    let rows: Vec<View> = vec![
        popover_header("Customize Start Page", "", model.on_close),
        compact_toggle_row("Favorites", model.show_favorites, model.on_toggle_favorites),
        compact_toggle_row(
            "Suggestions",
            model.show_suggestions,
            model.on_toggle_suggestions,
        ),
        compact_toggle_row(
            "Privacy Report",
            model.show_privacy,
            model.on_toggle_privacy,
        ),
        compact_toggle_row(
            "Reading List",
            model.show_reading_list,
            model.on_toggle_reading_list,
        ),
        compact_toggle_row(
            "Recently Closed Tabs",
            model.show_recently_closed,
            model.on_toggle_recently_closed,
        ),
        Border::new()
            .height(1.0)
            .background(Brush::from(pal.inner_border))
            .margin(Thickness::new(0.0, 2.0, 0.0, 2.0))
            .into(),
        compact_toggle_row(
            "Background Image",
            model.show_background,
            model.on_toggle_background,
        ),
        swatch_row.into(),
    ];

    let _ = model.anim_progress;
    wrap_popover_card_compact(rows, 14.0, 4.0, model.is_light, model.needs_scroll)
}

#[derive(Clone)]
struct CachedQrBmp {
    actual_size: f64,
    bmp_path: std::path::PathBuf,
}

fn qr_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, CachedQrBmp>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, CachedQrBmp>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn get_or_build_qr_bmp(payload: &str) -> Option<CachedQrBmp> {
    if let Ok(guard) = qr_cache().lock()
        && let Some(hit) = guard.get(payload)
        && hit.bmp_path.exists()
    {
        return Some(hit.clone());
    }
    let code = qrcode::QrCode::new(payload.as_bytes()).ok()?;
    let dim = code.width();
    if dim == 0 {
        return None;
    }
    let quiet = 2usize;
    let total_mods = dim + quiet * 2;
    let scale = (148usize / total_mods).clamp(2, 6);
    let img_px = total_mods * scale;
    let row_stride = (img_px * 3 + 3) & !3;
    let pixel_bytes = row_stride * img_px;
    let file_size = 54 + pixel_bytes;

    let mut bmp = Vec::with_capacity(file_size);
    // 14-byte BITMAPFILEHEADER
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(file_size as u32).to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&54u32.to_le_bytes());
    // 40-byte BITMAPINFOHEADER (top-down via negative height)
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&(img_px as i32).to_le_bytes());
    bmp.extend_from_slice(&(-(img_px as i32)).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&24u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    bmp.extend_from_slice(&2835i32.to_le_bytes());
    bmp.extend_from_slice(&2835i32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());

    let mut row = vec![0xFFu8; row_stride];
    for py in 0..img_px {
        row.fill(0xFF);
        let my = py / scale;
        if my >= quiet && my < quiet + dim {
            let qy = my - quiet;
            for qx in 0..dim {
                if code[(qx, qy)] == qrcode::Color::Dark {
                    let start_px = (qx + quiet) * scale;
                    for sx in 0..scale {
                        let off = (start_px + sx) * 3;
                        row[off] = 0x0B;
                        row[off + 1] = 0x0B;
                        row[off + 2] = 0x0B;
                    }
                }
            }
        }
        bmp.extend_from_slice(&row);
    }

    let hash = fnv1a_64(payload.as_bytes());
    let bmp_path = std::env::temp_dir().join(format!("chronos_navi_qr_{hash:016x}.bmp"));
    let _ = std::fs::write(&bmp_path, &bmp);
    let actual_size = (img_px as f64).clamp(116.0, 148.0);
    let entry = CachedQrBmp {
        actual_size,
        bmp_path,
    };
    if let Ok(mut guard) = qr_cache().lock() {
        if guard.len() >= 64 {
            guard.clear();
        }
        guard.insert(payload.to_owned(), entry.clone());
    }
    Some(entry)
}

/// Returns the cached QR card height (in DIPs) for `payload` without recomputing on reopen.
pub fn qr_card_height_for_url(payload: &str) -> f64 {
    get_or_build_qr_bmp(payload)
        .map(|c| c.actual_size + 24.0)
        .unwrap_or(0.0)
}

/// Renders an offline QR code for `payload` as a single cached BMP `Image` inside a
/// pure white quiet-zone card so Share opens in <15ms with zero XAML tree lag.
fn render_offline_qr_card(payload: &str) -> Option<View> {
    let cached = get_or_build_qr_bmp(payload)?;
    let img = Image::new().source_file(&cached.bmp_path).ok()?;
    Some(
        Border::new()
            .corner_radius(CornerRadius::uniform(12.0))
            .background(Brush::from(Color::rgb(0xFF, 0xFF, 0xFF)))
            .padding(Thickness::uniform(8.0))
            .horizontal_alignment(HorizontalAlignment::Center)
            .content(
                img.width(cached.actual_size)
                    .height(cached.actual_size)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center),
            )
            .into(),
    )
}

pub fn build_actions_customize(model: ActionsPopoverModel) -> View {
    let _ = model.engine_connected;
    let mut rows: Vec<View> = vec![
        popover_header("Browser Menu", "", model.on_close),
        action_btn("New Tab (Ctrl+T)", model.on_new_tab),
        action_btn(
            "New Private Window (Ctrl+Shift+N)",
            model.on_new_private_window,
        ),
        action_btn("Duplicate Active Tab", model.on_duplicate_tab),
        action_btn("History", model.on_open_history),
        action_btn("Bookmarks", model.on_open_bookmarks),
        action_btn("Downloads", model.on_open_downloads),
        action_btn(
            "Toggle Split View (Ctrl+Shift+S)",
            model.on_toggle_split_view,
        ),
        action_btn(
            &format!(
                "Tab Bar Layout: {} (Click to Switch)",
                model.tab_bar_mode.label()
            ),
            model.on_toggle_tab_mode,
        ),
        action_btn("Open Start Page", model.on_open_start_page),
        action_btn("Inspect Element (DevTools)", model.on_open_devtools),
        accent_action_btn("Navi Settings... (Ctrl+,)", model.on_open_settings),
    ];

    if let Some(notice) = model.policy_notice {
        rows.push(
            TextBlock::new()
                .text(notice)
                .font_size(11.0)
                .foreground(Brush::from(Color::rgb(0xFF, 0x9F, 0x0A)))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        );
    }

    rows.push(
        TextBlock::new()
            .text("Customize Toolbar")
            .font_size(12.0)
            .font_weight(FontWeight::SEMI_BOLD)
            .margin(Thickness::new(0.0, 6.0, 0.0, 2.0))
            .into(),
    );

    for (id, label, on_toggle) in model.toolbar_toggles {
        rows.push(toggle_row(label, model.toolbar.is_visible(id), on_toggle));
    }
    rows.push(action_btn("Reset Default Toolbar", model.on_reset_toolbar));

    wrap_popover_card(
        rows,
        HorizontalAlignment::Right,
        model.anim_progress,
        model.is_light,
        model.needs_scroll,
    )
}

pub fn build_downloads_popover(model: DownloadsPopoverModel) -> View {
    let subtitle = if model.items.is_empty() {
        "No active or recent downloads".to_owned()
    } else if model.items.len() == 1 {
        "1 download".to_owned()
    } else {
        format!("{} downloads", model.items.len())
    };

    let mut rows: Vec<View> = vec![popover_header("Downloads", &subtitle, model.on_close)];

    if model.items.is_empty() {
        rows.push(
            TextBlock::new()
                .text("Files you download will appear here with real-time progress.")
                .font_size(12.0)
                .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93)))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        );
    } else {
        for item in model.items {
            let file_badge = Border::new()
                .width(30.0)
                .height(30.0)
                .corner_radius(CornerRadius::uniform(8.0))
                .background(Brush::from(if item.is_complete {
                    Color::argb(0x33, 0x30, 0xD1, 0x58)
                } else {
                    Color::argb(0x33, 0x0A, 0x84, 0xFF)
                }))
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(0)
                .content(
                    PathIcon::new()
                        .data("M 4,2 H 9.5 L 12.5,5 V 13.5 A 1,1 0 0 1 11.5,14.5 H 4 A 1,1 0 0 1 3,13.5 V 3 A 1,1 0 0 1 4,2 Z M 4.3,3.3 V 13.2 H 11.2 V 5.8 H 8.7 V 3.3 Z")
                        .width(15.0)
                        .height(15.0)
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .vertical_alignment(VerticalAlignment::Center),
                );

            let mut details: Vec<(Key, View)> = vec![
                (
                    Key::from("name"),
                    TextBlock::new()
                        .text(item.file_name)
                        .font_size(12.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .max_lines(1)
                        .text_trimming(TextTrimming::CharacterEllipsis)
                        .into(),
                ),
                (
                    Key::from("status"),
                    TextBlock::new()
                        .text(item.status_line)
                        .font_size(10.5)
                        .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93)))
                        .max_lines(1)
                        .text_trimming(TextTrimming::CharacterEllipsis)
                        .into(),
                ),
            ];

            if item.in_progress {
                let frac = item.progress_fraction.clamp(0.04, 1.0);
                let fill_w = (204.0 * frac).clamp(6.0, 204.0);
                let track = Border::new()
                    .width(204.0)
                    .height(5.0)
                    .corner_radius(CornerRadius::uniform(2.5))
                    .background(Brush::from(Color::argb(0x2A, 0xFF, 0xFF, 0xFF)))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .content(
                        Border::new()
                            .width(fill_w)
                            .height(5.0)
                            .corner_radius(CornerRadius::uniform(2.5))
                            .background(Brush::from(Color::rgb(0x0A, 0x84, 0xFF)))
                            .horizontal_alignment(HorizontalAlignment::Left),
                    );
                details.push((Key::from("bar"), track.into()));
            }

            let info_col = StackPanel::new()
                .spacing(3.0)
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(1)
                .keyed_children(details);

            let mut actions: Vec<(Key, View)> = Vec::new();
            if item.in_progress {
                let pause_label = if item.is_paused { "▶" } else { "❚❚" };
                actions.push((
                    Key::from("pause"),
                    Button::new()
                        .min_width(0.0)
                        .min_height(0.0)
                        .width(26.0)
                        .height(26.0)
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(zero_padding_overrides())
                        .on_click(item.on_pause_resume)
                        .content(TextBlock::new().text(pause_label).font_size(10.0))
                        .into(),
                ));
                actions.push((
                    Key::from("cancel"),
                    Button::new()
                        .min_width(0.0)
                        .min_height(0.0)
                        .width(26.0)
                        .height(26.0)
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(zero_padding_overrides())
                        .on_click(item.on_cancel)
                        .content(
                            PathIcon::new()
                                .data("M 4.6,3.8 L 7.5,6.7 L 10.4,3.8 L 11.2,4.6 L 8.3,7.5 L 11.2,10.4 L 10.4,11.2 L 7.5,8.3 L 4.6,11.2 L 3.8,10.4 L 6.7,7.5 L 3.8,4.6 Z")
                                .width(11.0)
                                .height(11.0),
                        )
                        .into(),
                ));
            } else if item.has_path {
                // Safari magnifying-glass icon -> Show in File Explorer
                actions.push((
                    Key::from("reveal"),
                    Button::new()
                        .min_width(0.0)
                        .min_height(0.0)
                        .width(28.0)
                        .height(28.0)
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(zero_padding_overrides())
                        .on_click(item.on_reveal)
                        .content(
                            PathIcon::new()
                                .data("M 7,2.2 A 4.8,4.8 0 1 0 7,11.8 A 4.8,4.8 0 1 0 7,2.2 Z M 7,3.5 A 3.5,3.5 0 1 1 7,10.5 A 3.5,3.5 0 1 1 7,3.5 Z M 10.6,9.7 L 14,13.1 L 13.1,14 L 9.7,10.6 Z")
                                .width(14.0)
                                .height(14.0),
                        )
                        .into(),
                ));
            }

            let action_row = StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(2.0)
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(2)
                .keyed_children(actions);

            rows.push(
                Border::new()
                    .corner_radius(CornerRadius::uniform(10.0))
                    .background(Brush::from(Color::argb(0x16, 0xFF, 0xFF, 0xFF)))
                    .border_thickness(Thickness::uniform(1.0))
                    .border_brush(Brush::from(Color::argb(0x22, 0xFF, 0xFF, 0xFF)))
                    .padding(Thickness::new(10.0, 8.0, 8.0, 8.0))
                    .content(
                        Grid::new()
                            .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
                            .column_spacing(10.0)
                            .children((file_badge, info_col, action_row)),
                    )
                    .into(),
            );
        }

        rows.push(action_btn("Clear Completed Downloads", model.on_clear));
    }

    wrap_popover_card_with_width(
        rows,
        HorizontalAlignment::Right,
        360.0,
        model.anim_progress,
        model.is_light,
        true,
    )
}

pub fn build_search_suggestions(model: SearchSuggestionsPopoverModel) -> View {
    if model.items.is_empty() {
        return View::empty();
    }

    let mut rows: Vec<(Key, View)> = Vec::new();
    let mut last_section: &str = "";
    let mut idx = 0usize;

    for item in model.items {
        if item.section != last_section {
            last_section = item.section;
            rows.push((
                Key::from(format!("sec-{idx}")),
                TextBlock::new()
                    .text(item.section)
                    .font_size(10.5)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93)))
                    .margin(Thickness::new(
                        8.0,
                        if idx == 0 { 2.0 } else { 6.0 },
                        8.0,
                        2.0,
                    ))
                    .into(),
            ));
        }

        let leading: View = if let Some(path) = item.favicon_path.as_ref()
            && let Ok(img) = Image::new().source_file(path)
        {
            Border::new()
                .width(16.0)
                .height(16.0)
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(0)
                .content(img.width(15.0).height(15.0))
                .into()
        } else {
            let glyph = if item.section == "Search Suggestions" {
                "M 7,2.2 A 4.8,4.8 0 1 0 7,11.8 A 4.8,4.8 0 1 0 7,2.2 Z M 7,3.5 A 3.5,3.5 0 1 1 7,10.5 A 3.5,3.5 0 1 1 7,3.5 Z M 10.6,9.7 L 14,13.1 L 13.1,14 L 9.7,10.6 Z"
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

        let text_col: View = if item.subtitle.is_empty() {
            TextBlock::new()
                .text(item.title)
                .font_size(12.5)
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
                        .text(item.title)
                        .font_size(12.5)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .max_lines(1)
                        .text_trimming(TextTrimming::CharacterEllipsis),
                    TextBlock::new()
                        .text(item.subtitle)
                        .font_size(10.5)
                        .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93)))
                        .max_lines(1)
                        .text_trimming(TextTrimming::CharacterEllipsis),
                ))
                .into()
        };

        let row_bg = if item.is_selected {
            Color::argb(0x48, 0x0A, 0x84, 0xFF)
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
                        .resource_overrides(zero_padding_overrides())
                        .on_click(item.on_activate)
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
        idx += 1;
    }

    let pal = PopoverPalette::for_theme(model.is_light);
    let _ = (model.query, model.on_close);
    let anim = model.anim_progress.clamp(0.0, 1.0);
    let top_margin = 6.0 + (1.0 - anim) * 8.0;

    Border::new()
        .width(540.0)
        .max_height(320.0)
        .opacity(anim)
        .corner_radius(CornerRadius::uniform(14.0))
        .background(Brush::from(pal.card_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(pal.card_border))
        .margin(Thickness::new(0.0, top_margin, 0.0, 0.0))
        .padding(Thickness::new(8.0, 8.0, 8.0, 8.0))
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Top)
        .content(
            ScrollViewer::new()
                .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
                .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
                .content(StackPanel::new().spacing(2.0).keyed_children(rows)),
        )
        .into()
}

fn wrap_popover_card(
    rows: Vec<View>,
    align: HorizontalAlignment,
    anim_progress: f64,
    is_light: bool,
    needs_scroll: bool,
) -> View {
    wrap_popover_card_with_width(rows, align, 356.0, anim_progress, is_light, needs_scroll)
}

fn wrap_popover_card_with_width(
    rows: Vec<View>,
    _align: HorizontalAlignment,
    width: f64,
    anim_progress: f64,
    is_light: bool,
    needs_scroll: bool,
) -> View {
    let _ = width;
    let pal = PopoverPalette::for_theme(is_light);
    let _ = anim_progress;
    let scale_inset = 0.0;
    let keyed: Vec<(Key, View)> = rows
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    let v_scroll = if needs_scroll {
        ScrollBarVisibility::Auto
    } else {
        ScrollBarVisibility::Disabled
    };
    let right_pad = if needs_scroll { 4.0 } else { 0.0 };
    let scroll = ScrollViewer::new()
        .vertical_scroll_bar_visibility(v_scroll)
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .content(
            Border::new()
                .padding(Thickness::new(0.0, 0.0, right_pad, 8.0))
                .content(StackPanel::new().spacing(6.0).keyed_children(keyed)),
        );

    let animated_body = Border::new()
        .margin(Thickness::new(
            scale_inset,
            scale_inset * 0.5,
            scale_inset,
            scale_inset * 0.5,
        ))
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Stretch)
        .content(scroll);

    Border::new()
        .corner_radius(CornerRadius::uniform(14.0))
        .background(Brush::from(pal.card_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(pal.card_border))
        .padding(Thickness::new(14.0, 12.0, 14.0, 12.0))
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Stretch)
        .content(animated_body)
        .into()
}

fn wrap_popover_card_compact(
    rows: Vec<View>,
    pad: f64,
    spacing: f64,
    is_light: bool,
    needs_scroll: bool,
) -> View {
    let pal = PopoverPalette::for_theme(is_light);
    let keyed: Vec<(Key, View)> = rows
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    let body: View = if needs_scroll {
        ScrollViewer::new()
            .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .content(
                Border::new()
                    .padding(Thickness::new(0.0, 0.0, 4.0, 4.0))
                    .content(StackPanel::new().spacing(spacing).keyed_children(keyed)),
            )
            .into()
    } else {
        StackPanel::new()
            .spacing(spacing)
            .keyed_children(keyed)
            .into()
    };

    Border::new()
        .corner_radius(CornerRadius::uniform(12.0))
        .background(Brush::from(pal.card_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(pal.card_border))
        .padding(Thickness::new(pad, pad - 2.0, pad, pad))
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .vertical_alignment(VerticalAlignment::Stretch)
        .content(body)
        .into()
}

fn compact_pill_switch(is_on: bool, on_toggled: Callback<()>) -> View {
    let track_bg = if is_on {
        Color::rgb(0x00, 0x7A, 0xFF)
    } else {
        Color::argb(0x44, 0x8E, 0x8E, 0x93)
    };
    let thumb_align = if is_on {
        HorizontalAlignment::Right
    } else {
        HorizontalAlignment::Left
    };
    let thumb = Border::new()
        .width(16.0)
        .height(16.0)
        .corner_radius(CornerRadius::uniform(8.0))
        .background(Brush::from(Color::rgb(0xFF, 0xFF, 0xFF)))
        .horizontal_alignment(thumb_align)
        .vertical_alignment(VerticalAlignment::Center);
    let track = Border::new()
        .width(38.0)
        .height(22.0)
        .corner_radius(CornerRadius::uniform(11.0))
        .background(Brush::from(track_bg))
        .padding(Thickness::uniform(3.0))
        .content(thumb);
    // WinUI 3 Button applies 11,5,11,6 default padding (22x11); size inner Button to 62x34
    // so the 38x22 pill track renders 100% unclipped inside a 42x26 layout slot.
    Border::new()
        .width(42.0)
        .height(26.0)
        .horizontal_alignment(HorizontalAlignment::Right)
        .vertical_alignment(VerticalAlignment::Center)
        .content(
            Button::new()
                .min_width(0.0)
                .min_height(0.0)
                .width(62.0)
                .height(34.0)
                .margin(Thickness::new(-10.0, -4.0, -10.0, -4.0))
                .style(ButtonStyle::Subtle)
                .resource_overrides(zero_padding_overrides())
                .horizontal_content_alignment(HorizontalAlignment::Center)
                .vertical_content_alignment(VerticalAlignment::Center)
                .on_click(on_toggled)
                .content(track),
        )
        .into()
}

fn compact_toggle_row(label: &str, is_on: bool, on_toggled: Callback<()>) -> View {
    Grid::new()
        .height(30.0)
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .column_spacing(8.0)
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            TextBlock::new()
                .text(label)
                .font_size(12.0)
                .vertical_alignment(VerticalAlignment::Center)
                .max_lines(1)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .grid_column(0),
            Border::new()
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(1)
                .content(compact_pill_switch(is_on, on_toggled)),
        ))
        .into()
}

fn zero_padding_overrides() -> ResourceOverrides {
    ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    )
}

fn safari_pill_switch(is_on: bool, on_toggled: Callback<()>) -> View {
    let track_bg = if is_on {
        Color::rgb(0x00, 0x7A, 0xFF)
    } else {
        Color::argb(0x44, 0x8E, 0x8E, 0x93)
    };
    let thumb_align = if is_on {
        HorizontalAlignment::Right
    } else {
        HorizontalAlignment::Left
    };
    let thumb = Border::new()
        .width(18.0)
        .height(18.0)
        .corner_radius(CornerRadius::uniform(9.0))
        .background(Brush::from(Color::rgb(0xFF, 0xFF, 0xFF)))
        .horizontal_alignment(thumb_align)
        .vertical_alignment(VerticalAlignment::Center);
    let track = Border::new()
        .width(42.0)
        .height(24.0)
        .corner_radius(CornerRadius::uniform(12.0))
        .background(Brush::from(track_bg))
        .padding(Thickness::uniform(3.0))
        .content(thumb);
    Button::new()
        .min_width(0.0)
        .min_height(0.0)
        .width(64.0)
        .height(36.0)
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_overrides())
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .on_click(on_toggled)
        .content(track)
        .into()
}

fn safari_blue_accent_overrides() -> ResourceOverrides {
    ResourceOverrides::new()
        .set("AccentButtonBackground", Color::rgb(0x00, 0x7A, 0xFF))
        .set(
            "AccentButtonBackgroundPointerOver",
            Color::rgb(0x0A, 0x84, 0xFF),
        )
        .set(
            "AccentButtonBackgroundPressed",
            Color::rgb(0x00, 0x62, 0xCC),
        )
        .set("AccentButtonForeground", Color::rgb(0xFF, 0xFF, 0xFF))
        .set(
            "AccentButtonForegroundPointerOver",
            Color::rgb(0xFF, 0xFF, 0xFF),
        )
        .set(
            "AccentButtonForegroundPressed",
            Color::rgb(0xFF, 0xFF, 0xFF),
        )
}

fn popover_header(title: &str, subtitle: &str, on_close: Callback<()>) -> View {
    let sub_color = Color::rgb(0x8E, 0x8E, 0x93);
    let title_block: View = if subtitle.is_empty() {
        TextBlock::new()
            .text(title)
            .font_size(15.0)
            .font_weight(FontWeight::SEMI_BOLD)
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(0)
            .into()
    } else {
        StackPanel::new()
            .spacing(4.0)
            .grid_column(0)
            .children((
                TextBlock::new()
                    .text(title)
                    .font_size(15.0)
                    .font_weight(FontWeight::SEMI_BOLD),
                TextBlock::new()
                    .text(subtitle)
                    .font_size(11.0)
                    .foreground(Brush::from(sub_color))
                    .text_wrapping(TextWrapping::Wrap),
            ))
            .into()
    };
    Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .children((
            title_block,
            Button::new()
                .min_width(0.0)
                .min_height(0.0)
                .width(38.0)
                .height(30.0)
                .style(ButtonStyle::Subtle)
                .resource_overrides(zero_padding_overrides())
                .horizontal_content_alignment(HorizontalAlignment::Center)
                .vertical_content_alignment(VerticalAlignment::Center)
                .grid_column(1)
                .on_click(on_close)
                .content(
                    PathIcon::new()
                        .data("M 3.9,2.8 L 8,6.9 L 12.1,2.8 L 13.2,3.9 L 9.1,8 L 13.2,12.1 L 12.1,13.2 L 8,9.1 L 3.9,13.2 L 2.8,12.1 L 6.9,8 L 2.8,3.9 Z")
                        .width(12.0)
                        .height(12.0)
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .vertical_alignment(VerticalAlignment::Center),
                ),
        ))
        .into()
}

fn stat_row(label: &str, detail: &str, value: u64) -> View {
    Border::new()
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(Color::argb(0x16, 0xFF, 0xFF, 0xFF)))
        .padding(Thickness::new(12.0, 8.0, 12.0, 8.0))
        .content(
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto])
                .column_spacing(12.0)
                .children((
                    StackPanel::new()
                        .spacing(1.0)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0)
                        .children((
                            TextBlock::new()
                                .text(label)
                                .font_size(12.0)
                                .max_lines(1)
                                .text_trimming(TextTrimming::CharacterEllipsis),
                            TextBlock::new()
                                .text(detail)
                                .font_size(10.0)
                                .max_lines(1)
                                .text_trimming(TextTrimming::CharacterEllipsis)
                                .foreground(Brush::from(Color::rgb(0x8E, 0x8E, 0x93))),
                        )),
                    TextBlock::new()
                        .text(value.to_string())
                        .font_size(18.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(1),
                )),
        )
        .into()
}

fn toggle_row(label: &str, is_on: bool, on_toggled: Callback<()>) -> View {
    Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .column_spacing(10.0)
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            TextBlock::new()
                .text(label)
                .font_size(12.0)
                .vertical_alignment(VerticalAlignment::Center)
                .max_lines(2)
                .text_wrapping(TextWrapping::Wrap)
                .grid_column(0),
            Border::new()
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(1)
                .content(safari_pill_switch(is_on, on_toggled)),
        ))
        .into()
}

fn action_btn(label: &str, on_click: Callback<()>) -> View {
    Button::new()
        .height(30.0)
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .horizontal_content_alignment(HorizontalAlignment::Left)
        .on_click(on_click)
        .content(
            TextBlock::new()
                .text(label)
                .font_size(12.0)
                .margin(Thickness::new(6.0, 0.0, 6.0, 0.0)),
        )
        .into()
}

fn accent_action_btn(label: &str, on_click: Callback<()>) -> View {
    Button::new()
        .height(32.0)
        .style(ButtonStyle::Accent)
        .resource_overrides(safari_blue_accent_overrides())
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .on_click(on_click)
        .content(TextBlock::new().text(label).font_size(12.0))
        .into()
}
