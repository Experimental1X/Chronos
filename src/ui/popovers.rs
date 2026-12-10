//! Liquid Glass floating popovers overlaid cleanly over the browser viewport:
//! - Live Privacy Report (EasyList/EasyPrivacy + HTTPS-Only toggles)
//! - Quick Encrypted Vault (Argon2id + Windows Hello + one-click page autofill)
//! - Safari Actions & Customize Toolbar popover.

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, Callback, ChildrenControl, Color, ContentControl,
    CornerRadius, FontWeight, Grid, GridChildExt, GridLength, HorizontalAlignment, Key,
    LayoutControl, Orientation, PasswordBox, PasswordRevealMode, PathIcon, ResourceOverrides,
    ResourceValue, ScrollBarVisibility, ScrollViewer, StackPanel, TextBlock, TextBox, TextTrimming,
    TextWrapping, Thickness, ToggleSwitch, VerticalAlignment, View,
};

use crate::privacy::SitePrivacyReport;
use crate::tabs::{TabBarMode, ToolbarConfig, ToolbarItemId};
use crate::vault::VaultStatus;

/// Width reserved on the left/right of the CEF viewport when a toolbar popover is open.
pub const POPOVER_DRAWER_WIDTH_DIPS: f64 = 380.0;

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
}

impl PopoverKind {
    /// Horizontal viewport inset in DIPs reserved beside the CEF surface when open.
    pub fn drawer_width(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::TabOverview => 440.0,
            Self::PrivacyReport
            | Self::PageMenu
            | Self::VaultQuick
            | Self::ShareHandoff
            | Self::ActionsAndCustomize => POPOVER_DRAWER_WIDTH_DIPS,
        }
    }
}

pub struct PageMenuPopoverModel {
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
    pub title: String,
    pub domain: String,
    pub is_active: bool,
    pub is_private: bool,
    pub on_select: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct TabOverviewPopoverModel {
    pub tabs: Vec<TabOverviewCard>,
    pub split_active: bool,
    pub on_new_tab: Callback<()>,
    pub on_toggle_split_view: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct PrivacyPopoverModel {
    pub site_host: String,
    pub is_private: bool,
    pub blocker_enabled: bool,
    pub https_only_enabled: bool,
    pub rule_count: usize,
    pub report: SitePrivacyReport,
    pub on_toggle_blocker: Callback<bool>,
    pub on_toggle_https_only: Callback<bool>,
    pub on_clear_stats: Callback<()>,
    pub on_close: Callback<()>,
}

pub struct ShareHandoffPopoverModel {
    pub title: String,
    pub url: String,
    pub status_notice: Option<String>,
    pub on_native_share: Callback<()>,
    pub on_copy_link: Callback<()>,
    pub on_save_shortcut: Callback<()>,
    pub on_close: Callback<()>,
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
    pub on_toggle_setup_hello: Callback<bool>,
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
    pub toolbar_toggles: Vec<(ToolbarItemId, &'static str, Callback<bool>)>,
    pub on_reset_toolbar: Callback<()>,
    pub on_close: Callback<()>,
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
                .foreground(Brush::from(Color::argb(0x99, 0xFF, 0xFF, 0xFF)))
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
    wrap_popover_card(rows, HorizontalAlignment::Left)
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
                        .foreground(Brush::from(Color::argb(0x99, 0xFF, 0xFF, 0xFF)))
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
    wrap_popover_card(rows, HorizontalAlignment::Right)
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

    wrap_popover_card_with_width(rows, HorizontalAlignment::Right, 340.0)
}

pub fn build_tab_overview(model: TabOverviewPopoverModel) -> View {
    let count = model.tabs.len();
    let subtitle = if count == 1 {
        "1 open tab".to_owned()
    } else {
        format!("{count} open tabs")
    };

    let split_label = if model.split_active {
        "Exit Split View"
    } else {
        "Split View"
    };

    let top_actions: View = Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Star(1.0)])
        .column_spacing(8.0)
        .children((
            Button::new()
                .height(30.0)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .style(ButtonStyle::Accent)
                .on_click(model.on_new_tab)
                .grid_column(0)
                .content(TextBlock::new().text("+ New Tab").font_size(12.0)),
            Button::new()
                .height(30.0)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .on_click(model.on_toggle_split_view)
                .grid_column(1)
                .content(TextBlock::new().text(split_label).font_size(12.0)),
        ))
        .into();

    let mut rows: Vec<View> = vec![
        popover_header("Tab Overview", &subtitle, model.on_close),
        top_actions,
    ];

    let mut iter = model.tabs.into_iter();
    while let Some(left) = iter.next() {
        let left_card = tab_overview_card(left, 0);
        if let Some(right) = iter.next() {
            let right_card = tab_overview_card(right, 1);
            rows.push(
                Grid::new()
                    .columns([GridLength::Star(1.0), GridLength::Star(1.0)])
                    .column_spacing(8.0)
                    .children((left_card, right_card))
                    .into(),
            );
        } else {
            rows.push(
                Grid::new()
                    .columns([GridLength::Star(1.0), GridLength::Star(1.0)])
                    .column_spacing(8.0)
                    .children((left_card,))
                    .into(),
            );
        }
    }

    wrap_popover_card_with_width(rows, HorizontalAlignment::Right, 416.0)
}

fn tab_overview_card(tab: TabOverviewCard, col: i32) -> View {
    let (bg, border) = if tab.is_active {
        (
            Color::argb(0x36, 0x0A, 0x84, 0xFF),
            Color::argb(0x88, 0x5A, 0xAD, 0xFF),
        )
    } else if tab.is_private {
        (
            Color::argb(0x28, 0x5E, 0x45, 0x90),
            Color::argb(0x44, 0xA8, 0x82, 0xFF),
        )
    } else {
        (
            Color::argb(0x18, 0xFF, 0xFF, 0xFF),
            Color::argb(0x2A, 0xFF, 0xFF, 0xFF),
        )
    };

    let close_btn = Button::new()
        .min_width(0.0)
        .min_height(0.0)
        .width(26.0)
        .height(24.0)
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_overrides())
        .horizontal_content_alignment(HorizontalAlignment::Center)
        .vertical_content_alignment(VerticalAlignment::Center)
        .on_click(tab.on_close)
        .grid_column(1)
        .content(
            PathIcon::new()
                .data("M 4.6,3.8 L 7.5,6.7 L 10.4,3.8 L 11.2,4.6 L 8.3,7.5 L 11.2,10.4 L 10.4,11.2 L 7.5,8.3 L 4.6,11.2 L 3.8,10.4 L 6.7,7.5 L 3.8,4.6 Z")
                .width(12.0)
                .height(12.0),
        );

