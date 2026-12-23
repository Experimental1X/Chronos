//! Multi-pane macOS 27 Golden Gate Safari Navi Settings window (`General`,
//! `Tabs`, `AutoFill`, `Passwords`, `Search`, `Security`, `Privacy`,
//! `Websites`, `Profiles`, `Extensions`, `Advanced`).

use std::cell::Cell;
use std::sync::atomic::Ordering;

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, ChildrenControl, Color, ComboBox, Component,
    ComponentContext, ContentControl, CornerRadius, FontIcon, FontWeight, Grid, GridChildExt,
    GridLength, HorizontalAlignment, Image, Key, LayoutControl, Orientation, PasswordBox,
    PasswordRevealMode, ResourceOverrides, ResourceValue, ScrollBarVisibility, ScrollViewer,
    StackPanel, Symbol, SymbolIcon, TextBlock, TextBox, TextWrapping, Thickness, VerticalAlignment,
    View, ViewContext, WindowBackdrop, WindowVisuals,
};

use crate::engine::process;
use crate::state::{
    AppServices, AutoCloseTabs, AutoPlayPolicy, AutofillContactEntry, BookmarkFolder,
    BrowserConfigData, CrossWindowCommand, DiscoveredExtension, DohProvider, DownloadListRetention,
    ExtensionEntry, FingerprintingProtectionMode, HistoryRetention, MinimumFontSize,
    NewPageBehavior, NotifyInterval, NotifyWatcher, OrganizeTabsMode, PageZoomLevel, PopupPolicy,
    ProfileRecord, START_PAGE_TOKEN, SearchEngine, SettingsPane, SitePermissionPolicy,
    SiteRuleEntry, StartupBehavior, TabOpenBehavior, ThemePreference, TranslationLanguage,
    discover_rich_extensions, uninstall_extension_path,
};
use crate::tabs::{TabBarMode, ToolbarItemId};
use crate::vault::{VaultStatus, records::Credential};
use crate::window::{NativeWindow, host};

#[derive(Clone)]
pub struct SettingsInput {
    pub services: AppServices,
    pub initial_pane: SettingsPane,
}

impl PartialEq for SettingsInput {
    fn eq(&self, other: &Self) -> bool {
        self.initial_pane == other.initial_pane
            && self.services.snapshot_config().version == other.services.snapshot_config().version
    }
}

#[derive(Debug, Clone)]
pub enum SettingsMessage {
    SelectPane(SettingsPane),
    SetSearchEngine(Option<usize>),
    SetStartupBehavior(Option<usize>),
    SetNewWindowBehavior(Option<usize>),
    SetNewTabBehavior(Option<usize>),
    HomeUrlDraft(String),
    ApplyHomeUrl,
    ResetHomeUrl,
    ToggleAskForEachDownload(bool),
    SetGlassTint(f64),
    SetTheme(ThemePreference),
    ToggleShowColorInCompact(bool),
    ToggleAlwaysShowTitles(bool),
    SetTabBarMode(TabBarMode),
    SetTabOpenBehavior(Option<usize>),
    ToggleCtrlClickNewTab(bool),
    SetAutoCloseTabs(Option<usize>),
    ToggleToolbarItem(ToolbarItemId, bool),
    ResetToolbar,
    ToggleAutoFillEnabled(bool),
    MasterPasswordDraft(String),
    ToggleSetupHello(bool),
    SetupVault,
    UnlockWithPassword,
    UnlockWithHello,
    HelloFinished(Result<VaultStatus, String>),
    ToggleHelloEnabled(bool),
    LockVault,
    NewOriginDraft(String),
    NewUserDraft(String),
    NewPassDraft(String),
    SaveCredential,
    DeleteCredential(i64),
    CopyUsername(String),
    CopyPassword(String),
    ToggleReveal(i64),
    ToggleBlocker(bool),
    TogglePreventCrossSiteTracking(bool),
    ToggleHttpsOnly(bool),
    ToggleBlockAllCookies(bool),
    ClearWebsiteData,
    ToggleSearchSuggestions(bool),
    TogglePreloadTopHit(bool),
    ToggleQuickWebsiteSearch(bool),
    SetAutoPlay(Option<usize>),
    SetPopups(Option<usize>),
    SetPageZoom(Option<usize>),
    SetCameraPermission(Option<usize>),
    SetMicrophonePermission(Option<usize>),
    SetLocationPermission(Option<usize>),
    ReloadExtensions,
    ToggleExtension(String, bool),
    UninstallExtension(String, std::path::PathBuf),
    SwitchProfile(String),
    NewProfileNameDraft(String),
    CreateProfile,
    DeleteProfile(String),
    SetNotificationsPermission(Option<usize>),
    ToggleQuietNotifications(bool),
    SetNotifyInterval(Option<usize>),
    NewNotifyUrlDraft(String),
    AddNotifyWatcher,
    ToggleNotifyWatcher(String, bool),
    RemoveNotifyWatcher(String),
    ToggleFullUrl(bool),
    SetMinFontSize(Option<usize>),
    ToggleDevMode(bool),
    OpenDevTools,
    TranslationEndpointDraft(String),
    ApplyTranslationEndpoint,
    ResetTranslationEndpoint,
    SetTranslationLanguage(Option<usize>),
    TabSyncFolderDraft(String),
    ApplyTabSyncFolder,
    ExportTabsSession,
    ImportTabsSession,
    VaultExportPassDraft(String),
    ExportEncryptedVault,
    ImportEncryptedVault,
    PasskeyRpDraft(String),
    PasskeyUserDraft(String),
    EnrollPasskey,
    DeletePasskey(String),
    CardLabelDraft(String),
    CardHolderDraft(String),
    CardNumberDraft(String),
    CardExpMonthDraft(String),
    CardExpYearDraft(String),
    CardCvcDraft(String),
    SavePaymentCard,
    CopyCardNumber(String),
    DeletePaymentCard(String),
    AliasBaseDraft(String),
    AliasSiteDraft(String),
    GenerateEmailAlias,
    CopyAlias(String),
    ToggleAliasActive(String, bool),
    DeleteEmailAlias(String),
    ToggleDohEnabled(bool),
    SetDohProvider(Option<usize>),
    CustomDohDraft(String),
    ApplyCustomDoh,
    ToggleStrictAntiFingerprinting(bool),
    CustomProxyDraft(String),
    ApplyCustomProxy,
    ClearCustomProxy,
    SelectWebsiteCategory(usize),
    SelectExtension(usize),
    ToggleReduceTransparency(bool),
    ToggleTintWindowChrome(bool),
    SetHistoryRetention(Option<usize>),
    SetStartPageFavoritesFolder(Option<usize>),
    SetDownloadListRetention(Option<usize>),
    ToggleOpenSafeDownloads(bool),
    ToggleOrganizeTabsAutomatically(bool),
    ToggleCtrlNumberSwitchesTabs(bool),
    ToggleActivateNewTabs(bool),
    SetPrivateSearchEngine(Option<usize>),
    ToggleShowStartPageSuggestions(bool),
    ToggleWarnFraudulentSites(bool),
    ToggleEnableJavaScript(bool),
    ToggleHideIpFromTrackers(bool),
    ToggleTabHighlightsAllItems(bool),
    SetFingerprintingProtection(Option<usize>),
    ToggleReduceMotion(bool),
    SetGlassTintSlider(f64),
    SetHomeToCurrentPage,
    SetOrganizeTabsMode(Option<usize>),
    ToggleAutoFillContacts(bool),
    ToggleAutoFillOtherForms(bool),
    ToggleAutoFillSuggestStrong(bool),
    ToggleAutoFillContactsPanel,
    ToggleAutoFillOtherPanel,
    ContactNameDraft(String),
    ContactEmailDraft(String),
    ContactPhoneDraft(String),
    SaveAutofillContact,
    DeleteAutofillContact(usize),
    OtherFormKeyDraft(String),
    OtherFormValDraft(String),
    SaveOtherFormEntry,
    DeleteOtherFormEntry(usize),
    PasswordSearchDraft(String),
    GenerateStrongPassword,
    ToggleIncludeNaviSuggestions(bool),
    TogglePrivacyAdMeasurement(bool),
    ToggleWebsiteDataPanel,
    RemoveWebsiteDataHost(String),
    SetScreenSharingPermission(Option<usize>),
    SetSiteRule(String, String, String),
    OpenDataFolder,
    ConfigureWindowTick,
    ShowHelp,
    CloseWindow,
}

pub struct SettingsWindow {
    services: AppServices,
    active_pane: SettingsPane,
    home_draft: String,
    master_password_draft: String,
    setup_hello_toggle: bool,
    new_origin_draft: String,
    new_user_draft: String,
    new_pass_draft: String,
    new_profile_name_draft: String,
    new_notify_url_draft: String,
    translation_endpoint_draft: String,
    tab_sync_folder_draft: String,
    vault_export_pass_draft: String,
    passkey_rp_draft: String,
    passkey_user_draft: String,
    card_label_draft: String,
    card_holder_draft: String,
    card_number_draft: String,
    card_exp_month_draft: String,
    card_exp_year_draft: String,
    card_cvc_draft: String,
    alias_base_draft: String,
    alias_site_draft: String,
    custom_doh_draft: String,
    custom_proxy_draft: String,
    discovered_extensions: Vec<DiscoveredExtension>,
    selected_website_category: usize,
    selected_extension_idx: Option<usize>,
    revealed_ids: Vec<i64>,
    status_message: Option<String>,
    native_window: Option<NativeWindow>,
    startup_cfg_ticks: u8,
    observed_ctrl_version: u64,
    is_visible: bool,
    open_anim: f64,
    open_anim_started: Option<std::time::Instant>,
    closing_started: Option<std::time::Instant>,
    pane_anim: f64,
    pane_anim_started: Option<std::time::Instant>,
    hello_busy: bool,
    last_glass_tick: Option<std::time::Instant>,
    password_search_draft: String,
    show_website_data_panel: bool,
    show_autofill_contacts_panel: bool,
    show_autofill_other_panel: bool,
    contact_name_draft: String,
    contact_email_draft: String,
    contact_phone_draft: String,
    other_form_key_draft: String,
    other_form_val_draft: String,
    show_help_overlay: bool,
}

impl Component for SettingsWindow {
    type Input = SettingsInput;
    type Message = SettingsMessage;

