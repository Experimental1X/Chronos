//! Multi-tab management, colored Tahoe Tab Groups, Split View, and customizable
//! toolbar state for Chronos Navi windows.

use serde::{Deserialize, Serialize};

use crate::window::host::NativeWindow;

/// Monotonic per-tab identifier unique within the process.
pub type TabId = u64;
/// Monotonic per-group identifier within a window.
pub type GroupId = u64;

/// macOS Tahoe Safari tab bar layout modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TabBarMode {
    /// Classic two-tier bar (48 DIP Golden Gate toolbar + 38 DIP floating tab strip).
    Separate,
    /// Golden Gate compact glass bar merging URL pill + tabs into one 48 DIP strip.
    #[default]
    Compact,
    /// macOS 27.3 edge-to-edge sidebar hosting Vertical Tabs beside a clean 48 DIP bar.
    Vertical,
}

impl TabBarMode {
    /// Logical DIP height of the top navigation bar row.
    pub fn top_bar_height(self) -> f64 {
        match self {
            Self::Separate => 48.0,
            Self::Compact => 48.0,
            Self::Vertical => 48.0,
        }
    }

    /// Logical DIP height of the floating tab strip row below the top bar.
    pub fn tab_strip_height(self) -> f64 {
        match self {
            Self::Separate => 38.0,
            Self::Compact | Self::Vertical => 0.0,
        }
    }

    /// Logical DIP height occupied above the Chromium viewport.
    pub fn top_chrome_height(self) -> f64 {
        self.top_bar_height() + self.tab_strip_height()
    }

    /// Cycles Compact -> Separate -> Vertical -> Compact.
    pub fn next(self) -> Self {
        match self {
            Self::Compact => Self::Separate,
            Self::Separate => Self::Vertical,
            Self::Vertical => Self::Compact,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Separate => "Separate",
            Self::Compact => "Compact",
            Self::Vertical => "Vertical Tabs",
        }
    }
}

/// Tahoe swatch palette for collapsible tab groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TabGroupColor {
    #[default]
    Blue,
    Purple,
    Pink,
    Orange,
    Green,
    Teal,
    Indigo,
}

impl TabGroupColor {
    pub fn next(self) -> Self {
        match self {
            Self::Blue => Self::Purple,
            Self::Purple => Self::Pink,
            Self::Pink => Self::Orange,
            Self::Orange => Self::Green,
            Self::Green => Self::Teal,
            Self::Teal => Self::Indigo,
            Self::Indigo => Self::Blue,
        }
    }

    pub fn rgb(self) -> (u8, u8, u8) {
        match self {
            Self::Blue => (10, 132, 255),
            Self::Purple => (191, 90, 242),
            Self::Pink => (255, 55, 95),
            Self::Orange => (255, 159, 10),
            Self::Green => (48, 209, 88),
            Self::Teal => (100, 210, 255),
            Self::Indigo => (94, 92, 230),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Pink => "Pink",
            Self::Orange => "Orange",
            Self::Green => "Green",
            Self::Teal => "Teal",
            Self::Indigo => "Indigo",
        }
    }
}

/// Collapsible colored Tab Group inside a browser window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabGroup {
    pub id: GroupId,
    pub name: String,
    pub color: TabGroupColor,
    pub collapsed: bool,
}

/// Per-tab navigation and presentation state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabRecord {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub is_loading: bool,
    pub load_progress_milli: u16,
    pub reader_active: bool,
    pub pip_active: bool,
    pub zoom_percent: u32,
    pub zapper_active: bool,
    pub is_private: bool,
    pub group_id: Option<GroupId>,
    pub cef_window: Option<NativeWindow>,
    pub thumbnail_path: Option<std::path::PathBuf>,
    pub favicon_path: Option<std::path::PathBuf>,
}

impl TabRecord {
    pub fn new(
        id: TabId,
        url: impl Into<String>,
        is_private: bool,
        group_id: Option<GroupId>,
    ) -> Self {
        let url_str = url.into();
        let initial_title = if is_private {
            "Private Browsing".to_owned()
        } else if url_str.starts_with("data:") {
            "Start Page".to_owned()
        } else {
            "New Tab".to_owned()
        };
        Self {
            id,
            title: initial_title,
            url: url_str,
            can_go_back: false,
            can_go_forward: false,
            is_loading: false,
            load_progress_milli: 0,
            reader_active: false,
            pip_active: false,
            zoom_percent: 100,
            zapper_active: false,
            is_private,
            group_id,
            cef_window: None,
            thumbnail_path: None,
            favicon_path: None,
        }
    }

