//! Multi-pane macOS 27 Golden Gate Safari Navi Settings window (`General`,
//! `Appearance`, `Tabs`, `AutoFill`, `Privacy`, `Websites`, `Search`, `Advanced`).

use std::cell::Cell;
use std::sync::atomic::Ordering;

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, ChildrenControl, Color, ComboBox, Component,
    ComponentContext, ContentControl, CornerRadius, FontIcon, FontWeight, Grid, GridChildExt,
    GridLength, HorizontalAlignment, Image, Key, LayoutControl, Orientation, PasswordBox,
    PasswordRevealMode, ResourceOverrides, ResourceValue, ScrollBarVisibility, ScrollViewer,
    StackPanel, Symbol, SymbolIcon, TextBlock, TextBox, TextWrapping, Thickness, ToggleSwitch,
    VerticalAlignment, View, ViewContext, WindowBackdrop, WindowVisuals,
};

use crate::engine::process;
use crate::state::{
    AppServices, AutoCloseTabs, AutoPlayPolicy, BrowserConfigData, CrossWindowCommand,
    DiscoveredExtension, DohProvider, ExtensionEntry, MinimumFontSize, NewPageBehavior,
    NotifyInterval, NotifyWatcher, PageZoomLevel, PopupPolicy, ProfileRecord, START_PAGE_TOKEN,
    SearchEngine, SettingsPane, SitePermissionPolicy, StartupBehavior, TabOpenBehavior,
    ThemePreference, TranslationLanguage, discover_rich_extensions, uninstall_extension_path,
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
    revealed_ids: Vec<i64>,
    status_message: Option<String>,
    native_window: Option<NativeWindow>,
    hello_busy: bool,
}

impl Component for SettingsWindow {
    type Input = SettingsInput;
    type Message = SettingsMessage;

    fn create(input: &Self::Input, _context: &ComponentContext<Self>) -> Self {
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
            discovered_extensions,
            revealed_ids: Vec::new(),
            status_message: None,
            native_window: None,
            hello_busy: false,
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let cfg = self.services.snapshot_config();
        let is_light = cfg.theme.is_light();
        SETTINGS_IS_LIGHT.with(|c| c.set(is_light));
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(WindowBackdrop::Acrylic)
                .client_size(1080.0, 700.0)
                .theme(cfg.theme.to_window_theme()),
        );
        context.window_title("Navi Settings");
        if let Some(win) = self.native_window {
            host::set_window_dark_titlebar(win, !is_light);
        } else {
            host::set_titlebar_dark_by_title("Navi Settings", !is_light);
        }

