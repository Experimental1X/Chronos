//! Multi-pane macOS Tahoe Safari Settings window (`General`, `Tabs`,
//! `AutoFill & Passwords`, `Privacy`, `Advanced`).

use std::sync::atomic::Ordering;

use windows_reactor::{
    Border, Brush, Button, ButtonStyle, ChildrenControl, Color, ComboBox, Component,
    ComponentContext, ContentControl, CornerRadius, FontIcon, FontWeight, Grid, GridChildExt,
    GridLength, HorizontalAlignment, Key, LayoutControl, Orientation, PasswordBox,
    PasswordRevealMode, ScrollBarVisibility, ScrollViewer, StackPanel, Symbol, SymbolIcon,
    TextBlock, TextBox, TextWrapping, Thickness, ToggleSwitch, VerticalAlignment, View,
    ViewContext, WindowBackdrop, WindowTheme, WindowVisuals,
};

use crate::engine::process;
use crate::state::{AppServices, CrossWindowCommand, START_PAGE_TOKEN, SearchEngine, SettingsPane};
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
    HomeUrlDraft(String),
    ApplyHomeUrl,
    ResetHomeUrl,
    ToggleShowFavorites(bool),
    ToggleShowPrivacyStart(bool),
    SetTabBarMode(TabBarMode),
    SetGlassTint(f64),
    ToggleToolbarItem(ToolbarItemId, bool),
    ResetToolbar,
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
    ToggleReveal(i64),
    ToggleBlocker(bool),
    ToggleHttpsOnly(bool),
    ClearPrivacyStats,
    ToggleFullUrl(bool),
    ToggleDevMode(bool),
    OpenDevTools,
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
        Self {
            services: input.services.clone(),
            active_pane: input.initial_pane,
            home_draft: cfg.home_url,
            master_password_draft: String::new(),
            setup_hello_toggle: true,
            new_origin_draft: String::new(),
            new_user_draft: String::new(),
            new_pass_draft: String::new(),
            revealed_ids: Vec::new(),
            status_message: None,
            native_window: None,
            hello_busy: false,
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        context.window_visuals(
            WindowVisuals::new()
                .backdrop(WindowBackdrop::Acrylic)
                .client_size(840.0, 650.0)
                .theme(WindowTheme::System),
        );
        context.window_title("Chronos Navi — Settings");

        let cfg = self.services.snapshot_config();

        let pane_tabs: Vec<(Key, View)> = SettingsPane::ALL
            .into_iter()
            .map(|pane| {
                let selected = self.active_pane == pane;
                let bg = if selected {
                    Color::argb(0x36, 0x0A, 0x84, 0xFF)
                } else {
                    Color::argb(0x0D, 0xFF, 0xFF, 0xFF)
                };
                let border = if selected {
                    Color::argb(0x80, 0x5A, 0xAD, 0xFF)
                } else {
                    Color::argb(0x1E, 0xFF, 0xFF, 0xFF)
                };

                let icon: View = match pane {
                    SettingsPane::General => SymbolIcon::new().symbol(Symbol::Setting).into(),
                    SettingsPane::Appearance => FontIcon::new().glyph("\u{E790}").into(),
                    SettingsPane::Tabs => SymbolIcon::new().symbol(Symbol::TwoPage).into(),
                    SettingsPane::AutoFill => FontIcon::new().glyph("\u{E72E}").into(),
                    SettingsPane::Privacy => FontIcon::new().glyph("\u{EA18}").into(),
                    SettingsPane::Advanced => SymbolIcon::new().symbol(Symbol::Repair).into(),
                };

                let btn = Button::new()
                    .width(118.0)
                    .height(54.0)
                    .style(ButtonStyle::Subtle)
                    .on_click(context.message(SettingsMessage::SelectPane(pane)))
                    .content(
                        StackPanel::new()
                            .spacing(4.0)
                            .horizontal_alignment(HorizontalAlignment::Center)
                            .vertical_alignment(VerticalAlignment::Center)
                            .children((icon, TextBlock::new().text(pane.label()).font_size(11.0))),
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

        let top_nav = Border::new()
            .padding(Thickness::new(16.0, 12.0, 16.0, 12.0))
            .background(Brush::from(Color::argb(0x22, 0xFF, 0xFF, 0xFF)))
            .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
            .border_brush(Brush::from(Color::argb(0x20, 0xFF, 0xFF, 0xFF)))
            .grid_row(0)
            .content(
                StackPanel::new()
                    .orientation(Orientation::Horizontal)
                    .spacing(10.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .keyed_children(pane_tabs),
            );

        let body_content = match self.active_pane {
            SettingsPane::General => self.render_general(&cfg, context),
            SettingsPane::Appearance => self.render_appearance(&cfg, context),
            SettingsPane::Tabs => self.render_tabs(&cfg, context),
            SettingsPane::AutoFill => self.render_autofill(context),
            SettingsPane::Privacy => self.render_privacy(context),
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
                            .unwrap_or_else(|| "Chronos Navi 0.2.0 — Changes apply live.".into()),
                    )
                    .font_size(11.0)
                    .foreground(Brush::from(Color::argb(0xAA, 0xFF, 0xFF, 0xFF)))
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

        Grid::new()
            .rows([GridLength::Auto, GridLength::Star(1.0), GridLength::Auto])
            .children((top_nav, body_scroll, footer))
    }

    fn update(&mut self, msg: Self::Message, context: &ComponentContext<Self>) {
        if self.native_window.is_none() {
            self.native_window = host::claim_matching_window("Settings");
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
            SettingsMessage::ToggleShowFavorites(v) => {
                self.services
                    .update_config(|c| c.show_favorites_on_start = v);
            }
            SettingsMessage::ToggleShowPrivacyStart(v) => {
                self.services.update_config(|c| c.show_privacy_on_start = v);
            }
            SettingsMessage::SetTabBarMode(mode) => {
                self.services.update_config(|c| c.tab_bar_mode = mode);
                self.status_message = Some(format!("Tab layout switched to {}", mode.label()));
            }
            SettingsMessage::SetGlassTint(tint) => {
                let clamped = tint.clamp(0.0, 1.0);
                self.services.update_config(|c| c.glass_tint = clamped);
                let pct = (clamped * 100.0).round() as u32;
                self.status_message = Some(format!("Liquid Glass tint set to {pct}%."));
            }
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
            SettingsMessage::ToggleReveal(id) => {
                if let Some(pos) = self.revealed_ids.iter().position(|&x| x == id) {
                    self.revealed_ids.remove(pos);
                } else {
                    self.revealed_ids.push(id);
                }
            }
            SettingsMessage::ToggleBlocker(v) => {
                self.services.ledger.set_blocker_enabled(v);
            }
            SettingsMessage::ToggleHttpsOnly(v) => {
                self.services.ledger.set_https_only_enabled(v);
            }
            SettingsMessage::ClearPrivacyStats => {
                self.services.ledger.clear_stats();
                self.status_message = Some("Privacy Report counters cleared.".into());
            }
            SettingsMessage::ToggleFullUrl(v) => {
                self.services.update_config(|c| c.show_full_url = v);
            }
            SettingsMessage::ToggleDevMode(v) => {
                self.services.update_config(|c| c.developer_mode = v);
            }
            SettingsMessage::OpenDevTools => {
                self.services.push_command(CrossWindowCommand::OpenDevTools);
                self.status_message =
                    Some("Requested Chromium Web Inspector on active tab.".into());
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
    fn render_general(
        &self,
        cfg: &crate::state::BrowserConfigData,
        context: &mut ViewContext<Self>,
    ) -> View {
        let engines: Vec<&str> = SearchEngine::ALL.iter().map(|e| e.display_name()).collect();

        let search_row = setting_card(vec![
            TextBlock::new()
                .text("Search Engine")
                .font_size(13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
            ComboBox::new()
                .items_source(engines)
                .selected_index(Some(cfg.search_engine.to_index()))
                .on_selection_changed(context.callback(SettingsMessage::SetSearchEngine))
                .into(),
        ]);

        let home_row = setting_card(vec![
            TextBlock::new()
                .text("Homepage")
                .font_size(13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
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

        let start_page_card = setting_card(vec![
            TextBlock::new()
                .text("Start Page Customization")
                .font_size(13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
            toggle_setting(
                "Show Favorites grid on Start Page",
                cfg.show_favorites_on_start,
                context.callback(SettingsMessage::ToggleShowFavorites),
            ),
            toggle_setting(
                "Show Privacy Report card on Start Page",
                cfg.show_privacy_on_start,
                context.callback(SettingsMessage::ToggleShowPrivacyStart),
            ),
        ]);

        stack_cards(vec![search_row, home_row, start_page_card])
    }

    fn render_appearance(
        &self,
        cfg: &crate::state::BrowserConfigData,
        context: &mut ViewContext<Self>,
    ) -> View {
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
                        .foreground(Brush::from(Color::argb(0xCC, 0x64, 0xD2, 0xFF)))
                        .grid_column(1),
                ))
                .into(),
            TextBlock::new()
                .text("Adjusts toolbar and edge-to-edge sidebar frosted glass opacity live.")
                .font_size(11.0)
                .foreground(Brush::from(Color::argb(0xAA, 0xFF, 0xFF, 0xFF)))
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

        let layout_card = self.render_tab_layout_card(cfg, context);
        StackPanel::new()
            .spacing(16.0)
            .children((glass_card, layout_card))
            .into()
    }

    fn render_tab_layout_card(
        &self,
        cfg: &crate::state::BrowserConfigData,
        context: &mut ViewContext<Self>,
    ) -> View {
        let sep_selected = cfg.tab_bar_mode == TabBarMode::Separate;
        let cmp_selected = cfg.tab_bar_mode == TabBarMode::Compact;
        let vert_selected = cfg.tab_bar_mode == TabBarMode::Vertical;

        setting_card(vec![
            TextBlock::new()
                .text("Tab Bar Layout")
                .font_size(13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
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

    fn render_tabs(
        &self,
        cfg: &crate::state::BrowserConfigData,
        context: &mut ViewContext<Self>,
    ) -> View {
        let layout_card = self.render_tab_layout_card(cfg, context);

        let toolbar_card = setting_card(vec![
            TextBlock::new()
                .text("Customizable Toolbar Items")
                .font_size(13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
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

        stack_cards(vec![layout_card, toolbar_card])
    }

    fn render_autofill(&self, context: &mut ViewContext<Self>) -> View {
        let status = self.services.vault.status();
        let mut cards: Vec<View> = Vec::new();

        match status {
            VaultStatus::Uninitialized => {
                cards.push(setting_card(vec![
                    TextBlock::new()
                        .text("Create Offline Password Vault")
                        .font_size(14.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .into(),
                    TextBlock::new()
                        .text("Protected locally with Argon2id key derivation + AES-256-GCM.")
                        .font_size(12.0)
                        .text_wrapping(TextWrapping::Wrap)
                        .into(),
                    PasswordBox::new()
                        .password(self.master_password_draft.clone())
                        .placeholder_text("Master Password")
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
                    TextBlock::new()
                        .text("Vault Locked")
                        .font_size(14.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .into(),
                    PasswordBox::new()
                        .password(self.master_password_draft.clone())
                        .placeholder_text("Master Password")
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
                                .text(format!("Vault Unlocked ({entry_count} credentials)"))
                                .font_size(14.0)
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
                    TextBlock::new()
                        .text("Add Password")
                        .font_size(13.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .into(),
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
                let mut list_rows = vec![
                    TextBlock::new()
                        .text("Saved Passwords")
                        .font_size(13.0)
                        .font_weight(FontWeight::SEMI_BOLD)
                        .into(),
                ];
                if entry_views.is_empty() {
                    list_rows.push(
                        TextBlock::new()
                            .text("No passwords saved yet.")
                            .font_size(12.0)
                            .foreground(Brush::from(Color::argb(0x99, 0xFF, 0xFF, 0xFF)))
                            .into(),
                    );
                } else {
                    list_rows.extend(entry_views);
                }
                cards.push(setting_card(list_rows));
            }
        }

        stack_cards(cards)
    }

    fn render_credential_row(&self, cred: Credential, context: &mut ViewContext<Self>) -> View {
        let id = cred.id.unwrap_or_default();
        let revealed = self.revealed_ids.contains(&id);
        let secret_text = if revealed {
            cred.password
        } else {
            "••••••••••••".to_owned()
        };

        Border::new()
            .corner_radius(CornerRadius::uniform(8.0))
            .background(Brush::from(Color::argb(0x10, 0xFF, 0xFF, 0xFF)))
            .padding(Thickness::new(12.0, 8.0, 12.0, 8.0))
            .content(
                Grid::new()
                    .columns([GridLength::Star(1.0), GridLength::Auto, GridLength::Auto])
                    .column_spacing(8.0)
                    .children((
                        StackPanel::new().grid_column(0).children((
                            TextBlock::new()
                                .text(cred.origin)
                                .font_size(12.0)
                                .font_weight(FontWeight::SEMI_BOLD),
                            TextBlock::new()
                                .text(format!("{}   ·   {secret_text}", cred.username))
                                .font_size(11.0)
                                .foreground(Brush::from(Color::argb(0xBB, 0xFF, 0xFF, 0xFF))),
                        )),
                        Button::new()
                            .height(26.0)
                            .grid_column(1)
                            .on_click(context.message(SettingsMessage::ToggleReveal(id)))
                            .content(
                                TextBlock::new()
                                    .text(if revealed { "Hide" } else { "Reveal" })
                                    .font_size(11.0),
                            ),
                        Button::new()
                            .height(26.0)
                            .grid_column(2)
                            .on_click(context.message(SettingsMessage::DeleteCredential(id)))
                            .content(TextBlock::new().text("Delete").font_size(11.0)),
                    )),
            )
            .into()
    }

    fn render_privacy(&self, context: &mut ViewContext<Self>) -> View {
        let rule_count = self.services.blocker.rule_count();
        let total = self.services.ledger.total_blocked();

        let tracking_card = setting_card(vec![
            TextBlock::new()
                .text("Web Privacy & Tracker Blocking")
                .font_size(13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
            toggle_setting(
                &format!("Built-in Tracker & Fingerprinting Blocker ({rule_count} rules active)"),
                self.services.ledger.is_blocker_enabled(),
                context.callback(SettingsMessage::ToggleBlocker),
            ),
            toggle_setting(
                "HTTPS-Only Mode (automatically upgrade insecure requests)",
                self.services.ledger.is_https_only_enabled(),
                context.callback(SettingsMessage::ToggleHttpsOnly),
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
                        .height(28.0)
                        .grid_column(1)
                        .on_click(context.message(SettingsMessage::ClearPrivacyStats))
                        .content(TextBlock::new().text("Clear Stats").font_size(12.0)),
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
            TextBlock::new()
                .text("Ungoogled Engine Hardening")
                .font_size(13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
            TextBlock::new()
                .text(flags_preview)
                .font_size(11.0)
                .text_wrapping(TextWrapping::Wrap)
                .foreground(Brush::from(Color::argb(0xAA, 0xFF, 0xFF, 0xFF)))
                .into(),
        ]);

        stack_cards(vec![tracking_card, ungoogled_card])
    }

    fn render_advanced(
        &self,
        cfg: &crate::state::BrowserConfigData,
        context: &mut ViewContext<Self>,
    ) -> View {
        let display_card = setting_card(vec![
            TextBlock::new()
                .text("Smart Search Field & Developer Tools")
                .font_size(13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
            toggle_setting(
                "Show full website address",
                cfg.show_full_url,
                context.callback(SettingsMessage::ToggleFullUrl),
            ),
            toggle_setting(
                "Enable Web Inspector & Developer features",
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
            TextBlock::new()
                .text("Local Profile & Encrypted Storage")
                .font_size(13.0)
                .font_weight(FontWeight::SEMI_BOLD)
                .into(),
            TextBlock::new()
                .text(format!(
                    "Data Directory: {}\nCustom EasyList file: {}",
                    self.services.user_data_dir.display(),
                    self.services.user_data_dir.join("filters.txt").display()
                ))
                .font_size(11.0)
                .text_wrapping(TextWrapping::Wrap)
                .foreground(Brush::from(Color::argb(0xBB, 0xFF, 0xFF, 0xFF)))
                .into(),
        ]);

        stack_cards(vec![display_card, storage_card])
    }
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
    Border::new()
        .corner_radius(CornerRadius::uniform(12.0))
        .background(Brush::from(Color::argb(0x16, 0xFF, 0xFF, 0xFF)))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(Brush::from(Color::argb(0x22, 0xFF, 0xFF, 0xFF)))
        .padding(Thickness::uniform(16.0))
        .content(StackPanel::new().spacing(10.0).keyed_children(keyed))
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
    let bg = if selected {
        Color::argb(0x30, 0x0A, 0x84, 0xFF)
    } else {
        Color::argb(0x0C, 0xFF, 0xFF, 0xFF)
    };
    let border = if selected {
        Color::argb(0x90, 0x5A, 0xAD, 0xFF)
    } else {
        Color::argb(0x22, 0xFF, 0xFF, 0xFF)
    };

    Border::new()
        .corner_radius(CornerRadius::uniform(10.0))
        .background(Brush::from(bg))
        .border_thickness(Thickness::uniform(1.0))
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
                            .font_weight(FontWeight::SEMI_BOLD),
                        TextBlock::new()
                            .text(desc)
                            .font_size(11.0)
                            .text_wrapping(TextWrapping::Wrap)
                            .foreground(Brush::from(Color::argb(0xAA, 0xFF, 0xFF, 0xFF))),
                    )),
                ),
        )
        .into()
}
