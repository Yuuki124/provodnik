use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Context};
use egui::{Color32, TextureHandle};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::clipboard;
use crate::fs::{self, DupGroup};
use crate::model::{
    DriveInfo, Entry, GroupKey, NetworkItem, QuickLink, SortKey, ViewMode,
};
use crate::ole_drag;
use crate::phone_link::PhoneState;
use crate::shell_menu;
use crate::theme::{self, ThemeMode};
use crate::ui::folder_picker::FolderPickerState;
use crate::ui::settings::SettingsState;
use crate::update::UpdateState;

pub struct SearchJob {
    pub query: String,
    pub rx: Receiver<Vec<Entry>>,
}

pub struct SearchResults {
    pub query: String,
    pub entries: Vec<Entry>,
}

pub struct Tab {
    pub id: u64,
    pub path: PathBuf,
    pub history: Vec<(PathBuf, bool, bool)>,
    pub hist_pos: usize,
    pub computer: bool,
    pub network: bool,
    pub entries: Vec<Entry>,
    pub list: Vec<Entry>,
    pub results: Option<SearchResults>,
    pub selection: BTreeSet<PathBuf>,
    pub last_selected: Option<usize>,
    pub anchor: Option<usize>,
    pub sort: SortKey,
    pub asc: bool,
    pub view: ViewMode,
    pub group: GroupKey,
    pub filter: String,
    pub address: String,
    pub recursive: bool,
    pub search_job: Option<SearchJob>,
    pub last_search_start: Instant,
    pub scroll_to: Option<PathBuf>,
    pub error: Option<String>,
}

impl Tab {
    pub fn new(id: u64, path: PathBuf, show_hidden: bool) -> Self {
        let mut tab = Self {
            id,
            address: path.display().to_string(),
            path,
            history: Vec::new(),
            hist_pos: 0,
            computer: false,
            network: false,
            entries: Vec::new(),
            list: Vec::new(),
            results: None,
            selection: BTreeSet::new(),
            last_selected: None,
            anchor: None,
            sort: SortKey::Name,
            asc: true,
            view: ViewMode::Details,
            group: GroupKey::None,
            filter: String::new(),
            recursive: false,
            search_job: None,
            last_search_start: Instant::now(),
            scroll_to: None,
            error: None,
        };
        tab.history.push((tab.path.clone(), false, false));
        tab.reload(show_hidden);
        tab
    }

