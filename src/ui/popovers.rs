//! Liquid Glass floating popovers overlaid cleanly over the browser viewport:
//! - Live Privacy Report (EasyList/EasyPrivacy + HTTPS-Only toggles)
//! - Quick Encrypted Vault (Argon2id + Windows Hello + one-click page autofill)
//! - Safari Actions & Customize Toolbar popover.

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, Callback, ChildrenControl, Color, ContentControl,
    CornerRadius, FontWeight, Grid, GridChildExt, GridLength, HorizontalAlignment, Key,
    LayoutControl, PasswordBox, PasswordRevealMode, PathIcon, ScrollBarVisibility, ScrollViewer,
    StackPanel, TextBlock, TextBox, TextWrapping, Thickness, ToggleSwitch, VerticalAlignment, View,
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
    VaultQuick,
    ActionsAndCustomize,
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

pub struct VaultQuickCredential {
    pub origin: String,
    pub username: String,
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

pub fn build_actions_customize(model: ActionsPopoverModel) -> View {
    let engine_text = if model.engine_connected {
        "CEF 150 · Proprietary H.264/VP9/AV1 · Ungoogled Privacy"
    } else {
        "CEF 150 · Initializing Chromium surface..."
    };

    let mut rows: Vec<View> = vec![
        popover_header("Navi Settings", engine_text, model.on_close),
        action_btn("New Tab (Ctrl+T)", model.on_new_tab),
        action_btn("Duplicate Active Tab", model.on_duplicate_tab),
        action_btn(
            "New Private Window (Ctrl+Shift+N)",
            model.on_new_private_window,
        ),
        action_btn(
            &format!(
                "Tab Bar Layout: {} (Click to Switch)",
                model.tab_bar_mode.label()
            ),
            model.on_toggle_tab_mode,
        ),
        action_btn(
            "Toggle Split View (Ctrl+Shift+S)",
            model.on_toggle_split_view,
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
    let keyed: Vec<(Key, View)> = rows
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    let scroll = ScrollViewer::new()
        .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
        .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
        .max_height(520.0)
        .content(StackPanel::new().spacing(8.0).keyed_children(keyed));

    Border::new()
        .width(356.0)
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

fn popover_header(title: &str, subtitle: &str, on_close: Callback<()>) -> View {
    Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .children((
            StackPanel::new().grid_column(0).children((
                TextBlock::new()
                    .text(title)
                    .font_size(15.0)
                    .font_weight(FontWeight::SEMI_BOLD),
                TextBlock::new()
                    .text(subtitle)
                    .font_size(11.0)
                    .foreground(Brush::from(Color::argb(0x99, 0xFF, 0xFF, 0xFF)))
                    .text_wrapping(TextWrapping::Wrap),
            )),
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