    fn create(input: &Self::Input, context: &ComponentContext<Self>) -> Self {
        schedule_settings_cfg_tick(context, 0);
        input
            .services
            .settings_window_open
            .store(true, Ordering::Relaxed);
        let cfg = input.services.snapshot_config();
        let discovered_extensions = discover_rich_extensions(&input.services.user_data_dir);
        Self {
            services: input.services.clone(),
            active_pane: input.initial_pane,
            home_draft: cfg.home_url,
            master_password_draft: String::new(),
            setup_hello_toggle: true,
            new_origin_draft: String::new(),
            new_user_draft: String::new(),
            new_pass_draft: String::new(),
            new_profile_name_draft: String::new(),
            new_notify_url_draft: String::new(),
            translation_endpoint_draft: cfg.translation_endpoint,
            tab_sync_folder_draft: cfg.tab_sync_folder,
            vault_export_pass_draft: String::new(),
            passkey_rp_draft: String::new(),
            passkey_user_draft: String::new(),
            card_label_draft: String::new(),
            card_holder_draft: String::new(),
            card_number_draft: String::new(),
            card_exp_month_draft: String::new(),
            card_exp_year_draft: String::new(),
            card_cvc_draft: String::new(),
            alias_base_draft: cfg.hide_my_email_base,
            alias_site_draft: String::new(),
            custom_doh_draft: cfg.custom_doh_url,
            custom_proxy_draft: cfg.custom_proxy_url,
            selected_website_category: 0,
            selected_extension_idx: if discovered_extensions.is_empty() {
                None
            } else {
                Some(0)
            },
            discovered_extensions,
            revealed_ids: Vec::new(),
            status_message: None,
            native_window: None,
            startup_cfg_ticks: 0,
            observed_ctrl_version: input
                .services
                .settings_control
                .lock()
                .map(|c| c.version)
                .unwrap_or(0),
            is_visible: input
                .services
                .settings_control
                .lock()
                .map(|c| c.visible)
                .unwrap_or(true),
            open_anim: 1.0,
            open_anim_started: None,
            closing_started: None,
            pane_anim: 1.0,
            pane_anim_started: None,
            hello_busy: false,
            last_glass_tick: None,
            password_search_draft: String::new(),
            show_website_data_panel: false,
            show_autofill_contacts_panel: false,
            show_autofill_other_panel: false,
            contact_name_draft: String::new(),
            contact_email_draft: String::new(),
            contact_phone_draft: String::new(),
            other_form_key_draft: String::new(),
            other_form_val_draft: String::new(),
            show_help_overlay: false,
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let cfg = self.services.snapshot_config();
        let is_light = cfg.theme.is_light();
        SETTINGS_IS_LIGHT.with(|c| c.set(is_light));
        let backdrop = if cfg.reduce_transparency {
            WindowBackdrop::None
        } else {
            WindowBackdrop::Acrylic
        };
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(backdrop)
                .client_size(976.0, 560.0)
                .theme(cfg.theme.to_window_theme()),
        );
        context.window_title("Navi Settings");
        if let Some(win) = self.native_window {
            host::disable_window_transitions(win);
            host::set_window_dark_titlebar(win, !is_light);
            host::apply_live_acrylic_backdrop(
                win,
                cfg.glass_tint,
                is_light,
                cfg.reduce_transparency,
            );
        } else {
            host::configure_settings_window_by_title("Navi Settings", !is_light);
        }

        let pane_tabs: Vec<(Key, View)> = SettingsPane::ALL
            .into_iter()
            .enumerate()
            .map(|(col_idx, pane)| {
                let selected = self.active_pane == pane;
                let bg = if selected {
                    if is_light {
                        Color::argb(0xFF, 0xFF, 0xFF, 0xFF)
                    } else {
                        Color::argb(0x2E, 0x0A, 0x84, 0xFF)
                    }
                } else {
                    Color::argb(0x00, 0x00, 0x00, 0x00)
                };
                let border = if selected {
                    Color::argb(0x99, 0x00, 0x7A, 0xFF)
                } else {
                    Color::argb(0x00, 0x00, 0x00, 0x00)
                };
                let label_fg = if selected {
                    Color::rgb(0x00, 0x7A, 0xFF)
                } else {
                    secondary_text_color()
                };

                let glyph_view: View = match pane {
                    SettingsPane::General => SymbolIcon::new().symbol(Symbol::Setting).into(),
                    SettingsPane::Tabs => SymbolIcon::new().symbol(Symbol::TwoPage).into(),
                    SettingsPane::AutoFill => FontIcon::new().glyph("\u{E70F}").into(),
                    SettingsPane::Passwords => FontIcon::new().glyph("\u{E8D7}").into(),
                    SettingsPane::Search => FontIcon::new().glyph("\u{E721}").into(),
                    SettingsPane::Security => FontIcon::new().glyph("\u{E72E}").into(),
                    SettingsPane::Privacy => FontIcon::new().glyph("\u{EA18}").into(),
                    SettingsPane::Websites => FontIcon::new().glyph("\u{E774}").into(),
                    SettingsPane::Profiles => FontIcon::new().glyph("\u{E77B}").into(),
                    SettingsPane::Extensions => FontIcon::new().glyph("\u{EA86}").into(),
                    SettingsPane::Advanced => SymbolIcon::new().symbol(Symbol::Repair).into(),
                };

                let icon_slot = Border::new()
                    .width(24.0)
                    .height(24.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(glyph_view);

                let tab_content = StackPanel::new()
                    .spacing(4.0)
                    .margin(Thickness::new(6.0, 5.0, 6.0, 6.0))
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((
                        icon_slot,
                        TextBlock::new()
                            .text(pane.label())
                            .font_size(11.0)
                            .margin(Thickness::new(0.0, 0.0, 0.0, 1.0))
                            .font_weight(if selected {
                                FontWeight::SEMI_BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .foreground(Brush::from(label_fg))
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center),
                    ));
                let hit_btn = Button::new()
                    .min_width(0.0)
                    .min_height(0.0)
                    .height(54.0)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .style(ButtonStyle::Subtle)
                    .resource_overrides(tab_strip_button_overrides())
                    .on_click(context.message(SettingsMessage::SelectPane(pane)))
                    .content(View::empty());

                let card: View = Border::new()
                    .min_width(60.0)
                    .height(54.0)
                    .margin(Thickness::new(0.0, 2.0, 0.0, 2.0))
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .corner_radius(CornerRadius::uniform(10.0))
                    .background(Brush::from(bg))
                    .border_thickness(Thickness::uniform(if selected { 1.2 } else { 0.0 }))
                    .border_brush(Brush::from(border))
                    .grid_column(col_idx as i32)
                    .content(Grid::new().children((tab_content, hit_btn)))
                    .into();
                (Key::from(pane.label()), card)
            })
            .collect();

        let tint = cfg.glass_tint.clamp(0.0, 1.0);
        let _ = glass_surface_alpha(tint, is_light, cfg.reduce_transparency, true);
        let nav_alpha: u8 = if cfg.reduce_transparency {
            0xFF
        } else {
            ((0.04 + 0.34 * tint) * 255.0).round().clamp(10.0, 108.0) as u8
        };
        let rim_alpha = if is_light {
            ((1.0 - tint) * 80.0 + 72.0).round().clamp(52.0, 170.0) as u8
        } else {
            ((1.0 - tint) * 44.0 + 28.0).round().clamp(24.0, 96.0) as u8
        };
        let (nav_bg, nav_border) = if is_light {
            (
                Color::argb(nav_alpha, 0xFF, 0xFF, 0xFF),
                Color::argb(rim_alpha, 0xFF, 0xFF, 0xFF),
            )
        } else {
            (
                Color::argb(nav_alpha, 0x1C, 0x1C, 0x22),
                Color::argb(rim_alpha, 0xFF, 0xFF, 0xFF),
            )
        };
        let close_pill_bg = if is_light {
            Color::argb(0x28, 0x1D, 0x1D, 0x1F)
        } else {
            Color::argb(0x24, 0xFF, 0xFF, 0xFF)
        };
        let icon_fg = if is_light {
            Color::rgb(0x1D, 0x1D, 0x1F)
        } else {
            Color::rgb(0xF5, 0xF5, 0xF7)
        };
        let circle_hit_overrides = ResourceOverrides::new()
            .set(
                "ButtonPadding",
                ResourceValue::Thickness(Thickness::uniform(0.0)),
            )
            .set("ButtonBackground", Color::argb(0x00, 0x00, 0x00, 0x00))
            .set(
                "ButtonBackgroundPointerOver",
                if is_light {
                    Color::argb(0x18, 0x00, 0x00, 0x00)
                } else {
                    Color::argb(0x28, 0xFF, 0xFF, 0xFF)
                },
            )
            .set(
                "ButtonBackgroundPressed",
                if is_light {
                    Color::argb(0x28, 0x00, 0x00, 0x00)
                } else {
                    Color::argb(0x3C, 0xFF, 0xFF, 0xFF)
                },
            )
            .set("ButtonBorderBrush", Color::argb(0x00, 0x00, 0x00, 0x00));
        let close_header_btn = Border::new()
            .width(28.0)
            .height(28.0)
            .corner_radius(CornerRadius::uniform(14.0))
            .background(Brush::from(close_pill_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(nav_border))
            .margin(Thickness::new(0.0, 0.0, 10.0, 0.0))
            .horizontal_alignment(HorizontalAlignment::Right)
            .vertical_alignment(VerticalAlignment::Top)
            .grid_column(1)
            .content(
                Grid::new().children((
                    TextBlock::new()
                        .text("×")
                        .font_size(15.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(Brush::from(icon_fg))
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .vertical_alignment(VerticalAlignment::Center),
                    Button::new()
                        .min_width(0.0)
                        .min_height(0.0)
                        .width(28.0)
                        .height(28.0)
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(circle_hit_overrides.clone())
                        .on_click(context.message(SettingsMessage::CloseWindow))
                        .content(View::empty()),
                )),
            );
        let top_nav = Border::new()
            .padding(Thickness::new(12.0, 12.0, 10.0, 10.0))
            .background(Brush::from(nav_bg))
            .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
            .border_brush(Brush::from(nav_border))
            .grid_row(0)
            .content(
                Grid::new()
                    .columns([GridLength::Star(1.0), GridLength::Auto])
                    .children((
                        Border::new()
                            .grid_column(0)
                            .margin(Thickness::new(4.0, 0.0, 8.0, 0.0))
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .content(
                                Grid::new()
                                    .column_spacing(3.0)
                                    .columns([
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                        GridLength::Star(1.0),
                                    ])
                                    .keyed_children(pane_tabs),
                            ),
                        close_header_btn,
                    )),
            );

        let body_content = match self.active_pane {
            SettingsPane::General => self.render_general(&cfg, context),
            SettingsPane::Tabs => self.render_tabs(&cfg, context),
            SettingsPane::AutoFill => self.render_autofill(&cfg, context),
            SettingsPane::Passwords => self.render_passwords(&cfg, context),
            SettingsPane::Search => self.render_search(&cfg, context),
            SettingsPane::Security => self.render_security(&cfg, context),
            SettingsPane::Privacy => self.render_privacy(&cfg, context),
            SettingsPane::Websites => self.render_websites(&cfg, context),
            SettingsPane::Profiles => self.render_profiles(&cfg, context),
            SettingsPane::Extensions => self.render_extensions(&cfg, context),
            SettingsPane::Advanced => self.render_advanced(&cfg, context),
        };

        let pane_offset_y = if cfg.reduce_motion {
            0.0
        } else {
            (1.0 - self.pane_anim.clamp(0.0, 1.0)) * 6.0
        };
        let body_scroll = ScrollViewer::new()
            .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .grid_row(1)
            .content(
                Border::new()
                    .opacity(self.pane_anim.clamp(0.05, 1.0))
                    .margin(Thickness::new(0.0, pane_offset_y, 0.0, 0.0))
                    .padding(Thickness::new(28.0, 20.0, 28.0, 104.0))
                    .content(body_content),
            );

        let help_bg = if is_light {
            Color::rgb(0xFF, 0xFF, 0xFF)
        } else {
            Color::argb(0x1A, 0xFF, 0xFF, 0xFF)
        };
        let help_border = if is_light {
            Color::rgb(0xD2, 0xD2, 0xD7)
        } else {
            Color::argb(0x2E, 0xFF, 0xFF, 0xFF)
        };
        let help_btn = Border::new()
            .width(28.0)
            .height(28.0)
            .corner_radius(CornerRadius::uniform(14.0))
            .background(Brush::from(help_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(help_border))
            .vertical_alignment(VerticalAlignment::Center)
            .grid_column(1)
            .content(
                Grid::new().children((
                    TextBlock::new()
                        .text("?")
                        .font_size(13.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(Brush::from(icon_fg))
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .vertical_alignment(VerticalAlignment::Center),
                    Button::new()
                        .min_width(0.0)
                        .min_height(0.0)
                        .width(28.0)
                        .height(28.0)
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(circle_hit_overrides)
                        .on_click(context.message(SettingsMessage::ShowHelp))
                        .content(View::empty()),
                )),
            );

        let footer = Grid::new()
            .margin(Thickness::new(20.0, 10.0, 20.0, 12.0))
            .columns([GridLength::Star(1.0), GridLength::Auto, GridLength::Auto])
            .column_spacing(10.0)
            .grid_row(2)
            .children((
                TextBlock::new()
                    .text(
                        self.status_message
                            .clone()
                            .unwrap_or_else(|| "Navi Settings 0.2.0 — Changes apply live.".into()),
                    )
                    .font_size(11.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(0),
                help_btn,
                Button::new()
                    .width(88.0)
                    .height(30.0)
                    .style(ButtonStyle::Accent)
                    .resource_overrides(safari_blue_accent_overrides())
                    .grid_column(2)
                    .on_click(context.message(SettingsMessage::CloseWindow))
                    .content(TextBlock::new().text("Done").font_size(12.0)),
            ));

        let root_bg = if cfg.reduce_transparency {
            if is_light {
                Color::rgb(0xF5, 0xF5, 0xF7)
            } else {
                Color::rgb(0x16, 0x18, 0x1F)
            }
        } else {
            Color::argb(0x00, 0x00, 0x00, 0x00)
        };
        let win_offset_y = if cfg.reduce_motion {
            0.0
        } else {
            (1.0 - self.open_anim.clamp(0.0, 1.0)) * 8.0
        };
        let help_overlay: View = if self.show_help_overlay {
            let scrim = if is_light {
                Color::argb(0x66, 0x1D, 0x1D, 0x1F)
            } else {
                Color::argb(0x99, 0x00, 0x00, 0x00)
            };
            let card_bg = if is_light {
                Color::rgb(0xFF, 0xFF, 0xFF)
            } else {
                Color::rgb(0x22, 0x24, 0x2C)
            };
            let card_border = if is_light {
                Color::rgb(0xD2, 0xD2, 0xD7)
            } else {
                Color::argb(0x36, 0xFF, 0xFF, 0xFF)
            };
            let shortcut_rows = [
                (
                    "Ctrl + T / Ctrl + W",
                    "Open a new tab or close the active tab",
                ),
                ("Ctrl + L", "Focus the Smart Search & URL bar"),
                ("Ctrl + Shift + L", "Toggle the Golden Gate Sidebar"),
                ("Ctrl + Shift + O", "Open Tab Overview hero grid"),
                (
                    "Ctrl + Shift + N",
                    "Open an isolated Private Browsing window",
                ),
                ("Ctrl + ,", "Open or focus Navi Settings"),
            ];
            let mut items: Vec<(Key, View)> = vec![
                (
                    Key::from("help-hdr"),
                    Grid::new()
                        .columns([GridLength::Star(1.0), GridLength::Auto])
                        .children((
                            TextBlock::new()
                                .text("Chronos Navi Help & Keyboard Shortcuts")
                                .font_size(15.0)
                                .font_weight(FontWeight::SEMI_BOLD)
                                .foreground(Brush::from(primary_text_color()))
                                .vertical_alignment(VerticalAlignment::Center)
                                .grid_column(0),
                            Button::new()
                                .width(68.0)
                                .height(26.0)
                                .style(ButtonStyle::Accent)
                                .resource_overrides(safari_blue_accent_overrides())
                                .grid_column(1)
                                .on_click(context.message(SettingsMessage::ShowHelp))
                                .content(TextBlock::new().text("Close").font_size(11.0)),
                        )),
                ),
                (
                    Key::from("help-sub"),
                    TextBlock::new()
                        .text("All changes in Navi Settings apply live across windows. Tracker blocking, Passwords Vault, and Liquid Glass work 100% locally with zero cloud telemetry.")
                        .font_size(11.5)
                        .text_wrapping(TextWrapping::Wrap)
                        .foreground(Brush::from(secondary_text_color()))
                        .into(),
                ),
            ];
            for (idx, (keys, desc)) in shortcut_rows.into_iter().enumerate() {
                items.push((
                    Key::from(format!("help-row-{idx}")),
                    Grid::new()
                        .columns([GridLength::Pixel(156.0), GridLength::Star(1.0)])
                        .column_spacing(10.0)
                        .children((
                            TextBlock::new()
                                .text(keys)
                                .font_size(11.5)
                                .font_weight(FontWeight::SEMI_BOLD)
                                .foreground(Brush::from(Color::rgb(0x00, 0x7A, 0xFF)))
                                .grid_column(0),
                            TextBlock::new()
                                .text(desc)
                                .font_size(11.5)
                                .foreground(Brush::from(primary_text_color()))
                                .grid_column(1),
                        )),
                ));
            }
            Border::new()
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .vertical_alignment(VerticalAlignment::Stretch)
                .background(Brush::from(scrim))
                .grid_row(0)
                .grid_row_span(3)
                .content(
                    Border::new()
                        .width(480.0)
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .vertical_alignment(VerticalAlignment::Center)
                        .corner_radius(CornerRadius::uniform(14.0))
                        .background(Brush::from(card_bg))
                        .border_thickness(Thickness::uniform(1.0))
                        .border_brush(Brush::from(card_border))
                        .padding(Thickness::uniform(18.0))
                        .content(StackPanel::new().spacing(10.0).keyed_children(items)),
                )
                .into()
        } else {
            View::empty()
        };
        Border::new()
            .background(Brush::from(root_bg))
            .opacity(self.open_anim.clamp(0.0, 1.0))
            .margin(Thickness::new(0.0, win_offset_y, 0.0, 0.0))
            .content(
                Grid::new()
                    .rows([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
                    .children((top_nav, body_scroll, footer, help_overlay)),
            )
            .into()
    }

    fn update(&mut self, msg: Self::Message, context: &ComponentContext<Self>) {
        if self.native_window.is_none() {
            self.native_window = host::claim_matching_window("Navi Settings");
            if let Some(win) = self.native_window {
                let cfg = self.services.snapshot_config();
                let is_light = cfg.theme.is_light();
                host::configure_settings_window(win, !is_light);
                host::set_window_class_background(win, is_light);
                host::apply_live_acrylic_backdrop(
                    win,
                    cfg.glass_tint,
                    is_light,
                    cfg.reduce_transparency,
                );
                let main_raw = self.services.main_window_hwnd();
                if main_raw != 0 {
                    // SAFETY: main browser HWND stored by active `ChronosNaviApp`.
                    let owner = unsafe { NativeWindow::from_raw(main_raw as *mut _) };
                    host::set_window_owner(win, owner);
                }
                if !self.is_visible {
                    host::hide_floating_popup_window(win);
                }
            }
        }

        match msg {
            SettingsMessage::ConfigureWindowTick => {
                if self.native_window.is_none() && self.startup_cfg_ticks < 60 {
                    self.startup_cfg_ticks = self.startup_cfg_ticks.saturating_add(1);
                    schedule_settings_cfg_tick(context, 12);
                    return;
                }
                if let Some(win) = self.native_window {
                    let cfg = self.services.snapshot_config();
                    if let Ok(ctrl) = self.services.settings_control.lock() {
                        if ctrl.version != self.observed_ctrl_version {
                            self.observed_ctrl_version = ctrl.version;
                            if ctrl.visible {
                                self.active_pane = ctrl.pane;
                                self.status_message = None;
                                self.is_visible = true;
                                self.closing_started = None;
                                if cfg.reduce_motion {
                                    self.open_anim = 1.0;
                                    self.open_anim_started = None;
                                } else {
                                    self.open_anim = 0.0;
                                    self.open_anim_started = Some(std::time::Instant::now());
                                }
                                self.bind_main_window_owner(win);
                                host::show_and_focus_settings_window(win);
                            } else {
                                self.is_visible = false;
                                self.open_anim_started = None;
                                self.closing_started = None;
                                self.restore_main_window_focus();
                                host::hide_floating_popup_window(win);
                            }
                        } else if !self.is_visible
                            && self.closing_started.is_none()
                            && !ctrl.visible
                        {
                            host::hide_floating_popup_window(win);
                        }
                    }

                    let mut animating = false;
                    if let Some(started) = self.open_anim_started {
                        let dur = crate::ui::motion::EASE_SETTINGS_OPEN_MS as f64 / 1000.0;
                        let elapsed = started.elapsed().as_secs_f64();
                        self.open_anim =
                            crate::ui::motion::ease_crossfade(elapsed, dur, cfg.reduce_motion);
                        if self.open_anim >= 0.995 || elapsed >= dur {
                            self.open_anim = 1.0;
                            self.open_anim_started = None;
                        } else {
                            animating = true;
                        }
                    }
                    if let Some(started) = self.closing_started {
                        let dur = crate::ui::motion::EASE_SETTINGS_CLOSE_MS as f64 / 1000.0;
                        let elapsed = started.elapsed().as_secs_f64();
                        let p = crate::ui::motion::ease_crossfade(elapsed, dur, cfg.reduce_motion);
                        self.open_anim = (1.0 - p).clamp(0.0, 1.0);
                        if p >= 0.995 || elapsed >= dur {
                            self.closing_started = None;
                            self.is_visible = false;
                            self.open_anim = 1.0;
                            self.restore_main_window_focus();
                            host::disable_window_transitions(win);
                            host::hide_floating_popup_window(win);
                        } else {
                            animating = true;
                        }
                    }
                    if let Some(started) = self.pane_anim_started {
                        let dur = crate::ui::motion::EASE_SETTINGS_PANE_MS as f64 / 1000.0;
                        let elapsed = started.elapsed().as_secs_f64();
                        self.pane_anim =
                            crate::ui::motion::ease_crossfade(elapsed, dur, cfg.reduce_motion);
                        if self.pane_anim >= 0.995 || elapsed >= dur {
                            self.pane_anim = 1.0;
                            self.pane_anim_started = None;
                        } else {
                            animating = true;
                        }
                    }
                    schedule_settings_cfg_tick(context, if animating { 12 } else { 40 });
                }
            }
            SettingsMessage::SelectPane(pane) => {
                if self.active_pane != pane {
                    self.active_pane = pane;
                    self.status_message = None;
                    let cfg = self.services.snapshot_config();
                    if cfg.reduce_motion {
                        self.pane_anim = 1.0;
                        self.pane_anim_started = None;
                    } else {
                        self.pane_anim = 0.08;
                        self.pane_anim_started = Some(std::time::Instant::now());
                        schedule_settings_cfg_tick(context, 12);
                    }
                }
            }
            SettingsMessage::SetSearchEngine(Some(idx)) => {
                let engine = SearchEngine::from_index(idx);
                self.services.update_config(|c| c.search_engine = engine);
                self.status_message =
                    Some(format!("Search engine set to {}", engine.display_name()));
            }
            SettingsMessage::SetSearchEngine(None) => {}
            SettingsMessage::SetStartupBehavior(Some(idx)) => {
                let behavior = StartupBehavior::from_index(idx);
                self.services
                    .update_config(|c| c.startup_behavior = behavior);
                self.status_message = Some(format!(
                    "Chronos Navi opens with: {}",
                    behavior.display_name()
                ));
            }
            SettingsMessage::SetStartupBehavior(None) => {}
            SettingsMessage::SetNewWindowBehavior(Some(idx)) => {
                let behavior = NewPageBehavior::from_index(idx);
                self.services
                    .update_config(|c| c.new_window_opens_with = behavior);
            }
            SettingsMessage::SetNewWindowBehavior(None) => {}
            SettingsMessage::SetNewTabBehavior(Some(idx)) => {
                let behavior = NewPageBehavior::from_index(idx);
                self.services
                    .update_config(|c| c.new_tab_opens_with = behavior);
            }
            SettingsMessage::SetNewTabBehavior(None) => {}
            SettingsMessage::HomeUrlDraft(draft) => {
                self.home_draft = draft;
            }
            SettingsMessage::ApplyHomeUrl => {
                let next = if self.home_draft.trim().is_empty() {
                    START_PAGE_TOKEN.to_owned()
                } else {
                    self.home_draft.trim().to_owned()
                };
                self.home_draft = next.clone();
                self.services.update_config(|c| c.home_url = next);
                self.status_message = Some("Homepage updated.".into());
            }
            SettingsMessage::ResetHomeUrl => {
                self.home_draft = START_PAGE_TOKEN.to_owned();
                self.services
                    .update_config(|c| c.home_url = START_PAGE_TOKEN.to_owned());
                self.status_message = Some("Homepage reset to Chronos Navi Start Page.".into());
            }
            SettingsMessage::ToggleAskForEachDownload(v) => {
                self.services.update_config(|c| c.ask_for_each_download = v);
            }
            SettingsMessage::SetGlassTint(tint) => {
                let clamped = tint.clamp(0.0, 1.0);
                self.services.update_config(|c| {
                    c.glass_tint = clamped;
                    c.reduce_transparency = false;
                });
                let cfg = self.services.snapshot_config();
                if let Some(win) = self.native_window {
                    host::apply_live_acrylic_backdrop(win, clamped, cfg.theme.is_light(), false);
                }
                let pct = (clamped * 100.0).round() as u32;
                self.status_message = Some(format!("Liquid Glass tint set to {pct}%."));
            }
            SettingsMessage::SetTheme(theme) => {
                self.services.update_config(|c| c.theme = theme);
                let cfg = self.services.snapshot_config();
                let is_light = theme.is_light();
                if let Some(win) = self.native_window {
                    host::set_window_dark_titlebar(win, !is_light);
                    host::set_window_class_background(win, is_light);
                    host::apply_live_acrylic_backdrop(
                        win,
                        cfg.glass_tint,
                        is_light,
                        cfg.reduce_transparency,
                    );
                    host::bring_window_to_top_no_activate(win);
                    host::set_foreground_window(win);
                } else {
                    host::set_titlebar_dark_by_title("Navi Settings", !is_light);
                }
                self.status_message = Some(format!("Theme set to {}.", theme.display_name()));
            }
            SettingsMessage::ToggleShowColorInCompact(v) => {
                self.services
                    .update_config(|c| c.show_color_in_compact_tab_bar = v);
            }
            SettingsMessage::ToggleAlwaysShowTitles(v) => {
                self.services
                    .update_config(|c| c.always_show_website_titles = v);
            }
            SettingsMessage::SetTabBarMode(mode) => {
                self.services.update_config(|c| c.tab_bar_mode = mode);
                self.status_message = Some(format!("Tab layout switched to {}", mode.label()));
            }
            SettingsMessage::SetTabOpenBehavior(Some(idx)) => {
                let behavior = TabOpenBehavior::from_index(idx);
                self.services
                    .update_config(|c| c.tab_open_behavior = behavior);
            }
            SettingsMessage::SetTabOpenBehavior(None) => {}
            SettingsMessage::ToggleCtrlClickNewTab(v) => {
                self.services
                    .update_config(|c| c.ctrl_click_opens_new_tab = v);
            }
            SettingsMessage::SetAutoCloseTabs(Some(idx)) => {
                let schedule = AutoCloseTabs::from_index(idx);
                self.services
                    .update_config(|c| c.auto_close_tabs = schedule);
            }
            SettingsMessage::SetAutoCloseTabs(None) => {}
            SettingsMessage::ToggleToolbarItem(item, enabled) => {
                self.services.update_config(|c| {
                    if c.toolbar.is_visible(item) != enabled {
                        c.toolbar.toggle(item);
                    }
                });
            }
            SettingsMessage::ResetToolbar => {
                self.services.update_config(|c| c.toolbar.reset_defaults());
                self.status_message = Some("Toolbar reset to Chronos Navi defaults.".into());
            }
            SettingsMessage::ToggleAutoFillEnabled(v) => {
                self.services.update_config(|c| c.autofill_enabled = v);
            }
            SettingsMessage::MasterPasswordDraft(p) => {
                self.master_password_draft = p;
            }
            SettingsMessage::ToggleSetupHello(v) => {
                self.setup_hello_toggle = v;
            }
            SettingsMessage::SetupVault => {
                let pw = std::mem::take(&mut self.master_password_draft);
                match self
                    .services
                    .vault
                    .setup_vault(&pw, self.setup_hello_toggle)
                {
                    Ok(_) => self.status_message = Some("Encrypted vault initialized.".into()),
                    Err(e) => self.status_message = Some(format!("Vault setup failed: {e}")),
                }
            }
            SettingsMessage::UnlockWithPassword => {
                let pw = std::mem::take(&mut self.master_password_draft);
                match self.services.vault.unlock_with_password(&pw) {
                    Ok(_) => self.status_message = Some("Vault unlocked.".into()),
                    Err(_) => {
                        self.status_message = Some("Incorrect Master Password.".into());
                    }
                }
            }
            SettingsMessage::UnlockWithHello => {
                if self.hello_busy {
                    return;
                }
                self.hello_busy = true;
                self.status_message = Some("Waiting for Windows Hello verification...".into());
                let vault = self.services.vault.clone();
                let hwnd = self.native_window.map(|w| w.as_isize());
                let _task = context.spawn_background(move |_| {
                    let res = vault.unlock_with_hello(hwnd).map_err(|e| e.to_string());
                    SettingsMessage::HelloFinished(res)
                });
            }
            SettingsMessage::HelloFinished(res) => {
                self.hello_busy = false;
                match res {
                    Ok(_) => self.status_message = Some("Unlocked via Windows Hello.".into()),
                    Err(err) => self.status_message = Some(err),
                }
            }
            SettingsMessage::ToggleHelloEnabled(v) => {
                match self.services.vault.set_hello_enabled(v) {
                    Ok(_) => {
                        self.status_message = Some(if v {
                            "Windows Hello quick unlock enabled.".into()
                        } else {
                            "Windows Hello quick unlock removed from Credential Manager.".into()
                        })
                    }
                    Err(e) => self.status_message = Some(format!("Update failed: {e}")),
                }
            }
            SettingsMessage::LockVault => {
                self.services.vault.lock();
                self.revealed_ids.clear();
                self.status_message = Some("Vault locked and key material wiped.".into());
            }
            SettingsMessage::NewOriginDraft(v) => self.new_origin_draft = v,
            SettingsMessage::NewUserDraft(v) => self.new_user_draft = v,
            SettingsMessage::NewPassDraft(v) => self.new_pass_draft = v,
            SettingsMessage::SaveCredential => {
                let origin = self.new_origin_draft.trim().to_owned();
                let user = self.new_user_draft.trim().to_owned();
                let pass = std::mem::take(&mut self.new_pass_draft);
                match self
                    .services
                    .vault
                    .save_entry(None, &origin, &user, &pass, None)
                {
                    Ok(_) => {
                        self.new_origin_draft.clear();
                        self.new_user_draft.clear();
                        self.status_message = Some(format!("Saved credential for {origin}."));
                    }
                    Err(e) => self.status_message = Some(format!("Save failed: {e}")),
                }
            }
            SettingsMessage::DeleteCredential(id) => {
                if let Err(e) = self.services.vault.delete_entry(id) {
                    self.status_message = Some(format!("Delete failed: {e}"));
                } else {
                    self.revealed_ids.retain(|&x| x != id);
                    self.status_message = Some("Credential deleted.".into());
                }
            }
            SettingsMessage::CopyUsername(username) => {
                if host::copy_text_to_clipboard(&username) {
                    self.status_message = Some("Username copied to clipboard.".into());
                } else {
                    self.status_message = Some("Unable to access Windows clipboard.".into());
                }
            }
            SettingsMessage::CopyPassword(password) => {
                if host::copy_text_to_clipboard(&password) {
                    self.status_message = Some("Password copied to clipboard.".into());
                } else {
                    self.status_message = Some("Unable to access Windows clipboard.".into());
                }
            }
            SettingsMessage::ToggleReveal(id) => {
                if let Some(pos) = self.revealed_ids.iter().position(|&x| x == id) {
                    self.revealed_ids.remove(pos);
                } else {
                    self.revealed_ids.push(id);
                }
            }
            SettingsMessage::ToggleBlocker(v) => {
                self.services.ledger.set_blocker_enabled(v);
                self.services.update_config(|c| c.blocker_enabled = v);
            }
            SettingsMessage::TogglePreventCrossSiteTracking(v) => {
                self.services
                    .update_config(|c| c.prevent_cross_site_tracking = v);
            }
            SettingsMessage::ToggleHttpsOnly(v) => {
                self.services.ledger.set_https_only_enabled(v);
                self.services.update_config(|c| c.https_only_enabled = v);
            }
            SettingsMessage::ToggleBlockAllCookies(v) => {
                self.services.update_config(|c| c.block_all_cookies = v);
            }
            SettingsMessage::ClearWebsiteData => {
                self.services.ledger.clear_stats();
                self.status_message =
                    Some("Cleared website data and reset Privacy Report counters.".into());
            }
            SettingsMessage::ToggleSearchSuggestions(v) => {
                self.services
                    .update_config(|c| c.include_search_suggestions = v);
            }
            SettingsMessage::TogglePreloadTopHit(v) => {
                self.services.update_config(|c| c.preload_top_hit = v);
            }
            SettingsMessage::ToggleQuickWebsiteSearch(v) => {
                self.services.update_config(|c| c.quick_website_search = v);
            }
            SettingsMessage::SetAutoPlay(Some(idx)) => {
                let policy = AutoPlayPolicy::from_index(idx);
                self.services.update_config(|c| c.auto_play = policy);
                self.status_message = Some(format!("Auto-Play set to {}.", policy.display_name()));
            }
            SettingsMessage::SetAutoPlay(None) => {}
            SettingsMessage::SetPopups(Some(idx)) => {
                let policy = PopupPolicy::from_index(idx);
                self.services.update_config(|c| c.popups = policy);
                self.status_message =
                    Some(format!("Pop-up Windows set to {}.", policy.display_name()));
            }
            SettingsMessage::SetPopups(None) => {}
            SettingsMessage::SetPageZoom(Some(idx)) => {
                let zoom = PageZoomLevel::from_index(idx);
                self.services.update_config(|c| c.page_zoom = zoom);
                self.status_message =
                    Some(format!("Default Page Zoom set to {}.", zoom.display_name()));
            }
            SettingsMessage::SetPageZoom(None) => {}
            SettingsMessage::SetCameraPermission(Some(idx)) => {
                let policy = SitePermissionPolicy::from_index(idx);
                self.services
                    .update_config(|c| c.camera_permission = policy);
            }
            SettingsMessage::SetCameraPermission(None) => {}
            SettingsMessage::SetMicrophonePermission(Some(idx)) => {
                let policy = SitePermissionPolicy::from_index(idx);
                self.services
                    .update_config(|c| c.microphone_permission = policy);
            }
            SettingsMessage::SetMicrophonePermission(None) => {}
            SettingsMessage::SetLocationPermission(Some(idx)) => {
                let policy = SitePermissionPolicy::from_index(idx);
                self.services
                    .update_config(|c| c.location_permission = policy);
            }
            SettingsMessage::SetLocationPermission(None) => {}
            SettingsMessage::ReloadExtensions => {
                self.discovered_extensions = discover_rich_extensions(&self.services.user_data_dir);
                let count = self.discovered_extensions.len();
                self.selected_extension_idx = if count == 0 { None } else { Some(0) };
                self.status_message = Some(format!(
                    "Scanned Chrome & local Extensions folders ({count} found)."
                ));
            }
            SettingsMessage::ToggleExtension(id, enabled) => {
                self.services.update_config(|c| {
                    if let Some(item) = c.extensions.iter_mut().find(|e| e.filename == id) {
                        item.enabled = enabled;
                    } else {
                        c.extensions.push(ExtensionEntry {
                            filename: id,
                            enabled,
                        });
                    }
                });
            }
            SettingsMessage::UninstallExtension(id, path) => {
                match uninstall_extension_path(&path) {
                    Ok(()) => {
                        self.services.update_config(|c| {
                            c.extensions.retain(|e| e.filename != id);
                        });
                        self.discovered_extensions =
                            discover_rich_extensions(&self.services.user_data_dir);
                        self.selected_extension_idx = if self.discovered_extensions.is_empty() {
                            None
                        } else {
                            Some(0)
                        };
                        self.status_message = Some(format!("Uninstalled extension '{id}'."));
                    }
                    Err(err) => {
                        self.status_message = Some(format!("Could not uninstall: {err}"));
                    }
                }
            }
            SettingsMessage::SwitchProfile(id) => {
                let target_dir = self.services.user_data_dir.join("Profiles").join(&id);
                let _ = std::fs::create_dir_all(&target_dir);
                self.services.update_config(|c| {
                    c.active_profile_id = id.clone();
                });
                self.status_message = Some(format!("Active profile switched to {id}."));
            }
            SettingsMessage::NewProfileNameDraft(v) => {
                self.new_profile_name_draft = v;
            }
            SettingsMessage::CreateProfile => {
                let name = self.new_profile_name_draft.trim().to_owned();
                if name.is_empty() {
                    self.status_message = Some("Enter a profile name first.".into());
                    return;
                }
                let id: String = name
                    .to_ascii_lowercase()
                    .chars()
                    .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
                    .collect();
                let palette = [
                    (0x0A, 0x84, 0xFF),
                    (0x30, 0xD1, 0x58),
                    (0xAF, 0x52, 0xDE),
                    (0xFF, 0x9F, 0x0A),
                    (0xFF, 0x37, 0x5F),
                    (0x64, 0xD2, 0xFF),
                ];
                let target_dir = self.services.user_data_dir.join("Profiles").join(&id);
                let _ = std::fs::create_dir_all(&target_dir);
                self.new_profile_name_draft.clear();
                self.services.update_config(|c| {
                    if !c.profiles.iter().any(|p| p.id == id) {
                        let rgb = palette[c.profiles.len() % palette.len()];
                        c.profiles.push(ProfileRecord {
                            id: id.clone(),
                            name: name.clone(),
                            accent_rgb: rgb,
                        });
                    }
                    c.active_profile_id = id;
                });
                self.status_message = Some(format!("Created isolated profile '{name}'."));
            }
            SettingsMessage::DeleteProfile(id) => {
                if id == "personal" {
                    return;
                }
                self.services.update_config(|c| {
                    c.profiles.retain(|p| p.id != id);
                    if c.active_profile_id == id {
                        c.active_profile_id = "personal".to_owned();
                    }
                });
                self.status_message = Some(format!("Removed profile {id}."));
            }
            SettingsMessage::SetNotificationsPermission(Some(idx)) => {
                let policy = SitePermissionPolicy::from_index(idx);
                self.services
                    .update_config(|c| c.notifications_permission = policy);
            }
            SettingsMessage::SetNotificationsPermission(None) => {}
            SettingsMessage::ToggleQuietNotifications(v) => {
                self.services
                    .update_config(|c| c.quiet_notification_requests = v);
            }
            SettingsMessage::SetNotifyInterval(Some(idx)) => {
                let interval = NotifyInterval::from_index(idx);
                self.services
                    .update_config(|c| c.notify_me_interval = interval);
            }
            SettingsMessage::SetNotifyInterval(None) => {}
            SettingsMessage::NewNotifyUrlDraft(v) => {
                self.new_notify_url_draft = v;
            }
            SettingsMessage::AddNotifyWatcher => {
                let url = self.new_notify_url_draft.trim().to_owned();
                if url.is_empty() {
                    return;
                }
                self.new_notify_url_draft.clear();
                self.services.update_config(|c| {
                    if !c.notify_me_watchers.iter().any(|w| w.url == url) {
                        c.notify_me_watchers.push(NotifyWatcher {
                            url: url.clone(),
                            enabled: true,
                        });
                    }
                });
                self.status_message = Some(format!("Added Notify Me watcher for {url}."));
            }
            SettingsMessage::ToggleNotifyWatcher(url, enabled) => {
                self.services.update_config(|c| {
                    if let Some(w) = c.notify_me_watchers.iter_mut().find(|w| w.url == url) {
                        w.enabled = enabled;
                    }
                });
            }
            SettingsMessage::RemoveNotifyWatcher(url) => {
                self.services.update_config(|c| {
                    c.notify_me_watchers.retain(|w| w.url != url);
                });
            }
            SettingsMessage::ToggleFullUrl(v) => {
                self.services.update_config(|c| c.show_full_url = v);
                self.status_message = Some(if v {
                    "Address bar now shows full website addresses.".into()
                } else {
                    "Address bar now shows clean domain names when unfocused.".into()
                });
            }
            SettingsMessage::SetMinFontSize(Some(idx)) => {
                let floor = MinimumFontSize::from_index(idx);
                self.services.update_config(|c| c.min_font_size = floor);
            }
            SettingsMessage::SetMinFontSize(None) => {}
            SettingsMessage::ToggleDevMode(v) => {
                self.services.update_config(|c| c.developer_mode = v);
            }
            SettingsMessage::OpenDevTools => {
                self.services.push_command(CrossWindowCommand::OpenDevTools);
                self.status_message =
                    Some("Requested Chromium Web Inspector on active tab.".into());
            }
            SettingsMessage::TranslationEndpointDraft(v) => {
                self.translation_endpoint_draft = v;
            }
            SettingsMessage::ApplyTranslationEndpoint => {
                let endpoint = self.translation_endpoint_draft.trim().to_owned();
                let next = if endpoint.is_empty() {
                    "http://127.0.0.1:5000".to_owned()
                } else {
                    endpoint
                };
                self.translation_endpoint_draft = next.clone();
                self.services
                    .update_config(|c| c.translation_endpoint = next.clone());
                self.status_message = Some(format!("Translation endpoint saved: {next}"));
            }
            SettingsMessage::ResetTranslationEndpoint => {
                let default_ep = "http://127.0.0.1:5000".to_owned();
                self.translation_endpoint_draft = default_ep.clone();
                self.services
                    .update_config(|c| c.translation_endpoint = default_ep);
                self.status_message =
                    Some("Translation endpoint reset to local http://127.0.0.1:5000.".to_owned());
            }
            SettingsMessage::SetTranslationLanguage(Some(idx)) => {
                let lang = TranslationLanguage::from_index(idx);
                self.services
                    .update_config(|c| c.translation_target_lang = lang);
                self.status_message = Some(format!(
                    "Translation target set to {}.",
                    lang.display_name()
                ));
            }
            SettingsMessage::SetTranslationLanguage(None) => {}
            SettingsMessage::TabSyncFolderDraft(v) => {
                self.tab_sync_folder_draft = v;
            }
            SettingsMessage::ApplyTabSyncFolder => {
                let folder = self.tab_sync_folder_draft.trim().to_owned();
                if !folder.is_empty() {
                    let _ = std::fs::create_dir_all(&folder);
                    self.services
                        .update_config(|c| c.tab_sync_folder = folder.clone());
                    self.status_message = Some(format!("Tab sync folder saved: {folder}"));
                }
            }
            SettingsMessage::ExportTabsSession => {
                self.services
                    .push_command(CrossWindowCommand::ExportTabsSession);
                self.status_message =
                    Some("Exported open tabs & tab groups to chronos-navi-tabs.json.".to_owned());
            }
            SettingsMessage::ImportTabsSession => {
                self.services
                    .push_command(CrossWindowCommand::ImportTabsSession);
                self.status_message =
                    Some("Imported tabs & tab groups from chronos-navi-tabs.json.".to_owned());
            }
            SettingsMessage::VaultExportPassDraft(v) => {
                self.vault_export_pass_draft = v;
            }
            SettingsMessage::ExportEncryptedVault => {
                let backup_path = self
                    .services
                    .user_data_dir
                    .join("chronos-navi-backup.navi-vault");
                match self
                    .services
                    .vault
                    .export_encrypted_vault(&backup_path, &self.vault_export_pass_draft)
                {
                    Ok((path, count)) => {
                        self.vault_export_pass_draft.clear();
                        self.status_message = Some(format!(
                            "Exported {count} encrypted items to {}.",
                            path.display()
                        ));
                    }
                    Err(err) => {
                        self.status_message = Some(format!("Vault export failed: {err}"));
                    }
                }
            }
            SettingsMessage::ImportEncryptedVault => {
                let backup_path = self
                    .services
                    .user_data_dir
                    .join("chronos-navi-backup.navi-vault");
                match self
                    .services
                    .vault
                    .import_encrypted_vault(&backup_path, &self.vault_export_pass_draft)
                {
                    Ok((creds, extras)) => {
                        self.vault_export_pass_draft.clear();
                        self.status_message = Some(format!(
                            "Imported {creds} passwords and {extras} passkeys/cards/aliases."
                        ));
                    }
                    Err(err) => {
                        self.status_message = Some(format!("Vault import failed: {err}"));
                    }
                }
            }
            SettingsMessage::PasskeyRpDraft(v) => self.passkey_rp_draft = v,
            SettingsMessage::PasskeyUserDraft(v) => self.passkey_user_draft = v,
            SettingsMessage::EnrollPasskey => {
                let owner = self.native_window.map(|w| w.as_isize());
                match self.services.vault.enroll_passkey(
                    &self.passkey_rp_draft,
                    &self.passkey_user_draft,
                    &self.passkey_user_draft,
                    true,
                    owner,
                ) {
                    Ok(pk) => {
                        self.passkey_rp_draft.clear();
                        self.passkey_user_draft.clear();
                        let mode = if pk.windows_hello_backed {
                            "Windows Hello verified"
                        } else {
                            "vault-backed"
                        };
                        self.status_message =
                            Some(format!("Enrolled {mode} passkey for {}.", pk.rp_id));
                    }
                    Err(err) => {
                        self.status_message = Some(format!("Passkey enrollment failed: {err}"));
                    }
                }
            }
            SettingsMessage::DeletePasskey(id) => {
                let _ = self.services.vault.delete_passkey(&id);
                self.status_message = Some("Deleted passkey from encrypted vault.".to_owned());
            }
            SettingsMessage::CardLabelDraft(v) => self.card_label_draft = v,
            SettingsMessage::CardHolderDraft(v) => self.card_holder_draft = v,
            SettingsMessage::CardNumberDraft(v) => self.card_number_draft = v,
            SettingsMessage::CardExpMonthDraft(v) => self.card_exp_month_draft = v,
            SettingsMessage::CardExpYearDraft(v) => self.card_exp_year_draft = v,
            SettingsMessage::CardCvcDraft(v) => self.card_cvc_draft = v,
            SettingsMessage::SavePaymentCard => {
                match self.services.vault.save_payment_card(
                    &self.card_label_draft,
                    &self.card_holder_draft,
                    &self.card_number_draft,
                    &self.card_exp_month_draft,
                    &self.card_exp_year_draft,
                    &self.card_cvc_draft,
                ) {
                    Ok(card) => {
                        self.card_label_draft.clear();
                        self.card_holder_draft.clear();
                        self.card_number_draft.clear();
                        self.card_exp_month_draft.clear();
                        self.card_exp_year_draft.clear();
                        self.card_cvc_draft.clear();
                        self.status_message = Some(format!(
                            "Saved encrypted card {} ({}).",
                            card.label,
                            card.masked_number()
                        ));
                    }
                    Err(err) => {
                        self.status_message = Some(format!("Could not save card: {err}"));
                    }
                }
            }
            SettingsMessage::CopyCardNumber(num) => {
                if host::copy_text_to_clipboard(&num) {
                    self.status_message = Some("Copied card number to clipboard.".to_owned());
                }
            }
            SettingsMessage::DeletePaymentCard(id) => {
                let _ = self.services.vault.delete_payment_card(&id);
                self.status_message = Some("Deleted payment card from vault.".to_owned());
            }
            SettingsMessage::AliasBaseDraft(v) => self.alias_base_draft = v,
            SettingsMessage::AliasSiteDraft(v) => self.alias_site_draft = v,
            SettingsMessage::GenerateEmailAlias => {
                let base = self.alias_base_draft.trim().to_owned();
                if !base.is_empty() {
                    self.services
                        .update_config(|c| c.hide_my_email_base = base.clone());
                }
                match self
                    .services
                    .vault
                    .generate_email_alias(&base, &self.alias_site_draft, "")
                {
                    Ok(alias) => {
                        let _ = host::copy_text_to_clipboard(&alias.alias);
                        self.alias_site_draft.clear();
                        self.status_message =
                            Some(format!("Generated & copied local alias: {}", alias.alias));
                    }
                    Err(err) => {
                        self.status_message = Some(format!("Alias generator error: {err}"));
                    }
                }
            }
            SettingsMessage::CopyAlias(addr) => {
                if host::copy_text_to_clipboard(&addr) {
                    self.status_message = Some(format!("Copied alias {addr} to clipboard."));
                }
            }
            SettingsMessage::ToggleAliasActive(id, active) => {
                let _ = self.services.vault.toggle_email_alias(&id, active);
            }
            SettingsMessage::DeleteEmailAlias(id) => {
                let _ = self.services.vault.delete_email_alias(&id);
                self.status_message = Some("Deleted email alias record.".to_owned());
            }
            SettingsMessage::ToggleDohEnabled(enabled) => {
                self.services.update_config(|c| c.doh_enabled = enabled);
                self.status_message = Some(if enabled {
                    "DNS-over-HTTPS (DoH) enabled (applies on next launch).".to_owned()
                } else {
                    "DNS-over-HTTPS (DoH) disabled (applies on next launch).".to_owned()
                });
            }
            SettingsMessage::SetDohProvider(Some(idx)) => {
                let provider = DohProvider::from_index(idx);
                self.services.update_config(|c| c.doh_provider = provider);
                self.status_message = Some(format!(
                    "DoH provider set to {} (applies on next launch).",
                    provider.display_name()
                ));
            }
            SettingsMessage::SetDohProvider(None) => {}
            SettingsMessage::CustomDohDraft(v) => self.custom_doh_draft = v,
            SettingsMessage::ApplyCustomDoh => {
                let url = self.custom_doh_draft.trim().to_owned();
                self.services.update_config(|c| {
                    c.custom_doh_url = url.clone();
                    if !url.is_empty() {
                        c.doh_provider = DohProvider::Custom;
                    }
                });
                self.status_message =
                    Some("Saved custom DoH endpoint (applies on next launch).".to_owned());
            }
            SettingsMessage::ToggleStrictAntiFingerprinting(enabled) => {
                self.services
                    .update_config(|c| c.strict_anti_fingerprinting = enabled);
                self.status_message = Some(
                    "Updated strict anti-fingerprinting flags (applies on next launch).".to_owned(),
                );
            }
            SettingsMessage::CustomProxyDraft(v) => self.custom_proxy_draft = v,
            SettingsMessage::ApplyCustomProxy => {
                let proxy = self.custom_proxy_draft.trim().to_owned();
                self.services
                    .update_config(|c| c.custom_proxy_url = proxy.clone());
                self.status_message = Some(if proxy.is_empty() {
                    "Cleared custom proxy (direct connection on next launch).".to_owned()
                } else {
                    format!("Saved custom proxy {proxy} (applies on next launch).")
                });
            }
            SettingsMessage::ClearCustomProxy => {
                self.custom_proxy_draft.clear();
                self.services.update_config(|c| c.custom_proxy_url.clear());
                self.status_message =
                    Some("Cleared custom proxy (direct connection on next launch).".to_owned());
            }
            SettingsMessage::SelectWebsiteCategory(idx) => {
                self.selected_website_category = idx.min(10);
            }
            SettingsMessage::SelectExtension(idx) => {
                if idx < self.discovered_extensions.len() {
                    self.selected_extension_idx = Some(idx);
                }
            }
            SettingsMessage::ToggleReduceTransparency(v) => {
                self.services.update_config(|c| c.reduce_transparency = v);
                let cfg = self.services.snapshot_config();
                if let Some(win) = self.native_window {
                    host::apply_live_acrylic_backdrop(win, cfg.glass_tint, cfg.theme.is_light(), v);
                }
                self.status_message = Some(if v {
                    "Reduced glass transparency for higher contrast.".to_owned()
                } else {
                    "Restored Liquid Glass translucency.".to_owned()
                });
            }
            SettingsMessage::ToggleTintWindowChrome(v) => {
                self.services.update_config(|c| c.tint_window_chrome = v);
            }
            SettingsMessage::SetHistoryRetention(Some(idx)) => {
                let retention = HistoryRetention::from_index(idx);
                self.services
                    .update_config(|c| c.history_retention = retention);
            }
            SettingsMessage::SetHistoryRetention(None) => {}
            SettingsMessage::SetStartPageFavoritesFolder(Some(idx)) => {
                let folder = BookmarkFolder::from_index(idx);
                self.services
                    .update_config(|c| c.start_page_favorites_folder = folder);
            }
            SettingsMessage::SetStartPageFavoritesFolder(None) => {}
            SettingsMessage::SetDownloadListRetention(Some(idx)) => {
                let retention = DownloadListRetention::from_index(idx);
                self.services
                    .update_config(|c| c.download_list_retention = retention);
            }
            SettingsMessage::SetDownloadListRetention(None) => {}
            SettingsMessage::ToggleOpenSafeDownloads(v) => {
                self.services.update_config(|c| c.open_safe_downloads = v);
            }
            SettingsMessage::ToggleOrganizeTabsAutomatically(v) => {
                self.services
                    .update_config(|c| c.organize_tabs_automatically = v);
            }
            SettingsMessage::ToggleCtrlNumberSwitchesTabs(v) => {
                self.services
                    .update_config(|c| c.ctrl_number_switches_tabs = v);
            }
            SettingsMessage::ToggleActivateNewTabs(v) => {
                self.services.update_config(|c| c.activate_new_tabs = v);
            }
            SettingsMessage::SetPrivateSearchEngine(Some(idx)) => {
                let engine = SearchEngine::from_index(idx);
                self.services
                    .update_config(|c| c.private_search_engine = engine);
            }
            SettingsMessage::SetPrivateSearchEngine(None) => {}
            SettingsMessage::ToggleShowStartPageSuggestions(v) => {
                self.services
                    .update_config(|c| c.show_start_page_suggestions = v);
            }
            SettingsMessage::ToggleWarnFraudulentSites(v) => {
                self.services.update_config(|c| c.warn_fraudulent_sites = v);
            }
            SettingsMessage::ToggleEnableJavaScript(v) => {
                self.services.update_config(|c| c.enable_javascript = v);
            }
            SettingsMessage::ToggleHideIpFromTrackers(v) => {
                self.services.update_config(|c| c.hide_ip_from_trackers = v);
            }
            SettingsMessage::ToggleTabHighlightsAllItems(v) => {
                self.services
                    .update_config(|c| c.tab_highlights_all_items = v);
            }
            SettingsMessage::SetFingerprintingProtection(Some(idx)) => {
                let mode = FingerprintingProtectionMode::from_index(idx);
                self.services
                    .update_config(|c| c.fingerprinting_protection = mode);
            }
            SettingsMessage::SetFingerprintingProtection(None) => {}
            SettingsMessage::ToggleReduceMotion(v) => {
                self.services.update_config(|c| c.reduce_motion = v);
                self.status_message = Some(if v {
                    "Reduced UI motion and spring transitions.".to_owned()
                } else {
                    "Enabled smooth Golden Gate spring transitions.".to_owned()
                });
            }
            SettingsMessage::SetGlassTintSlider(pct_val) => {
                let clamped = (pct_val / 100.0).clamp(0.0, 1.0);
                let is_endpoint = pct_val <= 0.5 || pct_val >= 99.5 || (pct_val - 50.0).abs() < 0.5;
                let now = std::time::Instant::now();
                let should_commit = is_endpoint
                    || self
                        .last_glass_tick
                        .is_none_or(|prev| now.duration_since(prev).as_millis() >= 16);
                if should_commit {
                    self.last_glass_tick = Some(now);
                    self.services.update_config(|c| {
                        c.glass_tint = clamped;
                        if c.reduce_transparency {
                            c.reduce_transparency = false;
                        }
                    });
                    if let Some(win) = self.native_window {
                        let is_light = self.services.snapshot_config().theme.is_light();
                        host::apply_live_acrylic_backdrop(win, clamped, is_light, false);
                    }
                    let pct = (clamped * 100.0).round() as u32;
                    self.status_message = Some(format!("Liquid Glass opacity set to {pct}%."));
                }
            }
            SettingsMessage::SetHomeToCurrentPage => {
                let current = self.services.active_tab_url();
                let next = if current.trim().is_empty() {
                    START_PAGE_TOKEN.to_owned()
                } else {
                    current
                };
                self.home_draft = next.clone();
                self.services.update_config(|c| c.home_url = next.clone());
                self.status_message = Some(format!("Homepage set to {next}."));
            }
            SettingsMessage::SetOrganizeTabsMode(Some(idx)) => {
                let mode = OrganizeTabsMode::from_index(idx);
                self.services.update_config(|c| {
                    c.organize_tabs_mode = mode;
                    c.organize_tabs_automatically = mode != OrganizeTabsMode::Off;
                });
                self.status_message =
                    Some(format!("Organize Tabs set to {}.", mode.display_name()));
            }
            SettingsMessage::SetOrganizeTabsMode(None) => {}
            SettingsMessage::ToggleAutoFillContacts(v) => {
                self.services.update_config(|c| c.autofill_contacts = v);
            }
            SettingsMessage::ToggleAutoFillOtherForms(v) => {
                self.services.update_config(|c| c.autofill_other_forms = v);
            }
            SettingsMessage::ToggleAutoFillSuggestStrong(v) => {
                self.services
                    .update_config(|c| c.autofill_suggest_strong_passwords = v);
            }
            SettingsMessage::ToggleAutoFillContactsPanel => {
                self.show_autofill_contacts_panel = !self.show_autofill_contacts_panel;
            }
            SettingsMessage::ToggleAutoFillOtherPanel => {
                self.show_autofill_other_panel = !self.show_autofill_other_panel;
            }
            SettingsMessage::ContactNameDraft(v) => {
                self.contact_name_draft = v;
            }
            SettingsMessage::ContactEmailDraft(v) => {
                self.contact_email_draft = v;
            }
            SettingsMessage::ContactPhoneDraft(v) => {
                self.contact_phone_draft = v;
            }
            SettingsMessage::SaveAutofillContact => {
                let name = self.contact_name_draft.trim().to_owned();
                let email = self.contact_email_draft.trim().to_owned();
                let phone = self.contact_phone_draft.trim().to_owned();
                if !name.is_empty() || !email.is_empty() {
                    self.services.update_config(|c| {
                        c.saved_contacts.push(AutofillContactEntry {
                            name,
                            email,
                            phone,
                            address: String::new(),
                        });
                    });
                    self.contact_name_draft.clear();
                    self.contact_email_draft.clear();
                    self.contact_phone_draft.clear();
                    self.status_message = Some("Saved AutoFill contact.".into());
                }
            }
            SettingsMessage::DeleteAutofillContact(idx) => {
                self.services.update_config(|c| {
                    if idx < c.saved_contacts.len() {
                        c.saved_contacts.remove(idx);
                    }
                });
            }
            SettingsMessage::OtherFormKeyDraft(v) => {
                self.other_form_key_draft = v;
            }
            SettingsMessage::OtherFormValDraft(v) => {
                self.other_form_val_draft = v;
            }
            SettingsMessage::SaveOtherFormEntry => {
                let key = self.other_form_key_draft.trim().to_owned();
                let val = self.other_form_val_draft.trim().to_owned();
                if !key.is_empty() && !val.is_empty() {
                    self.services.update_config(|c| {
                        c.saved_other_forms.push((key, val));
                    });
                    self.other_form_key_draft.clear();
                    self.other_form_val_draft.clear();
                    self.status_message = Some("Saved AutoFill form value.".into());
                }
            }
            SettingsMessage::DeleteOtherFormEntry(idx) => {
                self.services.update_config(|c| {
                    if idx < c.saved_other_forms.len() {
                        c.saved_other_forms.remove(idx);
                    }
                });
            }
            SettingsMessage::PasswordSearchDraft(v) => {
                self.password_search_draft = v;
            }
            SettingsMessage::GenerateStrongPassword => {
                let pw = generate_strong_password();
                self.new_pass_draft = pw;
                self.status_message =
                    Some("Generated 20-character strong password (click eye icon to view).".into());
            }
            SettingsMessage::ToggleIncludeNaviSuggestions(v) => {
                self.services
                    .update_config(|c| c.include_navi_suggestions = v);
            }
            SettingsMessage::TogglePrivacyAdMeasurement(v) => {
                self.services
                    .update_config(|c| c.privacy_preserving_ad_measurement = v);
            }
            SettingsMessage::ToggleWebsiteDataPanel => {
                self.show_website_data_panel = !self.show_website_data_panel;
            }
            SettingsMessage::RemoveWebsiteDataHost(host_name) => {
                self.services.remove_website_data_for_host(&host_name);
                self.status_message = Some(format!("Removed website data for {host_name}."));
            }
            SettingsMessage::SetScreenSharingPermission(Some(idx)) => {
                let policy = SitePermissionPolicy::from_index(idx);
                self.services
                    .update_config(|c| c.screen_sharing_permission = policy);
            }
            SettingsMessage::SetScreenSharingPermission(None) => {}
            SettingsMessage::SetSiteRule(host_name, category_key, policy) => {
                let host_clean = host_name.trim().to_ascii_lowercase();
                if !host_clean.is_empty() {
                    self.services.update_config(|c| {
                        if let Some(existing) = c.per_site_overrides.iter_mut().find(|r| {
                            r.host.eq_ignore_ascii_case(&host_clean) && r.category == category_key
                        }) {
                            existing.policy = policy.clone();
                        } else {
                            c.per_site_overrides.push(SiteRuleEntry {
                                host: host_clean.clone(),
                                category: category_key.clone(),
                                policy: policy.clone(),
                            });
                        }
                    });
                    self.status_message =
                        Some(format!("Set {category_key} for {host_clean} to {policy}."));
                }
            }
            SettingsMessage::OpenDataFolder => {
                let _ = std::process::Command::new("explorer.exe")
                    .arg(&self.services.user_data_dir)
                    .spawn();
            }
            SettingsMessage::ShowHelp => {
                self.show_help_overlay = !self.show_help_overlay;
                let tip = match self.active_pane {
                    SettingsPane::General => {
                        "General: configure startup pages, downloads, theme, and Liquid Glass."
                    }
                    SettingsPane::Tabs => {
                        "Tabs: pick Separate, Compact, or Vertical Tabs and customize your toolbar."
                    }
                    SettingsPane::AutoFill => {
                        "AutoFill: manage offline encrypted payment cards and local email aliases."
                    }
                    SettingsPane::Passwords => {
                        "Passwords: Argon2id + AES-256-GCM vault with Windows Hello and passkeys."
                    }
                    SettingsPane::Search => {
                        "Search: select your default search engine and Smart Search suggestions."
                    }
                    SettingsPane::Security => {
                        "Security: enable HTTPS-Only, DoH, anti-fingerprinting, or a custom proxy."
                    }
                    SettingsPane::Privacy => {
                        "Privacy: control EasyList tracker blocking, cookies, and website data."
                    }
                    SettingsPane::Websites => {
                        "Websites: pick a category on the left to set default site permissions."
                    }
                    SettingsPane::Profiles => {
                        "Profiles: isolate cookies, history, and storage per browsing profile."
                    }
                    SettingsPane::Extensions => {
                        "Extensions: select an extension on the left to toggle or uninstall it."
                    }
                    SettingsPane::Advanced => {
                        "Advanced: full URLs, minimum font size, and Chromium Web Inspector."
                    }
                };
                self.status_message = Some(tip.to_owned());
            }
            SettingsMessage::CloseWindow => {
                if !self.hello_busy {
                    if let Ok(mut ctrl) = self.services.settings_control.lock() {
                        ctrl.visible = false;
                        ctrl.version = ctrl.version.wrapping_add(1);
                        self.observed_ctrl_version = ctrl.version;
                    }
                    let cfg = self.services.snapshot_config();
                    if cfg.reduce_motion || self.native_window.is_none() {
                        self.is_visible = false;
                        self.closing_started = None;
                        let target = self
                            .native_window
                            .or_else(|| host::find_window_by_title("Navi Settings"));
                        if let Some(win) = target {
                            self.restore_main_window_focus();
                            host::disable_window_transitions(win);
                            host::hide_floating_popup_window(win);
                        }
                    } else {
                        self.open_anim_started = None;
                        self.closing_started = Some(std::time::Instant::now());
                        schedule_settings_cfg_tick(context, 12);
                    }
                }
            }
        }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        self.services
            .settings_window_open
            .store(false, Ordering::Relaxed);
        if let Some(hwnd) = self.native_window.take() {
            host::release_window(hwnd);
        }
    }
}

impl SettingsWindow {
    fn bind_main_window_owner(&self, win: NativeWindow) {
        let main_raw = self.services.main_window_hwnd();
        if main_raw != 0 {
            // SAFETY: main browser HWND stored by active `ChronosNaviApp`.
            let owner = unsafe { NativeWindow::from_raw(main_raw as *mut _) };
            host::set_window_owner(win, owner);
        }
    }

    fn restore_main_window_focus(&self) {
        let main_raw = self.services.main_window_hwnd();
        if main_raw != 0 {
            // SAFETY: main browser HWND stored by active `ChronosNaviApp`.
            let owner = unsafe { NativeWindow::from_raw(main_raw as *mut _) };
            host::restore_focus_to_window(owner);
        }
    }

    fn render_general(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let engines: Vec<&str> = SearchEngine::ALL.iter().map(|e| e.display_name()).collect();
        let startups: Vec<&str> = StartupBehavior::ALL
            .iter()
            .map(|s| s.display_name())
            .collect();
        let new_pages: Vec<&str> = NewPageBehavior::ALL
            .iter()
            .map(|p| p.display_name())
            .collect();

        let history_opts: Vec<&str> = HistoryRetention::ALL
            .iter()
            .map(|h| h.display_name())
            .collect();
        let fav_folder_opts = vec!["Favorites", "Bookmarks", "Reading List"];

        let startup_card = setting_card(vec![
            section_title("Startup & New Pages"),
            combo_setting(
                "Chronos Navi opens with:",
                startups,
                cfg.startup_behavior.to_index(),
                context.callback(SettingsMessage::SetStartupBehavior),
            ),
            combo_setting(
                "New windows open with:",
                new_pages.clone(),
                cfg.new_window_opens_with.to_index(),
                context.callback(SettingsMessage::SetNewWindowBehavior),
            ),
            combo_setting(
                "New tabs open with:",
                new_pages,
                cfg.new_tab_opens_with.to_index(),
                context.callback(SettingsMessage::SetNewTabBehavior),
            ),
            combo_setting(
                "Default search engine:",
                engines,
                cfg.search_engine.to_index(),
                context.callback(SettingsMessage::SetSearchEngine),
            ),
            combo_setting(
                "Remove history items:",
                history_opts,
                cfg.history_retention.to_index(),
                context.callback(SettingsMessage::SetHistoryRetention),
            ),
            combo_setting(
                "Start Page Favorites:",
                fav_folder_opts,
                cfg.start_page_favorites_folder.index(),
                context.callback(SettingsMessage::SetStartPageFavoritesFolder),
            ),
        ]);

        let home_card = setting_card(vec![
            section_title("Homepage"),
            Grid::new()
                .columns([
                    GridLength::Pixel(230.0),
                    GridLength::Star(1.0),
                    GridLength::Auto,
                    GridLength::Auto,
                ])
                .column_spacing(10.0)
                .children((
                    TextBlock::new()
                        .text("Homepage:")
                        .font_size(12.0)
                        .foreground(Brush::from(primary_text_color()))
                        .horizontal_alignment(HorizontalAlignment::Right)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0),
                    TextBox::new()
                        .text(self.home_draft.clone())
                        .placeholder_text(START_PAGE_TOKEN)
                        .on_text_changed(context.callback(SettingsMessage::HomeUrlDraft))
                        .grid_column(1),
                    Button::new()
                        .height(32.0)
                        .grid_column(2)
                        .on_click(context.message(SettingsMessage::ApplyHomeUrl))
                        .content(TextBlock::new().text("Apply").font_size(12.0)),
                    Button::new()
                        .height(32.0)
                        .grid_column(3)
                        .on_click(context.message(SettingsMessage::SetHomeToCurrentPage))
                        .content(TextBlock::new().text("Set to Current Page").font_size(12.0)),
                ))
                .into(),
            Grid::new()
                .columns([GridLength::Pixel(230.0), GridLength::Auto])
                .column_spacing(10.0)
                .children((
                    Border::new().grid_column(0),
                    Button::new()
                        .height(28.0)
                        .grid_column(1)
                        .style(ButtonStyle::Subtle)
                        .on_click(context.message(SettingsMessage::ResetHomeUrl))
                        .content(
                            TextBlock::new()
                                .text("Reset to Chronos Navi Start Page")
                                .font_size(11.5)
                                .foreground(Brush::from(accent_info_color())),
                        ),
                ))
                .into(),
        ]);

        let dl_bg = if settings_is_light() {
            Color::rgb(0xF5, 0xF5, 0xF7)
        } else {
            Color::argb(0x14, 0xFF, 0xFF, 0xFF)
        };
        let downloads_card = setting_card(vec![
            section_title("Downloads"),
            Grid::new()
                .columns([GridLength::Pixel(230.0), GridLength::Star(1.0)])
                .column_spacing(12.0)
                .children((
                    TextBlock::new()
                        .text("File download location:")
                        .font_size(12.0)
                        .foreground(Brush::from(primary_text_color()))
                        .horizontal_alignment(HorizontalAlignment::Right)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0),
                    Border::new()
                        .corner_radius(CornerRadius::uniform(8.0))
                        .background(Brush::from(dl_bg))
                        .padding(Thickness::new(10.0, 6.0, 10.0, 6.0))
                        .grid_column(1)
                        .content(
                            TextBlock::new()
                                .text(cfg.download_dir.clone())
                                .font_size(11.5)
                                .foreground(Brush::from(secondary_text_color())),
                        ),
                ))
                .into(),
            toggle_setting(
                "Ask for each download:",
                cfg.ask_for_each_download,
                context.message(SettingsMessage::ToggleAskForEachDownload(
                    !cfg.ask_for_each_download,
                )),
            ),
            combo_setting(
                "Remove download list items:",
                DownloadListRetention::ALL
                    .iter()
                    .map(|d| d.display_name())
                    .collect(),
                cfg.download_list_retention.to_index(),
                context.callback(SettingsMessage::SetDownloadListRetention),
            ),
            toggle_setting(
                r#"Open "safe" files after downloading:"#,
                cfg.open_safe_downloads,
                context.message(SettingsMessage::ToggleOpenSafeDownloads(
                    !cfg.open_safe_downloads,
                )),
            ),
        ]);

        let pct = (cfg.glass_tint.clamp(0.0, 1.0) * 100.0).round() as u32;
        let preview_stage = render_liquid_glass_preview_stage(
            cfg.glass_tint,
            cfg.theme.is_light(),
            cfg.reduce_transparency,
            cfg.tint_window_chrome,
        );
        let badge_label = if cfg.reduce_transparency {
            "Opaque (Reduce Transparency)".to_owned()
        } else {
            format!("{pct}% Tinted")
        };
        let slider_opacity = if cfg.reduce_transparency { 0.45 } else { 1.0 };
        let active_pct = if cfg.reduce_transparency {
            100.0
        } else {
            (pct as f64).clamp(0.0, 100.0)
        };
        let fill_star = active_pct.max(0.5);
        let rest_star = (100.0 - active_pct).max(0.5);
        let track_bg = if cfg.theme.is_light() {
            Color::argb(0x26, 0x00, 0x00, 0x00)
        } else {
            Color::argb(0x38, 0xFF, 0xFF, 0xFF)
        };
        let thumb_border = if cfg.theme.is_light() {
            Color::argb(0x28, 0x00, 0x00, 0x00)
        } else {
            Color::argb(0x44, 0x00, 0x00, 0x00)
        };
        let track_visual = Border::new()
            .height(6.0)
            .corner_radius(CornerRadius::uniform(3.0))
            .background(Brush::from(track_bg))
            .vertical_alignment(VerticalAlignment::Center)
            .margin(Thickness::new(9.0, 0.0, 9.0, 0.0))
            .content(
                Grid::new()
                    .columns([GridLength::Star(fill_star), GridLength::Star(rest_star)])
                    .children((
                        Border::new()
                            .height(6.0)
                            .corner_radius(CornerRadius::uniform(3.0))
                            .background(Brush::from(Color::rgb(0x00, 0x7A, 0xFF)))
                            .grid_column(0),
                        View::empty(),
                    )),
            );
        let thumb_visual = Grid::new()
            .columns([
                GridLength::Star(fill_star),
                GridLength::Auto,
                GridLength::Star(rest_star),
            ])
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                View::empty(),
                Border::new()
                    .width(18.0)
                    .height(18.0)
                    .corner_radius(CornerRadius::uniform(9.0))
                    .background(Brush::from(Color::rgb(0xFF, 0xFF, 0xFF)))
                    .border_thickness(Thickness::uniform(1.0))
                    .border_brush(Brush::from(thumb_border))
                    .grid_column(1),
                View::empty(),
            ));
        let step_overrides = ResourceOverrides::new()
            .set(
                "ButtonPadding",
                ResourceValue::Thickness(Thickness::uniform(0.0)),
            )
            .set("ButtonBackground", Color::argb(0x00, 0x00, 0x00, 0x00))
            .set(
                "ButtonBackgroundPointerOver",
                Color::argb(0x0C, 0x00, 0x7A, 0xFF),
            )
            .set(
                "ButtonBackgroundPressed",
                Color::argb(0x18, 0x00, 0x7A, 0xFF),
            )
            .set("ButtonBorderBrush", Color::argb(0x00, 0x00, 0x00, 0x00));
        let mut step_buttons: Vec<(Key, View)> = Vec::with_capacity(11);
        for step in 0..=10u32 {
            let val = (step * 10) as f64;
            step_buttons.push((
                Key::from(format!("glass-step-{step}")),
                Button::new()
                    .min_width(0.0)
                    .min_height(0.0)
                    .height(26.0)
                    .horizontal_alignment(HorizontalAlignment::Stretch)
                    .is_enabled(!cfg.reduce_transparency)
                    .style(ButtonStyle::Subtle)
                    .resource_overrides(step_overrides.clone())
                    .grid_column(step as i32)
                    .on_click(context.message(SettingsMessage::SetGlassTintSlider(val)))
                    .content(View::empty()),
            ));
        }
        let step_hit_grid = Grid::new()
            .columns([
                GridLength::Star(1.0),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
            ])
            .keyed_children(step_buttons);
        let custom_apple_slider =
            Grid::new()
                .height(26.0)
                .children((track_visual, thumb_visual, step_hit_grid));
        let tick_label_btn = |label: &'static str,
                              align: HorizontalAlignment,
                              col: i32,
                              val: f64,
                              enabled: bool,
                              on_click: windows_reactor::Callback<()>|
         -> View {
            let _ = val;
            Grid::new()
                .height(24.0)
                .grid_column(col)
                .children((
                    TextBlock::new()
                        .text(label)
                        .font_size(11.0)
                        .foreground(Brush::from(secondary_text_color()))
                        .horizontal_alignment(align)
                        .vertical_alignment(VerticalAlignment::Center),
                    Button::new()
                        .min_width(0.0)
                        .min_height(0.0)
                        .height(24.0)
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .is_enabled(enabled)
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(zero_padding_overrides())
                        .on_click(on_click)
                        .content(View::empty()),
                ))
                .into()
        };
        let glass_slider_row: View = StackPanel::new()
            .spacing(4.0)
            .margin(Thickness::new(0.0, 0.0, 0.0, 6.0))
            .opacity(slider_opacity)
            .children((
                custom_apple_slider,
                Grid::new()
                    .margin(Thickness::new(0.0, 2.0, 0.0, 2.0))
                    .columns([
                        GridLength::Star(1.0),
                        GridLength::Star(1.0),
                        GridLength::Star(1.0),
                    ])
                    .children((
                        tick_label_btn(
                            "Clear (0%)",
                            HorizontalAlignment::Left,
                            0,
                            0.0,
                            !cfg.reduce_transparency,
                            context.message(SettingsMessage::SetGlassTint(0.0)),
                        ),
                        tick_label_btn(
                            "Medium (50%)",
                            HorizontalAlignment::Center,
                            1,
                            0.50,
                            !cfg.reduce_transparency,
                            context.message(SettingsMessage::SetGlassTint(0.50)),
                        ),
                        tick_label_btn(
                            "Tinted (100%)",
                            HorizontalAlignment::Right,
                            2,
                            1.0,
                            !cfg.reduce_transparency,
                            context.message(SettingsMessage::SetGlassTint(1.0)),
                        ),
                    )),
            ))
            .into();

        let appearance_card = setting_card(vec![
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto])
                .children((
                    TextBlock::new()
                        .text("Appearance & Liquid Glass")
                        .font_size(13.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(Brush::from(primary_text_color()))
                        .grid_column(0),
                    TextBlock::new()
                        .text(badge_label)
                        .font_size(12.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(Brush::from(accent_info_color()))
                        .grid_column(1),
                ))
                .into(),
            preview_stage,
            StackPanel::new()
                .orientation(Orientation::Horizontal)
                .spacing(16.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .children((
                    theme_thumbnail_tile(
                        "Auto",
                        0,
                        cfg.theme == ThemePreference::System,
                        context.message(SettingsMessage::SetTheme(ThemePreference::System)),
                    ),
                    theme_thumbnail_tile(
                        "Light",
                        1,
                        cfg.theme == ThemePreference::Light,
                        context.message(SettingsMessage::SetTheme(ThemePreference::Light)),
                    ),
                    theme_thumbnail_tile(
                        "Dark",
                        2,
                        cfg.theme == ThemePreference::Dark,
                        context.message(SettingsMessage::SetTheme(ThemePreference::Dark)),
                    ),
                ))
                .into(),
            glass_slider_row,
            toggle_setting(
                "Reduce Transparency:",
                cfg.reduce_transparency,
                context.message(SettingsMessage::ToggleReduceTransparency(
                    !cfg.reduce_transparency,
                )),
            ),
            toggle_setting(
                "Tint Window Chrome with Site/Wallpaper Color:",
                cfg.tint_window_chrome,
                context.message(SettingsMessage::ToggleTintWindowChrome(
                    !cfg.tint_window_chrome,
                )),
            ),
        ]);

        let lang_opts: Vec<&str> = TranslationLanguage::ALL
            .iter()
            .map(|l| l.display_name())
            .collect();
        let translation_card = setting_card(vec![
            section_title("Page Translation (Local / Custom Endpoint)"),
            Grid::new()
                .columns([
                    GridLength::Pixel(230.0),
                    GridLength::Star(1.0),
                    GridLength::Auto,
                    GridLength::Auto,
                ])
                .column_spacing(10.0)
                .children((
                    TextBlock::new()
                        .text("LibreTranslate URL:")
                        .font_size(12.0)
                        .foreground(Brush::from(primary_text_color()))
                        .horizontal_alignment(HorizontalAlignment::Right)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0),
                    TextBox::new()
                        .text(self.translation_endpoint_draft.clone())
                        .placeholder_text("http://127.0.0.1:5000")
                        .on_text_changed(
                            context.callback(SettingsMessage::TranslationEndpointDraft),
                        )
                        .grid_column(1),
                    Button::new()
                        .height(32.0)
                        .grid_column(2)
                        .on_click(context.message(SettingsMessage::ApplyTranslationEndpoint))
                        .content(TextBlock::new().text("Save").font_size(12.0)),
                    Button::new()
                        .height(32.0)
                        .grid_column(3)
                        .on_click(context.message(SettingsMessage::ResetTranslationEndpoint))
                        .content(TextBlock::new().text("Local Default").font_size(12.0)),
                ))
                .into(),
            combo_setting(
                "Target language:",
                lang_opts,
                cfg.translation_target_lang.to_index(),
                context.callback(SettingsMessage::SetTranslationLanguage),
            ),
        ]);

        stack_cards(vec![
            appearance_card,
            startup_card,
            home_card,
            downloads_card,
            translation_card,
        ])
    }

    fn render_tab_layout_card(
        &self,
        cfg: &BrowserConfigData,
        context: &mut ViewContext<Self>,
    ) -> View {
        let sep_selected = cfg.tab_bar_mode == TabBarMode::Separate;
        let cmp_selected = cfg.tab_bar_mode == TabBarMode::Compact;
        let vert_selected = cfg.tab_bar_mode == TabBarMode::Vertical;

        setting_card(vec![
            section_title("Tab layout"),
            Grid::new()
                .columns([
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                ])
                .column_spacing(14.0)
                .children((
                    tab_layout_preview_card(
                        "Separate",
                        "Tabs sit below the floating toolbar",
                        TabBarMode::Separate,
                        sep_selected,
                        context.message(SettingsMessage::SetTabBarMode(TabBarMode::Separate)),
                        0,
                    ),
                    tab_layout_preview_card(
                        "Compact",
                        "Single-row Liquid Glass strip",
                        TabBarMode::Compact,
                        cmp_selected,
                        context.message(SettingsMessage::SetTabBarMode(TabBarMode::Compact)),
                        1,
                    ),
                    tab_layout_preview_card(
                        "Vertical Tabs",
                        "Edge-to-edge sidebar rail",
                        TabBarMode::Vertical,
                        vert_selected,
                        context.message(SettingsMessage::SetTabBarMode(TabBarMode::Vertical)),
                        2,
                    ),
                ))
                .into(),
            toggle_setting(
                "Show color in tab bar:",
                cfg.show_color_in_compact_tab_bar,
                context.message(SettingsMessage::ToggleShowColorInCompact(
                    !cfg.show_color_in_compact_tab_bar,
                )),
            ),
            toggle_setting(
                "Always show website titles in tabs:",
                cfg.always_show_website_titles,
                context.message(SettingsMessage::ToggleAlwaysShowTitles(
                    !cfg.always_show_website_titles,
                )),
            ),
        ])
    }

    fn render_tabs(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let layout_card = self.render_tab_layout_card(cfg, context);
        let open_modes: Vec<&str> = TabOpenBehavior::ALL
            .iter()
            .map(|b| b.display_name())
            .collect();
        let close_modes: Vec<&str> = AutoCloseTabs::ALL
            .iter()
            .map(|c| c.display_name())
            .collect();

        let behavior_card = setting_card(vec![
            section_title("Tab Behavior & Shortcuts"),
            combo_setting(
                "Open pages in tabs instead of windows:",
                open_modes,
                cfg.tab_open_behavior.to_index(),
                context.callback(SettingsMessage::SetTabOpenBehavior),
            ),
            toggle_setting(
                "Ctrl+Click opens a link in a new tab:",
                cfg.ctrl_click_opens_new_tab,
                context.message(SettingsMessage::ToggleCtrlClickNewTab(
                    !cfg.ctrl_click_opens_new_tab,
                )),
            ),
            combo_setting(
                "Organize Tabs:",
                OrganizeTabsMode::ALL
                    .iter()
                    .map(|m| m.display_name())
                    .collect(),
                cfg.organize_tabs_mode.to_index(),
                context.callback(SettingsMessage::SetOrganizeTabsMode),
            ),
            toggle_setting(
                "Use Ctrl-1 through Ctrl-9 to switch tabs:",
                cfg.ctrl_number_switches_tabs,
                context.message(SettingsMessage::ToggleCtrlNumberSwitchesTabs(
                    !cfg.ctrl_number_switches_tabs,
                )),
            ),
            toggle_setting(
                "When a new tab or window opens, make it active:",
                cfg.activate_new_tabs,
                context.message(SettingsMessage::ToggleActivateNewTabs(
                    !cfg.activate_new_tabs,
                )),
            ),
            combo_setting(
                "Automatically close tabs:",
                close_modes,
                cfg.auto_close_tabs.to_index(),
                context.callback(SettingsMessage::SetAutoCloseTabs),
            ),
        ]);

        let toolbar_card = setting_card(vec![
            section_title("Customizable Toolbar Items"),
            toggle_setting(
                "Sidebar Toggle:",
                cfg.toolbar.is_visible(ToolbarItemId::Sidebar),
                context.message(SettingsMessage::ToggleToolbarItem(
                    ToolbarItemId::Sidebar,
                    !cfg.toolbar.is_visible(ToolbarItemId::Sidebar),
                )),
            ),
            toggle_setting(
                "Privacy Report Shield:",
                cfg.toolbar.is_visible(ToolbarItemId::PrivacyShield),
                context.message(SettingsMessage::ToggleToolbarItem(
                    ToolbarItemId::PrivacyShield,
                    !cfg.toolbar.is_visible(ToolbarItemId::PrivacyShield),
                )),
            ),
            toggle_setting(
                "Share Button:",
                cfg.toolbar.is_visible(ToolbarItemId::Share),
                context.message(SettingsMessage::ToggleToolbarItem(
                    ToolbarItemId::Share,
                    !cfg.toolbar.is_visible(ToolbarItemId::Share),
                )),
            ),
            toggle_setting(
                "Split View Button:",
                cfg.toolbar.is_visible(ToolbarItemId::SplitView),
                context.message(SettingsMessage::ToggleToolbarItem(
                    ToolbarItemId::SplitView,
                    !cfg.toolbar.is_visible(ToolbarItemId::SplitView),
                )),
            ),
            toggle_setting(
                "Reader Mode Button:",
                cfg.toolbar.is_visible(ToolbarItemId::ReaderMode),
                context.message(SettingsMessage::ToggleToolbarItem(
                    ToolbarItemId::ReaderMode,
                    !cfg.toolbar.is_visible(ToolbarItemId::ReaderMode),
                )),
            ),
            toggle_setting(
                "Picture-in-Picture Button:",
                cfg.toolbar.is_visible(ToolbarItemId::Pip),
                context.message(SettingsMessage::ToggleToolbarItem(
                    ToolbarItemId::Pip,
                    !cfg.toolbar.is_visible(ToolbarItemId::Pip),
                )),
            ),
            toggle_setting(
                "Password Vault Button:",
                cfg.toolbar.is_visible(ToolbarItemId::PasswordVault),
                context.message(SettingsMessage::ToggleToolbarItem(
                    ToolbarItemId::PasswordVault,
                    !cfg.toolbar.is_visible(ToolbarItemId::PasswordVault),
                )),
            ),
            Button::new()
                .height(30.0)
                .on_click(context.message(SettingsMessage::ResetToolbar))
                .content(
                    TextBlock::new()
                        .text("Restore Chronos Navi Defaults")
                        .font_size(12.0),
                )
                .into(),
        ]);

        let tab_sync_card = setting_card(vec![
            section_title("Local Session & Tab Group Sync (.json)"),
            TextBlock::new()
                .text("Export or import open tabs and Tab Groups as local JSON for Syncthing or OneDrive sync.")
                .font_size(11.0)
                .foreground(Brush::from(secondary_text_color()))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto])
                .column_spacing(8.0)
                .children((
                    TextBox::new()
                        .text(self.tab_sync_folder_draft.clone())
                        .placeholder_text("Local sync folder path")
                        .on_text_changed(context.callback(SettingsMessage::TabSyncFolderDraft))
                        .grid_column(0),
                    Button::new()
                        .height(32.0)
                        .grid_column(1)
                        .on_click(context.message(SettingsMessage::ApplyTabSyncFolder))
                        .content(TextBlock::new().text("Save Folder").font_size(12.0)),
                ))
                .into(),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Star(1.0)])
                .column_spacing(8.0)
                .children((
                    Button::new()
                        .height(32.0)
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .style(ButtonStyle::Accent)
                        .resource_overrides(safari_blue_accent_overrides())
                        .grid_column(0)
                        .on_click(context.message(SettingsMessage::ExportTabsSession))
                        .content(
                            TextBlock::new()
                                .text("Export Tabs & Groups (.json)")
                                .font_size(12.0),
                        ),
                    Button::new()
                        .height(32.0)
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .grid_column(1)
                        .on_click(context.message(SettingsMessage::ImportTabsSession))
                        .content(
                            TextBlock::new()
                                .text("Import Tabs & Groups (.json)")
                                .font_size(12.0),
                        ),
                ))
                .into(),
        ]);

        stack_cards(vec![
            layout_card,
            behavior_card,
            tab_sync_card,
            toolbar_card,
        ])
    }

    fn render_autofill(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let status = self.services.vault.status();
        let mut autofill_rows: Vec<View> = vec![
            section_title("AutoFill web forms"),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto])
                .column_spacing(10.0)
                .children((
                    Border::new().grid_column(0).content(toggle_setting(
                        "Using information from my contacts:",
                        cfg.autofill_contacts,
                        context.message(SettingsMessage::ToggleAutoFillContacts(
                            !cfg.autofill_contacts,
                        )),
                    )),
                    Button::new()
                        .height(28.0)
                        .grid_column(1)
                        .vertical_alignment(VerticalAlignment::Center)
                        .on_click(context.message(SettingsMessage::ToggleAutoFillContactsPanel))
                        .content(TextBlock::new().text("Edit...").font_size(12.0)),
                ))
                .into(),
            toggle_setting(
                "User names and passwords:",
                cfg.autofill_enabled,
                context.message(SettingsMessage::ToggleAutoFillEnabled(
                    !cfg.autofill_enabled,
                )),
            ),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto])
                .column_spacing(10.0)
                .children((
                    Border::new().grid_column(0).content(toggle_setting(
                        "Other forms:",
                        cfg.autofill_other_forms,
                        context.message(SettingsMessage::ToggleAutoFillOtherForms(
                            !cfg.autofill_other_forms,
                        )),
                    )),
                    Button::new()
                        .height(28.0)
                        .grid_column(1)
                        .vertical_alignment(VerticalAlignment::Center)
                        .on_click(context.message(SettingsMessage::ToggleAutoFillOtherPanel))
                        .content(TextBlock::new().text("Edit...").font_size(12.0)),
                ))
                .into(),
        ];
        if self.show_autofill_contacts_panel {
            autofill_rows.push(
                Grid::new()
                    .columns([
                        GridLength::Star(1.0),
                        GridLength::Star(1.0),
                        GridLength::Star(0.8),
                        GridLength::Auto,
                    ])
                    .column_spacing(8.0)
                    .children((
                        TextBox::new()
                            .text(self.contact_name_draft.clone())
                            .placeholder_text("Full Name")
                            .on_text_changed(context.callback(SettingsMessage::ContactNameDraft))
                            .grid_column(0),
                        TextBox::new()
                            .text(self.contact_email_draft.clone())
                            .placeholder_text("Email")
                            .on_text_changed(context.callback(SettingsMessage::ContactEmailDraft))
                            .grid_column(1),
                        TextBox::new()
                            .text(self.contact_phone_draft.clone())
                            .placeholder_text("Phone")
                            .on_text_changed(context.callback(SettingsMessage::ContactPhoneDraft))
                            .grid_column(2),
                        Button::new()
                            .height(32.0)
                            .grid_column(3)
                            .on_click(context.message(SettingsMessage::SaveAutofillContact))
                            .content(TextBlock::new().text("Add").font_size(12.0)),
                    ))
                    .into(),
            );
            for (idx, c) in cfg.saved_contacts.iter().enumerate() {
                autofill_rows.push(
                    Grid::new()
                        .columns([GridLength::Star(1.0), GridLength::Auto])
                        .children((
                            TextBlock::new()
                                .text(format!("{} · {} · {}", c.name, c.email, c.phone))
                                .font_size(11.5)
                                .foreground(Brush::from(secondary_text_color()))
                                .vertical_alignment(VerticalAlignment::Center)
                                .grid_column(0),
                            Button::new()
                                .height(26.0)
                                .style(ButtonStyle::Subtle)
                                .grid_column(1)
                                .on_click(
                                    context.message(SettingsMessage::DeleteAutofillContact(idx)),
                                )
                                .content(TextBlock::new().text("Remove").font_size(11.0)),
                        ))
                        .into(),
                );
            }
        }
        if self.show_autofill_other_panel {
            autofill_rows.push(
                Grid::new()
                    .columns([
                        GridLength::Star(1.0),
                        GridLength::Star(1.0),
                        GridLength::Auto,
                    ])
                    .column_spacing(8.0)
                    .children((
                        TextBox::new()
                            .text(self.other_form_key_draft.clone())
                            .placeholder_text("Field name (e.g. Company)")
                            .on_text_changed(context.callback(SettingsMessage::OtherFormKeyDraft))
                            .grid_column(0),
                        TextBox::new()
                            .text(self.other_form_val_draft.clone())
                            .placeholder_text("Saved value")
                            .on_text_changed(context.callback(SettingsMessage::OtherFormValDraft))
                            .grid_column(1),
                        Button::new()
                            .height(32.0)
                            .grid_column(2)
                            .on_click(context.message(SettingsMessage::SaveOtherFormEntry))
                            .content(TextBlock::new().text("Add").font_size(12.0)),
                    ))
                    .into(),
            );
            for (idx, (k, v)) in cfg.saved_other_forms.iter().enumerate() {
                autofill_rows.push(
                    Grid::new()
                        .columns([GridLength::Star(1.0), GridLength::Auto])
                        .children((
                            TextBlock::new()
                                .text(format!("{k}: {v}"))
                                .font_size(11.5)
                                .foreground(Brush::from(secondary_text_color()))
                                .vertical_alignment(VerticalAlignment::Center)
                                .grid_column(0),
                            Button::new()
                                .height(26.0)
                                .style(ButtonStyle::Subtle)
                                .grid_column(1)
                                .on_click(
                                    context.message(SettingsMessage::DeleteOtherFormEntry(idx)),
                                )
                                .content(TextBlock::new().text("Remove").font_size(11.0)),
                        ))
                        .into(),
                );
            }
        }
        let mut cards: Vec<View> = vec![setting_card(autofill_rows)];

        match status {
            VaultStatus::Uninitialized | VaultStatus::Locked { .. } => {
                cards.push(setting_card(vec![
                    section_title("Credit Cards & Hide My Email Aliases"),
                    TextBlock::new()
                        .text("Unlock your encrypted Password Vault in the Passwords tab to view or edit stored payment cards and local email aliases.")
                        .font_size(12.0)
                        .foreground(Brush::from(secondary_text_color()))
                        .text_wrapping(TextWrapping::Wrap)
                        .into(),
                    Button::new()
                        .height(30.0)
                        .style(ButtonStyle::Accent)
                        .resource_overrides(safari_blue_accent_overrides())
                        .on_click(context.message(SettingsMessage::SelectPane(
                            SettingsPane::Passwords,
                        )))
                        .content(
                            TextBlock::new()
                                .text("Open Passwords Vault")
                                .font_size(12.0),
                        )
                        .into(),
                ]));
            }
            VaultStatus::Unlocked { .. } => {
                let row_bg = if settings_is_light() {
                    Color::rgb(0xF5, 0xF5, 0xF7)
                } else {
                    Color::argb(0x10, 0xFF, 0xFF, 0xFF)
                };
                let payment_cards = self.services.vault.list_payment_cards().unwrap_or_default();
                let mut card_rows: Vec<View> = vec![
                    section_title("Credit Cards (Offline Encrypted AutoFill)"),
                    Grid::new()
                        .columns([GridLength::Star(1.0), GridLength::Star(1.0)])
                        .column_spacing(8.0)
                        .children((
                            TextBox::new()
                                .text(self.card_label_draft.clone())
                                .placeholder_text("Card nickname (e.g. Personal Visa)")
                                .on_text_changed(context.callback(SettingsMessage::CardLabelDraft))
                                .grid_column(0),
                            TextBox::new()
                                .text(self.card_holder_draft.clone())
                                .placeholder_text("Cardholder name")
                                .on_text_changed(context.callback(SettingsMessage::CardHolderDraft))
                                .grid_column(1),
                        ))
                        .into(),
                    Grid::new()
                        .columns([
                            GridLength::Star(2.0),
                            GridLength::Star(0.7),
                            GridLength::Star(0.7),
                            GridLength::Star(0.8),
                            GridLength::Auto,
                        ])
                        .column_spacing(6.0)
                        .children((
                            TextBox::new()
                                .text(self.card_number_draft.clone())
                                .placeholder_text("Card number")
                                .on_text_changed(context.callback(SettingsMessage::CardNumberDraft))
                                .grid_column(0),
                            TextBox::new()
                                .text(self.card_exp_month_draft.clone())
                                .placeholder_text("MM")
                                .on_text_changed(
                                    context.callback(SettingsMessage::CardExpMonthDraft),
                                )
                                .grid_column(1),
                            TextBox::new()
                                .text(self.card_exp_year_draft.clone())
                                .placeholder_text("YY")
                                .on_text_changed(
                                    context.callback(SettingsMessage::CardExpYearDraft),
                                )
                                .grid_column(2),
                            PasswordBox::new()
                                .password(self.card_cvc_draft.clone())
                                .placeholder_text("CVC")
                                .password_reveal_mode(PasswordRevealMode::Peek)
                                .on_password_changed(
                                    context.callback(SettingsMessage::CardCvcDraft),
                                )
                                .grid_column(3),
                            Button::new()
                                .height(32.0)
                                .style(ButtonStyle::Accent)
                                .resource_overrides(safari_blue_accent_overrides())
                                .grid_column(4)
                                .on_click(context.message(SettingsMessage::SavePaymentCard))
                                .content(TextBlock::new().text("Save Card").font_size(12.0)),
                        ))
                        .into(),
                ];
                if payment_cards.is_empty() {
                    card_rows.push(
                        TextBlock::new()
                            .text("No local payment cards stored yet.")
                            .font_size(11.5)
                            .foreground(Brush::from(secondary_text_color()))
                            .into(),
                    );
                } else {
                    for card in payment_cards {
                        let masked = card.masked_number();
                        let copy_num = card.number.clone();
                        let del_id = card.id.clone();
                        card_rows.push(
                            Border::new()
                                .corner_radius(CornerRadius::uniform(8.0))
                                .background(Brush::from(row_bg))
                                .padding(Thickness::new(12.0, 8.0, 12.0, 8.0))
                                .content(
                                    Grid::new()
                                        .columns([
                                            GridLength::Star(1.0),
                                            GridLength::Auto,
                                            GridLength::Auto,
                                        ])
                                        .column_spacing(6.0)
                                        .children((
                                            StackPanel::new().grid_column(0).children((
                                                TextBlock::new()
                                                    .text(format!("{}  ·  {masked}", card.label))
                                                    .font_size(12.0)
                                                    .font_weight(FontWeight::SEMI_BOLD)
                                                    .foreground(Brush::from(primary_text_color())),
                                                TextBlock::new()
                                                    .text(format!(
                                                        "{}  ·  Exp {}/{}",
                                                        card.cardholder,
                                                        card.exp_month,
                                                        card.exp_year
                                                    ))
                                                    .font_size(11.0)
                                                    .foreground(
                                                        Brush::from(secondary_text_color()),
                                                    ),
                                            )),
                                            Button::new()
                                                .height(26.0)
                                                .grid_column(1)
                                                .on_click(context.message(
                                                    SettingsMessage::CopyCardNumber(copy_num),
                                                ))
                                                .content(
                                                    TextBlock::new().text("Copy").font_size(11.0),
                                                ),
                                            Button::new()
                                                .height(26.0)
                                                .grid_column(2)
                                                .on_click(context.message(
                                                    SettingsMessage::DeletePaymentCard(del_id),
                                                ))
                                                .content(
                                                    TextBlock::new().text("Delete").font_size(11.0),
                                                ),
                                        )),
                                )
                                .into(),
                        );
                    }
                }
                cards.push(setting_card(card_rows));

                let aliases = self.services.vault.list_email_aliases().unwrap_or_default();
                let mut alias_rows: Vec<View> = vec![
                    section_title("Hide My Email — Local Alias Generator"),
                    TextBlock::new()
                        .text("Generates and tracks unique +alias labels locally inside your encrypted vault.")
                        .font_size(11.0)
                        .foreground(Brush::from(secondary_text_color()))
                        .text_wrapping(TextWrapping::Wrap)
                        .into(),
                    Grid::new()
                        .columns([
                            GridLength::Star(1.2),
                            GridLength::Star(1.0),
                            GridLength::Auto,
                        ])
                        .column_spacing(8.0)
                        .children((
                            TextBox::new()
                                .text(self.alias_base_draft.clone())
                                .placeholder_text("Base email (e.g. you@example.com)")
                                .on_text_changed(context.callback(SettingsMessage::AliasBaseDraft))
                                .grid_column(0),
                            TextBox::new()
                                .text(self.alias_site_draft.clone())
                                .placeholder_text("Site / label (e.g. newsletter)")
                                .on_text_changed(context.callback(SettingsMessage::AliasSiteDraft))
                                .grid_column(1),
                            Button::new()
                                .height(32.0)
                                .style(ButtonStyle::Accent)
                                .resource_overrides(safari_blue_accent_overrides())
                                .grid_column(2)
                                .on_click(context.message(SettingsMessage::GenerateEmailAlias))
                                .content(
                                    TextBlock::new().text("Generate & Copy").font_size(12.0),
                                ),
                        ))
                        .into(),
                ];
                if aliases.is_empty() {
                    alias_rows.push(
                        TextBlock::new()
                            .text("No local email aliases generated yet.")
                            .font_size(11.5)
                            .foreground(Brush::from(secondary_text_color()))
                            .into(),
                    );
                } else {
                    for alias in aliases {
                        let copy_addr = alias.alias.clone();
                        let toggle_id = alias.id.clone();
                        let del_id = alias.id.clone();
                        let status_tag = if alias.active { "Active" } else { "Paused" };
                        alias_rows.push(
                            Border::new()
                                .corner_radius(CornerRadius::uniform(8.0))
                                .background(Brush::from(row_bg))
                                .padding(Thickness::new(12.0, 8.0, 12.0, 8.0))
                                .content(
                                    Grid::new()
                                        .columns([
                                            GridLength::Star(1.0),
                                            GridLength::Auto,
                                            GridLength::Auto,
                                            GridLength::Auto,
                                        ])
                                        .column_spacing(6.0)
                                        .children((
                                            StackPanel::new().grid_column(0).children((
                                                TextBlock::new()
                                                    .text(alias.alias)
                                                    .font_size(12.0)
                                                    .font_weight(FontWeight::SEMI_BOLD)
                                                    .foreground(Brush::from(primary_text_color())),
                                                TextBlock::new()
                                                    .text(format!(
                                                        "{}  ·  {status_tag}",
                                                        alias.site
                                                    ))
                                                    .font_size(11.0)
                                                    .foreground(
                                                        Brush::from(secondary_text_color()),
                                                    ),
                                            )),
                                            Button::new()
                                                .height(26.0)
                                                .grid_column(1)
                                                .on_click(
                                                    context.message(SettingsMessage::CopyAlias(
                                                        copy_addr,
                                                    )),
                                                )
                                                .content(
                                                    TextBlock::new().text("Copy").font_size(11.0),
                                                ),
                                            Border::new()
                                                .vertical_alignment(VerticalAlignment::Center)
                                                .grid_column(2)
                                                .content(safari_pill_switch(
                                                    alias.active,
                                                    context.message(
                                                        SettingsMessage::ToggleAliasActive(
                                                            toggle_id,
                                                            !alias.active,
                                                        ),
                                                    ),
                                                )),
                                            Button::new()
                                                .height(26.0)
                                                .grid_column(3)
                                                .on_click(context.message(
                                                    SettingsMessage::DeleteEmailAlias(del_id),
                                                ))
                                                .content(
                                                    TextBlock::new().text("Delete").font_size(11.0),
                                                ),
                                        )),
                                )
                                .into(),
                        );
                    }
                }
                cards.push(setting_card(alias_rows));
            }
        }

        stack_cards(cards)
    }

    fn render_passwords(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let status = self.services.vault.status();
        let mut cards: Vec<View> = vec![setting_card(vec![
            section_title("Password Options"),
            toggle_setting(
                "AutoFill Passwords:",
                cfg.autofill_enabled,
                context.message(SettingsMessage::ToggleAutoFillEnabled(
                    !cfg.autofill_enabled,
                )),
            ),
            toggle_setting(
                "Suggest Strong Passwords:",
                cfg.autofill_suggest_strong_passwords,
                context.message(SettingsMessage::ToggleAutoFillSuggestStrong(
                    !cfg.autofill_suggest_strong_passwords,
                )),
            ),
        ])];
        let row_bg = if settings_is_light() {
            Color::rgb(0xF5, 0xF5, 0xF7)
        } else {
            Color::argb(0x10, 0xFF, 0xFF, 0xFF)
        };

        match status {
            VaultStatus::Uninitialized => {
                cards.push(setting_card(vec![
                    section_title("Encrypted Password Vault — Not Initialized"),
                    TextBlock::new()
                        .text("Protected locally with Argon2id key derivation + AES-256-GCM.")
                        .font_size(12.0)
                        .foreground(Brush::from(secondary_text_color()))
                        .text_wrapping(TextWrapping::Wrap)
                        .into(),
                    PasswordBox::new()
                        .password(self.master_password_draft.clone())
                        .placeholder_text("Create Master Password")
                        .password_reveal_mode(PasswordRevealMode::Peek)
                        .on_password_changed(context.callback(SettingsMessage::MasterPasswordDraft))
                        .into(),
                    toggle_setting(
                        "Windows Hello Quick Unlock:",
                        self.setup_hello_toggle,
                        context
                            .message(SettingsMessage::ToggleSetupHello(!self.setup_hello_toggle)),
                    ),
                    Button::new()
                        .height(32.0)
                        .style(ButtonStyle::Accent)
                        .resource_overrides(safari_blue_accent_overrides())
                        .on_click(context.message(SettingsMessage::SetupVault))
                        .content(TextBlock::new().text("Initialize Vault").font_size(12.0))
                        .into(),
                ]));
            }
            VaultStatus::Locked {
                hello_enrolled,
                hello_available,
            } => {
                let mut rows = vec![
                    section_title("Encrypted Password Vault — Locked"),
                    PasswordBox::new()
                        .password(self.master_password_draft.clone())
                        .placeholder_text("Enter Master Password")
                        .password_reveal_mode(PasswordRevealMode::Peek)
                        .on_password_changed(context.callback(SettingsMessage::MasterPasswordDraft))
                        .into(),
                    Button::new()
                        .height(32.0)
                        .style(ButtonStyle::Accent)
                        .resource_overrides(safari_blue_accent_overrides())
                        .on_click(context.message(SettingsMessage::UnlockWithPassword))
                        .content(TextBlock::new().text("Unlock Vault").font_size(12.0))
                        .into(),
                ];
                if hello_enrolled && hello_available {
                    rows.push(
                        Button::new()
                            .height(32.0)
                            .on_click(context.message(SettingsMessage::UnlockWithHello))
                            .content(
                                TextBlock::new()
                                    .text("Unlock with Windows Hello Biometrics / PIN")
                                    .font_size(12.0),
                            )
                            .into(),
                    );
                }
                cards.push(setting_card(rows));
            }
            VaultStatus::Unlocked {
                entry_count,
                hello_enrolled,
                hello_available,
            } => {
                cards.push(setting_card(vec![
                    Grid::new()
                        .columns([GridLength::Star(1.0), GridLength::Auto])
                        .children((
                            TextBlock::new()
                                .text(format!(
                                    "Encrypted Password Vault — Unlocked ({entry_count} saved)"
                                ))
                                .font_size(13.0)
                                .font_weight(FontWeight::SEMI_BOLD)
                                .foreground(Brush::from(primary_text_color()))
                                .grid_column(0),
                            Button::new()
                                .height(28.0)
                                .grid_column(1)
                                .on_click(context.message(SettingsMessage::LockVault))
                                .content(TextBlock::new().text("Lock Vault").font_size(12.0)),
                        ))
                        .into(),
                    toggle_setting(
                        if hello_available {
                            "Windows Hello Quick Unlock:"
                        } else {
                            "Windows Hello (Not configured):"
                        },
                        hello_enrolled,
                        context.message(SettingsMessage::ToggleHelloEnabled(!hello_enrolled)),
                    ),
                ]));

                cards.push(setting_card(vec![
                    section_title("Add Password"),
                    TextBox::new()
                        .text(self.new_origin_draft.clone())
                        .placeholder_text("Website (e.g. github.com)")
                        .on_text_changed(context.callback(SettingsMessage::NewOriginDraft))
                        .into(),
                    TextBox::new()
                        .text(self.new_user_draft.clone())
                        .placeholder_text("Username or Email")
                        .on_text_changed(context.callback(SettingsMessage::NewUserDraft))
                        .into(),
                    PasswordBox::new()
                        .password(self.new_pass_draft.clone())
                        .placeholder_text("Password")
                        .password_reveal_mode(PasswordRevealMode::Peek)
                        .on_password_changed(context.callback(SettingsMessage::NewPassDraft))
                        .into(),
                    StackPanel::new()
                        .orientation(Orientation::Horizontal)
                        .spacing(8.0)
                        .children((
                            Button::new()
                                .height(30.0)
                                .style(ButtonStyle::Accent)
                                .resource_overrides(safari_blue_accent_overrides())
                                .on_click(context.message(SettingsMessage::SaveCredential))
                                .content(TextBlock::new().text("Save Credential").font_size(12.0)),
                            Button::new()
                                .height(30.0)
                                .on_click(context.message(SettingsMessage::GenerateStrongPassword))
                                .content(
                                    TextBlock::new()
                                        .text("Generate Strong Password")
                                        .font_size(12.0),
                                ),
                        ))
                        .into(),
                ]));

                cards.push(setting_card(vec![
                    TextBox::new()
                        .text(self.password_search_draft.clone())
                        .placeholder_text("Search saved passwords by website or username...")
                        .on_text_changed(context.callback(SettingsMessage::PasswordSearchDraft))
                        .into(),
                ]));

                let search_q = self.password_search_draft.trim().to_ascii_lowercase();
                let entries = self.services.vault.list_entries().unwrap_or_default();
                let entry_views: Vec<View> = entries
                    .into_iter()
                    .filter(|c| {
                        search_q.is_empty()
                            || c.origin.to_ascii_lowercase().contains(&search_q)
                            || c.username.to_ascii_lowercase().contains(&search_q)
                    })
                    .map(|cred| self.render_credential_row(cred, context))
                    .collect();
                let mut list_rows = vec![section_title("Saved Passwords")];
                if entry_views.is_empty() {
                    list_rows.push(
                        TextBlock::new()
                            .text("No passwords saved yet.")
                            .font_size(12.0)
                            .foreground(Brush::from(secondary_text_color()))
                            .into(),
                    );
                } else {
                    list_rows.extend(entry_views);
                }
                cards.push(setting_card(list_rows));

                let passkeys = self.services.vault.list_passkeys().unwrap_or_default();
                let mut pk_rows: Vec<View> = vec![
                    section_title("WebAuthn & Windows Hello Passkeys"),
                    Grid::new()
                        .columns([
                            GridLength::Star(1.0),
                            GridLength::Star(1.0),
                            GridLength::Auto,
                        ])
                        .column_spacing(8.0)
                        .children((
                            TextBox::new()
                                .text(self.passkey_rp_draft.clone())
                                .placeholder_text("Site domain (e.g. github.com)")
                                .on_text_changed(context.callback(SettingsMessage::PasskeyRpDraft))
                                .grid_column(0),
                            TextBox::new()
                                .text(self.passkey_user_draft.clone())
                                .placeholder_text("Account / username")
                                .on_text_changed(
                                    context.callback(SettingsMessage::PasskeyUserDraft),
                                )
                                .grid_column(1),
                            Button::new()
                                .height(32.0)
                                .style(ButtonStyle::Accent)
                                .resource_overrides(safari_blue_accent_overrides())
                                .grid_column(2)
                                .on_click(context.message(SettingsMessage::EnrollPasskey))
                                .content(TextBlock::new().text("Enroll Passkey").font_size(12.0)),
                        ))
                        .into(),
                ];
                if passkeys.is_empty() {
                    pk_rows.push(
                        TextBlock::new()
                            .text("No local Windows Hello passkeys enrolled yet.")
                            .font_size(11.5)
                            .foreground(Brush::from(secondary_text_color()))
                            .into(),
                    );
                } else {
                    for pk in passkeys {
                        let pk_id = pk.id.clone();
                        let badge = if pk.windows_hello_backed {
                            "Windows Hello"
                        } else {
                            "Vault Passkey"
                        };
                        pk_rows.push(
                            Border::new()
                                .corner_radius(CornerRadius::uniform(8.0))
                                .background(Brush::from(row_bg))
                                .padding(Thickness::new(12.0, 8.0, 12.0, 8.0))
                                .content(
                                    Grid::new()
                                        .columns([GridLength::Star(1.0), GridLength::Auto])
                                        .column_spacing(8.0)
                                        .children((
                                            StackPanel::new().grid_column(0).children((
                                                TextBlock::new()
                                                    .text(format!("{}  ·  {badge}", pk.rp_id))
                                                    .font_size(12.0)
                                                    .font_weight(FontWeight::SEMI_BOLD)
                                                    .foreground(Brush::from(primary_text_color())),
                                                TextBlock::new()
                                                    .text(pk.username)
                                                    .font_size(11.0)
                                                    .foreground(
                                                        Brush::from(secondary_text_color()),
                                                    ),
                                            )),
                                            Button::new()
                                                .height(26.0)
                                                .grid_column(1)
                                                .on_click(
                                                    context.message(
                                                        SettingsMessage::DeletePasskey(pk_id),
                                                    ),
                                                )
                                                .content(
                                                    TextBlock::new().text("Delete").font_size(11.0),
                                                ),
                                        )),
                                )
                                .into(),
                        );
                    }
                }
                cards.push(setting_card(pk_rows));

                let backup_file = self
                    .services
                    .user_data_dir
                    .join("chronos-navi-backup.navi-vault");
                cards.push(setting_card(vec![
                    section_title("Encrypted .navi-vault Export / Import"),
                    TextBlock::new()
                        .text(format!(
                            "Portable Argon2id + AES-256-GCM archive: {}",
                            backup_file.display()
                        ))
                        .font_size(11.0)
                        .foreground(Brush::from(secondary_text_color()))
                        .text_wrapping(TextWrapping::Wrap)
                        .into(),
                    PasswordBox::new()
                        .password(self.vault_export_pass_draft.clone())
                        .placeholder_text("Backup encryption passphrase (min 4 chars)")
                        .password_reveal_mode(PasswordRevealMode::Peek)
                        .on_password_changed(
                            context.callback(SettingsMessage::VaultExportPassDraft),
                        )
                        .into(),
                    Grid::new()
                        .columns([GridLength::Star(1.0), GridLength::Star(1.0)])
                        .column_spacing(8.0)
                        .children((
                            Button::new()
                                .height(30.0)
                                .horizontal_alignment(HorizontalAlignment::Stretch)
                                .style(ButtonStyle::Accent)
                                .resource_overrides(safari_blue_accent_overrides())
                                .grid_column(0)
                                .on_click(context.message(SettingsMessage::ExportEncryptedVault))
                                .content(
                                    TextBlock::new().text("Export .navi-vault").font_size(12.0),
                                ),
                            Button::new()
                                .height(30.0)
                                .horizontal_alignment(HorizontalAlignment::Stretch)
                                .grid_column(1)
                                .on_click(context.message(SettingsMessage::ImportEncryptedVault))
                                .content(
                                    TextBlock::new().text("Import .navi-vault").font_size(12.0),
                                ),
                        ))
                        .into(),
                ]));
            }
        }

        stack_cards(cards)
    }

    fn render_credential_row(&self, cred: Credential, context: &mut ViewContext<Self>) -> View {
        let id = cred.id.unwrap_or_default();
        let revealed = self.revealed_ids.contains(&id);
        let secret_text = if revealed {
            cred.password.clone()
        } else {
            "••••••••••••".to_owned()
        };
        let copy_user = cred.username.clone();
        let copy_pass = cred.password;

        Border::new()
            .corner_radius(CornerRadius::uniform(8.0))
            .background(Brush::from(Color::argb(0x10, 0xFF, 0xFF, 0xFF)))
            .padding(Thickness::new(12.0, 8.0, 12.0, 8.0))
            .content(
                Grid::new()
                    .columns([
                        GridLength::Star(1.0),
                        GridLength::Auto,
                        GridLength::Auto,
                        GridLength::Auto,
                        GridLength::Auto,
                    ])
                    .column_spacing(6.0)
                    .children((
                        StackPanel::new().grid_column(0).children((
                            TextBlock::new()
                                .text(cred.origin)
                                .font_size(12.0)
                                .font_weight(FontWeight::SEMI_BOLD),
                            TextBlock::new()
                                .text(format!("{}   ·   {secret_text}", cred.username))
                                .font_size(11.0)
                                .foreground(Brush::from(secondary_text_color())),
                        )),
                        Button::new()
                            .height(26.0)
                            .grid_column(1)
                            .on_click(context.message(SettingsMessage::CopyUsername(copy_user)))
                            .content(TextBlock::new().text("Copy User").font_size(11.0)),
                        Button::new()
                            .height(26.0)
                            .grid_column(2)
                            .on_click(context.message(SettingsMessage::CopyPassword(copy_pass)))
                            .content(TextBlock::new().text("Copy Pass").font_size(11.0)),
                        Button::new()
                            .height(26.0)
                            .grid_column(3)
                            .on_click(context.message(SettingsMessage::ToggleReveal(id)))
                            .content(
                                TextBlock::new()
                                    .text(if revealed { "Hide" } else { "Reveal" })
                                    .font_size(11.0),
                            ),
                        Button::new()
                            .height(26.0)
                            .grid_column(4)
                            .on_click(context.message(SettingsMessage::DeleteCredential(id)))
                            .content(TextBlock::new().text("Delete").font_size(11.0)),
                    )),
            )
            .into()
    }

    fn render_security(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let doh_opts: Vec<&str> = DohProvider::ALL.iter().map(|p| p.display_name()).collect();
        let conn_card = setting_card(vec![
            section_title("Connection Security"),
            toggle_setting(
                "HTTPS-Only Mode:",
                self.services.ledger.is_https_only_enabled(),
                context.message(SettingsMessage::ToggleHttpsOnly(
                    !self.services.ledger.is_https_only_enabled(),
                )),
            ),
            toggle_setting(
                "Warn when visiting a fraudulent website:",
                cfg.warn_fraudulent_sites,
                context.message(SettingsMessage::ToggleWarnFraudulentSites(
                    !cfg.warn_fraudulent_sites,
                )),
            ),
            toggle_setting(
                "Enable JavaScript:",
                cfg.enable_javascript,
                context.message(SettingsMessage::ToggleEnableJavaScript(
                    !cfg.enable_javascript,
                )),
            ),
            toggle_setting(
                "Strict Anti-Fingerprinting:",
                cfg.strict_anti_fingerprinting,
                context.message(SettingsMessage::ToggleStrictAntiFingerprinting(
                    !cfg.strict_anti_fingerprinting,
                )),
            ),
        ]);

        let network_card =
            setting_card(vec![
            section_title("DNS-over-HTTPS (DoH) & Proxy"),
            toggle_setting(
                "Enable Local DoH:",
                cfg.doh_enabled,
                context.message(SettingsMessage::ToggleDohEnabled(!cfg.doh_enabled)),
            ),
            combo_setting(
                "DNS-over-HTTPS Provider:",
                doh_opts,
                cfg.doh_provider.to_index(),
                context.callback(SettingsMessage::SetDohProvider),
            ),
            Grid::new()
                .columns([GridLength::Pixel(230.0), GridLength::Star(1.0), GridLength::Auto])
                .column_spacing(10.0)
                .children((
                    TextBlock::new()
                        .text("Custom DoH URL:")
                        .font_size(12.0)
                        .foreground(Brush::from(primary_text_color()))
                        .horizontal_alignment(HorizontalAlignment::Right)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0),
                    TextBox::new()
                        .text(self.custom_doh_draft.clone())
                        .placeholder_text("https://dns.nextdns.io/...")
                        .on_text_changed(context.callback(SettingsMessage::CustomDohDraft))
                        .grid_column(1),
                    Button::new()
                        .height(32.0)
                        .grid_column(2)
                        .on_click(context.message(SettingsMessage::ApplyCustomDoh))
                        .content(TextBlock::new().text("Save DoH").font_size(12.0)),
                ))
                .into(),
            Grid::new()
                .columns([
                    GridLength::Pixel(230.0),
                    GridLength::Star(1.0),
                    GridLength::Auto,
                    GridLength::Auto,
                ])
                .column_spacing(10.0)
                .children((
                    TextBlock::new()
                        .text("Custom Proxy:")
                        .font_size(12.0)
                        .foreground(Brush::from(primary_text_color()))
                        .horizontal_alignment(HorizontalAlignment::Right)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0),
                    TextBox::new()
                        .text(self.custom_proxy_draft.clone())
                        .placeholder_text("socks5://127.0.0.1:1080 or http://127.0.0.1:8080")
                        .on_text_changed(context.callback(SettingsMessage::CustomProxyDraft))
                        .grid_column(1),
                    Button::new()
                        .height(32.0)
                        .grid_column(2)
                        .on_click(context.message(SettingsMessage::ApplyCustomProxy))
                        .content(TextBlock::new().text("Save Proxy").font_size(12.0)),
                    Button::new()
                        .height(32.0)
                        .grid_column(3)
                        .on_click(context.message(SettingsMessage::ClearCustomProxy))
                        .content(TextBlock::new().text("Clear").font_size(12.0)),
                ))
                .into(),
            TextBlock::new()
                .text("DoH, anti-fingerprinting, and proxy Chromium switches apply on next launch.")
                .font_size(11.0)
                .foreground(Brush::from(secondary_text_color()))
                .into(),
        ]);

        stack_cards(vec![conn_card, network_card])
    }

    fn render_privacy(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let rule_count = self.services.blocker.rule_count();
        let total = self.services.ledger.total_blocked();

        let tracking_card = setting_card(vec![
            section_title("Website Tracking & Cookies"),
            toggle_setting(
                &format!("Content Blocker ({rule_count} rules):"),
                self.services.ledger.is_blocker_enabled(),
                context.message(SettingsMessage::ToggleBlocker(
                    !self.services.ledger.is_blocker_enabled(),
                )),
            ),
            toggle_setting(
                "Prevent cross-site tracking:",
                cfg.prevent_cross_site_tracking,
                context.message(SettingsMessage::TogglePreventCrossSiteTracking(
                    !cfg.prevent_cross_site_tracking,
                )),
            ),
            toggle_setting(
                "Hide IP address from trackers:",
                cfg.hide_ip_from_trackers,
                context.message(SettingsMessage::ToggleHideIpFromTrackers(
                    !cfg.hide_ip_from_trackers,
                )),
            ),
            toggle_setting(
                "Block all cookies:",
                cfg.block_all_cookies,
                context.message(SettingsMessage::ToggleBlockAllCookies(
                    !cfg.block_all_cookies,
                )),
            ),
            toggle_setting(
                "Allow privacy-preserving ad measurement:",
                cfg.privacy_preserving_ad_measurement,
                context.message(SettingsMessage::TogglePrivacyAdMeasurement(
                    !cfg.privacy_preserving_ad_measurement,
                )),
            ),
            Grid::new()
                .columns([
                    GridLength::Pixel(230.0),
                    GridLength::Star(1.0),
                    GridLength::Auto,
                ])
                .column_spacing(12.0)
                .children((
                    TextBlock::new()
                        .text("Website data:")
                        .font_size(12.0)
                        .foreground(Brush::from(primary_text_color()))
                        .horizontal_alignment(HorizontalAlignment::Right)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0),
                    TextBlock::new()
                        .text(format!("Trackers prevented from profiling you: {total}"))
                        .font_size(12.0)
                        .foreground(Brush::from(secondary_text_color()))
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(1),
                    Button::new()
                        .height(30.0)
                        .grid_column(2)
                        .on_click(context.message(SettingsMessage::ToggleWebsiteDataPanel))
                        .content(
                            TextBlock::new()
                                .text(if self.show_website_data_panel {
                                    "Hide Website Data"
                                } else {
                                    "Manage Website Data..."
                                })
                                .font_size(12.0),
                        ),
                ))
                .into(),
        ]);

        let flags_preview = process::PRIVACY_SWITCHES
            .iter()
            .map(|(k, v)| match v {
                Some(val) => format!("--{k}={val}"),
                None => format!("--{k}"),
            })
            .collect::<Vec<_>>()
            .join("   ");

        let ungoogled_card = setting_card(vec![
            section_title("Ungoogled Engine Hardening"),
            TextBlock::new()
                .text(flags_preview)
                .font_size(11.0)
                .text_wrapping(TextWrapping::Wrap)
                .foreground(Brush::from(secondary_text_color()))
                .into(),
        ]);

        let mut priv_cards = vec![tracking_card];
        if self.show_website_data_panel {
            let domains = self.services.website_data_domains();
            let mut data_rows: Vec<View> = vec![
                Grid::new()
                    .columns([GridLength::Star(1.0), GridLength::Auto])
                    .children((
                        TextBlock::new()
                            .text(format!("Stored Website Data ({} sites)", domains.len()))
                            .font_size(13.0)
                            .font_weight(FontWeight::SEMI_BOLD)
                            .foreground(Brush::from(primary_text_color()))
                            .grid_column(0),
                        Button::new()
                            .height(28.0)
                            .grid_column(1)
                            .on_click(context.message(SettingsMessage::ClearWebsiteData))
                            .content(TextBlock::new().text("Remove All").font_size(11.5)),
                    ))
                    .into(),
            ];
            if domains.is_empty() {
                data_rows.push(
                    TextBlock::new()
                        .text("No stored website data or cookies recorded yet.")
                        .font_size(11.5)
                        .foreground(Brush::from(secondary_text_color()))
                        .into(),
                );
            } else {
                for (domain, count) in domains.into_iter().take(24) {
                    let dom_rm = domain.clone();
                    data_rows.push(
                        Grid::new()
                            .columns([GridLength::Star(1.0), GridLength::Auto])
                            .children((
                                TextBlock::new()
                                    .text(format!("{domain} ({count})"))
                                    .font_size(12.0)
                                    .foreground(Brush::from(primary_text_color()))
                                    .vertical_alignment(VerticalAlignment::Center)
                                    .grid_column(0),
                                Button::new()
                                    .height(26.0)
                                    .style(ButtonStyle::Subtle)
                                    .grid_column(1)
                                    .on_click(
                                        context.message(SettingsMessage::RemoveWebsiteDataHost(
                                            dom_rm,
                                        )),
                                    )
                                    .content(TextBlock::new().text("Remove").font_size(11.0)),
                            ))
                            .into(),
                    );
                }
            }
            priv_cards.push(setting_card(data_rows));
        }
        priv_cards.push(ungoogled_card);
        stack_cards(priv_cards)
    }

    fn render_websites(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let is_light = settings_is_light();
        let categories: [(&str, &str, Color); 11] = [
            ("Reader", "\u{E8A5}", Color::rgb(0x00, 0x7A, 0xFF)),
            ("Content Blockers", "\u{EA18}", Color::rgb(0x58, 0x56, 0xD6)),
            ("Auto-Play", "\u{E768}", Color::rgb(0xFF, 0x2D, 0x55)),
            ("Page Zoom", "\u{E71E}", Color::rgb(0x30, 0xB0, 0xC7)),
            ("Camera", "\u{E722}", Color::rgb(0x30, 0xD1, 0x58)),
            ("Microphone", "\u{E720}", Color::rgb(0xFF, 0x9F, 0x0A)),
            ("Screen Sharing", "\u{E7F4}", Color::rgb(0xAF, 0x52, 0xDE)),
            ("Location", "\u{E81D}", Color::rgb(0x0A, 0x84, 0xFF)),
            ("Downloads", "\u{E896}", Color::rgb(0x32, 0xAD, 0xE6)),
            ("Notifications", "\u{EA8F}", Color::rgb(0xFF, 0x3B, 0x30)),
            ("Pop-up Windows", "\u{E78B}", Color::rgb(0xFF, 0x95, 0x00)),
        ];

        let left_items: Vec<(Key, View)> = categories
            .iter()
            .enumerate()
            .map(|(idx, (name, glyph, badge_col))| {
                let selected = self.selected_website_category == idx;
                let row_bg = if selected {
                    Color::rgb(0x00, 0x7A, 0xFF)
                } else {
                    Color::argb(0x00, 0x00, 0x00, 0x00)
                };
                let text_col = if selected {
                    Color::rgb(0xFF, 0xFF, 0xFF)
                } else {
                    primary_text_color()
                };
                let squircle = Border::new()
                    .width(22.0)
                    .height(22.0)
                    .corner_radius(CornerRadius::uniform(6.0))
                    .background(Brush::from(*badge_col))
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(0)
                    .content(
                        FontIcon::new()
                            .glyph(*glyph)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center),
                    );
                let row: View = Border::new()
                    .corner_radius(CornerRadius::uniform(7.0))
                    .background(Brush::from(row_bg))
                    .content(
                        Button::new()
                            .min_width(0.0)
                            .min_height(0.0)
                            .height(32.0)
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .horizontal_content_alignment(HorizontalAlignment::Stretch)
                            .style(ButtonStyle::Subtle)
                            .resource_overrides(zero_padding_overrides())
                            .on_click(context.message(SettingsMessage::SelectWebsiteCategory(idx)))
                            .content(
                                Grid::new()
                                    .columns([GridLength::Auto, GridLength::Star(1.0)])
                                    .column_spacing(10.0)
                                    .margin(Thickness::new(8.0, 0.0, 8.0, 0.0))
                                    .vertical_alignment(VerticalAlignment::Center)
                                    .children((
                                        squircle,
                                        TextBlock::new()
                                            .text(*name)
                                            .font_size(12.0)
                                            .font_weight(if selected {
                                                FontWeight::SEMI_BOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .foreground(Brush::from(text_col))
                                            .vertical_alignment(VerticalAlignment::Center)
                                            .grid_column(1),
                                    )),
                            ),
                    )
                    .into();
                (Key::from(*name), row)
            })
            .collect();

        let (pane_bg, pane_border) = if is_light {
            (Color::rgb(0xFF, 0xFF, 0xFF), Color::rgb(0xD2, 0xD2, 0xD7))
        } else {
            (
                Color::argb(0x16, 0xFF, 0xFF, 0xFF),
                Color::argb(0x22, 0xFF, 0xFF, 0xFF),
            )
        };
        let left_bg = if is_light {
            Color::rgb(0xF5, 0xF5, 0xF7)
        } else {
            Color::argb(0x10, 0xFF, 0xFF, 0xFF)
        };

        let left_pane = Border::new()
            .corner_radius(CornerRadius::uniform(12.0))
            .background(Brush::from(left_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(pane_border))
            .padding(Thickness::uniform(8.0))
            .grid_column(0)
            .content(StackPanel::new().spacing(2.0).keyed_children(left_items));

        let autoplay_opts: Vec<&str> = AutoPlayPolicy::ALL
            .iter()
            .map(|p| p.display_name())
            .collect();
        let popup_opts: Vec<&str> = PopupPolicy::ALL.iter().map(|p| p.display_name()).collect();
        let zoom_opts: Vec<&str> = PageZoomLevel::ALL
            .iter()
            .map(|z| z.display_name())
            .collect();
        let perm_opts: Vec<&str> = SitePermissionPolicy::ALL
            .iter()
            .map(|p| p.display_name())
            .collect();

        let (cat_title, cat_desc, mut detail_rows, bottom_control): (
            &str,
            &str,
            Vec<View>,
            Option<View>,
        ) = match self.selected_website_category {
            0 => (
                "Reader",
                "Use Reader automatically on articles when available from the aA Page Menu.",
                vec![TextBlock::new()
                    .text("No websites configured individually. Trigger Reader anytime via the aA menu or toolbar.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .text_wrapping(TextWrapping::Wrap)
                    .into()],
                None,
            ),
            1 => {
                let rules = self.services.blocker.rule_count();
                (
                    "Content Blockers",
                    "Block trackers, ads, and analytics scripts across websites.",
                    vec![toggle_setting(
                        &format!("Enable EasyList ({rules} rules):"),
                        self.services.ledger.is_blocker_enabled(),
                        context.message(SettingsMessage::ToggleBlocker(
                            !self.services.ledger.is_blocker_enabled(),
                        )),
                    )],
                    None,
                )
            }
            2 => (
                "Auto-Play",
                "Control whether websites can play videos with sound automatically.",
                vec![TextBlock::new()
                    .text("No currently open websites have custom Auto-Play overrides.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .text_wrapping(TextWrapping::Wrap)
                    .into()],
                Some(combo_setting(
                    "When visiting other websites:",
                    autoplay_opts,
                    cfg.auto_play.to_index(),
                    context.callback(SettingsMessage::SetAutoPlay),
                )),
            ),
            3 => (
                "Page Zoom",
                "Choose the default magnification level for newly opened webpages.",
                vec![TextBlock::new()
                    .text("Adjust per-site zoom anytime from the aA Page Menu or Ctrl + / -.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .text_wrapping(TextWrapping::Wrap)
                    .into()],
                Some(combo_setting(
                    "When visiting other websites:",
                    zoom_opts,
                    cfg.page_zoom.to_index(),
                    context.callback(SettingsMessage::SetPageZoom),
                )),
            ),
            4 => (
                "Camera",
                "Allow or deny websites access to your camera.",
                vec![TextBlock::new()
                    .text("No websites currently configured for Camera access.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .into()],
                Some(combo_setting(
                    "When visiting other websites:",
                    perm_opts.clone(),
                    cfg.camera_permission.to_index(),
                    context.callback(SettingsMessage::SetCameraPermission),
                )),
            ),
            5 => (
                "Microphone",
                "Allow or deny websites access to your microphone.",
                vec![TextBlock::new()
                    .text("No websites currently configured for Microphone access.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .into()],
                Some(combo_setting(
                    "When visiting other websites:",
                    perm_opts.clone(),
                    cfg.microphone_permission.to_index(),
                    context.callback(SettingsMessage::SetMicrophonePermission),
                )),
            ),
            6 => (
                "Screen Sharing",
                "Allow or deny websites from capturing your screen or application windows.",
                vec![TextBlock::new()
                    .text("Screen sharing requests are enforced by the Chromium/CEF capture picker.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .text_wrapping(TextWrapping::Wrap)
                    .into()],
                Some(combo_setting(
                    "When visiting other websites:",
                    perm_opts.clone(),
                    cfg.screen_sharing_permission.to_index(),
                    context.callback(SettingsMessage::SetScreenSharingPermission),
                )),
            ),
            7 => (
                "Location",
                "Allow or deny websites access to your location.",
                vec![TextBlock::new()
                    .text("No websites currently configured for Location access.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .into()],
                Some(combo_setting(
                    "When visiting other websites:",
                    perm_opts.clone(),
                    cfg.location_permission.to_index(),
                    context.callback(SettingsMessage::SetLocationPermission),
                )),
            ),
            8 => (
                "Downloads",
                "Choose whether Chronos Navi asks before downloading files from websites.",
                vec![
                    TextBlock::new()
                        .text(format!("Save location: {}", cfg.download_dir))
                        .font_size(11.5)
                        .foreground(Brush::from(secondary_text_color()))
                        .text_wrapping(TextWrapping::Wrap)
                        .into(),
                    toggle_setting(
                        "Ask for each download:",
                        cfg.ask_for_each_download,
                        context.message(SettingsMessage::ToggleAskForEachDownload(
                            !cfg.ask_for_each_download,
                        )),
                    ),
                ],
                None,
            ),
            9 => {
                let interval_opts: Vec<&str> = NotifyInterval::ALL
                    .iter()
                    .map(|i| i.display_name())
                    .collect();
                let mut rows: Vec<View> = vec![
                    toggle_setting(
                        "Quieter notification prompts:",
                        cfg.quiet_notification_requests,
                        context.message(SettingsMessage::ToggleQuietNotifications(
                            !cfg.quiet_notification_requests,
                        )),
                    ),
                    section_title("Notify Me (Local Page-Change Watcher)"),
                    combo_setting(
                        "Background check interval:",
                        interval_opts,
                        cfg.notify_me_interval.to_index(),
                        context.callback(SettingsMessage::SetNotifyInterval),
                    ),
                    Grid::new()
                        .columns([GridLength::Star(1.0), GridLength::Auto])
                        .column_spacing(8.0)
                        .children((
                            TextBox::new()
                                .text(self.new_notify_url_draft.clone())
                                .placeholder_text("https://example.com/status")
                                .on_text_changed(
                                    context.callback(SettingsMessage::NewNotifyUrlDraft),
                                )
                                .grid_column(0),
                            Button::new()
                                .height(32.0)
                                .style(ButtonStyle::Accent)
                                .resource_overrides(safari_blue_accent_overrides())
                                .on_click(context.message(SettingsMessage::AddNotifyWatcher))
                                .grid_column(1)
                                .content(TextBlock::new().text("Track Page").font_size(12.0)),
                        ))
                        .into(),
                ];
                let item_bg = if is_light {
                    Color::rgb(0xF5, 0xF5, 0xF7)
                } else {
                    Color::argb(0x14, 0xFF, 0xFF, 0xFF)
                };
                for watcher in &cfg.notify_me_watchers {
                    let u_toggle = watcher.url.clone();
                    let u_del = watcher.url.clone();
                    rows.push(
                        Border::new()
                            .corner_radius(CornerRadius::uniform(8.0))
                            .background(Brush::from(item_bg))
                            .padding(Thickness::new(10.0, 6.0, 10.0, 6.0))
                            .content(
                                Grid::new()
                                    .columns([
                                        GridLength::Star(1.0),
                                        GridLength::Auto,
                                        GridLength::Auto,
                                    ])
                                    .column_spacing(8.0)
                                    .vertical_alignment(VerticalAlignment::Center)
                                    .children((
                                        TextBlock::new()
                                            .text(watcher.url.clone())
                                            .font_size(12.0)
                                            .foreground(Brush::from(primary_text_color()))
                                            .vertical_alignment(VerticalAlignment::Center)
                                            .grid_column(0),
                                        Border::new()
                                            .vertical_alignment(VerticalAlignment::Center)
                                            .grid_column(1)
                                            .content(safari_pill_switch(
                                                watcher.enabled,
                                                context.message(
                                                    SettingsMessage::ToggleNotifyWatcher(
                                                        u_toggle,
                                                        !watcher.enabled,
                                                    ),
                                                ),
                                            )),
                                        Button::new()
                                            .height(26.0)
                                            .style(ButtonStyle::Subtle)
                                            .on_click(context.message(
                                                SettingsMessage::RemoveNotifyWatcher(u_del),
                                            ))
                                            .grid_column(2)
                                            .content(
                                                TextBlock::new().text("Remove").font_size(11.0),
                                            ),
                                    )),
                            )
                            .into(),
                    );
                }
                (
                    "Notifications",
                    "Allow websites to ask for permission to send push notifications.",
                    rows,
                    Some(combo_setting(
                        "When visiting other websites:",
                        perm_opts,
                        cfg.notifications_permission.to_index(),
                        context.callback(SettingsMessage::SetNotificationsPermission),
                    )),
                )
            }
            _ => (
                "Pop-up Windows",
                "Block or allow pop-up windows opened by websites.",
                vec![TextBlock::new()
                    .text("No websites currently have custom pop-up exceptions.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .into()],
                Some(combo_setting(
                    "When visiting other websites:",
                    popup_opts,
                    cfg.popups.to_index(),
                    context.callback(SettingsMessage::SetPopups),
                )),
            ),
        };

        let mut right_rows: Vec<View> = vec![
            TextBlock::new()
                .text(cat_title)
                .font_size(15.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .foreground(Brush::from(primary_text_color()))
                .margin(Thickness::new(0.0, 4.0, 0.0, 0.0))
                .into(),
            TextBlock::new()
                .text(cat_desc)
                .font_size(11.5)
                .foreground(Brush::from(secondary_text_color()))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
        ];
        let cat_key = categories
            .get(self.selected_website_category)
            .map(|(n, _, _)| *n)
            .unwrap_or("Pop-up Windows");
        let open_hosts = self.services.open_site_hosts();
        let configured_hosts: Vec<(String, String)> = cfg
            .per_site_overrides
            .iter()
            .filter(|r| r.category == cat_key)
            .map(|r| (r.host.clone(), r.policy.clone()))
            .collect();
        let site_choices = ["Ask", "Deny", "Allow"];
        if !open_hosts.is_empty() {
            right_rows.push(
                TextBlock::new()
                    .text("Currently Open Websites")
                    .font_size(12.0)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(Brush::from(primary_text_color()))
                    .into(),
            );
            for host_name in open_hosts.iter().take(8) {
                let current_policy = configured_hosts
                    .iter()
                    .find(|(h, _)| h.eq_ignore_ascii_case(host_name))
                    .map(|(_, p)| p.as_str())
                    .unwrap_or("Ask");
                let sel_idx = site_choices
                    .iter()
                    .position(|s| s.eq_ignore_ascii_case(current_policy))
                    .unwrap_or(0);
                let h_for_cb = host_name.clone();
                let c_for_cb = cat_key.to_owned();
                right_rows.push(
                    Grid::new()
                        .columns([GridLength::Star(1.0), GridLength::Auto])
                        .column_spacing(8.0)
                        .children((
                            TextBlock::new()
                                .text(host_name.clone())
                                .font_size(12.0)
                                .foreground(Brush::from(primary_text_color()))
                                .vertical_alignment(VerticalAlignment::Center)
                                .grid_column(0),
                            ComboBox::new()
                                .min_width(110.0)
                                .items_source(site_choices.to_vec())
                                .selected_index(Some(sel_idx))
                                .on_selection_changed(context.callback(
                                    move |opt: Option<usize>| {
                                        let chosen = opt
                                            .and_then(|i| site_choices.get(i))
                                            .copied()
                                            .unwrap_or("Ask");
                                        SettingsMessage::SetSiteRule(
                                            h_for_cb.clone(),
                                            c_for_cb.clone(),
                                            chosen.to_owned(),
                                        )
                                    },
                                ))
                                .grid_column(1),
                        ))
                        .into(),
                );
            }
        }
        if !configured_hosts.is_empty() {
            right_rows.push(
                TextBlock::new()
                    .text("Configured Websites")
                    .font_size(12.0)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(Brush::from(primary_text_color()))
                    .into(),
            );
            for (host_name, policy) in configured_hosts.iter().take(12) {
                let sel_idx = site_choices
                    .iter()
                    .position(|s| s.eq_ignore_ascii_case(policy))
                    .unwrap_or(0);
                let h_for_cb = host_name.clone();
                let c_for_cb = cat_key.to_owned();
                right_rows.push(
                    Grid::new()
                        .columns([GridLength::Star(1.0), GridLength::Auto])
                        .column_spacing(8.0)
                        .children((
                            TextBlock::new()
                                .text(host_name.clone())
                                .font_size(12.0)
                                .foreground(Brush::from(secondary_text_color()))
                                .vertical_alignment(VerticalAlignment::Center)
                                .grid_column(0),
                            ComboBox::new()
                                .min_width(110.0)
                                .items_source(site_choices.to_vec())
                                .selected_index(Some(sel_idx))
                                .on_selection_changed(context.callback(
                                    move |opt: Option<usize>| {
                                        let chosen = opt
                                            .and_then(|i| site_choices.get(i))
                                            .copied()
                                            .unwrap_or("Ask");
                                        SettingsMessage::SetSiteRule(
                                            h_for_cb.clone(),
                                            c_for_cb.clone(),
                                            chosen.to_owned(),
                                        )
                                    },
                                ))
                                .grid_column(1),
                        ))
                        .into(),
                );
            }
        }
        right_rows.append(&mut detail_rows);
        if let Some(ctrl) = bottom_control {
            right_rows.push(ctrl);
        }

        let keyed_right: Vec<(Key, View)> = right_rows
            .into_iter()
            .enumerate()
            .map(|(i, v)| (Key::from(i), v))
            .collect();

        let right_pane = Border::new()
            .corner_radius(CornerRadius::uniform(12.0))
            .background(Brush::from(pane_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(pane_border))
            .padding(Thickness::new(18.0, 24.0, 18.0, 18.0))
            .grid_column(1)
            .content(StackPanel::new().spacing(12.0).keyed_children(keyed_right));

        Grid::new()
            .columns([GridLength::Pixel(230.0), GridLength::Star(1.0)])
            .column_spacing(14.0)
            .children((left_pane, right_pane))
            .into()
    }

    fn render_search(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let engines: Vec<&str> = SearchEngine::ALL.iter().map(|e| e.display_name()).collect();

        let engine_card = setting_card(vec![
            section_title("Search Engine"),
            combo_setting(
                "Default Search Engine:",
                engines.clone(),
                cfg.search_engine.to_index(),
                context.callback(SettingsMessage::SetSearchEngine),
            ),
            combo_setting(
                "Private Browsing Search Engine:",
                engines,
                cfg.private_search_engine.to_index(),
                context.callback(SettingsMessage::SetPrivateSearchEngine),
            ),
        ]);

        let smart_card = setting_card(vec![
            section_title("Smart Search Field"),
            toggle_setting(
                "Include search engine suggestions:",
                cfg.include_search_suggestions,
                context.message(SettingsMessage::ToggleSearchSuggestions(
                    !cfg.include_search_suggestions,
                )),
            ),
            toggle_setting(
                "Include Chronos Navi Suggestions:",
                cfg.include_navi_suggestions,
                context.message(SettingsMessage::ToggleIncludeNaviSuggestions(
                    !cfg.include_navi_suggestions,
                )),
            ),
            toggle_setting(
                "Include Quick Website Search:",
                cfg.quick_website_search,
                context.message(SettingsMessage::ToggleQuickWebsiteSearch(
                    !cfg.quick_website_search,
                )),
            ),
            toggle_setting(
                "Preload Top Hit in the background:",
                cfg.preload_top_hit,
                context.message(SettingsMessage::TogglePreloadTopHit(!cfg.preload_top_hit)),
            ),
            toggle_setting(
                "Show Favorites on Start Page search:",
                cfg.show_start_page_suggestions,
                context.message(SettingsMessage::ToggleShowStartPageSuggestions(
                    !cfg.show_start_page_suggestions,
                )),
            ),
        ]);

        stack_cards(vec![engine_card, smart_card])
    }

    fn render_extensions(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let is_light = settings_is_light();
        let ext_dir = self.services.user_data_dir.join("Extensions");
        let (pane_bg, pane_border) = if is_light {
            (Color::rgb(0xFF, 0xFF, 0xFF), Color::rgb(0xD2, 0xD2, 0xD7))
        } else {
            (
                Color::argb(0x16, 0xFF, 0xFF, 0xFF),
                Color::argb(0x22, 0xFF, 0xFF, 0xFF),
            )
        };
        let left_bg = if is_light {
            Color::rgb(0xF5, 0xF5, 0xF7)
        } else {
            Color::argb(0x10, 0xFF, 0xFF, 0xFF)
        };

        let mut left_rows: Vec<(Key, View)> = Vec::new();
        for (idx, ext) in self.discovered_extensions.iter().enumerate() {
            let selected = self.selected_extension_idx == Some(idx);
            let enabled = cfg
                .extensions
                .iter()
                .find(|e| e.filename == ext.id)
                .is_none_or(|e| e.enabled);
            let row_bg = if selected {
                Color::rgb(0x00, 0x7A, 0xFF)
            } else {
                Color::argb(0x00, 0x00, 0x00, 0x00)
            };
            let text_col = if selected {
                Color::rgb(0xFF, 0xFF, 0xFF)
            } else {
                primary_text_color()
            };
            let icon_view: View = if let Some(icon_path) = ext.icon_path.as_ref()
                && let Ok(img) = Image::new().source_file(icon_path)
            {
                img.width(22.0).height(22.0).into()
            } else {
                Border::new()
                    .width(22.0)
                    .height(22.0)
                    .corner_radius(CornerRadius::uniform(6.0))
                    .background(Brush::from(Color::argb(0x36, 0x30, 0xD1, 0x58)))
                    .content(
                        FontIcon::new()
                            .glyph("\u{EA86}")
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center),
                    )
                    .into()
            };
            let dot_col = if enabled {
                Color::rgb(0x30, 0xD1, 0x58)
            } else {
                Color::rgb(0x8E, 0x8E, 0x93)
            };
            let row: View = Border::new()
                .corner_radius(CornerRadius::uniform(8.0))
                .background(Brush::from(row_bg))
                .content(
                    Button::new()
                        .min_width(0.0)
                        .min_height(0.0)
                        .height(38.0)
                        .horizontal_alignment(HorizontalAlignment::Stretch)
                        .horizontal_content_alignment(HorizontalAlignment::Stretch)
                        .style(ButtonStyle::Subtle)
                        .resource_overrides(zero_padding_overrides())
                        .on_click(context.message(SettingsMessage::SelectExtension(idx)))
                        .content(
                            Grid::new()
                                .columns([
                                    GridLength::Auto,
                                    GridLength::Star(1.0),
                                    GridLength::Auto,
                                ])
                                .column_spacing(8.0)
                                .margin(Thickness::new(8.0, 0.0, 8.0, 0.0))
                                .vertical_alignment(VerticalAlignment::Center)
                                .children((
                                    Border::new().grid_column(0).content(icon_view),
                                    TextBlock::new()
                                        .text(ext.name.clone())
                                        .font_size(12.0)
                                        .font_weight(if selected {
                                            FontWeight::SEMI_BOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .foreground(Brush::from(text_col))
                                        .vertical_alignment(VerticalAlignment::Center)
                                        .grid_column(1),
                                    Border::new()
                                        .width(8.0)
                                        .height(8.0)
                                        .corner_radius(CornerRadius::uniform(4.0))
                                        .background(Brush::from(dot_col))
                                        .vertical_alignment(VerticalAlignment::Center)
                                        .grid_column(2),
                                )),
                        ),
                )
                .into();
            left_rows.push((Key::from(ext.id.clone()), row));
        }

        let left_list: View = if left_rows.is_empty() {
            TextBlock::new()
                .text("No extensions installed")
                .font_size(11.5)
                .foreground(Brush::from(secondary_text_color()))
                .margin(Thickness::new(8.0, 10.0, 8.0, 10.0))
                .into()
        } else {
            StackPanel::new()
                .spacing(4.0)
                .keyed_children(left_rows)
                .into()
        };

        let left_pane = Border::new()
            .corner_radius(CornerRadius::uniform(12.0))
            .background(Brush::from(left_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(pane_border))
            .padding(Thickness::uniform(10.0))
            .grid_column(0)
            .content(
                Grid::new()
                    .rows([GridLength::Star(1.0), GridLength::Auto])
                    .row_spacing(10.0)
                    .children((
                        Border::new().grid_row(0).content(left_list),
                        Button::new()
                            .height(30.0)
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .grid_row(1)
                            .on_click(context.message(SettingsMessage::ReloadExtensions))
                            .content(
                                TextBlock::new()
                                    .text("Add / Refresh Extensions")
                                    .font_size(11.5),
                            ),
                    )),
            );

        let right_content: View = if let Some(sel_idx) = self.selected_extension_idx
            && let Some(ext) = self.discovered_extensions.get(sel_idx)
        {
            let enabled = cfg
                .extensions
                .iter()
                .find(|e| e.filename == ext.id)
                .is_none_or(|e| e.enabled);
            let ext_id_toggle = ext.id.clone();
            let ext_id_del = ext.id.clone();
            let ext_path_del = ext.path.clone();
            let subtitle = if ext.version.is_empty() {
                ext.kind.clone()
            } else {
                format!("{}  ·  v{}", ext.kind, ext.version)
            };
            StackPanel::new()
                .spacing(12.0)
                .children((
                    TextBlock::new()
                        .text(ext.name.clone())
                        .font_size(16.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(Brush::from(primary_text_color())),
                    TextBlock::new()
                        .text(subtitle)
                        .font_size(12.0)
                        .foreground(Brush::from(secondary_text_color())),
                    TextBlock::new()
                        .text(format!("Location: {}", ext.path.display()))
                        .font_size(11.0)
                        .foreground(Brush::from(secondary_text_color()))
                        .text_wrapping(TextWrapping::Wrap),
                    toggle_setting(
                        "Enable extension:",
                        enabled,
                        context.message(SettingsMessage::ToggleExtension(ext_id_toggle, !enabled)),
                    ),
                    Button::new()
                        .height(30.0)
                        .on_click(context.message(SettingsMessage::UninstallExtension(
                            ext_id_del,
                            ext_path_del,
                        )))
                        .content(TextBlock::new().text("Uninstall Extension").font_size(12.0)),
                ))
                .into()
        } else {
            StackPanel::new()
                .spacing(10.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    TextBlock::new()
                        .text("Chronos Navi Extensions")
                        .font_size(15.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .foreground(Brush::from(primary_text_color()))
                        .horizontal_alignment(HorizontalAlignment::Center),
                    TextBlock::new()
                        .text(format!(
                            "Drop unpacked Chrome extensions, .crx packages, or custom .js/.css scripts into:\n{}",
                            ext_dir.display()
                        ))
                        .font_size(11.5)
                        .foreground(Brush::from(secondary_text_color()))
                        .text_wrapping(TextWrapping::Wrap)
                        .horizontal_alignment(HorizontalAlignment::Center),
                    Button::new()
                        .height(30.0)
                        .style(ButtonStyle::Accent)
                        .resource_overrides(safari_blue_accent_overrides())
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .on_click(context.message(SettingsMessage::ReloadExtensions))
                        .content(
                            TextBlock::new()
                                .text("Scan Extensions Folder")
                                .font_size(12.0),
                        ),
                ))
                .into()
        };

        let right_pane = Border::new()
            .corner_radius(CornerRadius::uniform(12.0))
            .background(Brush::from(pane_bg))
            .border_thickness(Thickness::uniform(1.0))
            .border_brush(Brush::from(pane_border))
            .padding(Thickness::uniform(22.0))
            .grid_column(1)
            .content(right_content);

        Grid::new()
            .columns([GridLength::Pixel(250.0), GridLength::Star(1.0)])
            .column_spacing(14.0)
            .children((left_pane, right_pane))
            .into()
    }

    fn render_profiles(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let mut rows: Vec<View> = vec![
            section_title("Isolated Browser Profiles"),
            TextBlock::new()
                .text("Keep cookies, history, and site storage separated per profile locally on disk.")
                .font_size(11.5)
                .text_wrapping(TextWrapping::Wrap)
                .foreground(Brush::from(secondary_text_color()))
                .into(),
        ];

        for prof in &cfg.profiles {
            let is_active = prof.id == cfg.active_profile_id;
            let (r, g, b) = prof.accent_rgb;
            let pid = prof.id.clone();
            let pid_del = prof.id.clone();
            let storage_path = self.services.user_data_dir.join("Profiles").join(&prof.id);

            let dot = Border::new()
                .width(12.0)
                .height(12.0)
                .corner_radius(CornerRadius::uniform(6.0))
                .background(Brush::from(Color::rgb(r, g, b)))
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(0);

            let info = StackPanel::new().grid_column(1).children((
                TextBlock::new()
                    .text(if is_active {
                        format!("{} (Active)", prof.name)
                    } else {
                        prof.name.clone()
                    })
                    .font_size(12.5)
                    .font_weight(FontWeight::SEMI_BOLD),
                TextBlock::new()
                    .text(storage_path.display().to_string())
                    .font_size(10.5)
                    .foreground(Brush::from(secondary_text_color())),
            ));

            let switch_btn = Button::new()
                .height(28.0)
                .is_enabled(!is_active)
                .style(if is_active {
                    ButtonStyle::Accent
                } else {
                    ButtonStyle::Subtle
                })
                .resource_overrides(safari_blue_accent_overrides())
                .on_click(context.message(SettingsMessage::SwitchProfile(pid)))
                .grid_column(2)
                .content(
                    TextBlock::new()
                        .text(if is_active { "Active" } else { "Switch" })
                        .font_size(11.5),
                );

            let del_btn: View = if prof.id == "personal" {
                View::empty()
            } else {
                Button::new()
                    .height(28.0)
                    .style(ButtonStyle::Subtle)
                    .on_click(context.message(SettingsMessage::DeleteProfile(pid_del)))
                    .grid_column(3)
                    .content(TextBlock::new().text("Delete").font_size(11.5))
                    .into()
            };

            rows.push(
                Border::new()
                    .corner_radius(CornerRadius::uniform(10.0))
                    .background(Brush::from(Color::argb(0x14, 0xFF, 0xFF, 0xFF)))
                    .padding(Thickness::new(12.0, 8.0, 12.0, 8.0))
                    .content(
                        Grid::new()
                            .columns([
                                GridLength::Auto,
                                GridLength::Star(1.0),
                                GridLength::Auto,
                                GridLength::Auto,
                            ])
                            .column_spacing(10.0)
                            .vertical_alignment(VerticalAlignment::Center)
                            .children((dot, info, switch_btn, del_btn)),
                    )
                    .into(),
            );
        }

        let create_card = setting_card(vec![
            section_title("New Profile"),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto])
                .column_spacing(8.0)
                .children((
                    TextBox::new()
                        .text(self.new_profile_name_draft.clone())
                        .placeholder_text("Profile name (e.g. Research, Gaming)")
                        .on_text_changed(context.callback(SettingsMessage::NewProfileNameDraft))
                        .grid_column(0),
                    Button::new()
                        .height(32.0)
                        .style(ButtonStyle::Accent)
                        .resource_overrides(safari_blue_accent_overrides())
                        .on_click(context.message(SettingsMessage::CreateProfile))
                        .grid_column(1)
                        .content(TextBlock::new().text("Create Profile").font_size(12.0)),
                ))
                .into(),
        ]);

        stack_cards(vec![setting_card(rows), create_card])
    }

    fn render_advanced(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let font_sizes: Vec<&str> = MinimumFontSize::ALL
            .iter()
            .map(|f| f.display_name())
            .collect();

        let fp_modes: Vec<&str> = FingerprintingProtectionMode::ALL
            .iter()
            .map(|m| m.display_name())
            .collect();
        let search_and_a11y = setting_card(vec![
            section_title("Smart Search Field, Accessibility & Privacy"),
            toggle_setting(
                "Show full website address:",
                cfg.show_full_url,
                context.message(SettingsMessage::ToggleFullUrl(!cfg.show_full_url)),
            ),
            combo_setting(
                "Never use font sizes smaller than:",
                font_sizes,
                cfg.min_font_size.to_index(),
                context.callback(SettingsMessage::SetMinFontSize),
            ),
            toggle_setting(
                "Press Tab to highlight each item on a webpage:",
                cfg.tab_highlights_all_items,
                context.message(SettingsMessage::ToggleTabHighlightsAllItems(
                    !cfg.tab_highlights_all_items,
                )),
            ),
            toggle_setting(
                "Block all cookies:",
                cfg.block_all_cookies,
                context.message(SettingsMessage::ToggleBlockAllCookies(
                    !cfg.block_all_cookies,
                )),
            ),
            combo_setting(
                "Use advanced tracking and fingerprinting protection:",
                fp_modes,
                cfg.fingerprinting_protection.to_index(),
                context.callback(SettingsMessage::SetFingerprintingProtection),
            ),
            toggle_setting(
                "Reduce Transparency:",
                cfg.reduce_transparency,
                context.message(SettingsMessage::ToggleReduceTransparency(
                    !cfg.reduce_transparency,
                )),
            ),
            toggle_setting(
                "Reduce Motion:",
                cfg.reduce_motion,
                context.message(SettingsMessage::ToggleReduceMotion(!cfg.reduce_motion)),
            ),
        ]);

        let gpu_card = setting_card(vec![
            section_title("Hardware Acceleration & Media Codecs"),
            TextBlock::new()
                .text(
                    "GPU Accelerated · D3D11VA Hardware Video Decode · WebGL 2.0 Enabled\n\
                     Engine: CEF 150 (Proprietary H.264 / VP9 / AV1 codecs active)",
                )
                .font_size(12.0)
                .text_wrapping(TextWrapping::Wrap)
                .foreground(Brush::from(accent_info_color()))
                .into(),
        ]);

        let dev_card = setting_card(vec![
            section_title("Web Developers"),
            toggle_setting(
                "Show features for web developers (DevTools / Inspect Element)",
                cfg.developer_mode,
                context.message(SettingsMessage::ToggleDevMode(!cfg.developer_mode)),
            ),
            Button::new()
                .height(30.0)
                .is_enabled(cfg.developer_mode)
                .on_click(context.message(SettingsMessage::OpenDevTools))
                .content(
                    TextBlock::new()
                        .text("Launch Chromium Web Inspector (DevTools)")
                        .font_size(12.0),
                )
                .into(),
        ]);

        let storage_card = setting_card(vec![
            section_title("Local Profile & Encrypted Storage"),
            TextBlock::new()
                .text(format!(
                    "Data Directory: {}\nCustom EasyList file: {}",
                    self.services.user_data_dir.display(),
                    self.services.user_data_dir.join("filters.txt").display()
                ))
                .font_size(11.0)
                .text_wrapping(TextWrapping::Wrap)
                .foreground(Brush::from(secondary_text_color()))
                .into(),
            Button::new()
                .height(30.0)
                .on_click(context.message(SettingsMessage::OpenDataFolder))
                .content(
                    TextBlock::new()
                        .text("Open Profile Folder in Explorer")
                        .font_size(12.0),
                )
                .into(),
        ]);

        stack_cards(vec![search_and_a11y, gpu_card, dev_card, storage_card])
    }
}
thread_local! {
    static SETTINGS_IS_LIGHT: Cell<bool> = const { Cell::new(false) };
}

fn settings_is_light() -> bool {
    SETTINGS_IS_LIGHT.with(Cell::get)
}

fn primary_text_color() -> Color {
    if settings_is_light() {
        Color::rgb(0x1D, 0x1D, 0x1F)
    } else {
        Color::rgb(0xF5, 0xF5, 0xF7)
    }
}

fn secondary_text_color() -> Color {
    if settings_is_light() {
        Color::rgb(0x6E, 0x6E, 0x73)
    } else {
        Color::argb(0xAA, 0xFF, 0xFF, 0xFF)
    }
}

fn accent_info_color() -> Color {
    if settings_is_light() {
        Color::rgb(0x00, 0x7A, 0xFF)
    } else {
        Color::argb(0xCC, 0x64, 0xD2, 0xFF)
    }
}

fn section_title(text: &str) -> View {
    TextBlock::new()
        .text(text)
        .font_size(13.0)
        .font_weight(FontWeight::SEMI_BOLD)
        .foreground(Brush::from(primary_text_color()))
        .into()
}

fn zero_padding_overrides() -> ResourceOverrides {
    ResourceOverrides::new().set(
        "ButtonPadding",
        ResourceValue::Thickness(Thickness::uniform(0.0)),
    )
}

fn safari_pill_switch(is_on: bool, on_toggled: windows_reactor::Callback<()>) -> View {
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

fn stack_cards(cards: Vec<View>) -> View {
    let keyed: Vec<(Key, View)> = cards
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    StackPanel::new()
        .spacing(14.0)
        .margin(Thickness::new(0.0, 0.0, 0.0, 16.0))
        .keyed_children(keyed)
        .into()
}

fn setting_card(rows: Vec<View>) -> View {
    let keyed: Vec<(Key, View)> = rows
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    let (bg, border) = if settings_is_light() {
        (
            Color::argb(0x28, 0xFF, 0xFF, 0xFF),
            Color::argb(0x70, 0xFF, 0xFF, 0xFF),
        )
    } else {
        (
            Color::argb(0x24, 0x22, 0x24, 0x2C),
            Color::argb(0x30, 0xFF, 0xFF, 0xFF),
        )
    };
    Border::new()
        .corner_radius(CornerRadius::uniform(12.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(border))
        .padding(Thickness::uniform(16.0))
        .content(StackPanel::new().spacing(10.0).keyed_children(keyed))
        .into()
}

fn combo_setting(
    label: &str,
    items: Vec<&str>,
    selected_index: usize,
    on_selection_changed: windows_reactor::Callback<Option<usize>>,
) -> View {
    Grid::new()
        .columns([GridLength::Pixel(230.0), GridLength::Star(1.0)])
        .column_spacing(14.0)
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            TextBlock::new()
                .text(label)
                .font_size(12.0)
                .foreground(Brush::from(primary_text_color()))
                .text_wrapping(TextWrapping::Wrap)
                .horizontal_alignment(HorizontalAlignment::Right)
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(0),
            ComboBox::new()
                .min_width(220.0)
                .items_source(items)
                .selected_index(Some(selected_index))
                .on_selection_changed(on_selection_changed)
                .grid_column(1),
        ))
        .into()
}

fn toggle_setting(label: &str, is_on: bool, on_toggled: windows_reactor::Callback<()>) -> View {
    Grid::new()
        .columns([GridLength::Pixel(230.0), GridLength::Star(1.0)])
        .column_spacing(14.0)
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            TextBlock::new()
                .text(label)
                .font_size(12.0)
                .foreground(Brush::from(primary_text_color()))
                .text_wrapping(TextWrapping::Wrap)
                .horizontal_alignment(HorizontalAlignment::Right)
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(0),
            Border::new()
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(1)
                .content(safari_pill_switch(is_on, on_toggled)),
        ))
        .into()
}

fn tab_layout_preview_card(
    title: &str,
    desc: &str,
    mode: TabBarMode,
    selected: bool,
    on_click: windows_reactor::Callback<()>,
    col: i32,
) -> View {
    let is_light = settings_is_light();
    let card_bg = if selected {
        if is_light {
            Color::argb(0x18, 0x00, 0x7A, 0xFF)
        } else {
            Color::argb(0x28, 0x0A, 0x84, 0xFF)
        }
    } else if is_light {
        Color::rgb(0xF5, 0xF5, 0xF7)
    } else {
        Color::argb(0x0E, 0xFF, 0xFF, 0xFF)
    };
    let card_border = if selected {
        Color::rgb(0x00, 0x7A, 0xFF)
    } else if is_light {
        Color::rgb(0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x24, 0xFF, 0xFF, 0xFF)
    };
    let wire_bg = if is_light {
        Color::rgb(0xFF, 0xFF, 0xFF)
    } else {
        Color::rgb(0x24, 0x24, 0x28)
    };
    let pill_col = if is_light {
        Color::rgb(0xE5, 0xE5, 0xEA)
    } else {
        Color::argb(0x36, 0xFF, 0xFF, 0xFF)
    };
    let active_pill = Color::rgb(0x00, 0x7A, 0xFF);

    let wireframe: View = match mode {
        TabBarMode::Separate => StackPanel::new()
            .spacing(4.0)
            .children((
                Border::new()
                    .height(10.0)
                    .corner_radius(CornerRadius::uniform(5.0))
                    .background(Brush::from(pill_col)),
                Grid::new()
                    .columns([
                        GridLength::Star(1.0),
                        GridLength::Star(1.0),
                        GridLength::Star(1.0),
                    ])
                    .column_spacing(4.0)
                    .children((
                        Border::new()
                            .height(8.0)
                            .corner_radius(CornerRadius::uniform(4.0))
                            .background(Brush::from(active_pill))
                            .grid_column(0),
                        Border::new()
                            .height(8.0)
                            .corner_radius(CornerRadius::uniform(4.0))
                            .background(Brush::from(pill_col))
                            .grid_column(1),
                        Border::new()
                            .height(8.0)
                            .corner_radius(CornerRadius::uniform(4.0))
                            .background(Brush::from(pill_col))
                            .grid_column(2),
                    )),
            ))
            .into(),
        TabBarMode::Compact => Grid::new()
            .columns([
                GridLength::Star(1.6),
                GridLength::Star(1.0),
                GridLength::Star(1.0),
            ])
            .column_spacing(4.0)
            .children((
                Border::new()
                    .height(12.0)
                    .corner_radius(CornerRadius::uniform(6.0))
                    .background(Brush::from(active_pill))
                    .grid_column(0),
                Border::new()
                    .height(12.0)
                    .corner_radius(CornerRadius::uniform(6.0))
                    .background(Brush::from(pill_col))
                    .grid_column(1),
                Border::new()
                    .height(12.0)
                    .corner_radius(CornerRadius::uniform(6.0))
                    .background(Brush::from(pill_col))
                    .grid_column(2),
            ))
            .into(),
        TabBarMode::Vertical => Grid::new()
            .columns([GridLength::Pixel(36.0), GridLength::Star(1.0)])
            .column_spacing(5.0)
            .children((
                StackPanel::new().spacing(3.0).grid_column(0).children((
                    Border::new()
                        .height(6.0)
                        .corner_radius(CornerRadius::uniform(3.0))
                        .background(Brush::from(active_pill)),
                    Border::new()
                        .height(6.0)
                        .corner_radius(CornerRadius::uniform(3.0))
                        .background(Brush::from(pill_col)),
                    Border::new()
                        .height(6.0)
                        .corner_radius(CornerRadius::uniform(3.0))
                        .background(Brush::from(pill_col)),
                )),
                Border::new()
                    .height(24.0)
                    .corner_radius(CornerRadius::uniform(5.0))
                    .background(Brush::from(pill_col))
                    .grid_column(1),
            ))
            .into(),
    };

    let preview_box = Border::new()
        .height(44.0)
        .corner_radius(CornerRadius::uniform(8.0))
        .background(Brush::from(wire_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(card_border))
        .padding(Thickness::new(8.0, 8.0, 8.0, 8.0))
        .content(wireframe);

    Border::new()
        .corner_radius(CornerRadius::uniform(12.0))
        .background(Brush::from(card_bg))
        .border_thickness(Thickness::uniform(if selected { 2.0 } else { 1.0 }))
        .border_brush(Brush::from(card_border))
        .grid_column(col)
        .content(
            Button::new()
                .height(114.0)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .horizontal_content_alignment(HorizontalAlignment::Stretch)
                .style(ButtonStyle::Subtle)
                .on_click(on_click)
                .content(
                    StackPanel::new().spacing(6.0).children((
                        preview_box,
                        TextBlock::new()
                            .text(title)
                            .font_size(12.5)
                            .font_weight(FontWeight::SEMI_BOLD)
                            .foreground(Brush::from(if selected {
                                Color::rgb(0x00, 0x7A, 0xFF)
                            } else {
                                primary_text_color()
                            }))
                            .horizontal_alignment(HorizontalAlignment::Center),
                        TextBlock::new()
                            .text(desc)
                            .font_size(10.5)
                            .foreground(Brush::from(secondary_text_color()))
                            .horizontal_alignment(HorizontalAlignment::Center),
                    )),
                ),
        )
        .into()
}

fn layout_choice_card(
    title: &str,
    desc: &str,
    selected: bool,
    on_click: windows_reactor::Callback<()>,
    col: i32,
) -> View {
    let is_light = settings_is_light();
    let bg = if selected {
        if is_light {
            Color::argb(0x22, 0x00, 0x7A, 0xFF)
        } else {
            Color::argb(0x30, 0x0A, 0x84, 0xFF)
        }
    } else if is_light {
        Color::rgb(0xF5, 0xF5, 0xF7)
    } else {
        Color::argb(0x0C, 0xFF, 0xFF, 0xFF)
    };
    let border = if selected {
        Color::rgb(0x00, 0x7A, 0xFF)
    } else if is_light {
        Color::rgb(0xD2, 0xD2, 0xD7)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };

    Border::new()
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(if selected { 1.5 } else { 1.0 }))
        .border_brush(Brush::from(border))
        .grid_column(col)
        .content(
            Button::new()
                .height(74.0)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .style(ButtonStyle::Subtle)
                .on_click(on_click)
                .content(
                    StackPanel::new().spacing(4.0).children((
                        TextBlock::new()
                            .text(title)
                            .font_size(13.0)
                            .font_weight(FontWeight::SEMI_BOLD)
                            .foreground(Brush::from(primary_text_color())),
                        TextBlock::new()
                            .text(desc)
                            .font_size(11.0)
                            .text_wrapping(TextWrapping::Wrap)
                            .foreground(Brush::from(secondary_text_color())),
                    )),
                ),
        )
        .into()
}

fn tab_strip_button_overrides() -> ResourceOverrides {
    ResourceOverrides::new()
        .set(
            "ButtonPadding",
            ResourceValue::Thickness(Thickness::uniform(0.0)),
        )
        .set("ButtonBorderBrush", Color::argb(0x00, 0x00, 0x00, 0x00))
        .set(
            "ButtonBorderBrushPointerOver",
            Color::argb(0x00, 0x00, 0x00, 0x00),
        )
        .set(
            "ButtonBorderBrushPressed",
            Color::argb(0x00, 0x00, 0x00, 0x00),
        )
        .set(
            "ButtonBackgroundPointerOver",
            Color::argb(0x18, 0x8E, 0x8E, 0x93),
        )
        .set(
            "ButtonBackgroundPressed",
            Color::argb(0x28, 0x8E, 0x8E, 0x93),
        )
}

fn generate_strong_password() -> String {
    const CHARSET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%&*-_";
    let mut raw = [0u8; 20];
    let _ = getrandom::fill(&mut raw);
    raw.iter()
        .map(|b| CHARSET[(*b as usize) % CHARSET.len()] as char)
        .collect()
}

fn render_liquid_glass_preview_stage(
    tint: f64,
    is_light: bool,
    reduce_transparency: bool,
    tint_window_chrome: bool,
) -> View {
    let t = tint.clamp(0.0, 1.0);
    let glass_alpha = glass_surface_alpha(t, is_light, reduce_transparency, true);
    let (bar_bg, card_bg, text_col, pill_bg, rim_col) = if is_light {
        let bar = if tint_window_chrome {
            Color::argb(glass_alpha, 0xE6, 0xEE, 0xFF)
        } else {
            Color::argb(glass_alpha, 0xFF, 0xFF, 0xFF)
        };
        (
            bar,
            Color::argb(glass_alpha.saturating_sub(14), 0xFF, 0xFF, 0xFF),
            Color::rgb(0x1D, 0x1D, 0x1F),
            Color::argb(0x55, 0xFF, 0xFF, 0xFF),
            Color::argb(0xB8, 0xFF, 0xFF, 0xFF),
        )
    } else {
        let bar = if tint_window_chrome {
            Color::argb(glass_alpha, 0x20, 0x2A, 0x42)
        } else {
            Color::argb(glass_alpha, 0x1C, 0x1C, 0x22)
        };
        (
            bar,
            Color::argb(glass_alpha.saturating_sub(14), 0x1C, 0x1C, 0x22),
            Color::rgb(0xF5, 0xF5, 0xF7),
            Color::argb(0x28, 0xFF, 0xFF, 0xFF),
            Color::argb(0x58, 0xFF, 0xFF, 0xFF),
        )
    };

    let stage_bg = if is_light {
        Color::rgb(0xD8, 0xE6, 0xFF)
    } else {
        Color::rgb(0x14, 0x1A, 0x30)
    };
    let soft_orb = |outer_sz: f64,
                    inner_sz: f64,
                    r: u8,
                    g: u8,
                    b: u8,
                    h_align: HorizontalAlignment,
                    v_align: VerticalAlignment,
                    margin: Thickness|
     -> View {
        Border::new()
            .width(outer_sz)
            .height(outer_sz)
            .corner_radius(CornerRadius::uniform(outer_sz / 2.0))
            .background(Brush::from(Color::argb(0x2A, r, g, b)))
            .horizontal_alignment(h_align)
            .vertical_alignment(v_align)
            .margin(margin)
            .content(
                Border::new()
                    .width(inner_sz)
                    .height(inner_sz)
                    .corner_radius(CornerRadius::uniform(inner_sz / 2.0))
                    .background(Brush::from(Color::argb(0x4A, r, g, b)))
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center),
            )
    };
    let blob_peach = soft_orb(
        82.0,
        46.0,
        0xFF,
        0x9F,
        0x7A,
        HorizontalAlignment::Left,
        VerticalAlignment::Top,
        Thickness::new(4.0, -8.0, 0.0, 0.0),
    );
    let blob_sky = soft_orb(
        112.0,
        66.0,
        0x38,
        0xB6,
        0xFF,
        HorizontalAlignment::Center,
        VerticalAlignment::Center,
        Thickness::uniform(0.0),
    );
    let blob_indigo = soft_orb(
        98.0,
        58.0,
        0x6C,
        0x5C,
        0xE7,
        HorizontalAlignment::Right,
        VerticalAlignment::Bottom,
        Thickness::new(0.0, 0.0, 10.0, -6.0),
    );
    let frost_veil_alpha = if reduce_transparency {
        0xCC
    } else {
        ((0.28 + 0.36 * t) * 255.0).round().clamp(64.0, 172.0) as u8
    };
    let frost_veil = Border::new()
        .corner_radius(CornerRadius::uniform(12.0))
        .background(Brush::from(if is_light {
            Color::argb(frost_veil_alpha, 0xF5, 0xF7, 0xFC)
        } else {
            Color::argb(frost_veil_alpha, 0x16, 0x19, 0x24)
        }));

    let mini_toolbar = Border::new()
        .height(30.0)
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(bar_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(rim_col))
        .padding(Thickness::new(10.0, 0.0, 10.0, 0.0))
        .content(
            Grid::new()
                .columns([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
                .column_spacing(8.0)
                .vertical_alignment(VerticalAlignment::Center)
                .children((
                    StackPanel::new()
                        .orientation(Orientation::Horizontal)
                        .spacing(5.0)
                        .grid_column(0)
                        .children((
                            Border::new()
                                .width(8.0)
                                .height(8.0)
                                .corner_radius(CornerRadius::uniform(4.0))
                                .background(Brush::from(Color::rgb(0xFF, 0x5F, 0x56))),
                            Border::new()
                                .width(8.0)
                                .height(8.0)
                                .corner_radius(CornerRadius::uniform(4.0))
                                .background(Brush::from(Color::rgb(0xFF, 0xBD, 0x2E))),
                            Border::new()
                                .width(8.0)
                                .height(8.0)
                                .corner_radius(CornerRadius::uniform(4.0))
                                .background(Brush::from(Color::rgb(0x27, 0xC9, 0x3F))),
                        )),
                    Border::new()
                        .height(20.0)
                        .corner_radius(CornerRadius::uniform(10.0))
                        .background(Brush::from(pill_bg))
                        .border_thickness(Thickness::uniform(1.0))
                        .border_brush(Brush::from(rim_col))
                        .padding(Thickness::new(10.0, 0.0, 10.0, 0.0))
                        .grid_column(1)
                        .content(
                            TextBlock::new()
                                .text("Chronos Navi  ·  Liquid Glass Live Preview")
                                .font_size(10.5)
                                .foreground(Brush::from(text_col))
                                .horizontal_alignment(HorizontalAlignment::Center)
                                .vertical_alignment(VerticalAlignment::Center),
                        ),
                    Border::new()
                        .width(20.0)
                        .height(20.0)
                        .corner_radius(CornerRadius::uniform(10.0))
                        .background(Brush::from(pill_bg))
                        .grid_column(2),
                )),
        );

    let mini_card = Border::new()
        .height(34.0)
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(card_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(rim_col))
        .padding(Thickness::new(18.0, 6.0, 18.0, 6.0))
        .content(
            TextBlock::new()
                .text(if reduce_transparency {
                    "Opaque Chrome Active — Reduce Transparency enabled"
                } else if is_light {
                    "Golden Gate Light Glass — Real DWM Acrylic refraction"
                } else {
                    "Golden Gate Dark Glass — Real DWM Acrylic refraction"
                })
                .font_size(11.0)
                .foreground(Brush::from(text_col))
                .horizontal_alignment(HorizontalAlignment::Center)
                .vertical_alignment(VerticalAlignment::Center),
        );

    let foreground_overlay = StackPanel::new()
        .spacing(4.0)
        .margin(Thickness::new(12.0, 8.0, 12.0, 8.0))
        .vertical_alignment(VerticalAlignment::Center)
        .children((mini_toolbar, mini_card));

    Border::new()
        .height(94.0)
        .corner_radius(CornerRadius::uniform(12.0))
        .background(Brush::from(stage_bg))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(rim_col))
        .content(Grid::new().children((
            blob_peach,
            blob_sky,
            blob_indigo,
            frost_veil,
            foreground_overlay,
        )))
        .into()
}

fn theme_thumbnail_tile(
    label: &str,
    mode: u8,
    selected: bool,
    on_click: windows_reactor::Callback<()>,
) -> View {
    let ring_col = if selected {
        Color::rgb(0x00, 0x7A, 0xFF)
    } else if settings_is_light() {
        Color::argb(0x44, 0x1D, 0x1D, 0x1F)
    } else {
        Color::argb(0x36, 0xFF, 0xFF, 0xFF)
    };
    let thumb_body: View = match mode {
        0 => Grid::new()
            .columns([GridLength::Star(1.0), GridLength::Star(1.0)])
            .children((
                Border::new()
                    .background(Brush::from(Color::rgb(0xF2, 0xF4, 0xF8)))
                    .grid_column(0)
                    .content(
                        Border::new()
                            .height(12.0)
                            .vertical_alignment(VerticalAlignment::Top)
                            .background(Brush::from(Color::rgb(0xFF, 0xFF, 0xFF))),
                    ),
                Border::new()
                    .background(Brush::from(Color::rgb(0x1C, 0x1E, 0x26)))
                    .grid_column(1)
                    .content(
                        Border::new()
                            .height(12.0)
                            .vertical_alignment(VerticalAlignment::Top)
                            .background(Brush::from(Color::rgb(0x2A, 0x2D, 0x38))),
                    ),
            ))
            .into(),
        1 => Border::new()
            .background(Brush::from(Color::rgb(0xF2, 0xF4, 0xF8)))
            .content(
                Grid::new()
                    .rows([GridLength::Pixel(14.0), GridLength::Star(1.0)])
                    .children((
                        Border::new()
                            .grid_row(0)
                            .background(Brush::from(Color::rgb(0xFF, 0xFF, 0xFF)))
                            .padding(Thickness::new(14.0, 3.0, 14.0, 3.0))
                            .content(
                                Border::new()
                                    .corner_radius(CornerRadius::uniform(4.0))
                                    .background(Brush::from(Color::rgb(0xE6, 0xE8, 0xEE))),
                            ),
                        Grid::new()
                            .grid_row(1)
                            .columns([GridLength::Pixel(20.0), GridLength::Star(1.0)])
                            .children((
                                Border::new()
                                    .grid_column(0)
                                    .background(Brush::from(Color::rgb(0xE9, 0xEC, 0xF2)))
                                    .border_thickness(Thickness::new(0.0, 0.0, 1.0, 0.0))
                                    .border_brush(Brush::from(Color::rgb(0xD2, 0xD6, 0xDF))),
                                Border::new()
                                    .grid_column(1)
                                    .margin(Thickness::uniform(5.0))
                                    .corner_radius(CornerRadius::uniform(4.0))
                                    .background(Brush::from(Color::rgb(0xDF, 0xE8, 0xFF))),
                            )),
                    )),
            )
            .into(),
        _ => Border::new()
            .background(Brush::from(Color::rgb(0x18, 0x1A, 0x22)))
            .content(
                Grid::new()
                    .rows([GridLength::Pixel(14.0), GridLength::Star(1.0)])
                    .children((
                        Border::new()
                            .grid_row(0)
                            .background(Brush::from(Color::rgb(0x28, 0x2B, 0x36)))
                            .padding(Thickness::new(14.0, 3.0, 14.0, 3.0))
                            .content(
                                Border::new()
                                    .corner_radius(CornerRadius::uniform(4.0))
                                    .background(Brush::from(Color::rgb(0x3A, 0x3E, 0x4C))),
                            ),
                        Grid::new()
                            .grid_row(1)
                            .columns([GridLength::Pixel(20.0), GridLength::Star(1.0)])
                            .children((
                                Border::new()
                                    .grid_column(0)
                                    .background(Brush::from(Color::rgb(0x20, 0x23, 0x2D)))
                                    .border_thickness(Thickness::new(0.0, 0.0, 1.0, 0.0))
                                    .border_brush(Brush::from(Color::rgb(0x34, 0x38, 0x46))),
                                Border::new()
                                    .grid_column(1)
                                    .margin(Thickness::uniform(5.0))
                                    .corner_radius(CornerRadius::uniform(4.0))
                                    .background(Brush::from(Color::rgb(0x2D, 0x35, 0x4E))),
                            )),
                    )),
            )
            .into(),
    };

    Button::new()
        .min_width(0.0)
        .min_height(0.0)
        .style(ButtonStyle::Subtle)
        .resource_overrides(zero_padding_overrides())
        .on_click(on_click)
        .content(
            StackPanel::new()
                .spacing(6.0)
                .horizontal_alignment(HorizontalAlignment::Center)
                .children((
                    Border::new()
                        .width(88.0)
                        .height(54.0)
                        .corner_radius(CornerRadius::uniform(8.0))
                        .border_thickness(Thickness::uniform(if selected { 2.0 } else { 1.0 }))
                        .border_brush(Brush::from(ring_col))
                        .content(thumb_body),
                    TextBlock::new()
                        .text(label)
                        .font_size(11.5)
                        .font_weight(if selected {
                            FontWeight::SEMI_BOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .foreground(Brush::from(if selected {
                            Color::rgb(0x00, 0x7A, 0xFF)
                        } else {
                            primary_text_color()
                        }))
                        .horizontal_alignment(HorizontalAlignment::Center),
                )),
        )
        .into()
}

fn glass_surface_alpha(
    tint: f64,
    is_light: bool,
    reduce_transparency: bool,
    is_header: bool,
) -> u8 {
    if reduce_transparency {
        return 0xFF;
    }
    let t = tint.clamp(0.0, 1.0);
    let base_frac = if is_light {
        0.08 + 0.77 * t + if is_header { 0.03 } else { 0.0 }
    } else {
        0.06 + 0.79 * t + if is_header { 0.04 } else { 0.0 }
    };
    (base_frac.clamp(0.05, 0.90) * 255.0).round() as u8
}

fn schedule_settings_cfg_tick(context: &ComponentContext<SettingsWindow>, delay_ms: u64) {
    let _task = context.spawn_background(move |token| {
        if !token.is_cancelled() && delay_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(delay_ms));
        }
        SettingsMessage::ConfigureWindowTick
    });
}