    let header = Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .column_spacing(4.0)
        .children((
            TextBlock::new()
                .text(tab.title)
                .font_size(12.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .max_lines(1)
                .text_trimming(TextTrimming::CharacterEllipsis)
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(0),
            close_btn,
        ));

    let domain_label = TextBlock::new()
        .text(if tab.domain.is_empty() {
            "Start Page".to_owned()
        } else {
            tab.domain
        })
        .font_size(10.5)
        .max_lines(1)
        .text_trimming(TextTrimming::CharacterEllipsis)
        .foreground(Brush::from(Color::argb(0xAA, 0xFF, 0xFF, 0xFF)));

    Border::new()
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .padding(Thickness::new(8.0, 6.0, 6.0, 8.0))
        .grid_column(col)
        .content(
            StackPanel::new().spacing(6.0).children((
                header,
                Button::new()
                    .height(42.0)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .horizontal_content_alignment(HorizontalAlignment::Left)
                    .vertical_content_alignment(VerticalAlignment::Bottom)
                    .style(ButtonStyle::Subtle)
                    .resource_overrides(zero_padding_overrides())
                    .on_click(tab.on_select)
                    .content(
                        StackPanel::new()
                            .orientation(Orientation::Vertical)
                            .spacing(2.0)
                            .children((
                                domain_label,
                                TextBlock::new()
                                    .text(if tab.is_active {
                                        "Active Tab"
                                    } else {
                                        "Switch"
                                    })
                                    .font_size(10.0)
                                    .foreground(Brush::from(Color::rgb(0x64, 0xD2, 0xFF))),
                            )),
                    ),
            )),
        )
        .into()
}

pub fn build_share_handoff(model: ShareHandoffPopoverModel) -> View {
    let subtitle = if model.url.trim().is_empty() {
        "Open a website to share or hand off".to_owned()
    } else {
        model.url.clone()
    };

    let mut rows: Vec<View> = vec![popover_header("Share & Handoff", &subtitle, model.on_close)];

    if !model.url.trim().is_empty() {
        if let Some(qr_view) = render_offline_qr_card(&model.url) {
            rows.push(qr_view);
        }
        rows.push(
            TextBlock::new()
                .text("Scan with your phone camera for instant offline URL handoff — generated 100% locally with zero network requests.")
                .font_size(11.0)
                .foreground(Brush::from(Color::argb(0xAA, 0xFF, 0xFF, 0xFF)))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        );
    }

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
    wrap_popover_card(rows, HorizontalAlignment::Right)
}

/// Renders an offline QR code for `payload` using merged horizontal module runs inside a
/// pure white quiet-zone card so iOS/Android cameras scan reliably in both Dark and Light mode.
fn render_offline_qr_card(payload: &str) -> Option<View> {
    let code = qrcode::QrCode::new(payload.as_bytes()).ok()?;
    let dim = code.width();
    if dim == 0 {
        return None;
    }
    let target_size = 180.0_f64;
    let module_px = (target_size / (dim as f64)).floor().max(2.0);
    let actual_size = module_px * (dim as f64);

    let mut rects: Vec<(Key, View)> = Vec::new();
    let mut key_idx = 0usize;
    for y in 0..dim {
        let mut x = 0usize;
        while x < dim {
            if code[(x, y)] == qrcode::Color::Dark {
                let start_x = x;
                while x < dim && code[(x, y)] == qrcode::Color::Dark {
                    x += 1;
                }
                let run_w = ((x - start_x) as f64) * module_px;
                let rect: View = Border::new()
                    .width(run_w)
                    .height(module_px)
                    .background(Brush::from(Color::rgb(0x0B, 0x0B, 0x0B)))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .vertical_alignment(VerticalAlignment::Top)
                    .margin(Thickness::new(
                        (start_x as f64) * module_px,
                        (y as f64) * module_px,
                        0.0,
                        0.0,
                    ))
                    .into();
                rects.push((Key::from(key_idx), rect));
                key_idx += 1;
            } else {
                x += 1;
            }
        }
    }

    let qr_grid = Grid::new()
        .width(actual_size)
        .height(actual_size)
        .horizontal_alignment(HorizontalAlignment::Center)
        .vertical_alignment(VerticalAlignment::Center)
        .keyed_children(rects);

    Some(
        Border::new()
            .corner_radius(CornerRadius::uniform(12.0))
            .background(Brush::from(Color::rgb(0xFF, 0xFF, 0xFF)))
            .padding(Thickness::uniform(14.0))
            .horizontal_alignment(HorizontalAlignment::Center)
            .content(qr_grid)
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

    wrap_popover_card(rows, HorizontalAlignment::Right)
}

fn wrap_popover_card(rows: Vec<View>, align: HorizontalAlignment) -> View {
    wrap_popover_card_with_width(rows, align, 356.0)
}

fn wrap_popover_card_with_width(rows: Vec<View>, align: HorizontalAlignment, width: f64) -> View {
    let keyed: Vec<(Key, View)> = rows
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    let scroll = ScrollViewer::new()
        .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .max_height(580.0)
        .content(
            Border::new()
                .padding(Thickness::new(0.0, 0.0, 4.0, 14.0))
                .content(StackPanel::new().spacing(8.0).keyed_children(keyed)),
        );

    Border::new()
        .width(width)
        .corner_radius(CornerRadius::uniform(14.0))
        .background(Brush::from(Color::argb(0xF0, 0x22, 0x22, 0x27)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x36, 0xFF, 0xFF, 0xFF)))
        .margin(Thickness::uniform(12.0))
        .padding(Thickness::uniform(16.0))
        .horizontal_alignment(align)
        .vertical_alignment(VerticalAlignment::Top)
        .content(scroll)
        .into()
}

fn zero_padding_overrides() -> ResourceOverrides {
    ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    )
}