    pub fn title(&self) -> String {
        if self.network {
            return "Сеть".into();
        }
        if self.computer {
            return "Этот компьютер".into();
        }
        let text = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| self.path.display().to_string());
        if text.chars().count() > 22 {
            let cut: String = text.chars().take(21).collect();
            format!("{cut}…")
        } else {
            text
        }
    }

    pub fn reload(&mut self, show_hidden: bool) {
        if self.computer || self.network {
            self.results = None;
            self.search_job = None;
            self.list.clear();
            return;
        }
        match fs::read_dir(&self.path) {
            Ok(entries) => {
                self.entries = entries;
                self.error = None;
            }
            Err(err) => {
                self.entries.clear();
                self.error = Some(format!("Не удалось открыть папку: {err}"));
            }
        }
        self.results = None;
        self.refresh_list(show_hidden);
    }

    pub fn refresh_list(&mut self, show_hidden: bool) {
        if self.computer || self.network {
            return;
        }
        if let Some(results) = &self.results {
            if results.query == self.filter.trim().to_lowercase() {
                self.list = results.entries.clone();
                fs::sort_entries(&mut self.list, self.sort, self.asc);
                return;
            }
        }
        let query = self.filter.trim().to_lowercase();
        self.list = self
            .entries
            .iter()
            .filter(|entry| {
                (show_hidden || !entry.hidden)
                    && (query.is_empty() || entry.name.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();
        fs::sort_entries(&mut self.list, self.sort, self.asc);
    }

    pub fn navigate(&mut self, path: PathBuf, show_hidden: bool) {
        if !self.computer && !self.network && path == self.path {
            self.reload(show_hidden);
            return;
        }
        self.history.truncate(self.hist_pos + 1);
        self.history.push((path.clone(), false, false));
        self.hist_pos = self.history.len() - 1;
        self.apply_path(path, false, false, show_hidden);
    }

    pub fn show_computer(&mut self, show_hidden: bool) {
        if self.computer && !self.network {
            return;
        }
        self.history.truncate(self.hist_pos + 1);
        self.history.push((self.path.clone(), true, false));
        self.hist_pos = self.history.len() - 1;
        let path = self.path.clone();
        self.apply_path(path, true, false, show_hidden);
    }

    pub fn show_network(&mut self, show_hidden: bool) {
        if self.network {
            return;
        }
        self.history.truncate(self.hist_pos + 1);
        self.history.push((self.path.clone(), true, true));
        self.hist_pos = self.history.len() - 1;
        let path = self.path.clone();
        self.apply_path(path, true, true, show_hidden);
    }

    fn apply_path(
        &mut self,
        path: PathBuf,
        computer: bool,
        network: bool,
        show_hidden: bool,
    ) {
        self.path = path;
        self.computer = computer;
        self.network = network;
        self.address = if network {
            "Сеть".into()
        } else if computer {
            "Этот компьютер".into()
        } else {
            self.path.display().to_string()
        };
        self.filter.clear();
        self.results = None;
        self.search_job = None;
        self.selection.clear();
        self.last_selected = None;
        self.anchor = None;
        if computer || network {
            self.entries.clear();
            self.list.clear();
            self.error = None;
        } else {
            self.reload(show_hidden);
        }
    }

    pub fn back(&mut self, show_hidden: bool) {
        if self.hist_pos > 0 {
            self.hist_pos -= 1;
            let (path, computer, network) = self.history[self.hist_pos].clone();
            self.apply_path(path, computer, network, show_hidden);
        }
    }

    pub fn forward(&mut self, show_hidden: bool) {
        if self.hist_pos + 1 < self.history.len() {
            self.hist_pos += 1;
            let (path, computer, network) = self.history[self.hist_pos].clone();
            self.apply_path(path, computer, network, show_hidden);
        }
    }

    pub fn up(&mut self, show_hidden: bool) {
        if self.computer {
            return;
        }
        if let Some(parent) = self.path.parent() {
            let parent = if parent.as_os_str().is_empty() {
                PathBuf::from("C:\\")
            } else {
                parent.to_path_buf()
            };
            if parent != self.path {
                self.navigate(parent, show_hidden);
            }
        }
    }

    pub fn can_back(&self) -> bool {
        self.hist_pos > 0
    }

    pub fn can_forward(&self) -> bool {
        self.hist_pos + 1 < self.history.len()
    }

    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.selection.iter().cloned().collect()
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        if self.selection.len() != 1 {
            return None;
        }
        let path = self.selection.iter().next()?;
        self.list.iter().find(|e| &e.path == path)
    }

    pub fn start_search(&mut self) {
        if self.computer {
            return;
        }
        let query = self.filter.trim().to_lowercase();
        if query.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let root = self.path.clone();
        let worker_query = query.clone();
        std::thread::spawn(move || {
            let found = fs::search_recursive(&root, &worker_query, 5000);
            let _ = tx.send(found);
        });
        self.search_job = Some(SearchJob { query, rx });
        self.last_search_start = Instant::now();
    }

    pub fn clear_search(&mut self, show_hidden: bool) {
        self.filter.clear();
        self.results = None;
        self.search_job = None;
        self.refresh_list(show_hidden);
    }
}

#[derive(Clone)]
pub struct Clipboard {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

#[derive(Clone)]
pub struct DragPayload {
    pub paths: Vec<PathBuf>,
}

#[derive(Clone)]
pub struct Marquee {
    pub start: egui::Pos2,
    pub current: egui::Pos2,
    pub additive: bool,
    pub base_selection: BTreeSet<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConflictAction {
    Replace,
    Skip,
    KeepBoth,
    Rename,
}

pub struct PasteJob {
    pub queue: VecDeque<PathBuf>,
    pub current: Option<PathBuf>,
    pub dest: PathBuf,
    pub copy: bool,
    pub cut: bool,
    pub existing: PathBuf,
    pub rename: String,
    pub rename_error: Option<String>,
    pub apply_all: Option<ConflictAction>,
    pub apply_all_checked: bool,
    pub done: usize,
    pub errors: usize,
    pub skipped: usize,
}

pub struct NetworkDialogState {
    pub path: String,
    pub letter: String,
    pub persistent: bool,
    pub error: Option<String>,
    pub focus: bool,
}

pub struct RenameState {
    pub path: PathBuf,
    pub name: String,
    pub focus: bool,
}

pub enum PendingAction {
    Trash(Vec<PathBuf>),
    Permanent(Vec<PathBuf>),
    Duplicates(Vec<PathBuf>),
}

pub struct ConfirmState {
    pub title: String,
    pub body: String,
    pub action: PendingAction,
}

pub struct Toast {
    pub text: String,
    pub until: Instant,
    pub error: bool,
}

pub struct PreviewKey {
    pub path: PathBuf,
    pub modified: Option<std::time::SystemTime>,
    pub len: u64,
}

pub enum PreviewData {
    Empty,
    Image(TextureHandle, [usize; 2]),
    Text(String, bool),
    Table(String, Vec<Vec<String>>),
    Document(String, String),
    Meta,
}

pub struct PreviewCache {
    pub key: Option<PreviewKey>,
    pub data: PreviewData,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PropertyTab {
    General,
    Access,
    Security,
}

pub struct PropertiesState {
    pub path: PathBuf,
    pub name: String,
    pub type_name: String,
    pub is_dir: bool,
    pub size: u64,
    pub created: Option<std::time::SystemTime>,
    pub modified: Option<std::time::SystemTime>,
    pub accessed: Option<std::time::SystemTime>,
    pub drive: Option<DriveInfo>,
    pub tab: PropertyTab,
    pub readonly: bool,
    pub hidden: bool,
    pub archive: bool,
    pub system: bool,
    pub show_advanced: bool,
    pub share_checked: bool,
    pub share_unc: Option<String>,
    pub security: Option<Vec<String>>,
    pub computer: bool,
    pub info: Vec<(String, String)>,
}

pub struct DupState {
    pub open: bool,
    pub root: PathBuf,
    pub root_input: String,
    pub custom_root: bool,
    pub synced_marker: Option<(u64, PathBuf, bool, bool)>,
    pub view_marker: Option<(u64, PathBuf, bool, bool)>,
    pub min_kb: u64,
    pub scanning: bool,
    pub cancel: Arc<AtomicBool>,
    pub scanned: Arc<AtomicUsize>,
    pub rx: Option<Receiver<Vec<DupGroup>>>,
    pub groups: Vec<DupGroup>,
    pub checked: BTreeSet<PathBuf>,
    pub error: Option<String>,
    pub confirm_open: bool,
}

impl DupState {
    fn new(root: PathBuf) -> Self {
        let root_input = root.display().to_string();
        Self {
            open: false,
            root,
            root_input,
            custom_root: false,
            synced_marker: None,
            view_marker: None,
            min_kb: 64,
            scanning: false,
            cancel: Arc::new(AtomicBool::new(false)),
            scanned: Arc::new(AtomicUsize::new(0)),
            rx: None,
            groups: Vec::new(),
            checked: BTreeSet::new(),
            error: None,
            confirm_open: false,
        }
    }

    pub fn checked_paths(&self) -> Vec<PathBuf> {
        self.checked.iter().cloned().collect()
    }

    pub fn mark_copies(&mut self) {
        self.checked.clear();
        for group in &self.groups {
            for path in group.files.iter().skip(1) {
                self.checked.insert(path.clone());
            }
        }
    }
}

pub enum Action {
    Open(PathBuf),
    OpenNewTab(PathBuf),
    Copy(Vec<PathBuf>),
    Cut(Vec<PathBuf>),
    Paste(PathBuf),
    Rename(PathBuf),
    Delete(Vec<PathBuf>),
    CopyPath(PathBuf),
    Reveal(PathBuf),
    Pin(PathBuf),
    Unpin(PathBuf),
    Refresh,
    SetView(ViewMode),
    SetSort(SortKey, bool),
    SetGroup(GroupKey),
    Properties(PathBuf),
    ComputerProperties,
    AddNetworkResource,
    RefreshNetwork,
    OpenPhoneView,
    OpenShellPath(String),
    ShellPathProperties(String),
    BeginDrag(Vec<PathBuf>),
    DropFiles {
        paths: Vec<PathBuf>,
        dest: PathBuf,
        copy: bool,
    },
    ShellMenu(Vec<PathBuf>),
    BackgroundShellMenu(PathBuf),
    PasteShortcut(PathBuf),
    OpenTerminal(PathBuf),
    FolderPropertiesWindows(PathBuf),
    ShareFolder(PathBuf),
    NewFolder,
    NewFile,
}

pub struct App {
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_tab_id: u64,
    pub mode: ThemeMode,
    pub accent: Color32,
    pub accent_index: usize,
    pub start_folder: Option<PathBuf>,
    pub settings: SettingsState,
    pub show_hidden: bool,
    pub show_preview: bool,
    pub quick: Vec<QuickLink>,
    pub quick_expanded: bool,
    pub pinned_expanded: bool,
    pub recent: Vec<PathBuf>,
    pub pinned: Vec<PathBuf>,
    pub drives: Vec<DriveInfo>,
    pub drives_rx: Option<Receiver<Vec<DriveInfo>>>,
    pub drives_loading: bool,
    pub network_items: Vec<NetworkItem>,
    pub network_rx: Option<Receiver<Vec<NetworkItem>>>,
    pub network_loading: bool,
    pub this_pc_expanded: bool,
    pub networks_expanded: bool,
    pub pc_folders_collapsed: bool,
    pub pc_drives_collapsed: bool,
    pub pc_network_collapsed: bool,
    pub net_resources_collapsed: bool,
    pub net_devices_collapsed: bool,
    pub clipboard: Option<Clipboard>,
    clipboard_seq: Option<u32>,
    hwnd: Option<isize>,
    pub drag_payload: Option<DragPayload>,
    pub marquee: Option<Marquee>,
    pub marquee_press: Option<(egui::Pos2, bool)>,
    pub marquee_base: Option<BTreeSet<PathBuf>>,
    pub paste_job: Option<PasteJob>,
    pub network_dialog: Option<NetworkDialogState>,
    was_focused: bool,
    pub rename: Option<RenameState>,
    pub confirm: Option<ConfirmState>,
    pub properties: Option<PropertiesState>,
    pub toast: Option<Toast>,
    pub preview: PreviewCache,
    pub dup: DupState,
    pub folder_picker: Option<FolderPickerState>,
    pub phone: PhoneState,
    pub update: UpdateState,
    pub tab_rects: Vec<(u64, egui::Rect)>,
    pub drag_tab: Option<u64>,
    pub focus_address: bool,
    fit_attempts: u8,
    fit_done: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        theme::install_fonts(ctx);
        let saved_settings = fs::load_settings();
        let start_folder = saved_settings.start_folder;
        let mode = if saved_settings.dark_theme {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        let accent_index = saved_settings
            .accent_index
            .min(theme::ACCENTS.len().saturating_sub(1));
        let accent = theme::ACCENTS[accent_index].1;
        theme::apply(ctx, mode, accent);

        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\"));
        let cli_path = std::env::args()
            .nth(1)
            .map(PathBuf::from)
            .filter(|path| path.is_dir());
        let saved_path = start_folder.clone().filter(|path| path.is_dir());
        let start_path = cli_path.or(saved_path);
        let (tabs, dup_root) = if let Some(path) = start_path {
            (vec![Tab::new(1, path.clone(), false)], path)
        } else {
            let mut tab = Tab::new(1, home.clone(), false);
            tab.show_computer(false);
            tab.history.clear();
            tab.history.push((home.clone(), true, false));
            tab.hist_pos = 0;
            (vec![tab], home.clone())
        };
        let hwnd = cc.window_handle().ok().and_then(|handle| match handle.as_raw() {
            RawWindowHandle::Win32(window) => Some(window.hwnd.get()),
            _ => None,
        });
        let pinned = fs::load_pinned();
        let quick = fs::quick_links();
        let receive_dir = home.join("Downloads").join("Provodnik");
        let phone = PhoneState::start(receive_dir, ctx);
        let recent = fs::load_recent();
        let mut app = Self {
            tabs,
            active: 0,
            next_tab_id: 2,
            mode,
            accent,
            accent_index,
            start_folder,
            settings: SettingsState::default(),
            show_hidden: false,
            show_preview: true,
            quick,
            quick_expanded: true,
            pinned_expanded: true,
            recent,
            pinned,
            drives: fs::drive_roots(),
            drives_rx: None,
            drives_loading: false,
            network_items: Vec::new(),
            network_rx: None,
            network_loading: false,
            this_pc_expanded: true,
            networks_expanded: true,
            pc_folders_collapsed: false,
            pc_drives_collapsed: false,
            pc_network_collapsed: false,
            net_resources_collapsed: false,
            net_devices_collapsed: false,
            clipboard: None,
            clipboard_seq: None,
            hwnd,
            drag_payload: None,
            marquee: None,
            marquee_press: None,
            marquee_base: None,
            paste_job: None,
            network_dialog: None,
            was_focused: true,
            rename: None,
            confirm: None,
            properties: None,
            toast: None,
            preview: PreviewCache {
                key: None,
                data: PreviewData::Empty,
            },
            dup: DupState::new(dup_root),
            folder_picker: None,
            phone,
            update: UpdateState::new(),
            tab_rects: Vec::new(),
            drag_tab: None,
            focus_address: false,
            fit_attempts: 0,
            fit_done: false,
        };
        app.refresh_drives();
        app
    }

    pub fn tab(&self) -> &Tab {
        &self.tabs[self.active.min(self.tabs.len() - 1)]
    }

    pub fn tab_mut(&mut self) -> &mut Tab {
        let index = self.active.min(self.tabs.len() - 1);
        &mut self.tabs[index]
    }

    pub fn add_tab(&mut self, path: PathBuf) {
        if self
            .drive_for_path(&path)
            .is_some_and(|drive| !drive.available)
        {
            self.toast_error("Диск недоступен");
            return;
        }
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = Tab::new(id, path, self.show_hidden);
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
    }

    pub fn add_computer_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let path = self.tab().path.clone();
        let hidden = self.show_hidden;
        let mut tab = Tab::new(id, path, hidden);
        tab.show_computer(hidden);
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
    }

    pub fn add_network_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let path = self.tab().path.clone();
        let hidden = self.show_hidden;
        let mut tab = Tab::new(id, path, hidden);
        tab.show_network(hidden);
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
    }

    pub fn close_tab(&mut self, index: usize) {
        if self.tabs.len() == 1 {
            let home = std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:\\"));
            self.tabs[0].navigate(home, self.show_hidden);
            return;
        }
        self.tabs.remove(index);
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if self.active > index {
            self.active -= 1;
        }
    }

    pub fn note_recent(&mut self, path: PathBuf) {
        if path.as_os_str().is_empty() || !path.exists() {
            return;
        }
        self.recent.retain(|existing| !fs::same_path(existing, &path));
        self.recent.insert(0, path);
        self.recent.truncate(20);
        fs::save_recent(&self.recent);
    }

    pub fn remove_recent(&mut self, path: &Path) {
        self.recent.retain(|existing| !fs::same_path(existing, path));
        fs::save_recent(&self.recent);
    }

    pub fn set_theme(&mut self, ctx: &Context, mode: ThemeMode) {
        self.mode = mode;
        theme::apply(ctx, mode, self.accent);
        self.persist_settings();
    }

    pub fn set_accent(&mut self, ctx: &Context, index: usize) {
        self.accent_index = index.min(theme::ACCENTS.len() - 1);
        self.accent = theme::ACCENTS[self.accent_index].1;
        theme::apply(ctx, self.mode, self.accent);
        self.persist_settings();
    }

    pub fn persist_settings(&self) {
        fs::save_settings(&fs::AppSettings {
            dark_theme: self.mode == ThemeMode::Dark,
            accent_index: self.accent_index,
            start_folder: self.start_folder.clone(),
        });
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            until: Instant::now() + Duration::from_secs(3),
            error: false,
        });
    }

    pub fn toast_error(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            until: Instant::now() + Duration::from_secs(5),
            error: true,
        });
    }

    pub fn open_path(&mut self, path: PathBuf) {
        if self
            .drive_for_path(&path)
            .is_some_and(|drive| !drive.available)
        {
            self.toast_error("Диск недоступен");
            return;
        }
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        {
            if let Some(target) = fs::resolve_shortcut(&path) {
                if target.is_dir() {
                    self.note_recent(target.clone());
                    let hidden = self.show_hidden;
                    self.tab_mut().navigate(target, hidden);
                    return;
                }
            }
        }
        if path.is_dir() {
            self.note_recent(path.clone());
            let hidden = self.show_hidden;
            self.tab_mut().navigate(path, hidden);
        } else {
            match opener::open(&path) {
                Ok(()) => self.note_recent(path),
                Err(err) => self.toast_error(format!("Не удалось открыть: {err}")),
            }
        }
    }

    pub fn apply_action(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::Open(path) => self.open_path(path),
            Action::OpenNewTab(path) => {
                if path.is_dir() {
                    self.note_recent(path.clone());
                }
                self.add_tab(path);
            }
            Action::Copy(paths) => self.copy_to_clipboard(paths, false),
            Action::Cut(paths) => self.copy_to_clipboard(paths, true),
            Action::Paste(dest) => self.paste_into(dest),
            Action::Rename(path) => self.start_rename(path),
            Action::Delete(paths) => self.confirm_delete(paths),
            Action::CopyPath(path) => {
                ctx.copy_text(path.display().to_string());
                self.toast("Путь скопирован");
            }
            Action::Reveal(path) => {
                if let Some(parent) = path.parent() {
                    let parent = parent.to_path_buf();
                    let hidden = self.show_hidden;
                    self.tab_mut().navigate(parent, hidden);
                    let tab = self.tab_mut();
                    tab.selection.clear();
                    tab.selection.insert(path.clone());
                    tab.anchor = None;
                    tab.last_selected = None;
                    tab.scroll_to = Some(path);
                }
            }
            Action::Pin(path) => self.pin_to_quick(path),
            Action::Unpin(path) => self.unpin_from_quick(&path),
            Action::Refresh => self.refresh_current(),
            Action::SetView(view) => self.tab_mut().view = view,
            Action::SetSort(key, asc) => {
                let hidden = self.show_hidden;
                let tab = self.tab_mut();
                tab.sort = key;
                tab.asc = asc;
                tab.refresh_list(hidden);
            }
            Action::SetGroup(group) => {
                let hidden = self.show_hidden;
                let tab = self.tab_mut();
                tab.group = group;
                tab.refresh_list(hidden);
            }
            Action::Properties(path) => self.open_properties(path),
            Action::ComputerProperties => self.open_computer_properties(),
            Action::AddNetworkResource => self.open_network_dialog(),
            Action::RefreshNetwork => {
                self.refresh_drives();
                self.refresh_network();
            }
            Action::OpenPhoneView => self.open_phone_view(),
            Action::OpenShellPath(location) => {
                if !shell_menu::open_shell_path(&location) {
                    self.toast_error("Не удалось открыть устройство");
                }
            }
            Action::ShellPathProperties(location) => {
                if !shell_menu::show_shell_properties(&location) {
                    self.toast_error("Не удалось открыть свойства");
                }
            }
            Action::ShellMenu(paths) => self.show_shell_menu(ctx, paths),
            Action::BackgroundShellMenu(path) => self.show_background_shell_menu(ctx, path),
            Action::PasteShortcut(dest) => self.paste_shortcuts_into(dest),
            Action::OpenTerminal(path) => self.open_terminal(path),
            Action::FolderPropertiesWindows(path) => {
                if let Some(hwnd) = self.hwnd {
                    shell_menu::show_object_properties(hwnd, &path);
                }
            }
            Action::ShareFolder(path) => {
                if let Some(hwnd) = self.hwnd {
                    if !shell_menu::share_folder(hwnd, &path) {
                        shell_menu::show_object_properties(hwnd, &path);
                    }
                }
            }
            Action::BeginDrag(paths) => {
                if !paths.is_empty() {
                    self.drag_payload = Some(DragPayload { paths });
                    ctx.request_repaint();
                }
            }
            Action::DropFiles { paths, dest, copy } => {
                self.drag_payload = None;
                if !dest.is_dir() {
                    self.toast_error("Папка назначения недоступна");
                    return;
                }
                self.begin_transfer(paths, dest, copy, false);
            }
            Action::NewFolder => self.new_folder(),
            Action::NewFile => self.new_file(),
        }
    }

    pub fn apply_file_attributes(
        &mut self,
        path: &Path,
        readonly: bool,
        hidden: bool,
        archive: bool,
        system: bool,
    ) {
        if fs::set_attributes(path, readonly, hidden, archive, system) {
            let hidden_mode = self.show_hidden;
            self.tabs[self.active].refresh_list(hidden_mode);
            self.toast("Атрибуты изменены");
        } else {
            self.toast("Не удалось изменить атрибуты");
        }
    }

    pub fn copy_to_clipboard(&mut self, paths: Vec<PathBuf>, cut: bool) {
        if paths.is_empty() {
            return;
        }
        let count = paths.len();
        let written = clipboard::write_files(self.hwnd, &paths, cut);
        self.clipboard = Some(Clipboard { paths, cut });
        self.clipboard_seq = Some(clipboard::sequence());
        let verb = if cut { "Вырезано" } else { "Скопировано" };
        if written {
            self.toast(format!("{verb} объектов: {count}"));
        } else {
            self.toast_error(format!(
                "{verb} внутри проводника: {count}. Системный буфер обмена недоступен."
            ));
        }
    }

    fn sync_clipboard(&mut self) {
        let seq = clipboard::sequence();
        if self.clipboard_seq == Some(seq) {
            return;
        }
        self.clipboard_seq = Some(seq);
        self.clipboard = clipboard::read_files().map(|(paths, cut)| Clipboard { paths, cut });
    }

    pub fn refresh_after_ops(&mut self) {
        let hidden = self.show_hidden;
        for tab in &mut self.tabs {
            if !tab.computer {
                tab.reload(hidden);
                tab.selection.retain(|path| path.exists());
            }
        }
        self.sync_computer_list();
        self.preview.key = None;
    }

    pub fn open_properties(&mut self, path: PathBuf) {
        let mut drive = self
            .drives
            .iter()
            .find(|drive| fs::same_path(&drive.path, &path))
            .cloned();
        if let Some(info) = drive.as_mut() {
            if !info.ready || info.total == 0 {
                fs::load_drive_details(info);
                info.ready = true;
            }
        }
        let name = drive
            .as_ref()
            .map(|drive| drive.display_name())
            .unwrap_or_else(|| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| path.display().to_string())
            });
        let mut is_dir = false;
        let mut size = 0;
        let mut created = None;
        let mut modified = None;
        let mut accessed = None;
        let mut type_name = "Файл".to_string();
        let mut readonly = false;
        let mut hidden = false;
        let mut archive = false;
        let mut system = false;

        if let Some(drive) = &drive {
            is_dir = true;
            size = drive.total;
            type_name = drive.kind.label().to_string();
        } else if let Ok(metadata) = std::fs::metadata(&path) {
            is_dir = metadata.is_dir();
            size = metadata.len();
            created = metadata.created().ok();
            modified = metadata.modified().ok();
            accessed = metadata.accessed().ok();
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                let flags = metadata.file_attributes();
                readonly = flags & 0x1 != 0;
                hidden = flags & 0x2 != 0;
                system = flags & 0x4 != 0;
                archive = flags & 0x20 != 0;
            }
            if is_dir {
                type_name = "Папка с файлами".to_string();
            } else {
                let entry = Entry {
                    path: path.clone(),
                    name: name.clone(),
                    is_dir: false,
                    size,
                    created,
                    modified,
                    hidden: false,
                };
                type_name = entry.type_name();
            }
        }

        self.properties = Some(PropertiesState {
            path,
            name,
            type_name,
            is_dir,
            size,
            created,
            modified,
            accessed,
            drive,
            tab: PropertyTab::General,
            readonly,
            hidden,
            archive,
            system,
            show_advanced: false,
            share_checked: false,
            share_unc: None,
            security: None,
            computer: false,
            info: Vec::new(),
        });
    }

    pub fn open_computer_properties(&mut self) {
        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\"));
        let info = fs::system_info(&self.drives);
        self.properties = Some(PropertiesState {
            path: home,
            name: "Этот компьютер".to_string(),
            type_name: "Компьютер".to_string(),
            is_dir: true,
            size: 0,
            created: None,
            modified: None,
            accessed: None,
            drive: None,
            tab: PropertyTab::General,
            readonly: false,
            hidden: false,
            archive: false,
            system: false,
            show_advanced: false,
            share_checked: false,
            share_unc: None,
            security: None,
            computer: true,
            info,
        });
    }

    pub fn pin_to_quick(&mut self, path: PathBuf) {
        if self
            .pinned
            .iter()
            .any(|pinned| fs::same_path(pinned, &path))
        {
            self.toast("Уже закреплено");
            return;
        }
        self.pinned.push(path);
        fs::save_pinned(&self.pinned);
        self.toast("Закреплено");
    }

    pub fn unpin_from_quick(&mut self, path: &Path) {
        self.pinned
            .retain(|pinned| !fs::same_path(pinned, path));
        fs::save_pinned(&self.pinned);
        self.toast("Откреплено");
    }

    pub fn refresh_current(&mut self) {
        let network = self.tab().network;
        let computer = self.tab().computer;
        if network {
            self.refresh_drives();
            self.refresh_network();
        } else if computer {
            self.refresh_drives();
        } else {
            let hidden = self.show_hidden;
            self.tab_mut().reload(hidden);
        }
    }

    pub fn start_rename(&mut self, path: PathBuf) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.is_empty() {
            return;
        }
        self.rename = Some(RenameState {
            path,
            name,
            focus: true,
        });
    }

    pub fn do_rename(&mut self, path: &Path, new_name: &str) -> bool {
        let new_name = new_name.trim();
        let old_name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if new_name.is_empty() {
            self.toast_error("Имя не может быть пустым");
            return false;
        }
        if new_name == old_name {
            return true;
        }
        let target = path.with_file_name(new_name);
        if target.exists() {
            self.toast_error("Файл с таким именем уже существует");
            return false;
        }
        match std::fs::rename(path, &target) {
            Ok(()) => {
                let hidden = self.show_hidden;
                self.tab_mut().reload(hidden);
                let tab = self.tab_mut();
                tab.selection.clear();
                tab.selection.insert(target.clone());
                tab.anchor = None;
                tab.last_selected = None;
                tab.scroll_to = Some(target);
                self.preview.key = None;
                self.toast("Переименовано");
                true
            }
            Err(err) => {
                self.toast_error(format!("Ошибка переименования: {err}"));
                false
            }
        }
    }

    pub fn confirm_delete(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let body = if paths.len() == 1 {
            format!(
                "«{}» будет перемещён в корзину.",
                paths[0]
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            )
        } else {
            format!("{} объектов будут перемещены в корзину.", paths.len())
        };
        self.confirm = Some(ConfirmState {
            title: "Удалить?".into(),
            body,
            action: PendingAction::Trash(paths),
        });
    }

    pub fn confirm_delete_permanent(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let body = if paths.len() == 1 {
            format!(
                "«{}» будет удалён без возможности восстановления.",
                paths[0]
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            )
        } else {
            format!(
                "{} объектов будут удалены без возможности восстановления.",
                paths.len()
            )
        };
        self.confirm = Some(ConfirmState {
            title: "Удалить безвозвратно?".into(),
            body,
            action: PendingAction::Permanent(paths),
        });
    }

    pub fn delete_to_trash(&mut self, paths: Vec<PathBuf>) {
        match trash::delete_all(&paths) {
            Ok(()) => {
                let hidden = self.show_hidden;
                let tab = self.tab_mut();
                for path in &paths {
                    tab.selection.remove(path);
                }
                tab.reload(hidden);
                self.preview.key = None;
                self.toast(format!("Перемещено в корзину: {}", paths.len()));
            }
            Err(err) => self.toast_error(format!("Не удалось удалить: {err}")),
        }
    }

    pub fn delete_permanently(&mut self, paths: Vec<PathBuf>) {
        let mut deleted = 0usize;
        let mut errors = 0usize;
        for path in &paths {
            if !path.exists() && std::fs::symlink_metadata(path).is_err() {
                deleted += 1;
                continue;
            }
            match fs::remove_any(path) {
                Ok(()) => deleted += 1,
                Err(_) if !path.exists() => deleted += 1,
                Err(_) => errors += 1,
            }
        }
        let hidden = self.show_hidden;
        let tab = self.tab_mut();
        for path in &paths {
            tab.selection.remove(path);
        }
        tab.reload(hidden);
        self.preview.key = None;
        if errors > 0 {
            self.toast_error(format!(
                "Удалено безвозвратно: {deleted}, ошибок: {errors}"
            ));
        } else {
            self.toast(format!("Удалено безвозвратно: {deleted}"));
        }
    }

    pub fn paste_into(&mut self, dest: PathBuf) {
        if !dest.is_dir() {
            self.toast_error("Папка назначения недоступна");
            return;
        }
        self.sync_clipboard();
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        self.begin_transfer(clip.paths, dest, !clip.cut, clip.cut);
    }

    pub fn begin_transfer(&mut self, paths: Vec<PathBuf>, dest: PathBuf, copy: bool, cut: bool) {
        if paths.is_empty() {
            return;
        }
        self.paste_job = Some(PasteJob {
            queue: paths.into(),
            current: None,
            dest,
            copy,
            cut,
            existing: PathBuf::new(),
            rename: String::new(),
            rename_error: None,
            apply_all: None,
            apply_all_checked: false,
            done: 0,
            errors: 0,
            skipped: 0,
        });
        self.advance_transfer();
    }

    fn advance_transfer(&mut self) {
        loop {
            let Some(job) = self.paste_job.as_mut() else {
                return;
            };
            let Some(src) = job.queue.pop_front() else {
                self.finish_transfer();
                return;
            };
            if !src.exists() {
                job.errors += 1;
                continue;
            }
            let Some(name) = src.file_name().map(|value| value.to_os_string()) else {
                job.errors += 1;
                continue;
            };
            let dest = job.dest.clone();
            if !dest.is_dir()
                || fs::same_path(&src, &dest)
                || (src.is_dir() && fs::is_within(&dest, &src))
            {
                job.errors += 1;
                continue;
            }
            let same_parent = src
                .parent()
                .is_some_and(|parent| fs::same_path(parent, &dest));
            if !job.copy && same_parent {
                job.skipped += 1;
                continue;
            }
            let mut target = dest.join(&name);
            if same_parent && job.copy {
                target = fs::unique_child(&dest, &name.to_string_lossy());
                let result = fs::copy_to(&src, &target);
                if result.is_ok() {
                    job.done += 1;
                } else {
                    job.errors += 1;
                }
                continue;
            }
            if target.exists() {
                if let Some(action) = job.apply_all {
                    let _ = job_apply_conflict(job, &src, &target, action, None);
                    continue;
                }
                let unique = fs::unique_child(&dest, &name.to_string_lossy());
                job.rename = unique
                    .file_name()
                    .map(|value| value.to_string_lossy().to_string())
                    .unwrap_or_else(|| name.to_string_lossy().to_string());
                job.current = Some(src);
                job.existing = target;
                job.rename_error = None;
                return;
            }
            let result = transfer_one(&src, &target, job.copy);
            if result.is_ok() {
                job.done += 1;
            } else {
                job.errors += 1;
            }
        }
    }

    pub fn commit_conflict(&mut self, mut job: PasteJob, action: ConflictAction) {
        let Some(src) = job.current.clone() else {
            self.paste_job = Some(job);
            return;
        };
        let existing = job.existing.clone();
        let rename = if action == ConflictAction::Rename {
            Some(job.rename.clone())
        } else {
            None
        };
        if let Err(message) = job_apply_conflict(
            &mut job,
            &src,
            &existing,
            action,
            rename.as_deref(),
        ) {
            job.rename_error = Some(message);
            self.paste_job = Some(job);
            return;
        }
        if job.apply_all_checked && action != ConflictAction::Rename {
            job.apply_all = Some(action);
        }
        job.current = None;
        job.rename_error = None;
        self.paste_job = Some(job);
        self.advance_transfer();
    }

    pub fn cancel_transfer(&mut self) {
        let Some(mut job) = self.paste_job.take() else {
            return;
        };
        job.current = None;
        job.queue.clear();
        self.paste_job = Some(job);
        self.finish_transfer();
    }

    fn finish_transfer(&mut self) {
        let Some(job) = self.paste_job.take() else {
            return;
        };
        if job.cut && job.done > 0 {
            clipboard::clear(self.hwnd);
            self.clipboard = None;
            self.clipboard_seq = Some(clipboard::sequence());
        }
        self.refresh_after_ops();
        let verb = if job.cut { "Перенесено" } else { "Скопировано" };
        if job.done == 0 && job.errors == 0 && job.skipped > 0 {
            if job.cut {
                self.toast("Файлы уже находятся в этой папке");
            } else {
                self.toast(format!("Пропущено объектов: {}", job.skipped));
            }
            return;
        }
        if job.done == 0 && job.errors == 0 {
            return;
        }
        let suffix = if job.skipped > 0 {
            format!(", пропущено: {}", job.skipped)
        } else {
            String::new()
        };
        if job.errors > 0 {
            self.toast_error(format!(
                "{verb}: {}, ошибок: {}{suffix}",
                job.done, job.errors
            ));
        } else {
            self.toast(format!("{verb} объектов: {}{suffix}", job.done));
        }
    }

    pub fn show_shell_menu(&mut self, ctx: &Context, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        const ID_NEW_TAB: u32 = 0x8001;
        const ID_PIN: u32 = 0x8002;
        const ID_COPY_PATH: u32 = 0x8003;
        const ID_PROPERTIES: u32 = 0x8004;
        const ID_RENAME: u32 = 0x8005;
        const ID_DELETE: u32 = 0x8006;
        const ID_DELETE_PERMANENT: u32 = 0x8007;
        let single = paths.len() == 1;
        let mut custom: Vec<(u32, String)> = Vec::new();
        if single && paths[0].is_dir() {
            custom.push((ID_NEW_TAB, "Открыть в новой вкладке".into()));
        }
        if single {
            custom.push((ID_RENAME, "Переименовать".into()));
        }
        custom.push((ID_DELETE, "Удалить в корзину".into()));
        custom.push((ID_DELETE_PERMANENT, "Удалить безвозвратно".into()));
        if single {
            let pinned = self
                .pinned
                .iter()
                .any(|pinned| fs::same_path(pinned, &paths[0]));
            custom.push((
                ID_PIN,
                if pinned {
                    "Открепить".into()
                } else {
                    "Закрепить".into()
                },
            ));
            custom.push((ID_COPY_PATH, "Копировать путь".into()));
            custom.push((ID_PROPERTIES, "Свойства проводника".into()));
        }
        let Some(hwnd) = self.hwnd else {
            return;
        };
        let chosen = shell_menu::show_items_menu(hwnd, &paths, &custom);
        match chosen {
            Some(ID_NEW_TAB) => self.add_tab(paths[0].clone()),
            Some(ID_RENAME) => self.start_rename(paths[0].clone()),
            Some(ID_DELETE) => self.confirm_delete(paths.clone()),
            Some(ID_DELETE_PERMANENT) => self.confirm_delete_permanent(paths.clone()),
            Some(ID_PIN) => {
                if self
                    .pinned
                    .iter()
                    .any(|pinned| fs::same_path(pinned, &paths[0]))
                {
                    self.unpin_from_quick(&paths[0]);
                } else {
                    self.pin_to_quick(paths[0].clone());
                }
            }
            Some(ID_COPY_PATH) => {
                ctx.copy_text(paths[0].display().to_string());
                self.toast("Путь скопирован");
            }
            Some(ID_PROPERTIES) => self.open_properties(paths[0].clone()),
            _ => {}
        }
        self.refresh_after_ops();
        ctx.request_repaint();
    }

    pub fn show_background_shell_menu(&mut self, ctx: &Context, folder: PathBuf) {
        if let Some(hwnd) = self.hwnd {
            let _ = shell_menu::show_background_menu(hwnd, &folder, &[]);
        }
        self.refresh_after_ops();
        ctx.request_repaint();
    }

    pub fn paste_shortcuts_into(&mut self, dest: PathBuf) {
        self.sync_clipboard();
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        let mut created = 0usize;
        for src in &clip.paths {
            if !src.exists() {
                continue;
            }
            if fs::create_shortcut_in_dir(src, &dest).is_ok() {
                created += 1;
            }
        }
        self.refresh_after_ops();
        if created > 0 {
            self.toast(format!("Создано ярлыков: {created}"));
        } else {
            self.toast_error("Не удалось создать ярлыки");
        }
    }

    pub fn open_terminal(&mut self, folder: PathBuf) {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("cmd.exe")
                .arg("/K")
                .arg(format!("cd /d \"{}\"", folder.display()))
                .current_dir(&folder)
                .creation_flags(0x0000_0010)
                .spawn();
        }
        #[cfg(not(windows))]
        {
            let _ = folder;
        }
    }

    pub fn open_network_dialog(&mut self) {
        self.network_dialog = Some(NetworkDialogState {
            path: String::new(),
            letter: String::new(),
            persistent: true,
            error: None,
            focus: true,
        });
    }

    pub fn connect_network(&mut self, remote: &str, letter: &str, persistent: bool) -> Result<(), String> {
        let remote = remote.trim();
        let letter_text = letter.trim().trim_end_matches(':').trim();
        let letter = if letter_text.is_empty() {
            None
        } else {
            let upper = letter_text.to_ascii_uppercase();
            let mut chars = upper.chars();
            let ch = chars.next().filter(|c| c.is_ascii_alphabetic()).ok_or_else(|| {
                "Буква диска должна быть одной латинской буквой".to_string()
            })?;
            if chars.next().is_some() {
                return Err("Буква диска должна быть одной латинской буквой".into());
            }
            Some(ch)
        };
        let assigned = fs::map_network_drive(remote, letter, persistent)?;
        self.drives_loading = false;
        if self.drives_rx.is_none() {
            self.refresh_drives();
        }
        self.refresh_network();
        self.networks_expanded = true;
        self.toast(format!("Сетевой диск {assigned}: подключён"));
        Ok(())
    }

    pub fn new_folder(&mut self) {
        let dir = self.tab().path.clone();
        let path = fs::unique_child(&dir, "Новая папка");
        match std::fs::create_dir(&path) {
            Ok(()) => {
                let hidden = self.show_hidden;
                self.tab_mut().reload(hidden);
                let tab = self.tab_mut();
                tab.selection.clear();
                tab.selection.insert(path.clone());
                tab.anchor = None;
                tab.last_selected = None;
                tab.scroll_to = Some(path.clone());
                self.rename = Some(RenameState {
                    path,
                    name: "Новая папка".into(),
                    focus: true,
                });
            }
            Err(err) => self.toast_error(format!("Не удалось создать папку: {err}")),
        }
    }

    pub fn new_file(&mut self) {
        let dir = self.tab().path.clone();
        let path = fs::unique_child(&dir, "Новый текстовый документ.txt");
        match std::fs::write(&path, b"") {
            Ok(()) => {
                let hidden = self.show_hidden;
                self.tab_mut().reload(hidden);
                let tab = self.tab_mut();
                tab.selection.clear();
                tab.selection.insert(path.clone());
                tab.anchor = None;
                tab.last_selected = None;
                tab.scroll_to = Some(path.clone());
                self.rename = Some(RenameState {
                    path,
                    name: "Новый текстовый документ.txt".into(),
                    focus: true,
                });
            }
            Err(err) => self.toast_error(format!("Не удалось создать файл: {err}")),
        }
    }

    pub fn open_duplicates(&mut self) {
        if self.phone.open {
            self.close_phone_view();
        }
        if self.dup.scanning {
            self.dup.open = true;
            return;
        }
        let raw = self.dup.root_input.trim().trim_matches('"').to_string();
        if raw.is_empty() {
            self.toast_error("Укажите папку для поиска дубликатов");
            return;
        }
        let path = PathBuf::from(&raw);
        if !path.is_dir() {
            self.toast_error(format!("Папка не найдена: {raw}"));
            return;
        }
        self.dup.root = path.clone();
        self.dup.root_input = path.display().to_string();
        self.dup.custom_root = true;
        self.dup.open = true;
        let marker = {
            let tab = self.tab();
            (tab.id, tab.path.clone(), tab.computer, tab.network)
        };
        self.dup.view_marker = Some(marker);
        self.start_dup_scan();
    }

    pub fn close_duplicates_view(&mut self) {
        if self.dup.scanning {
            self.dup.cancel.store(true, Ordering::Relaxed);
            self.dup.scanning = false;
            self.dup.rx = None;
            self.dup.cancel = Arc::new(AtomicBool::new(false));
            self.dup.scanned = Arc::new(AtomicUsize::new(0));
        }
        self.dup.open = false;
        self.dup.view_marker = None;
    }

    fn sync_dup_state(&mut self) {
        let (marker, is_folder) = {
            let tab = self.tab();
            (
                (tab.id, tab.path.clone(), tab.computer, tab.network),
                !tab.computer && !tab.network,
            )
        };
        if self.dup.open {
            if self.dup.view_marker.as_ref() != Some(&marker) {
                self.close_duplicates_view();
            } else {
                return;
            }
        }
        let changed = self.dup.synced_marker.as_ref() != Some(&marker);
        self.dup.synced_marker = Some(marker.clone());
        if changed && !self.dup.custom_root && is_folder && marker.1.is_dir() {
            self.dup.root = marker.1.clone();
            self.dup.root_input = marker.1.display().to_string();
            self.dup.groups.clear();
            self.dup.checked.clear();
            self.dup.error = None;
        }
    }

    pub fn start_dup_scan(&mut self) {
        if self.dup.scanning {
            return;
        }
        self.dup.scanning = true;
        self.dup.groups.clear();
        self.dup.checked.clear();
        self.dup.error = None;
        self.dup.confirm_open = false;
        self.dup.cancel.store(false, Ordering::Relaxed);
        self.dup.scanned.store(0, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        let root = self.dup.root.clone();
        let min_size = self.dup.min_kb * 1024;
        let cancel = self.dup.cancel.clone();
        let scanned = self.dup.scanned.clone();
        std::thread::spawn(move || {
            let groups = fs::find_duplicates(&root, min_size, &cancel, &scanned);
            let _ = tx.send(groups);
        });
        self.dup.rx = Some(rx);
    }

    pub fn refresh_all(&mut self) {
        let hidden = self.show_hidden;
        for tab in &mut self.tabs {
            tab.reload(hidden);
        }
        self.preview.key = None;
    }

    pub fn refresh_drives(&mut self) {
        if self.drives_rx.is_some() {
            return;
        }
        self.drives_loading = true;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut drives = fs::drive_roots();
            let _ = tx.send(drives.clone());
            for index in 0..drives.len() {
                fs::load_drive_details(&mut drives[index]);
                drives[index].ready = true;
                let _ = tx.send(drives.clone());
            }
        });
        self.drives_rx = Some(rx);
    }

    pub fn refresh_network(&mut self) {
        if self.network_rx.is_some() {
            return;
        }
        self.network_loading = true;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let items = fs::network_items();
            let _ = tx.send(items);
        });
        self.network_rx = Some(rx);
    }

    pub fn sync_computer_list(&mut self) {
        if !self.tabs.iter().any(|tab| tab.computer && !tab.network) {
            return;
        }
        let drives = &self.drives;
        for tab in &mut self.tabs {
            if !tab.computer || tab.network {
                continue;
            }
            let query = tab.filter.trim().to_lowercase();
            let entries: Vec<Entry> = drives
                .iter()
                .filter(|drive| {
                    query.is_empty() || drive.display_name().to_lowercase().contains(&query)
                })
                .map(|drive| Entry {
                    path: drive.path.clone(),
                    name: drive.display_name(),
                    is_dir: true,
                    size: drive.total,
                    created: None,
                    modified: None,
                    hidden: false,
                })
                .collect();
            let paths: BTreeSet<PathBuf> = entries.iter().map(|entry| entry.path.clone()).collect();
            tab.selection.retain(|path| paths.contains(path));
            tab.anchor = None;
            if tab.selection.is_empty() {
                tab.last_selected = None;
            }
            tab.list = entries;
        }
    }

    pub fn drive_for_path(&self, path: &Path) -> Option<&DriveInfo> {
        let text = path.to_string_lossy();
        let trimmed = text.trim_end_matches(['\\', '/']);
        self.drives.iter().find(|drive| {
            let drive_text = drive.path.to_string_lossy();
            drive_text
                .trim_end_matches(['\\', '/'])
                .eq_ignore_ascii_case(trimmed)
        })
    }

    pub fn move_selection(&mut self, delta: isize, extend: bool) {
        let tab = self.tab_mut();
        if tab.list.is_empty() {
            return;
        }
        let last = tab.list.len() as isize - 1;
        let current = match tab.last_selected {
            Some(index) => index as isize + delta,
            None => {
                if delta > 0 {
                    0
                } else {
                    last
                }
            }
        };
        let next = current.clamp(0, last) as usize;
        let path = tab.list[next].path.clone();
        if extend {
            let anchor = tab
                .anchor
                .or(tab.last_selected)
                .unwrap_or(next)
                .min(tab.list.len() - 1);
            tab.anchor = Some(anchor);
            let (from, to) = (anchor.min(next), anchor.max(next));
            tab.selection.clear();
            for k in from..=to {
                tab.selection.insert(tab.list[k].path.clone());
            }
        } else {
            tab.anchor = Some(next);
            tab.selection.clear();
            tab.selection.insert(path.clone());
        }
        tab.last_selected = Some(next);
        tab.scroll_to = Some(path);
    }

    pub fn update_marquee(&mut self, ctx: &Context, targets: &[(PathBuf, egui::Rect)]) {
        let Some(marquee) = self.marquee.clone() else {
            return;
        };
        let (pos, released) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.any_released() || !i.pointer.primary_down(),
            )
        });
        let current = pos.unwrap_or(marquee.current);
        if let Some(active) = self.marquee.as_mut() {
            active.current = current;
        }
        let rect = egui::Rect::from_two_pos(marquee.start, current);
        {
            let tab = self.tab_mut();
            let mut selection = if marquee.additive {
                marquee.base_selection.clone()
            } else {
                BTreeSet::new()
            };
            for (path, target) in targets {
                if rect.intersects(*target) {
                    selection.insert(path.clone());
                }
            }
            tab.selection = selection;
            tab.anchor = None;
            tab.last_selected = None;
        }
        if released {
            self.marquee = None;
            self.marquee_press = None;
            self.marquee_base = None;
            ctx.request_repaint();
            return;
        }
        let p = theme::palette(self.mode, self.accent);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("mt-marquee"),
        ));
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(2),
            p.accent.gamma_multiply(0.16),
        );
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(2),
            egui::Stroke::new(1.0_f32, p.accent),
            egui::StrokeKind::Inside,
        );
        ctx.request_repaint();
    }

    fn fit_window(&mut self, ctx: &Context) {
        if self.fit_done {
            return;
        }
        let (monitor, inner, outer, maximized) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.monitor_size,
                viewport.inner_rect,
                viewport.outer_rect,
                viewport.maximized.unwrap_or(false),
            )
        });
        let Some(monitor) = monitor else {
            self.fit_attempts = self.fit_attempts.saturating_add(1);
            if self.fit_attempts < 20 {
                ctx.request_repaint();
            } else {
                self.fit_done = true;
            }
            return;
        };
        if maximized {
            self.fit_done = true;
            return;
        }

        let reserved_bottom = 64.0;
        let max_width = (monitor.x - 72.0).max(720.0);
        let max_height = (monitor.y - reserved_bottom - 16.0).max(480.0);
        let mut changed = false;

        if let Some(inner) = inner {
            let target = egui::vec2(
                inner.width().min(max_width),
                inner.height().min(max_height),
            );
            if (target.x - inner.width()).abs() > 0.5
                || (target.y - inner.height()).abs() > 0.5
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(target));
                changed = true;
            }
        }

        if let Some(outer) = outer {
            let bottom_limit = monitor.y - reserved_bottom;
            if outer.max.y > bottom_limit {
                let y = (bottom_limit - outer.height()).max(0.0);
                if (y - outer.min.y).abs() > 0.5 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                        outer.min.x.max(0.0),
                        y,
                    )));
                    changed = true;
                }
            }
        }

        if changed {
            self.fit_attempts = self.fit_attempts.saturating_add(1);
            if self.fit_attempts >= 6 {
                self.fit_done = true;
            }
            ctx.request_repaint();
        } else {
            self.fit_done = true;
        }
    }

    fn handle_resize_edges(&mut self, ctx: &Context) {
        let (maximized, fullscreen) = ctx.input(|i| {
            let viewport = i.viewport();
            (
                viewport.maximized.unwrap_or(false),
                viewport.fullscreen.unwrap_or(false),
            )
        });
        if maximized || fullscreen {
            return;
        }
        let Some(pos) = ctx.pointer_hover_pos() else {
            return;
        };
        let rect = ctx.screen_rect();
        let edge = 4.0;
        let left = pos.x <= rect.left() + edge;
        let right = pos.x >= rect.right() - edge;
        let top = pos.y <= rect.top() + edge;
        let bottom = pos.y >= rect.bottom() - edge;
        if !left && !right && !top && !bottom {
            return;
        }
        let (direction, cursor) = match (left, right, top, bottom) {
            (true, _, true, _) => (
                egui::viewport::ResizeDirection::NorthWest,
                egui::CursorIcon::ResizeNwSe,
            ),
            (_, true, true, _) => (
                egui::viewport::ResizeDirection::NorthEast,
                egui::CursorIcon::ResizeNeSw,
            ),
            (true, _, _, true) => (
                egui::viewport::ResizeDirection::SouthWest,
                egui::CursorIcon::ResizeNeSw,
            ),
            (_, true, _, true) => (
                egui::viewport::ResizeDirection::SouthEast,
                egui::CursorIcon::ResizeNwSe,
            ),
            (true, _, _, _) => (
                egui::viewport::ResizeDirection::West,
                egui::CursorIcon::ResizeHorizontal,
            ),
            (_, true, _, _) => (
                egui::viewport::ResizeDirection::East,
                egui::CursorIcon::ResizeHorizontal,
            ),
            (_, _, true, _) => (
                egui::viewport::ResizeDirection::North,
                egui::CursorIcon::ResizeVertical,
            ),
            (_, _, _, true) => (
                egui::viewport::ResizeDirection::South,
                egui::CursorIcon::ResizeVertical,
            ),
            _ => return,
        };
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        if self.dup.open {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.close_duplicates_view();
            }
            return;
        }
        if self.phone.open {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.close_phone_view();
            }
            return;
        }
        let computer = self.tab().computer;
        let (
            delete,
            f2,
            f5,
            enter,
            backspace,
            up,
            down,
            ctrl_c,
            ctrl_x,
            ctrl_v,
            ctrl_a,
            ctrl_t,
            ctrl_w,
            ctrl_tab,
            ctrl_l,
            alt_left,
            alt_right,
            escape,
        ) = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl;
            (
                i.key_pressed(egui::Key::Delete),
                i.key_pressed(egui::Key::F2),
                i.key_pressed(egui::Key::F5),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                ctrl && i.key_pressed(egui::Key::C),
                ctrl && i.key_pressed(egui::Key::X),
                ctrl && i.key_pressed(egui::Key::V),
                ctrl && i.key_pressed(egui::Key::A),
                ctrl && i.key_pressed(egui::Key::T),
                ctrl && i.key_pressed(egui::Key::W),
                ctrl && i.key_pressed(egui::Key::Tab),
                ctrl && i.key_pressed(egui::Key::L),
                i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft),
                i.modifiers.alt && i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Escape),
            )
        });

        if ctrl_l {
            self.focus_address = true;
        }
        if ctrl_t {
            let path = self.tab().path.clone();
            self.add_tab(path);
        }
        if ctrl_w {
            self.close_tab(self.active);
        }
        if ctrl_tab && !self.tabs.is_empty() {
            self.active = (self.active + 1) % self.tabs.len();
        }
        if alt_left {
            let hidden = self.show_hidden;
            self.tab_mut().back(hidden);
        }
        if alt_right {
            let hidden = self.show_hidden;
            self.tab_mut().forward(hidden);
        }
        if f5 {
            let network = self.tab().network;
            if network {
                self.refresh_drives();
                self.refresh_network();
            } else if computer {
                self.refresh_drives();
            } else {
                let hidden = self.show_hidden;
                self.tab_mut().reload(hidden);
            }
        }
        if backspace {
            let hidden = self.show_hidden;
            self.tab_mut().up(hidden);
        }
        if escape {
            if self.marquee.is_some() || self.marquee_press.is_some() {
                let restore = self
                    .marquee
                    .take()
                    .map(|marquee| marquee.base_selection)
                    .or_else(|| self.marquee_base.take());
                self.marquee_press = None;
                self.marquee_base = None;
                if let Some(selection) = restore {
                    let tab = self.tab_mut();
                    tab.selection = selection;
                    tab.anchor = None;
                    tab.last_selected = None;
                }
            } else if self.drag_payload.is_some() {
                self.drag_payload = None;
            } else {
                let hidden = self.show_hidden;
                let tab = self.tab_mut();
                if !tab.filter.is_empty() {
                    tab.clear_search(hidden);
                } else {
                    tab.selection.clear();
                    tab.anchor = None;
                    tab.last_selected = None;
                }
            }
        }
        if ctrl_a {
            let tab = self.tab_mut();
            tab.selection = tab.list.iter().map(|e| e.path.clone()).collect();
            tab.anchor = None;
            tab.last_selected = None;
        }
        if (ctrl_c || ctrl_x) && !computer {
            let paths: Vec<PathBuf> = self.tab().selected_paths();
            if !paths.is_empty() {
                self.copy_to_clipboard(paths, ctrl_x);
            }
        }
        if ctrl_v && !computer {
            let dest = self.tab().path.clone();
            self.paste_into(dest);
        }
        if up || down {
            let extend = ctx.input(|i| i.modifiers.shift);
            self.move_selection(if down { 1 } else { -1 }, extend);
        }
        if enter {
            if let Some(entry) = self.tab().selected_entry().cloned() {
                self.open_path(entry.path);
            }
        }
        if delete && !computer {
            let paths: Vec<PathBuf> = self.tab().selected_paths();
            let shift = ctx.input(|i| i.modifiers.shift);
            if shift {
                self.confirm_delete_permanent(paths);
            } else {
                self.confirm_delete(paths);
            }
        }
        if f2 && !computer {
            if let Some(path) = self.tab().selected_entry().map(|e| e.path.clone()) {
                self.start_rename(path);
            }
        }
    }

    fn handle_dropped(&mut self, ctx: &Context) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        if files.is_empty() {
            return;
        }
        self.drag_payload = None;
        if self.tab().computer {
            return;
        }
        let dest = self.tab().path.clone();
        let mut paths: Vec<PathBuf> = Vec::new();
        for file in files {
            let Some(path) = file.path else { continue };
            if !path.exists() || fs::same_path(&path, &dest) {
                continue;
            }
            if paths.iter().any(|existing| fs::same_path(existing, &path)) {
                continue;
            }
            paths.push(path);
        }
        if paths.is_empty() {
            return;
        }
        let modifiers = ctx.input(|i| i.modifiers);
        let copy = !modifiers.shift;
        self.begin_transfer(paths, dest, copy, false);
    }

    fn draw_drag_ghost(&self, ctx: &Context) {
        let Some(drag) = &self.drag_payload else {
            return;
        };
        let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) else {
            return;
        };
        let p = theme::palette(self.mode, self.accent);
        let count = drag.paths.len();
        let action = ctx.input(|i| {
            if i.modifiers.ctrl {
                "Копировать"
            } else if i.modifiers.shift {
                "Переместить"
            } else {
                "Перетащить"
            }
        });
        let label = if count == 1 {
            let name = drag.paths[0]
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| drag.paths[0].display().to_string());
            format!("{action}: {name}")
        } else {
            format!("{action}: объектов {count}")
        };
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::new("mt-drag-ghost"),
        ));
        let galley = painter.layout_no_wrap(
            label,
            egui::FontId::proportional(12.0),
            p.text,
        );
        let rect = egui::Rect::from_min_size(
            pos + egui::vec2(14.0, 16.0),
            galley.size() + egui::vec2(18.0, 10.0),
        );
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(6),
            p.card.gamma_multiply(0.96),
        );
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(6),
            egui::Stroke::new(1.0_f32, p.accent),
            egui::StrokeKind::Inside,
        );
        painter.galley(rect.min + egui::vec2(9.0, 5.0), galley, p.text);
    }

    fn run_native_drag(&mut self, paths: Vec<PathBuf>) {
        let count = paths.len();
        let outcome = ole_drag::drag_files(self.hwnd, &paths);
        match outcome {
            ole_drag::DragOutcome::Copy => {
                self.toast(format!("Скопировано объектов: {count}"));
            }
            ole_drag::DragOutcome::Move => {
                let mut moved = 0usize;
                let mut errors = 0usize;
                for path in &paths {
                    if !path.exists() {
                        moved += 1;
                        continue;
                    }
                    match fs::remove_any(path) {
                        Ok(()) => moved += 1,
                        Err(_) => errors += 1,
                    }
                }
                self.refresh_after_ops();
                if errors > 0 {
                    self.toast_error(format!(
                        "Перемещено: {moved}, не удалось убрать исходные: {errors}"
                    ));
                } else {
                    self.toast(format!("Перемещено объектов: {moved}"));
                }
            }
            ole_drag::DragOutcome::None => {
                let missing = paths.iter().filter(|path| !path.exists()).count();
                if missing > 0 {
                    self.refresh_after_ops();
                    self.toast(format!("Перемещено объектов: {missing}"));
                }
            }
        }
    }

    fn handle_native_drag(&mut self, ctx: &Context) {
        if self.drag_payload.is_none() {
            return;
        }
        let (inside, focused, minimized) = ctx.input(|i| {
            let viewport = i.viewport();
            let pos = i.pointer.latest_pos();
            let inside = pos.is_some_and(|point| {
                viewport
                    .inner_rect
                    .is_none_or(|rect| rect.contains(point))
            });
            (
                inside,
                viewport.focused.unwrap_or(true),
                viewport.minimized.unwrap_or(false),
            )
        });
        let down = left_button_down(ctx);
        if !down {
            self.drag_payload = None;
            return;
        }
        if !inside || !focused || minimized {
            let Some(drag) = self.drag_payload.take() else {
                return;
            };
            if !drag.paths.is_empty() {
                self.run_native_drag(drag.paths);
            }
        }
    }

    fn poll_jobs(&mut self, ctx: &Context) {
        let hidden = self.show_hidden;
        let mut busy = false;
        for tab in &mut self.tabs {
            let query_now = tab.filter.trim().to_lowercase();
            if let Some(job) = tab.search_job.take() {
                match job.rx.try_recv() {
                    Ok(found) => {
                        if job.query == query_now {
                            tab.results = Some(SearchResults {
                                query: job.query.clone(),
                                entries: found,
                            });
                            tab.refresh_list(hidden);
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => {
                        tab.search_job = Some(job);
                        busy = true;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {}
                }
            }
            let needs_search = tab
                .results
                .as_ref()
                .is_none_or(|r| r.query != query_now);
            if tab.recursive
                && !tab.computer
                && !query_now.is_empty()
                && tab.search_job.is_none()
                && needs_search
                && tab.last_search_start.elapsed() > Duration::from_millis(220)
            {
                tab.start_search();
                busy = true;
            } else if tab.recursive
                && !tab.computer
                && !query_now.is_empty()
                && tab.search_job.is_none()
                && needs_search
            {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }

        if let Some(rx) = self.dup.rx.take() {
            match rx.try_recv() {
                Ok(groups) => {
                    self.dup.groups = groups;
                    self.dup.scanning = false;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.dup.rx = Some(rx);
                    busy = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.dup.scanning = false;
                }
            }
        }

        if let Some(rx) = self.drives_rx.take() {
            let mut latest = None;
            let mut closed = false;
            loop {
                match rx.try_recv() {
                    Ok(drives) => latest = Some(drives),
                    Err(mpsc::TryRecvError::Empty) => {
                        busy = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        closed = true;
                        break;
                    }
                }
            }
            if let Some(drives) = latest {
                self.drives = drives;
                self.sync_computer_list();
            }
            if closed {
                self.drives_loading = false;
            } else {
                self.drives_rx = Some(rx);
            }
        }

        if let Some(rx) = self.network_rx.take() {
            match rx.try_recv() {
                Ok(items) => {
                    self.network_items = items;
                    self.network_loading = false;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.network_rx = Some(rx);
                    busy = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.network_loading = false;
                }
            }
        }

        if self.toast.as_ref().is_some_and(|t| Instant::now() >= t.until) {
            self.toast = None;
        }
        if busy {
            ctx.request_repaint_after(Duration::from_millis(90));
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.was_focused {
            self.refresh_after_ops();
        }
        self.was_focused = focused;
        self.sync_clipboard();
        self.fit_window(ctx);
        self.handle_shortcuts(ctx);
        self.handle_dropped(ctx);
        self.poll_jobs(ctx);
        self.sync_dup_state();
        self.sync_phone_state();
        self.sync_update_state(ctx);

        self.tabs_bar(ctx);
        self.toolbar(ctx);
        self.command_bar(ctx);
        self.status_bar(ctx);
        self.sidebar(ctx);
        self.preview_panel(ctx);
        self.files_panel(ctx);
        self.draw_drag_ghost(ctx);
        self.handle_native_drag(ctx);
        self.dialogs(ctx);
        self.toast_ui(ctx);
        self.handle_resize_edges(ctx);

        if self.drag_payload.is_some() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        if focused {
            ctx.request_repaint_after(Duration::from_millis(600));
        }
        if self.toast.is_some()
            || self.dup.scanning
            || self.drives_loading
            || self.update.checking
            || self.update.downloading.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
}

#[cfg(windows)]
fn left_button_down(_ctx: &Context) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    let state = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) };
    (state as u16 & 0x8000) != 0
}

#[cfg(not(windows))]
fn left_button_down(ctx: &Context) -> bool {
    ctx.input(|i| i.pointer.primary_down())
}

fn transfer_one(src: &Path, target: &Path, copy: bool) -> std::io::Result<()> {
    if copy {
        fs::copy_to(src, target)
    } else {
        fs::move_to(src, target)
    }
}

fn job_apply_conflict(
    job: &mut PasteJob,
    src: &Path,
    existing: &Path,
    action: ConflictAction,
    rename: Option<&str>,
) -> Result<(), String> {
    let name = src
        .file_name()
        .map(|value| value.to_string_lossy().to_string())
        .ok_or_else(|| "Недопустимое имя файла".to_string())?;
    let target = match action {
        ConflictAction::Skip => {
            job.skipped += 1;
            return Ok(());
        }
        ConflictAction::Replace => {
            if existing.exists() && fs::remove_any(existing).is_err() {
                job.errors += 1;
                return Ok(());
            }
            job.dest.join(&name)
        }
        ConflictAction::KeepBoth => fs::unique_child(&job.dest, &name),
        ConflictAction::Rename => {
            let new_name = rename.unwrap_or_default().trim();
            if new_name.is_empty()
                || new_name == "."
                || new_name == ".."
                || new_name.contains(['/', '\\', ':'])
            {
                return Err("Введите корректное имя файла".into());
            }
            let target = job.dest.join(new_name);
            if target.exists() {
                return Err("Файл с таким именем уже существует".into());
            }
            target
        }
    };
    match transfer_one(src, &target, job.copy) {
        Ok(()) => job.done += 1,
        Err(_) => job.errors += 1,
    }
    Ok(())
}