    pub fn display_title(&self) -> &str {
        let trimmed = self.title.trim();
        if trimmed.is_empty() {
            if self.is_private {
                "Private Tab"
            } else {
                "Start Page"
            }
        } else {
            trimmed
        }
    }
}

/// Side-by-side dual viewport pairing inside a single window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitViewState {
    pub primary_tab_id: TabId,
    pub secondary_tab_id: TabId,
    pub ratio: f64,
}

/// Optional customizable items available in the Safari toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolbarItemId {
    Sidebar,
    PrivacyShield,
    SplitView,
    ReaderMode,
    Pip,
    PasswordVault,
    Share,
    TabOverview,
}

/// User-customizable Safari toolbar visibility flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolbarConfig {
    pub show_sidebar: bool,
    pub show_privacy_shield: bool,
    pub show_split_view: bool,
    pub show_reader_mode: bool,
    pub show_pip: bool,
    pub show_vault: bool,
    pub show_share: bool,
    pub show_tab_overview: bool,
}

impl Default for ToolbarConfig {
    fn default() -> Self {
        Self {
            show_sidebar: true,
            show_privacy_shield: true,
            show_split_view: true,
            show_reader_mode: false,
            show_pip: false,
            show_vault: false,
            show_share: true,
            show_tab_overview: true,
        }
    }
}

impl ToolbarConfig {
    pub fn is_visible(&self, item: ToolbarItemId) -> bool {
        match item {
            ToolbarItemId::Sidebar => self.show_sidebar,
            ToolbarItemId::PrivacyShield => self.show_privacy_shield,
            ToolbarItemId::SplitView => self.show_split_view,
            ToolbarItemId::ReaderMode => self.show_reader_mode,
            ToolbarItemId::Pip => self.show_pip,
            ToolbarItemId::PasswordVault => self.show_vault,
            ToolbarItemId::Share => self.show_share,
            ToolbarItemId::TabOverview => self.show_tab_overview,
        }
    }

    pub fn toggle(&mut self, item: ToolbarItemId) {
        let slot = match item {
            ToolbarItemId::Sidebar => &mut self.show_sidebar,
            ToolbarItemId::PrivacyShield => &mut self.show_privacy_shield,
            ToolbarItemId::SplitView => &mut self.show_split_view,
            ToolbarItemId::ReaderMode => &mut self.show_reader_mode,
            ToolbarItemId::Pip => &mut self.show_pip,
            ToolbarItemId::PasswordVault => &mut self.show_vault,
            ToolbarItemId::Share => &mut self.show_share,
            ToolbarItemId::TabOverview => &mut self.show_tab_overview,
        };
        *slot = !*slot;
    }

    pub fn reset_defaults(&mut self) {
        *self = Self::default();
    }
}

/// Result of closing a tab inside a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseTabOutcome {
    Switched { next_active_id: TabId },
    LastTabClosed,
}

/// Result of pressing the Split View button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitViewToggleOutcome {
    Disabled,
    EnabledExisting { primary: TabId, secondary: TabId },
    SpawnedSecondary { primary: TabId, secondary: TabId },
}

/// Per-window multi-tab, group, and Split View coordinator.
#[derive(Debug, Clone)]
pub struct TabManager {
    tabs: Vec<TabRecord>,
    groups: Vec<TabGroup>,
    active_tab_id: TabId,
    split_view: Option<SplitViewState>,
    is_private_window: bool,
    next_id: u64,
    next_group_id: u64,
}

impl TabManager {
    pub fn new(initial_tab_id: TabId, initial_url: impl Into<String>, is_private: bool) -> Self {
        let tab = TabRecord::new(initial_tab_id, initial_url, is_private, None);
        Self {
            tabs: vec![tab],
            groups: Vec::new(),
            active_tab_id: initial_tab_id,
            split_view: None,
            is_private_window: is_private,
            next_id: initial_tab_id + 1,
            next_group_id: 1,
        }
    }

    pub fn allocate_id(&mut self) -> TabId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn tabs(&self) -> &[TabRecord] {
        &self.tabs
    }