fn popover_header(title: &str, subtitle: &str, on_close: Callback<()>) -> View {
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
            .grid_column(0)
            .children((
                TextBlock::new()
                    .text(title)
                    .font_size(15.0)
                    .font_weight(FontWeight::SEMI_BOLD),
                TextBlock::new()
                    .text(subtitle)
                    .font_size(11.0)
                    .foreground(Brush::from(Color::argb(0x99, 0xFF, 0xFF, 0xFF)))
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
                .width(40.0)
                .height(28.0)
                .style(ButtonStyle::Subtle)
                .horizontal_content_alignment(HorizontalAlignment::Center)
                .vertical_content_alignment(VerticalAlignment::Center)
                .grid_column(1)
                .on_click(on_close)
                .content(
                    PathIcon::new()
                        .data("M 3.9,2.8 L 8,6.9 L 12.1,2.8 L 13.2,3.9 L 9.1,8 L 13.2,12.1 L 12.1,13.2 L 8,9.1 L 3.9,13.2 L 2.8,12.1 L 6.9,8 L 2.8,3.9 Z")
                        .width(16.0)
                        .height(16.0),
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
                .children((
                    StackPanel::new().grid_column(0).children((
                        TextBlock::new().text(label).font_size(12.0),
                        TextBlock::new()
                            .text(detail)
                            .font_size(10.0)
                            .foreground(Brush::from(Color::argb(0x99, 0xFF, 0xFF, 0xFF))),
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

fn toggle_row(label: &str, is_on: bool, on_toggled: Callback<bool>) -> View {
    Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            TextBlock::new()
                .text(label)
                .font_size(12.0)
                .vertical_alignment(VerticalAlignment::Center)
                .text_wrapping(TextWrapping::Wrap)
                .grid_column(0),
            ToggleSwitch::new()
                .is_on(is_on)
                .on_toggled(on_toggled)
                .grid_column(1),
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
        .horizontal_alignment(HorizontalAlignment::Stretch)
        .on_click(on_click)
        .content(TextBlock::new().text(label).font_size(12.0))
        .into()
}