        let pane_tabs: Vec<(Key, View)> = SettingsPane::ALL
            .into_iter()
            .map(|pane| {
                let selected = self.active_pane == pane;
                let bg = if selected {
                    if is_light {
                        Color::argb(0x28, 0x00, 0x7A, 0xFF)
                    } else {
                        Color::argb(0x34, 0x0A, 0x84, 0xFF)
                    }
                } else if is_light {
                    Color::argb(0xB0, 0xFF, 0xFF, 0xFF)
                } else {
                    Color::argb(0x0D, 0xFF, 0xFF, 0xFF)
                };
                let border = if selected {
                    Color::argb(0x88, 0x0A, 0x84, 0xFF)
                } else if is_light {
                    Color::rgb(0xD2, 0xD2, 0xD7)
                } else {
                    Color::argb(0x1E, 0xFF, 0xFF, 0xFF)
                };

                let (badge_color, glyph_view): (Color, View) = match pane {
                    SettingsPane::General => (
                        Color::rgb(0x5E, 0x83, 0xA8),
                        SymbolIcon::new().symbol(Symbol::Setting).into(),
                    ),
                    SettingsPane::Appearance => (
                        Color::rgb(0xAF, 0x52, 0xDE),
                        FontIcon::new().glyph("\u{E790}").into(),
                    ),
                    SettingsPane::Tabs => (
                        Color::rgb(0x0A, 0x84, 0xFF),
                        SymbolIcon::new().symbol(Symbol::TwoPage).into(),
                    ),
                    SettingsPane::AutoFill => (
                        Color::rgb(0xFF, 0x9F, 0x0A),
                        FontIcon::new().glyph("\u{E72E}").into(),
                    ),
                    SettingsPane::Privacy => (
                        Color::rgb(0x00, 0x7A, 0xFF),
                        FontIcon::new().glyph("\u{EA18}").into(),
                    ),
                    SettingsPane::Websites => (
                        Color::rgb(0x5E, 0x5C, 0xE6),
                        FontIcon::new().glyph("\u{E774}").into(),
                    ),
                    SettingsPane::Search => (
                        Color::rgb(0x30, 0xB0, 0xC7),
                        FontIcon::new().glyph("\u{E721}").into(),
                    ),
                    SettingsPane::Extensions => (
                        Color::rgb(0x30, 0xD1, 0x58),
                        FontIcon::new().glyph("\u{EA86}").into(),
                    ),
                    SettingsPane::Profiles => (
                        Color::rgb(0xFF, 0x37, 0x5F),
                        FontIcon::new().glyph("\u{E77B}").into(),
                    ),
                    SettingsPane::Notifications => (
                        Color::rgb(0xFF, 0x45, 0x3A),
                        FontIcon::new().glyph("\u{EA8F}").into(),
                    ),
                    SettingsPane::Advanced => (
                        Color::rgb(0xE0, 0x7A, 0x38),
                        SymbolIcon::new().symbol(Symbol::Repair).into(),
                    ),
                };

                let squircle_badge = Border::new()
                    .width(28.0)
                    .height(28.0)
                    .corner_radius(CornerRadius::uniform(8.0))
                    .background(Brush::from(badge_color))
                    .border_thickness(Thickness::uniform(1.0))
                    .border_brush(Brush::from(Color::argb(0x40, 0xFF, 0xFF, 0xFF)))
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(glyph_view);

                let btn = Button::new()
                    .min_width(0.0)
                    .min_height(0.0)
                    .width(88.0)
                    .height(60.0)
                    .style(ButtonStyle::Subtle)
                    .resource_overrides(zero_padding_overrides())
                    .horizontal_content_alignment(HorizontalAlignment::Center)
                    .vertical_content_alignment(VerticalAlignment::Center)
                    .on_click(context.message(SettingsMessage::SelectPane(pane)))
                    .content(
                        StackPanel::new()
                            .spacing(5.0)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center)
                            .children((
                                squircle_badge,
                                TextBlock::new()
                                    .text(pane.label())
                                    .font_size(11.0)
                                    .foreground(Brush::from(primary_text_color())),
                            )),
                    );

                let card: View = Border::new()
                    .corner_radius(CornerRadius::uniform(10.0))
                    .background(Brush::from(bg))
                    .border_thickness(Thickness::uniform(1.0))
                    .border_brush(Brush::from(border))
                    .content(btn)
                    .into();
                (Key::from(pane.label()), card)
            })
            .collect();

        let (nav_bg, nav_border) = if is_light {
            (
                Color::argb(0xF2, 0xF5, 0xF5, 0xF7),
                Color::rgb(0xD2, 0xD2, 0xD7),
            )
        } else {
            (
                Color::argb(0x22, 0xFF, 0xFF, 0xFF),
                Color::argb(0x20, 0xFF, 0xFF, 0xFF),
            )
        };
        let top_nav = Border::new()
            .padding(Thickness::new(14.0, 12.0, 14.0, 12.0))
            .background(Brush::from(nav_bg))
            .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
            .border_brush(Brush::from(nav_border))
            .grid_row(0)
            .content(
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(6.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .keyed_children(pane_tabs),
            );

        let body_content = match self.active_pane {
            SettingsPane::General => self.render_general(&cfg, context),
            SettingsPane::Appearance => self.render_appearance(&cfg, context),
            SettingsPane::Tabs => self.render_tabs(&cfg, context),
            SettingsPane::AutoFill => self.render_autofill(&cfg, context),
            SettingsPane::Privacy => self.render_privacy(&cfg, context),
            SettingsPane::Websites => self.render_websites(&cfg, context),
            SettingsPane::Search => self.render_search(&cfg, context),
            SettingsPane::Extensions => self.render_extensions(&cfg, context),
            SettingsPane::Profiles => self.render_profiles(&cfg, context),
            SettingsPane::Notifications => self.render_notifications(&cfg, context),
            SettingsPane::Advanced => self.render_advanced(&cfg, context),
        };

        let body_scroll = ScrollViewer::new()
            .vertical_scroll_bar_visibility(ScrollBarVisibility::Auto)
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .grid_row(1)
            .content(
                Border::new()
                    .padding(Thickness::new(28.0, 20.0, 28.0, 20.0))
                    .content(body_content),
            );

        let footer = Grid::new()
            .margin(Thickness::new(20.0, 10.0, 20.0, 12.0))
            .columns([GridLength::Star(1.0), GridLength::Auto])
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
                Button::new()
                    .width(96.0)
                    .height(30.0)
                    .style(ButtonStyle::Accent)
                    .grid_column(1)
                    .on_click(context.message(SettingsMessage::CloseWindow))
                    .content(TextBlock::new().text("Done").font_size(12.0)),
            ));

        let root_bg = if is_light {
            Color::argb(0xEC, 0xEC, 0xEC, 0xEF)
        } else {
            Color::argb(0x00, 0x00, 0x00, 0x00)
        };
        Border::new()
            .background(Brush::from(root_bg))
            .content(
                Grid::new()
                    .rows([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
                    .children((top_nav, body_scroll, footer)),
            )
            .into()
    }

    fn update(&mut self, msg: Self::Message, context: &ComponentContext<Self>) {
        if self.native_window.is_none() {
            self.native_window = host::claim_matching_window("Navi Settings");
            if let Some(win) = self.native_window {
                let is_light = self.services.snapshot_config().theme.is_light();
                host::set_window_dark_titlebar(win, !is_light);
            }
        }

        match msg {
            SettingsMessage::SelectPane(pane) => {
                self.active_pane = pane;
                self.status_message = None;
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
                self.services.update_config(|c| c.glass_tint = clamped);
                let pct = (clamped * 100.0).round() as u32;
                self.status_message = Some(format!("Liquid Glass tint set to {pct}%."));
            }
            SettingsMessage::SetTheme(theme) => {
                self.services.update_config(|c| c.theme = theme);
                let is_light = theme.is_light();
                if let Some(win) = self.native_window {
                    host::set_window_dark_titlebar(win, !is_light);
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
            SettingsMessage::CloseWindow => {
                if !self.hello_busy {
                    let _ = context.window().request_close();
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

        let search_card = setting_card(vec![
            section_title("Search"),
            combo_setting(
                "Default Search Engine",
                engines,
                cfg.search_engine.to_index(),
                context.callback(SettingsMessage::SetSearchEngine),
            ),
        ]);

        let startup_card = setting_card(vec![
            section_title("Startup & New Pages"),
            combo_setting(
                "Chronos Navi opens with",
                startups,
                cfg.startup_behavior.to_index(),
                context.callback(SettingsMessage::SetStartupBehavior),
            ),
            combo_setting(
                "New windows open with",
                new_pages.clone(),
                cfg.new_window_opens_with.to_index(),
                context.callback(SettingsMessage::SetNewWindowBehavior),
            ),
            combo_setting(
                "New tabs open with",
                new_pages,
                cfg.new_tab_opens_with.to_index(),
                context.callback(SettingsMessage::SetNewTabBehavior),
            ),
        ]);

        let home_card = setting_card(vec![
            section_title("Homepage"),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto, GridLength::Auto])
                .column_spacing(8.0)
                .children((
                    TextBox::new()
                        .text(self.home_draft.clone())
                        .placeholder_text(START_PAGE_TOKEN)
                        .on_text_changed(context.callback(SettingsMessage::HomeUrlDraft))
                        .grid_column(0),
                    Button::new()
                        .height(32.0)
                        .grid_column(1)
                        .on_click(context.message(SettingsMessage::ApplyHomeUrl))
                        .content(TextBlock::new().text("Apply").font_size(12.0)),
                    Button::new()
                        .height(32.0)
                        .grid_column(2)
                        .on_click(context.message(SettingsMessage::ResetHomeUrl))
                        .content(TextBlock::new().text("Start Page").font_size(12.0)),
                ))
                .into(),
        ]);

        let downloads_card = setting_card(vec![
            section_title("Downloads"),
            Grid::new()
                .columns([GridLength::Auto, GridLength::Star(1.0)])
                .column_spacing(12.0)
                .children((
                    TextBlock::new()
                        .text("File download location")
                        .font_size(12.0)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0),
                    Border::new()
                        .corner_radius(CornerRadius::uniform(8.0))
                        .background(Brush::from(Color::argb(0x14, 0xFF, 0xFF, 0xFF)))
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
                "Ask for each download",
                cfg.ask_for_each_download,
                context.callback(SettingsMessage::ToggleAskForEachDownload),
            ),
        ]);

        let lang_opts: Vec<&str> = TranslationLanguage::ALL
            .iter()
            .map(|l| l.display_name())
            .collect();
        let translation_card = setting_card(vec![
            section_title("Page Translation (Local / Custom Endpoint)"),
            TextBlock::new()
                .text("Triggers from the aA Page Menu using your local LibreTranslate server (default http://127.0.0.1:5000) or any custom endpoint — zero heavy ML models bundled.")
                .font_size(11.0)
                .foreground(Brush::from(secondary_text_color()))
                .text_wrapping(TextWrapping::Wrap)
                .into(),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto, GridLength::Auto])
                .column_spacing(8.0)
                .children((
                    TextBox::new()
                        .text(self.translation_endpoint_draft.clone())
                        .placeholder_text("http://127.0.0.1:5000")
                        .on_text_changed(
                            context.callback(SettingsMessage::TranslationEndpointDraft),
                        )
                        .grid_column(0),
                    Button::new()
                        .height(32.0)
                        .grid_column(1)
                        .on_click(context.message(SettingsMessage::ApplyTranslationEndpoint))
                        .content(TextBlock::new().text("Save").font_size(12.0)),
                    Button::new()
                        .height(32.0)
                        .grid_column(2)
                        .on_click(context.message(SettingsMessage::ResetTranslationEndpoint))
                        .content(TextBlock::new().text("Local Default").font_size(12.0)),
                ))
                .into(),
            combo_setting(
                "Target translation language",
                lang_opts,
                cfg.translation_target_lang.to_index(),
                context.callback(SettingsMessage::SetTranslationLanguage),
            ),
        ]);

        stack_cards(vec![
            search_card,
            startup_card,
            home_card,
            downloads_card,
            translation_card,
        ])
    }

    fn render_appearance(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let pct = (cfg.glass_tint.clamp(0.0, 1.0) * 100.0).round() as u32;
        let stops: [(f64, &str); 5] = [
            (0.0, "Clear"),
            (0.25, "25%"),
            (0.50, "50%"),
            (0.75, "Golden Gate"),
            (1.0, "Tinted"),
        ];
        let stop_views: Vec<(Key, View)> = stops
            .into_iter()
            .enumerate()
            .map(|(i, (val, label))| {
                let active = (cfg.glass_tint - val).abs() < 0.12;
                let bg = if active {
                    Color::argb(0x40, 0x0A, 0x84, 0xFF)
                } else {
                    Color::argb(0x16, 0xFF, 0xFF, 0xFF)
                };
                let border = if active {
                    Color::argb(0x99, 0x5A, 0xAD, 0xFF)
                } else {
                    Color::argb(0x28, 0xFF, 0xFF, 0xFF)
                };
                let pill: View = Border::new()
                    .corner_radius(CornerRadius::uniform(8.0))
                    .background(Brush::from(bg))
                    .border_thickness(Thickness::uniform(1.0))
                    .border_brush(Brush::from(border))
                    .grid_column(i as i32)
                    .content(
                        Button::new()
                            .height(30.0)
                            .horizontal_alignment(HorizontalAlignment::Stretch)
                            .horizontal_content_alignment(HorizontalAlignment::Center)
                            .style(ButtonStyle::Subtle)
                            .on_click(context.message(SettingsMessage::SetGlassTint(val)))
                            .content(TextBlock::new().text(label).font_size(11.0)),
                    )
                    .into();
                (Key::from(label), pill)
            })
            .collect();

        let glass_card = setting_card(vec![
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto])
                .children((
                    TextBlock::new()
                        .text("Liquid Glass Transparency (Clear <-> Tinted)")
                        .font_size(13.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .grid_column(0),
                    TextBlock::new()
                        .text(format!("{pct}% Tinted"))
                        .font_size(12.0)
                        .foreground(Brush::from(accent_info_color()))
                        .grid_column(1),
                ))
                .into(),
            TextBlock::new()
                .text("Adjusts toolbar and edge-to-edge sidebar frosted glass opacity live.")
                .font_size(11.0)
                .foreground(Brush::from(secondary_text_color()))
                .into(),
            Grid::new()
                .columns([
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                ])
                .column_spacing(8.0)
                .keyed_children(stop_views)
                .into(),
        ]);

        let theme_card = setting_card(vec![
            section_title("Theme"),
            Grid::new()
                .columns([
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                ])
                .column_spacing(10.0)
                .children((
                    layout_choice_card(
                        "System",
                        "Match Windows appearance",
                        cfg.theme == ThemePreference::System,
                        context.message(SettingsMessage::SetTheme(ThemePreference::System)),
                        0,
                    ),
                    layout_choice_card(
                        "Light",
                        "Bright frosted glass chrome",
                        cfg.theme == ThemePreference::Light,
                        context.message(SettingsMessage::SetTheme(ThemePreference::Light)),
                        1,
                    ),
                    layout_choice_card(
                        "Dark",
                        "Golden Gate dark glass chrome",
                        cfg.theme == ThemePreference::Dark,
                        context.message(SettingsMessage::SetTheme(ThemePreference::Dark)),
                        2,
                    ),
                ))
                .into(),
        ]);

        let tab_bar_style_card = setting_card(vec![
            section_title("Tab Bar & Website Titles"),
            toggle_setting(
                "Show Color in Compact Tab Bar",
                cfg.show_color_in_compact_tab_bar,
                context.callback(SettingsMessage::ToggleShowColorInCompact),
            ),
            toggle_setting(
                "Always Show Website Titles in Tabs",
                cfg.always_show_website_titles,
                context.callback(SettingsMessage::ToggleAlwaysShowTitles),
            ),
        ]);

        stack_cards(vec![glass_card, theme_card, tab_bar_style_card])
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
            section_title("Tab Bar Layout"),
            Grid::new()
                .columns([
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                    GridLength::Star(1.0),
                ])
                .column_spacing(10.0)
                .children((
                    layout_choice_card(
                        "Compact",
                        "Single-row Golden Gate glass strip",
                        cmp_selected,
                        context.message(SettingsMessage::SetTabBarMode(TabBarMode::Compact)),
                        0,
                    ),
                    layout_choice_card(
                        "Separate",
                        "Floating tab pills below toolbar",
                        sep_selected,
                        context.message(SettingsMessage::SetTabBarMode(TabBarMode::Separate)),
                        1,
                    ),
                    layout_choice_card(
                        "Vertical Tabs",
                        "Edge-to-edge full-height sidebar",
                        vert_selected,
                        context.message(SettingsMessage::SetTabBarMode(TabBarMode::Vertical)),
                        2,
                    ),
                ))
                .into(),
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
            section_title("Tab Behavior"),
            combo_setting(
                "Open pages in tabs instead of windows",
                open_modes,
                cfg.tab_open_behavior.to_index(),
                context.callback(SettingsMessage::SetTabOpenBehavior),
            ),
            toggle_setting(
                "Ctrl+Click opens a link in a new tab",
                cfg.ctrl_click_opens_new_tab,
                context.callback(SettingsMessage::ToggleCtrlClickNewTab),
            ),
            combo_setting(
                "Automatically close tabs",
                close_modes,
                cfg.auto_close_tabs.to_index(),
                context.callback(SettingsMessage::SetAutoCloseTabs),
            ),
        ]);

        let toolbar_card = setting_card(vec![
            section_title("Customizable Toolbar Items"),
            toggle_setting(
                "Sidebar Toggle",
                cfg.toolbar.is_visible(ToolbarItemId::Sidebar),
                context.callback(|v| SettingsMessage::ToggleToolbarItem(ToolbarItemId::Sidebar, v)),
            ),
            toggle_setting(
                "Privacy Report Shield",
                cfg.toolbar.is_visible(ToolbarItemId::PrivacyShield),
                context.callback(|v| {
                    SettingsMessage::ToggleToolbarItem(ToolbarItemId::PrivacyShield, v)
                }),
            ),
            toggle_setting(
                "Share Button",
                cfg.toolbar.is_visible(ToolbarItemId::Share),
                context.callback(|v| SettingsMessage::ToggleToolbarItem(ToolbarItemId::Share, v)),
            ),
            toggle_setting(
                "Split View Button",
                cfg.toolbar.is_visible(ToolbarItemId::SplitView),
                context
                    .callback(|v| SettingsMessage::ToggleToolbarItem(ToolbarItemId::SplitView, v)),
            ),
            toggle_setting(
                "Reader Mode Button",
                cfg.toolbar.is_visible(ToolbarItemId::ReaderMode),
                context
                    .callback(|v| SettingsMessage::ToggleToolbarItem(ToolbarItemId::ReaderMode, v)),
            ),
            toggle_setting(
                "Picture-in-Picture Button",
                cfg.toolbar.is_visible(ToolbarItemId::Pip),
                context.callback(|v| SettingsMessage::ToggleToolbarItem(ToolbarItemId::Pip, v)),
            ),
            toggle_setting(
                "Password Vault Button",
                cfg.toolbar.is_visible(ToolbarItemId::PasswordVault),
                context.callback(|v| {
                    SettingsMessage::ToggleToolbarItem(ToolbarItemId::PasswordVault, v)
                }),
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
                .text("Export or import open tabs and Tahoe Tab Groups as local JSON. Point the folder to Syncthing or OneDrive for optional device sync without cloud lock-in.")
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
        let mut cards: Vec<View> = vec![setting_card(vec![
            section_title("AutoFill"),
            toggle_setting(
                "AutoFill user names and passwords",
                cfg.autofill_enabled,
                context.callback(SettingsMessage::ToggleAutoFillEnabled),
            ),
        ])];

        match status {
            VaultStatus::Uninitialized => {
                cards.push(setting_card(vec![
                    section_title("Encrypted Password Vault — Not Initialized"),
                    TextBlock::new()
                        .text("Protected locally with Argon2id key derivation + AES-256-GCM.")
                        .font_size(12.0)
                        .text_wrapping(TextWrapping::Wrap)
                        .into(),
                    PasswordBox::new()
                        .password(self.master_password_draft.clone())
                        .placeholder_text("Create Master Password")
                        .password_reveal_mode(PasswordRevealMode::Peek)
                        .on_password_changed(context.callback(SettingsMessage::MasterPasswordDraft))
                        .into(),
                    toggle_setting(
                        "Store DPAPI-protected key in Windows Credential Manager for Windows Hello",
                        self.setup_hello_toggle,
                        context.callback(SettingsMessage::ToggleSetupHello),
                    ),
                    Button::new()
                        .height(32.0)
                        .style(ButtonStyle::Accent)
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
                            "Enable Windows Hello Quick Unlock"
                        } else {
                            "Enable Windows Hello Quick Unlock (Hello not configured on OS)"
                        },
                        hello_enrolled,
                        context.callback(SettingsMessage::ToggleHelloEnabled),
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
                    Button::new()
                        .height(30.0)
                        .style(ButtonStyle::Accent)
                        .on_click(context.message(SettingsMessage::SaveCredential))
                        .content(TextBlock::new().text("Save Credential").font_size(12.0))
                        .into(),
                ]));

                let entries = self.services.vault.list_entries().unwrap_or_default();
                let entry_views: Vec<View> = entries
                    .into_iter()
                    .map(|cred| self.render_credential_row(cred, context))
                    .collect();
                let mut list_rows = vec![section_title("Saved Credentials")];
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

                // Encrypted .navi-vault portable export / import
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

                // WebAuthn / Windows Hello Passkeys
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
                                .background(Brush::from(Color::argb(0x10, 0xFF, 0xFF, 0xFF)))
                                .padding(Thickness::new(12.0, 8.0, 12.0, 8.0))
                                .content(
                                    Grid::new()
                                        .columns([GridLength::Star(1.0), GridLength::Auto])
                                        .column_spacing(8.0)
                                        .children((
                                            StackPanel::new().grid_column(0).children((
                                                TextBlock::new()
                                                    .text(format!("{}  ·  {}", pk.rp_id, badge))
                                                    .font_size(12.0)
                                                    .font_weight(FontWeight::SEMI_BOLD),
                                                TextBlock::new()
                                                    .text(pk.username)
                                                    .font_size(11.0)
                                                    .foreground(Brush::from(Color::argb(
                                                        0xBB, 0xFF, 0xFF, 0xFF,
                                                    ))),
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

                // Local Encrypted Payment Cards
                let payment_cards = self.services.vault.list_payment_cards().unwrap_or_default();
                let mut card_rows: Vec<View> = vec![
                    section_title("Local Encrypted Payment Cards (Offline AutoFill)"),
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
                                .background(Brush::from(Color::argb(0x10, 0xFF, 0xFF, 0xFF)))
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
                                                    .font_weight(FontWeight::SEMI_BOLD),
                                                TextBlock::new()
                                                    .text(format!(
                                                        "{}  ·  Exp {}/{}",
                                                        card.cardholder,
                                                        card.exp_month,
                                                        card.exp_year
                                                    ))
                                                    .font_size(11.0)
                                                    .foreground(Brush::from(Color::argb(
                                                        0xBB, 0xFF, 0xFF, 0xFF,
                                                    ))),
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

                // Hide My Email — 100% local +alias generator & tracker
                let aliases = self.services.vault.list_email_aliases().unwrap_or_default();
                let mut alias_rows: Vec<View> = vec![
                    section_title("Hide My Email — Local Alias Generator"),
                    TextBlock::new()
                        .text("Generates and tracks unique +alias labels locally inside your encrypted vault (zero external APIs).")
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
                                .background(Brush::from(Color::argb(0x10, 0xFF, 0xFF, 0xFF)))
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
                                                    .font_weight(FontWeight::SEMI_BOLD),
                                                TextBlock::new()
                                                    .text(format!(
                                                        "{}  ·  {status_tag}",
                                                        alias.site
                                                    ))
                                                    .font_size(11.0)
                                                    .foreground(Brush::from(Color::argb(
                                                        0xBB, 0xFF, 0xFF, 0xFF,
                                                    ))),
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
                                            ToggleSwitch::new()
                                                .is_on(alias.active)
                                                .on_toggled(context.callback(move |v| {
                                                    SettingsMessage::ToggleAliasActive(
                                                        toggle_id.clone(),
                                                        v,
                                                    )
                                                }))
                                                .grid_column(2),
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

    fn render_privacy(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let rule_count = self.services.blocker.rule_count();
        let total = self.services.ledger.total_blocked();

        let tracking_card = setting_card(vec![
            section_title("Website Tracking & Content Blocker"),
            toggle_setting(
                &format!("EasyList / EasyPrivacy Content Blocker ({rule_count} rules active)"),
                self.services.ledger.is_blocker_enabled(),
                context.callback(SettingsMessage::ToggleBlocker),
            ),
            toggle_setting(
                "Prevent cross-site tracking",
                cfg.prevent_cross_site_tracking,
                context.callback(SettingsMessage::TogglePreventCrossSiteTracking),
            ),
            toggle_setting(
                "HTTPS-Only Mode (automatically upgrade insecure requests)",
                self.services.ledger.is_https_only_enabled(),
                context.callback(SettingsMessage::ToggleHttpsOnly),
            ),
            toggle_setting(
                "Block all cookies",
                cfg.block_all_cookies,
                context.callback(SettingsMessage::ToggleBlockAllCookies),
            ),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto])
                .children((
                    TextBlock::new()
                        .text(format!("Trackers prevented from profiling you: {total}"))
                        .font_size(12.0)
                        .vertical_alignment(VerticalAlignment::Center)
                        .grid_column(0),
                    Button::new()
                        .height(30.0)
                        .grid_column(1)
                        .on_click(context.message(SettingsMessage::ClearWebsiteData))
                        .content(
                            TextBlock::new()
                                .text("Manage / Clear Website Data")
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

        let doh_opts: Vec<&str> = DohProvider::ALL.iter().map(|p| p.display_name()).collect();
        let network_privacy_card = setting_card(vec![
            section_title("Private Network, DNS-over-HTTPS (DoH) & Proxy"),
            toggle_setting(
                "Enable Local DNS-over-HTTPS (DoH)",
                cfg.doh_enabled,
                context.callback(SettingsMessage::ToggleDohEnabled),
            ),
            combo_setting(
                "DNS-over-HTTPS Provider",
                doh_opts,
                cfg.doh_provider.to_index(),
                context.callback(SettingsMessage::SetDohProvider),
            ),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto])
                .column_spacing(8.0)
                .children((
                    TextBox::new()
                        .text(self.custom_doh_draft.clone())
                        .placeholder_text("Custom DoH URL (e.g. https://dns.nextdns.io/...)")
                        .on_text_changed(context.callback(SettingsMessage::CustomDohDraft))
                        .grid_column(0),
                    Button::new()
                        .height(32.0)
                        .grid_column(1)
                        .on_click(context.message(SettingsMessage::ApplyCustomDoh))
                        .content(TextBlock::new().text("Save DoH").font_size(12.0)),
                ))
                .into(),
            toggle_setting(
                "Strict Anti-Fingerprinting (Canvas Noise & WebRTC IP Protection)",
                cfg.strict_anti_fingerprinting,
                context.callback(SettingsMessage::ToggleStrictAntiFingerprinting),
            ),
            Grid::new()
                .columns([GridLength::Star(1.0), GridLength::Auto, GridLength::Auto])
                .column_spacing(8.0)
                .children((
                    TextBox::new()
                        .text(self.custom_proxy_draft.clone())
                        .placeholder_text(
                            "Optional proxy (socks5://127.0.0.1:1080 or http://127.0.0.1:8080)",
                        )
                        .on_text_changed(context.callback(SettingsMessage::CustomProxyDraft))
                        .grid_column(0),
                    Button::new()
                        .height(32.0)
                        .grid_column(1)
                        .on_click(context.message(SettingsMessage::ApplyCustomProxy))
                        .content(TextBlock::new().text("Save Proxy").font_size(12.0)),
                    Button::new()
                        .height(32.0)
                        .grid_column(2)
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

        stack_cards(vec![tracking_card, network_privacy_card, ungoogled_card])
    }

    fn render_websites(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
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

        let media_card = setting_card(vec![
            section_title("Media, Pop-ups & Zoom"),
            TextBlock::new()
                .text("Default policies applied when visiting websites.")
                .font_size(11.5)
                .foreground(Brush::from(secondary_text_color()))
                .into(),
            combo_setting(
                "Auto-Play",
                autoplay_opts,
                cfg.auto_play.to_index(),
                context.callback(SettingsMessage::SetAutoPlay),
            ),
            combo_setting(
                "Pop-up Windows",
                popup_opts,
                cfg.popups.to_index(),
                context.callback(SettingsMessage::SetPopups),
            ),
            combo_setting(
                "Page Zoom",
                zoom_opts,
                cfg.page_zoom.to_index(),
                context.callback(SettingsMessage::SetPageZoom),
            ),
        ]);

        let permissions_card = setting_card(vec![
            section_title("Privacy Permissions"),
            combo_setting(
                "Camera",
                perm_opts.clone(),
                cfg.camera_permission.to_index(),
                context.callback(SettingsMessage::SetCameraPermission),
            ),
            combo_setting(
                "Microphone",
                perm_opts.clone(),
                cfg.microphone_permission.to_index(),
                context.callback(SettingsMessage::SetMicrophonePermission),
            ),
            combo_setting(
                "Location",
                perm_opts,
                cfg.location_permission.to_index(),
                context.callback(SettingsMessage::SetLocationPermission),
            ),
        ]);

        stack_cards(vec![media_card, permissions_card])
    }

    fn render_search(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let engines: Vec<&str> = SearchEngine::ALL.iter().map(|e| e.display_name()).collect();

        let engine_card = setting_card(vec![
            section_title("Search Engine"),
            combo_setting(
                "Default Search Engine",
                engines,
                cfg.search_engine.to_index(),
                context.callback(SettingsMessage::SetSearchEngine),
            ),
        ]);

        let smart_card = setting_card(vec![
            section_title("Smart Search Field"),
            toggle_setting(
                "Include search engine suggestions",
                cfg.include_search_suggestions,
                context.callback(SettingsMessage::ToggleSearchSuggestions),
            ),
            toggle_setting(
                "Preload Top Hit in the background",
                cfg.preload_top_hit,
                context.callback(SettingsMessage::TogglePreloadTopHit),
            ),
            toggle_setting(
                "Quick Website Search",
                cfg.quick_website_search,
                context.callback(SettingsMessage::ToggleQuickWebsiteSearch),
            ),
        ]);

        stack_cards(vec![engine_card, smart_card])
    }

    fn render_extensions(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let ext_dir = self.services.user_data_dir.join("Extensions");
        let mut list_rows: Vec<View> = vec![
            section_title("Installed Chrome & Local Extensions"),
            TextBlock::new()
                .text(format!(
                    "Displays Chromium/CEF extensions installed in your profile alongside unpacked folders, .crx packages, and custom .js / .css / .txt scripts in:\n{}",
                    ext_dir.display()
                ))
                .font_size(11.5)
                .text_wrapping(TextWrapping::Wrap)
                .foreground(Brush::from(secondary_text_color()))
                .into(),
            Button::new()
                .height(30.0)
                .on_click(context.message(SettingsMessage::ReloadExtensions))
                .content(
                    TextBlock::new()
                        .text("Refresh Installed Extensions")
                        .font_size(12.0),
                )
                .into(),
        ];

        if self.discovered_extensions.is_empty() {
            list_rows.push(
                TextBlock::new()
                    .text("No Chrome extensions or local scripts found yet.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .into(),
            );
        } else {
            for ext in &self.discovered_extensions {
                let enabled = cfg
                    .extensions
                    .iter()
                    .find(|e| e.filename == ext.id)
                    .is_none_or(|e| e.enabled);
                let ext_id_toggle = ext.id.clone();
                let ext_id_del = ext.id.clone();
                let ext_path_del = ext.path.clone();

                let icon_view: View = if let Some(icon_path) = ext.icon_path.as_ref()
                    && let Ok(img) = Image::new().source_file(icon_path)
                {
                    img.width(26.0).height(26.0).into()
                } else {
                    Border::new()
                        .width(26.0)
                        .height(26.0)
                        .corner_radius(CornerRadius::uniform(7.0))
                        .background(Brush::from(Color::argb(0x36, 0x30, 0xD1, 0x58)))
                        .content(
                            FontIcon::new()
                                .glyph("\u{EA86}")
                                .horizontal_alignment(HorizontalAlignment::Center)
                                .vertical_alignment(VerticalAlignment::Center),
                        )
                        .into()
                };

                let subtitle = if ext.version.is_empty() {
                    ext.kind.clone()
                } else {
                    format!("{}  ·  v{}", ext.kind, ext.version)
                };

                let info = StackPanel::new()
                    .spacing(2.0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(1)
                    .children((
                        TextBlock::new()
                            .text(ext.name.clone())
                            .font_size(12.5)
                            .font_weight(FontWeight::SEMI_BOLD),
                        TextBlock::new()
                            .text(subtitle)
                            .font_size(11.0)
                            .foreground(Brush::from(secondary_text_color())),
                    ));

                let toggle = ToggleSwitch::new()
                    .is_on(enabled)
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(2)
                    .on_toggled(context.callback(move |v| {
                        SettingsMessage::ToggleExtension(ext_id_toggle.clone(), v)
                    }));

                let uninstall_btn = Button::new()
                    .height(28.0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .grid_column(3)
                    .on_click(context.message(SettingsMessage::UninstallExtension(
                        ext_id_del,
                        ext_path_del,
                    )))
                    .content(TextBlock::new().text("Uninstall").font_size(11.0));

                list_rows.push(
                    Border::new()
                        .corner_radius(CornerRadius::uniform(10.0))
                        .background(Brush::from(Color::argb(0x16, 0xFF, 0xFF, 0xFF)))
                        .border_thickness(Thickness::uniform(1.0))
                        .border_brush(Brush::from(Color::argb(0x22, 0xFF, 0xFF, 0xFF)))
                        .padding(Thickness::new(12.0, 10.0, 12.0, 10.0))
                        .content(
                            Grid::new()
                                .columns([
                                    GridLength::Auto,
                                    GridLength::Star(1.0),
                                    GridLength::Auto,
                                    GridLength::Auto,
                                ])
                                .column_spacing(12.0)
                                .vertical_alignment(VerticalAlignment::Center)
                                .children((
                                    Border::new()
                                        .grid_column(0)
                                        .vertical_alignment(VerticalAlignment::Center)
                                        .content(icon_view),
                                    info,
                                    toggle,
                                    uninstall_btn,
                                )),
                        )
                        .into(),
                );
            }
        }

        stack_cards(vec![setting_card(list_rows)])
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
                        .on_click(context.message(SettingsMessage::CreateProfile))
                        .grid_column(1)
                        .content(TextBlock::new().text("Create Profile").font_size(12.0)),
                ))
                .into(),
        ]);

        stack_cards(vec![setting_card(rows), create_card])
    }

    fn render_notifications(
        &self,
        cfg: &BrowserConfigData,
        context: &mut ViewContext<Self>,
    ) -> View {
        let perm_opts: Vec<&str> = SitePermissionPolicy::ALL
            .iter()
            .map(|p| p.display_name())
            .collect();
        let interval_opts: Vec<&str> = NotifyInterval::ALL
            .iter()
            .map(|i| i.display_name())
            .collect();

        let site_card = setting_card(vec![
            section_title("Website Notifications"),
            combo_setting(
                "Allow websites to ask for permission to send notifications",
                perm_opts,
                cfg.notifications_permission.to_index(),
                context.callback(SettingsMessage::SetNotificationsPermission),
            ),
            toggle_setting(
                "Use quieter notification prompts",
                cfg.quiet_notification_requests,
                context.callback(SettingsMessage::ToggleQuietNotifications),
            ),
        ]);

        let mut notify_rows: Vec<View> = vec![
            section_title("Notify Me (Local Page-Change Watcher)"),
            TextBlock::new()
                .text("Track webpages locally and alert when page content changes.")
                .font_size(11.5)
                .foreground(Brush::from(secondary_text_color()))
                .into(),
            combo_setting(
                "Background check interval",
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
                        .on_text_changed(context.callback(SettingsMessage::NewNotifyUrlDraft))
                        .grid_column(0),
                    Button::new()
                        .height(32.0)
                        .style(ButtonStyle::Accent)
                        .on_click(context.message(SettingsMessage::AddNotifyWatcher))
                        .grid_column(1)
                        .content(TextBlock::new().text("Track Page").font_size(12.0)),
                ))
                .into(),
        ];

        if cfg.notify_me_watchers.is_empty() {
            notify_rows.push(
                TextBlock::new()
                    .text("No webpages tracked yet.")
                    .font_size(12.0)
                    .foreground(Brush::from(secondary_text_color()))
                    .into(),
            );
        } else {
            for watcher in &cfg.notify_me_watchers {
                let u_toggle = watcher.url.clone();
                let u_del = watcher.url.clone();
                notify_rows.push(
                    Border::new()
                        .corner_radius(CornerRadius::uniform(8.0))
                        .background(Brush::from(Color::argb(0x14, 0xFF, 0xFF, 0xFF)))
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
                                        .vertical_alignment(VerticalAlignment::Center)
                                        .grid_column(0),
                                    ToggleSwitch::new()
                                        .is_on(watcher.enabled)
                                        .on_toggled(context.callback(move |v| {
                                            SettingsMessage::ToggleNotifyWatcher(
                                                u_toggle.clone(),
                                                v,
                                            )
                                        }))
                                        .grid_column(1),
                                    Button::new()
                                        .height(26.0)
                                        .style(ButtonStyle::Subtle)
                                        .on_click(
                                            context.message(SettingsMessage::RemoveNotifyWatcher(
                                                u_del,
                                            )),
                                        )
                                        .grid_column(2)
                                        .content(TextBlock::new().text("Remove").font_size(11.0)),
                                )),
                        )
                        .into(),
                );
            }
        }

        stack_cards(vec![site_card, setting_card(notify_rows)])
    }

    fn render_advanced(&self, cfg: &BrowserConfigData, context: &mut ViewContext<Self>) -> View {
        let font_sizes: Vec<&str> = MinimumFontSize::ALL
            .iter()
            .map(|f| f.display_name())
            .collect();

        let search_and_a11y = setting_card(vec![
            section_title("Smart Search Field & Accessibility"),
            toggle_setting(
                "Show full website address",
                cfg.show_full_url,
                context.callback(SettingsMessage::ToggleFullUrl),
            ),
            combo_setting(
                "Never use font sizes smaller than",
                font_sizes,
                cfg.min_font_size.to_index(),
                context.callback(SettingsMessage::SetMinFontSize),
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
                context.callback(SettingsMessage::ToggleDevMode),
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

fn stack_cards(cards: Vec<View>) -> View {
    let keyed: Vec<(Key, View)> = cards
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    StackPanel::new().spacing(14.0).keyed_children(keyed).into()
}

fn setting_card(rows: Vec<View>) -> View {
    let keyed: Vec<(Key, View)> = rows
        .into_iter()
        .enumerate()
        .map(|(i, v)| (Key::from(i), v))
        .collect();
    let (bg, border) = if settings_is_light() {
        (Color::rgb(0xFF, 0xFF, 0xFF), Color::rgb(0xD2, 0xD2, 0xD7))
    } else {
        (
            Color::argb(0x16, 0xFF, 0xFF, 0xFF),
            Color::argb(0x22, 0xFF, 0xFF, 0xFF),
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
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .column_spacing(12.0)
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            TextBlock::new()
                .text(label)
                .font_size(12.0)
                .foreground(Brush::from(primary_text_color()))
                .text_wrapping(TextWrapping::Wrap)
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

fn toggle_setting(label: &str, is_on: bool, on_toggled: windows_reactor::Callback<bool>) -> View {
    Grid::new()
        .columns([GridLength::Star(1.0), GridLength::Auto])
        .vertical_alignment(VerticalAlignment::Center)
        .children((
            TextBlock::new()
                .text(label)
                .font_size(12.0)
                .foreground(Brush::from(primary_text_color()))
                .text_wrapping(TextWrapping::Wrap)
                .vertical_alignment(VerticalAlignment::Center)
                .grid_column(0),
            ToggleSwitch::new()
                .is_on(is_on)
                .on_toggled(on_toggled)
                .grid_column(1),
        ))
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