    pub fn groups(&self) -> &[TabGroup] {
        &self.groups
    }

    pub fn active_tab_id(&self) -> TabId {
        self.active_tab_id
    }

    pub fn split_view(&self) -> Option<SplitViewState> {
        self.split_view
    }

    pub fn is_private_window(&self) -> bool {
        self.is_private_window
    }

    pub fn active_tab(&self) -> Option<&TabRecord> {
        self.tab_by_id(self.active_tab_id)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabRecord> {
        self.tab_by_id_mut(self.active_tab_id)
    }

    pub fn tab_by_id(&self, id: TabId) -> Option<&TabRecord> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn tab_by_id_mut(&mut self, id: TabId) -> Option<&mut TabRecord> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// Stores a freshly captured live thumbnail path for `id`, returning the
    /// previous thumbnail path (if any) so the caller can clean it up.
    pub fn set_tab_thumbnail(
        &mut self,
        id: TabId,
        path: std::path::PathBuf,
    ) -> Option<std::path::PathBuf> {
        let tab = self.tab_by_id_mut(id)?;
        tab.thumbnail_path.replace(path)
    }

    /// Stores the cached favicon image path for `id`.
    pub fn set_tab_favicon(&mut self, id: TabId, path: std::path::PathBuf) {
        if let Some(tab) = self.tab_by_id_mut(id) {
            tab.favicon_path = Some(path);
        }
    }

    /// Opens `tab_id` side-by-side in Split View with the current active tab
    /// (or spawns `fallback_new_id` if `tab_id` is already the active/only tab).
    pub fn open_tab_in_split_view(
        &mut self,
        tab_id: TabId,
        fallback_new_id: TabId,
        fallback_url: &str,
    ) {
        let active_id = self.active_tab_id();
        if tab_id != active_id {
            self.split_view = Some(SplitViewState {
                primary_tab_id: active_id,
                secondary_tab_id: tab_id,
                ratio: 0.5,
            });
            return;
        }
        if let Some(other) = self.tabs.iter().find(|t| t.id != tab_id).map(|t| t.id) {
            self.split_view = Some(SplitViewState {
                primary_tab_id: tab_id,
                secondary_tab_id: other,
                ratio: 0.5,
            });
        } else {
            self.push_created_tab(fallback_new_id, fallback_url.to_owned(), None, false);
            self.split_view = Some(SplitViewState {
                primary_tab_id: tab_id,
                secondary_tab_id: fallback_new_id,
                ratio: 0.5,
            });
        }
    }

    pub fn group_by_id(&self, id: GroupId) -> Option<&TabGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn push_created_tab(
        &mut self,
        id: TabId,
        url: impl Into<String>,
        group_id: Option<GroupId>,
        activate: bool,
    ) {
        if id >= self.next_id {
            self.next_id = id + 1;
        }
        let tab = TabRecord::new(id, url, self.is_private_window, group_id);
        self.tabs.push(tab);
        if activate {
            self.active_tab_id = id;
        }
        if let Some(gid) = group_id
            && let Some(group) = self.groups.iter_mut().find(|g| g.id == gid)
        {
            group.collapsed = false;
        }
    }

    pub fn switch_to(&mut self, id: TabId) -> bool {
        let Some(pos) = self.tabs.iter().position(|t| t.id == id) else {
            return false;
        };
        self.active_tab_id = id;
        if let Some(gid) = self.tabs[pos].group_id
            && let Some(group) = self.groups.iter_mut().find(|g| g.id == gid)
        {
            group.collapsed = false;
        }
        true
    }

    pub fn cycle(&mut self, forward: bool) -> Option<TabId> {
        if self.tabs.len() <= 1 {
            return None;
        }
        let idx = self
            .tabs
            .iter()
            .position(|t| t.id == self.active_tab_id)
            .unwrap_or(0);
        let next_idx = if forward {
            (idx + 1) % self.tabs.len()
        } else if idx == 0 {
            self.tabs.len() - 1
        } else {
            idx - 1
        };
        let next_id = self.tabs[next_idx].id;
        self.switch_to(next_id);
        Some(next_id)
    }

    pub fn close_tab(&mut self, id: TabId) -> CloseTabOutcome {
        let Some(pos) = self.tabs.iter().position(|t| t.id == id) else {
            return CloseTabOutcome::Switched {
                next_active_id: self.active_tab_id,
            };
        };

        if let Some(split) = self.split_view
            && (split.primary_tab_id == id || split.secondary_tab_id == id)
        {
            self.split_view = None;
        }

        self.tabs.remove(pos);
        if self.tabs.is_empty() {
            return CloseTabOutcome::LastTabClosed;
        }

        if self.active_tab_id == id {
            let next_pos = pos.min(self.tabs.len() - 1);
            self.active_tab_id = self.tabs[next_pos].id;
        }
        CloseTabOutcome::Switched {
            next_active_id: self.active_tab_id,
        }
    }

    /// Creates a new Tab Group or moves `tab_id` into an existing group.
    pub fn create_group(
        &mut self,
        name: impl Into<String>,
        color: TabGroupColor,
        tab_id: TabId,
    ) -> GroupId {
        let gid = self.next_group_id;
        self.next_group_id += 1;
        let label = name.into();
        self.groups.push(TabGroup {
            id: gid,
            name: if label.trim().is_empty() {
                format!("Group {gid}")
            } else {
                label
            },
            color,
            collapsed: false,
        });
        if let Some(tab) = self.tab_by_id_mut(tab_id) {
            tab.group_id = Some(gid);
        }
        gid
    }

    pub fn assign_to_group(&mut self, tab_id: TabId, group_id: Option<GroupId>) {
        if let Some(tab) = self.tab_by_id_mut(tab_id) {
            tab.group_id = group_id;
        }
        self.groups.retain(|g| {
            self.tabs.iter().any(|t| t.group_id == Some(g.id)) || Some(g.id) == group_id
        });
    }

    pub fn toggle_group_collapsed(&mut self, group_id: GroupId) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == group_id) {
            group.collapsed = !group.collapsed;
        }
    }

    pub fn cycle_group_color(&mut self, group_id: GroupId) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == group_id) {
            group.color = group.color.next();
        }
    }

    /// Toggles Split View: exits if already active, pairs with the adjacent tab if
    /// 2+ tabs exist, or spawns a new side-by-side tab using `spawn_id`.
    pub fn toggle_split_view(
        &mut self,
        spawn_id: TabId,
        new_tab_url: &str,
    ) -> SplitViewToggleOutcome {
        if self.split_view.is_some() {
            self.split_view = None;
            return SplitViewToggleOutcome::Disabled;
        }

        let primary = self.active_tab_id;
        if let Some(other) = self.tabs.iter().find(|t| t.id != primary).map(|t| t.id) {
            self.split_view = Some(SplitViewState {
                primary_tab_id: primary,
                secondary_tab_id: other,
                ratio: 0.5,
            });
            return SplitViewToggleOutcome::EnabledExisting {
                primary,
                secondary: other,
            };
        }

        self.push_created_tab(spawn_id, new_tab_url, None, false);
        self.split_view = Some(SplitViewState {
            primary_tab_id: primary,
            secondary_tab_id: spawn_id,
            ratio: 0.5,
        });
        SplitViewToggleOutcome::SpawnedSecondary {
            primary,
            secondary: spawn_id,
        }
    }

    pub fn swap_split_panes(&mut self) {
        if let Some(split) = &mut self.split_view {
            std::mem::swap(&mut split.primary_tab_id, &mut split.secondary_tab_id);
        }
    }

    /// Returns the 1 visible tab ID (normal mode) or 2 visible tab IDs (Split View).
    pub fn visible_tab_ids(&self) -> Vec<TabId> {
        if let Some(split) = self.split_view {
            vec![split.primary_tab_id, split.secondary_tab_id]
        } else {
            vec![self.active_tab_id]
        }
    }

    /// Returns all currently attached Chromium child HWNDs belonging to visible panes.
    pub fn visible_cef_windows(&self) -> Vec<NativeWindow> {
        self.visible_tab_ids()
            .into_iter()
            .filter_map(|id| self.tab_by_id(id).and_then(|t| t.cef_window))
            .filter(|w| w.is_valid())
            .collect()
    }

    /// Exports non-private open tabs and tab groups to a portable local JSON snapshot.
    pub fn export_session_json(&self) -> Result<String, String> {
        let exported_tabs: Vec<ExportedTab> = self
            .tabs
            .iter()
            .filter(|t| !t.is_private)
            .map(|t| ExportedTab {
                title: t.title.clone(),
                url: t.url.clone(),
                group_id: t.group_id,
            })
            .collect();
        let payload = TabSessionExport {
            version: 1,
            exported_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or_default(),
            groups: self.groups.clone(),
            tabs: exported_tabs,
        };
        serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())
    }

    /// Imports tabs and tab groups from a local JSON snapshot and returns newly created
    /// `(TabId, url)` pairs ready to spawn in CEF.
    pub fn import_session_json(
        &mut self,
        raw_json: &str,
        mut alloc_tab_id: impl FnMut() -> TabId,
    ) -> Result<Vec<(TabId, String)>, String> {
        let snapshot: TabSessionExport =
            serde_json::from_str(raw_json).map_err(|e| format!("invalid tab session JSON: {e}"))?;
        let mut group_id_map = std::collections::HashMap::new();
        for grp in snapshot.groups {
            let new_gid = self.next_group_id;
            self.next_group_id += 1;
            self.groups.push(TabGroup {
                id: new_gid,
                name: grp.name,
                color: grp.color,
                collapsed: grp.collapsed,
            });
            group_id_map.insert(grp.id, new_gid);
        }

        let mut spawned = Vec::new();
        for tab in snapshot.tabs {
            let trimmed = tab.url.trim();
            if trimmed.is_empty() {
                continue;
            }
            let new_id = alloc_tab_id();
            let mapped_group = tab.group_id.and_then(|old| group_id_map.get(&old).copied());
            self.push_created_tab(new_id, trimmed.to_owned(), mapped_group, false);
            if let Some(rec) = self.tab_by_id_mut(new_id)
                && !tab.title.trim().is_empty()
            {
                rec.title = tab.title;
            }
            spawned.push((new_id, trimmed.to_owned()));
        }
        Ok(spawned)
    }
}

/// Serializable tab entry stored in a local JSON tab session export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedTab {
    pub title: String,
    pub url: String,
    pub group_id: Option<GroupId>,
}

/// Portable local JSON snapshot of open tabs and Tahoe Tab Groups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabSessionExport {
    pub version: u32,
    pub exported_at: u64,
    #[serde(default)]
    pub groups: Vec<TabGroup>,
    #[serde(default)]
    pub tabs: Vec<ExportedTab>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_lifecycle_switch_cycle_and_close() {
        let mut mgr = TabManager::new(1, "https://start.example", false);
        let t2 = mgr.allocate_id();
        mgr.push_created_tab(t2, "https://two.example", None, true);
        let t3 = mgr.allocate_id();
        mgr.push_created_tab(t3, "https://three.example", None, true);

        assert_eq!(mgr.active_tab_id(), t3);
        assert_eq!(mgr.cycle(true), Some(1));
        assert_eq!(mgr.cycle(false), Some(t3));

        assert_eq!(
            mgr.close_tab(t3),
            CloseTabOutcome::Switched { next_active_id: t2 }
        );
        assert_eq!(mgr.tabs().len(), 2);
    }

    #[test]
    fn tab_groups_expand_when_child_tab_activated() {
        let mut mgr = TabManager::new(1, "https://a.example", false);
        let gid = mgr.create_group("Research", TabGroupColor::Purple, 1);
        mgr.toggle_group_collapsed(gid);
        assert!(mgr.group_by_id(gid).expect("group").collapsed);

        let t2 = mgr.allocate_id();
        mgr.push_created_tab(t2, "https://b.example", None, true);
        assert!(mgr.switch_to(1));
        assert!(!mgr.group_by_id(gid).expect("group").collapsed);
    }

    #[test]
    fn split_view_spawns_pairs_swaps_and_cleans_up_on_close() {
        let mut mgr = TabManager::new(1, "https://left.example", false);
        let outcome = mgr.toggle_split_view(2, "https://right.example");
        assert_eq!(
            outcome,
            SplitViewToggleOutcome::SpawnedSecondary {
                primary: 1,
                secondary: 2
            }
        );
        assert_eq!(mgr.visible_tab_ids(), vec![1, 2]);
        mgr.swap_split_panes();
        assert_eq!(mgr.visible_tab_ids(), vec![2, 1]);

        mgr.close_tab(2);
        assert!(mgr.split_view().is_none());
        assert_eq!(mgr.visible_tab_ids(), vec![1]);
    }
}
