use std::path::{Path, PathBuf};

use eframe::egui::{self, Context, Id, Response, Sense, Ui};
use egui::{Align2, CornerRadius, FontId, Rect, RichText, Stroke};

use crate::app::{Action, App, Marquee, RenameState, Tab};
use crate::fs;
use crate::model::{
    DriveKind, Entry, GroupKey, NetworkItem, NetworkItemKind, QuickIcon, SortKey, ViewMode,
};
use crate::theme::{self, Palette};
use crate::ui::{drop_copy_modifiers, drop_highlight, icons, prepare_menu};

enum RenameEditResult {
    Commit,
    Cancel,
}

fn inline_rename_editor(
    ui: &mut Ui,
    rect: Rect,
    rename: &mut Option<RenameState>,
    path: &Path,
    p: &Palette,
    result: &mut Option<RenameEditResult>,
) -> bool {
    let Some(state) = rename.as_mut() else {
        return false;
    };
    if state.path != path {
        return false;
    }
    let id = Id::new(("mt-inline-rename", &state.path));
    let resp = ui.put(
        rect,
        egui::TextEdit::singleline(&mut state.name)
            .id(id)
            .font(FontId::proportional(13.0))
            .margin(egui::Margin::symmetric(6, 3))
            .text_color(p.text),
    );
    if state.focus {
        resp.request_focus();
        state.focus = false;
    } else if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *result = Some(RenameEditResult::Cancel);
    } else if resp.lost_focus() {
        *result = Some(RenameEditResult::Commit);
    }
    true
}

fn apply_rename_outcome(app: &mut App, rename: Option<RenameState>, result: Option<RenameEditResult>) {
    app.rename = rename;
    match result {
        Some(RenameEditResult::Cancel) => {
            app.rename = None;
        }
        Some(RenameEditResult::Commit) => {
            if let Some(state) = app.rename.take() {
                if !app.do_rename(&state.path, &state.name) {
                    app.rename = Some(RenameState {
                        path: state.path,
                        name: state.name,
                        focus: true,
                    });
                }
            }
        }
        None => {}
    }
}

fn column_rects(rect: Rect) -> (Rect, Rect, Rect, Rect) {
    let size_w = 92.0;
    let type_w = 132.0;
    let date_w = 150.0;
    let size = Rect::from_min_max(
        egui::pos2(rect.right() - size_w - 12.0, rect.top()),
        egui::pos2(rect.right() - 12.0, rect.bottom()),
    );
    let kind = Rect::from_min_max(
        egui::pos2(size.left() - type_w, rect.top()),
        egui::pos2(size.left() - 10.0, rect.bottom()),
    );
    let date = Rect::from_min_max(
        egui::pos2(kind.left() - date_w, rect.top()),
        egui::pos2(kind.left() - 10.0, rect.bottom()),
    );
    let name = Rect::from_min_max(
        egui::pos2(rect.left() + 12.0, rect.top()),
        egui::pos2(date.left() - 8.0, rect.bottom()),
    );
    (name, date, kind, size)
}

struct TileStyle {
    icon: f32,
    width: f32,
    height: f32,
    label_below: bool,
    meta: bool,
}

enum ListRow {
    Header(String),
    Entry(usize),
}

fn build_rows(list: &[Entry], key: GroupKey, asc: bool) -> Vec<ListRow> {
    if key == GroupKey::None {
        return (0..list.len()).map(ListRow::Entry).collect();
    }
    let mut rows = Vec::with_capacity(list.len() + 8);
    for (label, indices) in build_groups(list, key, asc) {
        if !label.is_empty() {
            rows.push(ListRow::Header(label));
        }
        rows.extend(indices.into_iter().map(ListRow::Entry));
    }
    rows
}

fn build_groups(list: &[Entry], key: GroupKey, asc: bool) -> Vec<(String, Vec<usize>)> {
    if key == GroupKey::None {
        return vec![(String::new(), (0..list.len()).collect())];
    }
    let today = chrono::Local::now().date_naive();
    let mut groups: std::collections::BTreeMap<String, Vec<usize>> =
        std::collections::BTreeMap::new();
    for (index, entry) in list.iter().enumerate() {
        groups
            .entry(group_label(entry, key, today))
            .or_default()
            .push(index);
    }
    let mut groups: Vec<(String, Vec<usize>)> = groups.into_iter().collect();
    groups.sort_by_key(|(label, _)| group_rank(key, label));
    if !asc {
        groups.reverse();
    }
    groups
}

fn group_rank(key: GroupKey, label: &str) -> (u8, String) {
    let rank = match key {
        GroupKey::Modified | GroupKey::Created => match label {
            "Сегодня" => 0,
            "Вчера" => 1,
            "На этой неделе" => 2,
            "В этом месяце" => 3,
            "В этом году" => 4,
            "Без даты" => 8,
            "Позже" => 9,
            _ => 5,
        },
        GroupKey::Size => match label {
            "Папки" => 0,
            "0–16 КБ" => 1,
            "16 КБ – 1 МБ" => 2,
            "1–16 МБ" => 3,
            "16–128 МБ" => 4,
            "128 МБ – 4 ГБ" => 5,
            "Больше 4 ГБ" => 6,
            _ => 7,
        },
        _ => 0,
    };
    (rank, label.to_lowercase())
}

fn group_label(entry: &Entry, key: GroupKey, today: chrono::NaiveDate) -> String {
    match key {
        GroupKey::None => String::new(),
        GroupKey::Name => entry
            .name
            .chars()
            .find(|c| c.is_alphanumeric())
            .map(|c| c.to_uppercase().collect::<String>())
            .unwrap_or_else(|| "#".to_string()),
        GroupKey::Kind => entry.type_name(),
        GroupKey::Size => {
            if entry.is_dir {
                "Папки".to_string()
            } else if entry.size < 16 * 1024 {
                "0–16 КБ".to_string()
            } else if entry.size < 1024 * 1024 {
                "16 КБ – 1 МБ".to_string()
            } else if entry.size < 16 * 1024 * 1024 {
                "1–16 МБ".to_string()
            } else if entry.size < 128 * 1024 * 1024 {
                "16–128 МБ".to_string()
            } else if entry.size < 4 * 1024 * 1024 * 1024 {
                "128 МБ – 4 ГБ".to_string()
            } else {
                "Больше 4 ГБ".to_string()
            }
        }
        GroupKey::Modified => date_group(entry.modified, today),
        GroupKey::Created => date_group(entry.created, today),
    }
}

fn date_group(time: Option<std::time::SystemTime>, today: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let Some(time) = time else {
        return "Без даты".to_string();
    };
    let dt: chrono::DateTime<chrono::Local> = time.into();
    let date = dt.date_naive();
    let days = (today - date).num_days();
    if days < 0 {
        return "Позже".to_string();
    }
    match days {
        0 => "Сегодня".to_string(),
        1 => "Вчера".to_string(),
        2..=6 => "На этой неделе".to_string(),
        _ if date.year() == today.year() && date.month() == today.month() => {
            "В этом месяце".to_string()
        }
        _ if date.year() == today.year() => "В этом году".to_string(),
        _ => date.format("%Y").to_string(),
    }
}

fn draw_group_header(ui: &mut Ui, width: f32, label: &str, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 30.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().rect_filled(rect, 0, p.panel);
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.bottom() - 0.5),
            egui::pos2(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, p.border),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        p.muted,
    );
}

impl TileStyle {
    fn for_mode(mode: ViewMode) -> Self {
        match mode {
            ViewMode::ExtraLargeIcons => Self {
                icon: 92.0,
                width: 140.0,
                height: 152.0,
                label_below: true,
                meta: false,
            },
            ViewMode::LargeIcons => Self {
                icon: 64.0,
                width: 114.0,
                height: 116.0,
                label_below: true,
                meta: false,
            },
            ViewMode::MediumIcons => Self {
                icon: 46.0,
                width: 94.0,
                height: 92.0,
                label_below: true,
                meta: false,
            },
            ViewMode::SmallIcons => Self {
                icon: 20.0,
                width: 210.0,
                height: 28.0,
                label_below: false,
                meta: false,
            },
            ViewMode::List => Self {
                icon: 16.0,
                width: 230.0,
                height: 24.0,
                label_below: false,
                meta: false,
            },
            ViewMode::Tiles => Self {
                icon: 44.0,
                width: 236.0,
                height: 66.0,
                label_below: false,
                meta: true,
            },
            ViewMode::Content => Self {
                icon: 32.0,
                width: 330.0,
                height: 48.0,
                label_below: false,
                meta: true,
            },
            ViewMode::Details => Self {
                icon: 46.0,
                width: 120.0,
                height: 120.0,
                label_below: true,
                meta: false,
            },
        }
    }
}
impl App {
    fn start_marquee(&mut self, ui: &Ui, pressed_on_background: bool) {
        let (origin, latest, additive) = ui.input(|i| {
            let press = self.marquee_press.map(|(pos, _)| pos);
            let origin = i
                .pointer
                .press_origin()
                .or(press)
                .or_else(|| i.pointer.latest_pos());
            let additive = self
                .marquee_press
                .map(|(_, add)| add)
                .unwrap_or(i.modifiers.ctrl || i.modifiers.shift);
            (origin, i.pointer.latest_pos(), additive)
        });
        if !pressed_on_background {
            return;
        }
        let Some(start) = origin else {
            return;
        };
        let base_selection = self
            .marquee_base
            .clone()
            .unwrap_or_else(|| self.tab().selection.clone());
        self.marquee = Some(Marquee {
            start,
            current: latest.unwrap_or(start),
            additive,
            base_selection,
        });
    }

    pub fn files_panel(&mut self, ctx: &Context) {
        let p = theme::palette(self.mode, self.accent);
        self.sync_computer_list();
        let frame = egui::Frame::NONE
            .fill(p.card)
            .inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 12,
                bottom: 10,
            });
        egui::CentralPanel::default()
            .frame(frame)
            .show(ctx, |ui| {
                if self.dup.open {
                    self.duplicates_view(ui, &p);
                    return;
                }
                if self.phone.open {
                    self.phone_view(ui, &p);
                    return;
                }
                let tab = self.tab();
                let network = tab.network;
                let computer = tab.computer;
                let view = tab.view;
                if network {
                    self.network_view(ui, &p);
                } else if computer {
                    self.computer_view(ui, &p);
                } else {
                    match view {
                        ViewMode::Details => self.details_view(ui, &p),
                        ViewMode::ExtraLargeIcons => {
                            self.icon_view(ui, &p, ViewMode::ExtraLargeIcons)
                        }
                        ViewMode::LargeIcons => {
                            self.icon_view(ui, &p, ViewMode::LargeIcons)
                        }
                        ViewMode::MediumIcons => {
                            self.icon_view(ui, &p, ViewMode::MediumIcons)
                        }
                        ViewMode::SmallIcons => {
                            self.icon_view(ui, &p, ViewMode::SmallIcons)
                        }
                        ViewMode::List => self.icon_view(ui, &p, ViewMode::List),
                        ViewMode::Tiles => self.icon_view(ui, &p, ViewMode::Tiles),
                        ViewMode::Content => self.icon_view(ui, &p, ViewMode::Content),
                    }
                }
            });
    }

    fn details_view(&mut self, ui: &mut Ui, p: &Palette) {
        let mut new_sort: Option<SortKey> = None;
        let hidden = self.show_hidden;
        let cut_list: Vec<PathBuf> = self
            .clipboard
            .as_ref()
            .filter(|c| c.cut)
            .map(|c| c.paths.clone())
            .unwrap_or_default();
        let search_active = self.tab().results.is_some() && !self.tab().filter.trim().is_empty();
        let error = self.tab().error.clone();
        let sort = self.tab().sort;
        let asc = self.tab().asc;
        let folder_view = self.tab().view;
        let folder_group = self.tab().group;
        let tab_id = self.tab().id;

        if let Some(error) = error {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Не удалось открыть папку")
                        .size(17.0)
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.label(RichText::new(error).size(12.0).color(p.muted));
            });
            return;
        }

        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 30.0), Sense::hover());
        ui.painter().rect_filled(rect, 0, p.card);
        ui.painter().line_segment(
            [
                egui::pos2(rect.left(), rect.bottom() - 0.5),
                egui::pos2(rect.right(), rect.bottom() - 0.5),
            ],
            Stroke::new(1.0_f32, p.border),
        );
        let (name_rect, date_rect, kind_rect, size_rect) = column_rects(rect);
        let columns = [
            (SortKey::Name, name_rect),
            (SortKey::Modified, date_rect),
            (SortKey::Kind, kind_rect),
            (SortKey::Size, size_rect),
        ];
        for (key, col_rect) in columns {
            let resp = ui.interact(
                col_rect,
                Id::new(("mt-sort", tab_id, key.label())),
                Sense::click(),
            );
            let active = sort == key;
            let label = if active {
                format!("{} {}", key.label(), if asc { "▲" } else { "▼" })
            } else {
                key.label().to_string()
            };
            ui.painter().text(
                col_rect.left_center() + egui::vec2(0.0, -1.0),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(12.0),
                if active { p.text } else { p.muted },
            );
            if resp.clicked() {
                new_sort = Some(key);
            }
        }

        let mut actions: Vec<Action> = Vec::new();
        let row_width = ui.available_width();
        let has_clipboard = self.clipboard.is_some();
        let drag_paths: Vec<PathBuf> = self
            .drag_payload
            .as_ref()
            .map(|payload| payload.paths.clone())
            .unwrap_or_default();
        let folder_path = self.tab().path.clone();
        let bg_rect = ui.available_rect_before_wrap();
        let bg = ui.interact(
            bg_rect,
            Id::new(("mt-bg", tab_id)),
            Sense::click_and_drag(),
        );
        bg.context_menu(|ui| {
            empty_folder_menu(
                ui,
                &mut actions,
                &folder_path,
                has_clipboard,
                folder_view,
                sort,
                asc,
                folder_group,
            );
        });
        // NOTE: не вызывать внутри ui.input методов Response, которые сами
        // берут блокировку контекста (drag_started_by/dragged_by) — это дедлок.
        let (pressed_bg, drag_started, primary_drag, released_now) = ui.input(|i| {
            (
                i.pointer.primary_pressed() && bg.is_pointer_button_down_on(),
                bg.drag_started(),
                i.pointer.primary_down() || i.pointer.primary_released(),
                i.pointer.any_released(),
            )
        });
        if pressed_bg {
            if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                let additive = ui.input(|i| i.modifiers.ctrl || i.modifiers.shift);
                let previous_selection = self.tab().selection.clone();
                if !additive {
                    let tab = self.tab_mut();
                    tab.selection.clear();
                    tab.anchor = None;
                    tab.last_selected = None;
                }
                self.marquee_base = Some(previous_selection);
                self.marquee_press = Some((pos, additive));
            }
        } else if released_now && self.marquee.is_none() {
            self.marquee_press = None;
            self.marquee_base = None;
        }
        if drag_started && primary_drag {
            self.start_marquee(ui, self.marquee_press.is_some());
        }
        let bg_clicked = bg.clicked()
            && ui.input(|i| !(i.modifiers.ctrl || i.modifiers.shift));
        if bg_clicked && self.marquee.is_none() {
            let tab = self.tab_mut();
            tab.selection.clear();
            tab.anchor = None;
            tab.last_selected = None;
            self.marquee_press = None;
            self.marquee_base = None;
        }

        let mut marquee_targets: Vec<(PathBuf, Rect)> = Vec::new();
        let mut rename = self.rename.take();
        let mut rename_result: Option<RenameEditResult> = None;
        {
            let tab = &mut self.tabs[self.active];
            if tab.list.is_empty() {
                ui.add_space(70.0);
                ui.vertical_centered(|ui| {
                    let text = if search_active || !tab.filter.is_empty() {
                        "Ничего не найдено"
                    } else {
                        "Папка пуста"
                    };
                    ui.label(RichText::new(text).size(16.0).color(p.muted));
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(if search_active {
                            "Попробуйте изменить запрос или включить поиск в подпапках"
                        } else {
                            "Перетащите файлы сюда или создайте новую папку"
                        })
                        .size(11.5)
                        .color(p.muted),
                    );
                });
            } else {
                let rows = build_rows(&tab.list, tab.group, tab.asc);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, 30.0, rows.len(), |ui, range| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for flat in range {
                            match &rows[flat] {
                                ListRow::Header(label) => {
                                    draw_group_header(ui, row_width, label, p);
                                }
                                ListRow::Entry(index) => details_row(
                                    ui,
                                    tab,
                                    *index,
                                    row_width,
                                    p,
                                    &cut_list,
                                    &drag_paths,
                                    &mut actions,
                                    &mut rename,
                                    &mut rename_result,
                                    &mut marquee_targets,
                                ),
                            }
                        }
                    });
            }
        }

        self.update_marquee(ui.ctx(), &marquee_targets);
        apply_rename_outcome(self, rename, rename_result);
        if let Some(key) = new_sort {
            let tab = self.tab_mut();
            if tab.sort == key {
                tab.asc = !tab.asc;
            } else {
                tab.sort = key;
                tab.asc = true;
            }
            tab.refresh_list(hidden);
        }
        for action in actions {
            self.apply_action(ui.ctx(), action);
        }
    }

    fn icon_view(&mut self, ui: &mut Ui, p: &Palette, mode: ViewMode) {
        let style = TileStyle::for_mode(mode);
        let mut actions: Vec<Action> = Vec::new();
        let tab_id = self.tab().id;
        let has_clipboard = self.clipboard.is_some();
        let drag_paths: Vec<PathBuf> = self
            .drag_payload
            .as_ref()
            .map(|payload| payload.paths.clone())
            .unwrap_or_default();
        let folder_path = self.tab().path.clone();
        let sort = self.tab().sort;
        let asc = self.tab().asc;
        let group = self.tab().group;
        let bg_rect = ui.available_rect_before_wrap();
        let bg = ui.interact(
            bg_rect,
            Id::new(("mt-bg-icons", tab_id)),
            Sense::click_and_drag(),
        );
        bg.context_menu(|ui| {
            empty_folder_menu(
                ui,
                &mut actions,
                &folder_path,
                has_clipboard,
                mode,
                sort,
                asc,
                group,
            );
        });
        // NOTE: не вызывать внутри ui.input методов Response, которые сами
        // берут блокировку контекста (drag_started_by/dragged_by) — это дедлок.
        let (pressed_bg, drag_started, primary_drag, released_now) = ui.input(|i| {
            (
                i.pointer.primary_pressed() && bg.is_pointer_button_down_on(),
                bg.drag_started(),
                i.pointer.primary_down() || i.pointer.primary_released(),
                i.pointer.any_released(),
            )
        });
        if pressed_bg {
            if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                let additive = ui.input(|i| i.modifiers.ctrl || i.modifiers.shift);
                let previous_selection = self.tab().selection.clone();
                if !additive {
                    let tab = self.tab_mut();
                    tab.selection.clear();
                    tab.anchor = None;
                    tab.last_selected = None;
                }
                self.marquee_base = Some(previous_selection);
                self.marquee_press = Some((pos, additive));
            }
        } else if released_now && self.marquee.is_none() {
            self.marquee_press = None;
            self.marquee_base = None;
        }
        if drag_started && primary_drag {
            self.start_marquee(ui, self.marquee_press.is_some());
        }
        let bg_clicked = bg.clicked()
            && ui.input(|i| !(i.modifiers.ctrl || i.modifiers.shift));
        if bg_clicked && self.marquee.is_none() {
            let tab = self.tab_mut();
            tab.selection.clear();
            tab.anchor = None;
            tab.last_selected = None;
            self.marquee_press = None;
            self.marquee_base = None;
        }
        let cut_list: Vec<PathBuf> = self
            .clipboard
            .as_ref()
            .filter(|clip| clip.cut)
            .map(|clip| clip.paths.clone())
            .unwrap_or_default();
        let mut marquee_targets: Vec<(PathBuf, Rect)> = Vec::new();
        let mut rename = self.rename.take();
        let mut rename_result: Option<RenameEditResult> = None;

        let tab = &mut self.tabs[self.active];
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if tab.list.is_empty() {
                    ui.add_space(70.0);
                    ui.vertical_centered(|ui| {
                        let text = if tab.filter.is_empty() {
                            "Папка пуста"
                        } else {
                            "Ничего не найдено"
                        };
                        ui.label(RichText::new(text).size(16.0).color(p.muted));
                    });
                    return;
                }
                let width = ui.available_width();
                let gap_x = if style.label_below { 8.0 } else { 6.0 };
                let gap_y = if style.label_below { 10.0 } else { 4.0 };
                let per_row =
                    (((width + gap_x) / (style.width + gap_x)).floor() as usize).max(1);
                ui.spacing_mut().item_spacing = egui::vec2(gap_x, gap_y);

                let groups = build_groups(&tab.list, tab.group, tab.asc);
                for (label, indices) in &groups {
                    if !label.is_empty() {
                        draw_group_header(ui, width, label, p);
                    }
                    for chunk in indices.chunks(per_row) {
                        ui.horizontal(|ui| {
                            for &index in chunk {
                            let entry = &tab.list[index];
                            let path = entry.path.clone();
                            let name = entry.name.clone();
                            let is_dir = entry.is_dir;
                            let kind = entry.kind();
                            let type_name = entry.type_name();
                            let size_text = if is_dir {
                                "—".to_string()
                            } else {
                                fs::format_size(entry.size)
                            };
                            let date_text = fs::format_time(entry.modified);
                            let selected = tab.selection.contains(&path);
                            let dim = cut_list.contains(&path);
                            let rename_active =
                                rename.as_ref().is_some_and(|state| state.path == path);

                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(style.width, style.height),
                                Sense::click_and_drag(),
                            );
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            marquee_targets.push((path.clone(), rect));
                            if selected {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(6),
                                    p.selection,
                                );
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(6),
                                    p.hover,
                                );
                            }
                            let color = if dim { p.muted } else { p.text };

                            if style.label_below {
                                let icon_rect = Rect::from_center_size(
                                    egui::pos2(
                                        rect.center().x,
                                        rect.top() + 10.0 + style.icon / 2.0,
                                    ),
                                    egui::vec2(style.icon, style.icon),
                                );
                                icons::entry_icon(ui.painter(), icon_rect, kind, p);
                                if dim {
                                    ui.painter().rect_filled(
                                        icon_rect,
                                        CornerRadius::same(4),
                                        p.card.gamma_multiply(0.5),
                                    );
                                }
                                let name_rect = Rect::from_min_max(
                                    egui::pos2(rect.left() + 4.0, icon_rect.bottom() + 4.0),
                                    egui::pos2(rect.right() - 4.0, rect.bottom()),
                                );
                                if rename_active {
                                    inline_rename_editor(
                                        ui,
                                        name_rect,
                                        &mut rename,
                                        &path,
                                        p,
                                        &mut rename_result,
                                    );
                                } else {
                                    let painter = ui.painter().with_clip_rect(name_rect);
                                    let galley = painter.layout(
                                        name.clone(),
                                        FontId::proportional(12.0),
                                        color,
                                        name_rect.width(),
                                    );
                                    let text_pos = egui::pos2(
                                        rect.center().x - galley.size().x / 2.0,
                                        name_rect.top(),
                                    );
                                    painter.galley(text_pos, galley, color);
                                }
                            } else {
                                let icon_rect = Rect::from_center_size(
                                    egui::pos2(
                                        rect.left() + 8.0 + style.icon / 2.0,
                                        rect.center().y,
                                    ),
                                    egui::vec2(style.icon, style.icon),
                                );
                                icons::entry_icon(ui.painter(), icon_rect, kind, p);
                                if dim {
                                    ui.painter().rect_filled(
                                        icon_rect,
                                        CornerRadius::same(4),
                                        p.card.gamma_multiply(0.5),
                                    );
                                }
                                let text_left = rect.left() + 12.0 + style.icon;
                                let text_right = rect.right() - 8.0;
                                let text_rect = Rect::from_min_max(
                                    egui::pos2(text_left, rect.top()),
                                    egui::pos2(text_right, rect.bottom()),
                                );
                                let name_y = if style.meta {
                                    rect.center().y - 7.0
                                } else {
                                    rect.center().y
                                };
                                if rename_active {
                                    let edit_rect = Rect::from_min_size(
                                        egui::pos2(text_left, name_y - 13.0),
                                        egui::vec2(text_rect.width().max(120.0), 26.0),
                                    );
                                    inline_rename_editor(
                                        ui,
                                        edit_rect,
                                        &mut rename,
                                        &path,
                                        p,
                                        &mut rename_result,
                                    );
                                } else {
                                    ui.painter()
                                        .with_clip_rect(text_rect)
                                        .text(
                                            egui::pos2(text_left, name_y),
                                            Align2::LEFT_CENTER,
                                            &name,
                                            FontId::proportional(if mode == ViewMode::List {
                                                12.0
                                            } else {
                                                13.0
                                            }),
                                            color,
                                        );
                                }
                                if style.meta && !rename_active {
                                    let mut meta = if is_dir {
                                        type_name.clone()
                                    } else {
                                        format!("{} · {}", type_name, size_text)
                                    };
                                    if mode == ViewMode::Content {
                                        meta = format!("{} · {}", meta, date_text);
                                    }
                                    ui.painter()
                                        .with_clip_rect(text_rect)
                                        .text(
                                            egui::pos2(text_left, name_y + 16.0),
                                            Align2::LEFT_CENTER,
                                            meta,
                                            FontId::proportional(10.5),
                                            p.muted,
                                        );
                                }
                            }

                            if !rename_active && resp.clicked() {
                                handle_click(ui, tab, index, &path);
                            }
                            if !rename_active && resp.double_clicked() {
                                actions.push(Action::Open(path.clone()));
                            }
                            if !rename_active && resp.middle_clicked() && is_dir {
                                actions.push(Action::OpenNewTab(path.clone()));
                            }
                            if !rename_active && resp.secondary_clicked() && !tab.selection.contains(&path) {
                                tab.selection.clear();
                                tab.selection.insert(path.clone());
                                tab.anchor = Some(index);
                                tab.last_selected = Some(index);
                            }
                            if !rename_active && resp.secondary_clicked() {
                                let sel: Vec<PathBuf> =
                                    tab.selection.iter().cloned().collect();
                                actions.push(Action::ShellMenu(sel));
                            }
                            if !rename_active && resp.drag_started() {
                                let paths = if tab.selection.contains(&path) {
                                    tab.selected_paths()
                                } else {
                                    tab.selection.clear();
                                    tab.selection.insert(path.clone());
                                    tab.anchor = Some(index);
                                    tab.last_selected = Some(index);
                                    vec![path.clone()]
                                };
                                actions.push(Action::BeginDrag(paths));
                            }
                            if is_dir
                                && !drag_paths.is_empty()
                                && !drag_paths.iter().any(|p| fs::same_path(p, &path))
                                && ui.rect_contains_pointer(rect)
                            {
                                drop_highlight(ui, rect, p.accent);
                                if ui.input(|i| i.pointer.any_released()) {
                                    let copy = drop_copy_modifiers(ui, &drag_paths, &path);
                                    actions.push(Action::DropFiles {
                                        paths: drag_paths.clone(),
                                        dest: path.clone(),
                                        copy,
                                    });
                                }
                            }
                            let _ = resp.on_hover_text(path.display().to_string());

                            if tab.scroll_to.as_ref() == Some(&path) {
                                ui.scroll_to_rect(rect, Some(egui::Align::Center));
                                tab.scroll_to = None;
                            }
                        }
                    });
                    }
                }
            });

        self.update_marquee(ui.ctx(), &marquee_targets);
        apply_rename_outcome(self, rename, rename_result);
        for action in actions {
            self.apply_action(ui.ctx(), action);
        }
    }
    fn computer_view(&mut self, ui: &mut Ui, p: &Palette) {
        let mut actions: Vec<Action> = Vec::new();
        let mut refresh = false;
        let width = ui.available_width();
        let quick: Vec<_> = self
            .quick
            .iter()
            .filter(|link| {
                matches!(
                    link.icon,
                    crate::model::QuickIcon::Desktop
                        | crate::model::QuickIcon::Downloads
                        | crate::model::QuickIcon::Documents
                        | crate::model::QuickIcon::Pictures
                        | crate::model::QuickIcon::Music
                        | crate::model::QuickIcon::Videos
                )
            })
            .cloned()
            .collect();
        let drives = self.drives.clone();
        let pinned = self.pinned.clone();
        let all_list = self.tab().list.clone();
        let network_paths: std::collections::BTreeSet<PathBuf> = drives
            .iter()
            .filter(|drive| drive.kind == crate::model::DriveKind::Network)
            .map(|drive| drive.path.clone())
            .collect();
        let list: Vec<Entry> = all_list
            .iter()
            .filter(|entry| !network_paths.contains(&entry.path))
            .cloned()
            .collect();
        let network_list: Vec<Entry> = all_list
            .iter()
            .filter(|entry| network_paths.contains(&entry.path))
            .cloned()
            .collect();
        let filter = self.tab().filter.clone();
        let tab_id = self.tab().id;
        let drag_paths: Vec<PathBuf> = self
            .drag_payload
            .as_ref()
            .map(|payload| payload.paths.clone())
            .unwrap_or_default();
        let folders_collapsed = self.pc_folders_collapsed;
        let drives_collapsed = self.pc_drives_collapsed;
        let network_collapsed = self.pc_network_collapsed;
        let mut toggle_folders = false;
        let mut toggle_drives = false;
        let mut toggle_network = false;
        let bg_rect = ui.available_rect_before_wrap();
        let bg = ui.interact(bg_rect, Id::new(("mt-pc-bg", tab_id)), Sense::click());
        bg.context_menu(|ui| {
            prepare_menu(ui);
            if ui.button("Свойства").clicked() {
                actions.push(Action::ComputerProperties);
                ui.close_menu();
            }
            if ui.button("Обновить").clicked() {
                actions.push(Action::Refresh);
                ui.close_menu();
            }
        });

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(2.0);
                if filter.trim().is_empty() {
                    let folder_header =
                        section_toggle(ui, "Папки", quick.len(), folders_collapsed, p);
                    if folder_header.clicked() {
                        toggle_folders = true;
                    }
                    if !folders_collapsed {
                    ui.add_space(8.0);
                    let gap = 10.0;
                    let per_row = (((width + gap) / (215.0 + gap)).floor() as usize)
                        .clamp(2, 4);
                    let folder_w =
                        (width - gap * per_row.saturating_sub(1) as f32) / per_row as f32;
                    let folder_h = 58.0;
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for chunk in quick.chunks(per_row) {
                        ui.horizontal(|ui| {
                            for link in chunk {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(folder_w, folder_h),
                                    Sense::click(),
                                );
                                if !ui.is_rect_visible(rect) {
                                    continue;
                                }
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    if resp.hovered() { p.hover } else { p.input },
                                );
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(8),
                                    Stroke::new(
                                        1.0_f32,
                                        if resp.hovered() {
                                            p.accent.gamma_multiply(0.55)
                                        } else {
                                            p.border
                                        },
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                let icon_rect = Rect::from_center_size(
                                    egui::pos2(rect.left() + 29.0, rect.center().y),
                                    egui::vec2(25.0, 25.0),
                                );
                                icons::quick_icon(
                                    ui.painter(),
                                    icon_rect,
                                    link.icon,
                                    p.muted,
                                    p,
                                );
                                let text_left = rect.left() + 50.0;
                                ui.painter()
                                    .with_clip_rect(Rect::from_min_max(
                                        egui::pos2(text_left, rect.top()),
                                        egui::pos2(rect.right() - 10.0, rect.bottom()),
                                    ))
                                    .text(
                                        egui::pos2(text_left, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        &link.label,
                                        FontId::proportional(12.5),
                                        p.text,
                                    );
                                if resp.clicked() {
                                    actions.push(Action::Open(link.path.clone()));
                                }
                                resp.context_menu(|ui| {
                                    prepare_menu(ui);
                                    if ui.button("Открыть").clicked() {
                                        actions.push(Action::Open(link.path.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Открыть в новой вкладке").clicked() {
                                        actions.push(Action::OpenNewTab(link.path.clone()));
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Копировать путь").clicked() {
                                        actions.push(Action::CopyPath(link.path.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Свойства").clicked() {
                                        actions.push(Action::Properties(link.path.clone()));
                                        ui.close_menu();
                                    }
                                });
                                if !drag_paths.is_empty()
                                    && ui.rect_contains_pointer(rect)
                                    && !drag_paths.iter().any(|p| fs::same_path(p, &link.path))
                                {
                                    drop_highlight(ui, rect, p.accent);
                                    if ui.input(|i| i.pointer.any_released()) {
                                        let copy =
                                            drop_copy_modifiers(ui, &drag_paths, &link.path);
                                        actions.push(Action::DropFiles {
                                            paths: drag_paths.clone(),
                                            dest: link.path.clone(),
                                            copy,
                                        });
                                    }
                                }
                            }
                        });
                    }
                    ui.add_space(18.0);
                    }
                }

                ui.horizontal(|ui| {
                    let drives_header =
                        section_toggle(ui, "Устройства и диски", list.len(), drives_collapsed, p);
                    if drives_header.clicked() {
                        toggle_drives = true;
                    }
                });
                if !drives_collapsed {
                    ui.add_space(8.0);
                    if list.is_empty() {
                    ui.add_space(16.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(if filter.trim().is_empty() {
                                "Локальные диски не найдены"
                            } else {
                                "Ничего не найдено"
                            })
                            .size(12.5)
                            .color(p.muted),
                        );
                    });
                } else {
                let gap = 10.0;
                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                let per_row = (((width + gap) / (320.0 + gap)).floor() as usize).clamp(1, 3);
                let card_w =
                    (width - gap * per_row.saturating_sub(1) as f32) / per_row as f32;
                let card_h = 104.0;
                let card_count = list.len();

                for row_start in (0..card_count).step_by(per_row) {
                    ui.horizontal(|ui| {
                        for (index, entry) in list
                            .iter()
                            .enumerate()
                            .skip(row_start)
                            .take(per_row)
                        {
                            let path = entry.path.clone();
                            let info = drives.iter().find(|drive| drive.path == path);
                            let selected =
                                self.tabs[self.active].selection.contains(&path);
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(card_w, card_h),
                                Sense::click(),
                            );
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            if selected {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    p.selection,
                                );
                            } else if resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    p.hover,
                                );
                            } else {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    p.input,
                                );
                            }
                            ui.painter().rect_stroke(
                                rect,
                                CornerRadius::same(8),
                                Stroke::new(
                                    1.0_f32,
                                    if selected { p.accent } else { p.border },
                                ),
                                egui::StrokeKind::Inside,
                            );

                            let icon_rect = Rect::from_center_size(
                                egui::pos2(rect.left() + 32.0, rect.top() + 34.0),
                                egui::vec2(34.0, 34.0),
                            );
                            match info {
                                Some(drive) => icons::drive_icon(
                                    ui.painter(),
                                    icon_rect,
                                    drive.kind,
                                    drive.available,
                                    p,
                                ),
                                None => icons::entry_icon(
                                    ui.painter(),
                                    icon_rect,
                                    crate::model::FileKind::Folder,
                                    p,
                                ),
                            }

                            let text_left = rect.left() + 58.0;
                            let text_clip = Rect::from_min_max(
                                egui::pos2(text_left, rect.top()),
                                egui::pos2(rect.right() - 12.0, rect.bottom()),
                            );
                            ui.painter()
                                .with_clip_rect(text_clip)
                                .text(
                                    egui::pos2(text_left, rect.top() + 20.0),
                                    Align2::LEFT_CENTER,
                                    &entry.name,
                                    FontId::proportional(13.0),
                                    p.text,
                                );

                            let subtitle = match info {
                                Some(drive) => {
                                    if drive.kind == crate::model::DriveKind::Network {
                                        drive.kind.label().to_string()
                                    } else if !drive.file_system.is_empty() {
                                        format!(
                                            "{} · {}",
                                            drive.kind.label(),
                                            drive.file_system
                                        )
                                    } else {
                                        drive.kind.label().to_string()
                                    }
                                }
                                None => "Диск".to_string(),
                            };
                            ui.painter().with_clip_rect(text_clip).text(
                                egui::pos2(text_left, rect.top() + 39.0),
                                Align2::LEFT_CENTER,
                                subtitle,
                                FontId::proportional(10.5),
                                p.muted,
                            );

                            match info {
                                Some(drive) if drive.total > 0 => {
                                    let bar = Rect::from_min_max(
                                        egui::pos2(rect.left() + 16.0, rect.bottom() - 30.0),
                                        egui::pos2(rect.right() - 16.0, rect.bottom() - 24.0),
                                    );
                                    ui.painter().rect_filled(
                                        bar,
                                        CornerRadius::same(3),
                                        p.bg,
                                    );
                                    let usage = drive.usage().clamp(0.0, 1.0);
                                    if usage > 0.001 {
                                        ui.painter().rect_filled(
                                            Rect::from_min_size(
                                                bar.min,
                                                egui::vec2(bar.width() * usage, bar.height()),
                                            ),
                                            CornerRadius::same(3),
                                            if usage > 0.9 { p.danger } else { p.accent },
                                        );
                                    }
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 16.0, rect.bottom() - 12.0),
                                        Align2::LEFT_CENTER,
                                        format!(
                                            "Свободно {} из {}",
                                            fs::format_size(drive.free),
                                            fs::format_size(drive.total)
                                        ),
                                        FontId::proportional(9.5),
                                        p.muted,
                                    );
                                }
                                Some(drive) => {
                                    let text = if drive.available {
                                        drive.kind.label()
                                    } else {
                                        "Недоступен"
                                    };
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 16.0, rect.bottom() - 16.0),
                                        Align2::LEFT_CENTER,
                                        text,
                                        FontId::proportional(10.0),
                                        if drive.available {
                                            p.muted
                                        } else {
                                            p.danger
                                        },
                                    );
                                }
                                None => {}
                            }

                            if resp.clicked() {
                                let orig = self.tabs[self.active]
                                    .list
                                    .iter()
                                    .position(|item| item.path == path)
                                    .unwrap_or(index);
                                let tab = &mut self.tabs[self.active];
                                handle_click(ui, tab, orig, &path);
                            }
                            if resp.double_clicked() {
                                actions.push(Action::Open(path.clone()));
                            }
                            if resp.middle_clicked() {
                                actions.push(Action::OpenNewTab(path.clone()));
                            }
                            if resp.secondary_clicked()
                                && !self.tabs[self.active].selection.contains(&path)
                            {
                                let orig = self.tabs[self.active]
                                    .list
                                    .iter()
                                    .position(|item| item.path == path)
                                    .unwrap_or(index);
                                let tab = &mut self.tabs[self.active];
                                tab.selection.clear();
                                tab.selection.insert(path.clone());
                                tab.anchor = Some(orig);
                                tab.last_selected = Some(orig);
                            }
                            resp.context_menu(|ui| {
                                prepare_menu(ui);
                                if ui.button("Открыть").clicked() {
                                    actions.push(Action::Open(path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Открыть в новой вкладке").clicked() {
                                    actions.push(Action::OpenNewTab(path.clone()));
                                    ui.close_menu();
                                }
                                let is_pinned = pinned
                                    .iter()
                                    .any(|pinned| fs::same_path(pinned, &path));
                                if ui
                                    .button(if is_pinned { "Открепить" } else { "Закрепить" })
                                    .clicked()
                                {
                                    if is_pinned {
                                        actions.push(Action::Unpin(path.clone()));
                                    } else {
                                        actions.push(Action::Pin(path.clone()));
                                    }
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Копировать путь").clicked() {
                                    actions.push(Action::CopyPath(path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Свойства").clicked() {
                                    actions.push(Action::Properties(path.clone()));
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Обновить").clicked() {
                                    actions.push(Action::Refresh);
                                    ui.close_menu();
                                }
                            });
                            if info.is_some_and(|drive| drive.available)
                                && !drag_paths.is_empty()
                                && ui.rect_contains_pointer(rect)
                            {
                                drop_highlight(ui, rect, p.accent);
                                if ui.input(|i| i.pointer.any_released()) {
                                    let copy = drop_copy_modifiers(ui, &drag_paths, &path);
                                    actions.push(Action::DropFiles {
                                        paths: drag_paths.clone(),
                                        dest: path.clone(),
                                        copy,
                                    });
                                }
                            }
                            let _ = resp.on_hover_text(path.display().to_string());

                            if self.tabs[self.active].scroll_to.as_ref() == Some(&path) {
                                ui.scroll_to_rect(rect, Some(egui::Align::Center));
                                self.tabs[self.active].scroll_to = None;
                            }
                        }
                    });
                }
                }
                }

                ui.add_space(20.0);
                let net_header =
                    section_toggle(ui, "Сеть", network_list.len(), network_collapsed, p);
                let net_clicked = net_header.clicked();
                if net_clicked {
                    toggle_network = true;
                }
                net_header.context_menu(|ui| {
                    prepare_menu(ui);
                    if ui.button("Добавить сетевой ресурс…").clicked() {
                        actions.push(Action::AddNetworkResource);
                        ui.close_menu();
                    }
                    if ui.button("Обновить").clicked() {
                        refresh = true;
                        ui.close_menu();
                    }
                });
                if !network_collapsed {
                ui.add_space(4.0);
                if network_list.is_empty() {
                    ui.label(
                        RichText::new("Нет сетевых дисков")
                            .size(11.0)
                            .color(p.muted),
                    );
                } else {
                    let gap = 10.0;
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    let per_row =
                        (((width + gap) / (320.0 + gap)).floor() as usize).clamp(1, 3);
                    let card_w =
                        (width - gap * per_row.saturating_sub(1) as f32) / per_row as f32;
                    let card_h = 104.0;
                    for row_start in (0..network_list.len()).step_by(per_row) {
                        ui.horizontal(|ui| {
                            for (index, entry) in network_list
                                .iter()
                                .enumerate()
                                .skip(row_start)
                                .take(per_row)
                            {
                                let path = entry.path.clone();
                                let info = drives.iter().find(|drive| drive.path == path);
                                let selected =
                                    self.tabs[self.active].selection.contains(&path);
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(card_w, card_h),
                                    Sense::click(),
                                );
                                if !ui.is_rect_visible(rect) {
                                    continue;
                                }
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    if selected {
                                        p.selection
                                    } else if resp.hovered() {
                                        p.hover
                                    } else {
                                        p.input
                                    },
                                );
                                ui.painter().rect_stroke(
                                    rect,
                                    CornerRadius::same(8),
                                    Stroke::new(
                                        1.0_f32,
                                        if selected { p.accent } else { p.border },
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                let icon_rect = Rect::from_center_size(
                                    egui::pos2(rect.left() + 32.0, rect.top() + 34.0),
                                    egui::vec2(34.0, 34.0),
                                );
                                if let Some(drive) = info {
                                    icons::drive_icon(
                                        ui.painter(),
                                        icon_rect,
                                        drive.kind,
                                        drive.available,
                                        p,
                                    );
                                    ui.painter()
                                        .with_clip_rect(Rect::from_min_max(
                                            egui::pos2(rect.left() + 58.0, rect.top()),
                                            egui::pos2(rect.right() - 12.0, rect.bottom()),
                                        ))
                                        .text(
                                            egui::pos2(rect.left() + 58.0, rect.top() + 20.0),
                                            Align2::LEFT_CENTER,
                                            &entry.name,
                                            FontId::proportional(13.0),
                                            p.text,
                                        );
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 58.0, rect.top() + 40.0),
                                        Align2::LEFT_CENTER,
                                        drive
                                            .unc
                                            .clone()
                                            .unwrap_or_else(|| drive.kind.label().to_string()),
                                        FontId::proportional(10.5),
                                        p.muted,
                                    );
                                }
                                if resp.clicked() {
                                    let orig = self.tabs[self.active]
                                        .list
                                        .iter()
                                        .position(|item| item.path == path)
                                        .unwrap_or(index);
                                    let tab = &mut self.tabs[self.active];
                                    handle_click(ui, tab, orig, &path);
                                }
                                if resp.double_clicked() {
                                    actions.push(Action::Open(path.clone()));
                                }
                                if resp.middle_clicked() {
                                    actions.push(Action::OpenNewTab(path.clone()));
                                }
                                if resp.secondary_clicked()
                                    && !self.tabs[self.active].selection.contains(&path)
                                {
                                    let orig = self.tabs[self.active]
                                        .list
                                        .iter()
                                        .position(|item| item.path == path)
                                        .unwrap_or(index);
                                    let tab = &mut self.tabs[self.active];
                                    tab.selection.clear();
                                    tab.selection.insert(path.clone());
                                    tab.anchor = Some(orig);
                                    tab.last_selected = Some(orig);
                                }
                                resp.context_menu(|ui| {
                                    prepare_menu(ui);
                                    if ui.button("Открыть").clicked() {
                                        actions.push(Action::Open(path.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Открыть в новой вкладке").clicked() {
                                        actions.push(Action::OpenNewTab(path.clone()));
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Свойства").clicked() {
                                        actions.push(Action::Properties(path.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Добавить сетевой ресурс…").clicked() {
                                        actions.push(Action::AddNetworkResource);
                                        ui.close_menu();
                                    }
                                    if ui.button("Обновить").clicked() {
                                        refresh = true;
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                    }
                }
                }
            });

        if toggle_folders {
            self.pc_folders_collapsed = !folders_collapsed;
        }
        if toggle_drives {
            self.pc_drives_collapsed = !drives_collapsed;
        }
        if toggle_network {
            self.pc_network_collapsed = !network_collapsed;
        }
        if refresh {
            self.refresh_drives();
        }
        for action in actions {
            self.apply_action(ui.ctx(), action);
        }
    }

    fn network_view(&mut self, ui: &mut Ui, p: &Palette) {
        let mut actions: Vec<Action> = Vec::new();
        let loading = self.network_loading;
        let resources_collapsed = self.net_resources_collapsed;
        let devices_collapsed = self.net_devices_collapsed;
        let mut toggle_resources = false;
        let mut toggle_devices = false;
        let filter = self.tab().filter.trim().to_lowercase();
        let tab_id = self.tab().id;
        let drives = self.drives.clone();
        let shell_items = self.network_items.clone();

        let mut resources: Vec<NetworkItem> = Vec::new();
        for drive in drives.iter().filter(|drive| drive.kind == DriveKind::Network) {
            let name = if drive.label.trim().is_empty() {
                drive.display_name()
            } else {
                drive.label.clone()
            };
            let detail = if let Some(unc) = &drive.unc {
                format!("Сетевой диск {}: · {}", drive.letter, unc)
            } else {
                format!("Сетевой диск {}:", drive.letter)
            };
            resources.push(NetworkItem {
                name,
                detail,
                location: drive
                    .unc
                    .clone()
                    .unwrap_or_else(|| drive.path.display().to_string()),
                path: Some(drive.path.clone()),
                kind: NetworkItemKind::Share,
            });
        }

        let mut devices: Vec<NetworkItem> = Vec::new();
        for item in shell_items {
            if item.kind == NetworkItemKind::Device {
                devices.push(item);
                continue;
            }
            let duplicate = item.path.as_ref().is_some_and(|path| {
                resources.iter().any(|resource| {
                    resource
                        .path
                        .as_ref()
                        .is_some_and(|existing| fs::same_path(existing, path))
                })
            });
            if !duplicate {
                resources.push(item);
            }
        }

        for device in self.phone.online_devices() {
            devices.push(NetworkItem {
                name: device.name,
                detail: format!("Телефон Provodnik · {}", device.ip),
                location: "provodnik://phone".into(),
                path: None,
                kind: NetworkItemKind::Device,
            });
        }

        if !filter.is_empty() {
            resources.retain(|item| {
                item.name.to_lowercase().contains(&filter)
                    || item.detail.to_lowercase().contains(&filter)
                    || item.location.to_lowercase().contains(&filter)
            });
            devices.retain(|item| {
                item.name.to_lowercase().contains(&filter)
                    || item.detail.to_lowercase().contains(&filter)
                    || item.location.to_lowercase().contains(&filter)
            });
        }

        let bg_rect = ui.available_rect_before_wrap();
        let bg = ui.interact(bg_rect, Id::new(("mt-net-bg", tab_id)), Sense::click());
        bg.context_menu(|ui| {
            prepare_menu(ui);
            if ui.button("Добавить сетевой ресурс…").clicked() {
                actions.push(Action::AddNetworkResource);
                ui.close_menu();
            }
            if ui.button("Обновить").clicked() {
                actions.push(Action::RefreshNetwork);
                ui.close_menu();
            }
        });

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(4.0);
                let content_width = ui.available_width().max(160.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(content_width, 30.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(RichText::new("Сеть").size(16.0).strong().color(p.text));
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if loading {
                                    ui.spinner();
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Обновить").size(11.0),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    actions.push(Action::RefreshNetwork);
                                }
                                if ui
                                    .button(
                                        RichText::new("Добавить сетевой ресурс…")
                                            .size(11.5),
                                    )
                                    .clicked()
                                {
                                    actions.push(Action::AddNetworkResource);
                                }
                            },
                        );
                    },
                );
                ui.add_space(10.0);
                if network_section(
                    ui,
                    "Сетевые ресурсы",
                    &resources,
                    content_width,
                    loading,
                    resources_collapsed,
                    "Сетевые ресурсы не найдены",
                    p,
                    &mut actions,
                ) {
                    toggle_resources = true;
                }
                ui.add_space(18.0);
                if network_section(
                    ui,
                    "Устройства в сети",
                    &devices,
                    content_width,
                    loading,
                    devices_collapsed,
                    "Устройства в сети не найдены",
                    p,
                    &mut actions,
                ) {
                    toggle_devices = true;
                }
            });

        if toggle_resources {
            self.net_resources_collapsed = !resources_collapsed;
        }
        if toggle_devices {
            self.net_devices_collapsed = !devices_collapsed;
        }
        for action in actions {
            self.apply_action(ui.ctx(), action);
        }
    }
}

fn section_toggle(
    ui: &mut Ui,
    title: &str,
    count: usize,
    collapsed: bool,
    p: &Palette,
) -> Response {
    let title_galley =
        ui.painter()
            .layout_no_wrap(title.to_owned(), FontId::proportional(13.0), p.text);
    let count_galley = ui.painter().layout_no_wrap(
        format!("· {count}"),
        FontId::proportional(11.0),
        p.muted,
    );
    let width =
        (20.0 + title_galley.size().x + 7.0 + count_galley.size().x + 12.0).max(120.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 26.0), Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), p.hover);
        }
        let cx = rect.left() + 8.0;
        let cy = rect.center().y;
        if collapsed {
            ui.painter().line_segment(
                [egui::pos2(cx - 2.0, cy - 4.0), egui::pos2(cx + 2.5, cy)],
                Stroke::new(1.3_f32, p.muted),
            );
            ui.painter().line_segment(
                [egui::pos2(cx + 2.5, cy), egui::pos2(cx - 2.0, cy + 4.0)],
                Stroke::new(1.3_f32, p.muted),
            );
        } else {
            ui.painter().line_segment(
                [egui::pos2(cx - 4.0, cy - 2.0), egui::pos2(cx, cy + 2.5)],
                Stroke::new(1.3_f32, p.muted),
            );
            ui.painter().line_segment(
                [egui::pos2(cx, cy + 2.5), egui::pos2(cx + 4.0, cy - 2.0)],
                Stroke::new(1.3_f32, p.muted),
            );
        }
        let title_pos = egui::pos2(rect.left() + 18.0, cy - title_galley.size().y * 0.5);
        let title_width = title_galley.size().x;
        ui.painter().galley(title_pos, title_galley, p.text);
        let count_pos = egui::pos2(
            title_pos.x + title_width + 7.0,
            cy - count_galley.size().y * 0.5,
        );
        ui.painter().galley(count_pos, count_galley, p.muted);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(clippy::too_many_arguments)]
fn network_section(
    ui: &mut Ui,
    title: &str,
    items: &[NetworkItem],
    width: f32,
    loading: bool,
    collapsed: bool,
    empty_text: &str,
    p: &Palette,
    actions: &mut Vec<Action>,
) -> bool {
    let header = section_toggle(ui, title, items.len(), collapsed, p);
    let toggled = header.clicked();
    if collapsed {
        return toggled;
    }
    ui.add_space(8.0);
    if items.is_empty() {
        ui.label(
            RichText::new(if loading { "Поиск…" } else { empty_text })
                .size(11.0)
                .color(p.muted),
        );
        return toggled;
    }
    let gap = 10.0;
    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
    let per_row = ((width + gap) / (285.0 + gap)).floor() as usize;
    let per_row = per_row.clamp(1, 4);
    let card_w = (width - gap * per_row.saturating_sub(1) as f32) / per_row as f32;
    let card_h = 92.0;
    for chunk in items.chunks(per_row) {
        ui.horizontal(|ui| {
            for item in chunk {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(card_w, card_h), Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(8),
                    if resp.hovered() { p.hover } else { p.input },
                );
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0_f32, p.border),
                    egui::StrokeKind::Inside,
                );
                let icon_rect = Rect::from_center_size(
                    egui::pos2(rect.left() + 32.0, rect.top() + 35.0),
                    egui::vec2(32.0, 32.0),
                );
                match item.kind {
                    NetworkItemKind::Share => icons::drive_icon(
                        ui.painter(),
                        icon_rect,
                        DriveKind::Network,
                        true,
                        p,
                    ),
                    NetworkItemKind::Computer | NetworkItemKind::Device => icons::quick_icon(
                        ui.painter(),
                        icon_rect,
                        QuickIcon::Computer,
                        p.muted,
                        p,
                    ),
                }
                let text_left = rect.left() + 58.0;
                let clip = Rect::from_min_max(
                    egui::pos2(text_left, rect.top()),
                    egui::pos2(rect.right() - 10.0, rect.bottom()),
                );
                ui.painter().with_clip_rect(clip).text(
                    egui::pos2(text_left, rect.top() + 26.0),
                    Align2::LEFT_CENTER,
                    &item.name,
                    FontId::proportional(13.0),
                    p.text,
                );
                ui.painter().with_clip_rect(clip).text(
                    egui::pos2(text_left, rect.top() + 47.0),
                    Align2::LEFT_CENTER,
                    &item.detail,
                    FontId::proportional(10.5),
                    p.muted,
                );
                let subtitle = if item.kind == NetworkItemKind::Device {
                    String::new()
                } else if let Some(path) = &item.path {
                    path.display().to_string()
                } else {
                    item.location.clone()
                };
                if !subtitle.is_empty() {
                    ui.painter().with_clip_rect(clip).text(
                        egui::pos2(text_left, rect.top() + 67.0),
                        Align2::LEFT_CENTER,
                        subtitle,
                        FontId::proportional(10.0),
                        p.muted,
                    );
                }
                let tip = if item.location.is_empty() {
                    format!("{}\n{}", item.name, item.detail)
                } else {
                    format!("{}\n{}\n{}", item.name, item.detail, item.location)
                };
                let resp = resp.on_hover_text(tip);
                let is_phone_link = item.location == "provodnik://phone";
                if resp.clicked() {
                    if is_phone_link {
                        actions.push(Action::OpenPhoneView);
                    } else if let Some(path) = &item.path {
                        actions.push(Action::Open(path.clone()));
                    } else if !item.location.is_empty() {
                        actions.push(Action::OpenShellPath(item.location.clone()));
                    }
                }
                resp.context_menu(|ui| {
                    prepare_menu(ui);
                    if ui.button("Открыть").clicked() {
                        if is_phone_link {
                            actions.push(Action::OpenPhoneView);
                        } else if let Some(path) = &item.path {
                            actions.push(Action::Open(path.clone()));
                        } else if !item.location.is_empty() {
                            actions.push(Action::OpenShellPath(item.location.clone()));
                        }
                        ui.close_menu();
                    }
                    if let Some(path) = &item.path {
                        if ui.button("Открыть в новой вкладке").clicked() {
                            actions.push(Action::OpenNewTab(path.clone()));
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Копировать путь").clicked() {
                            actions.push(Action::CopyPath(path.clone()));
                            ui.close_menu();
                        }
                        if ui.button("Свойства").clicked() {
                            actions.push(Action::Properties(path.clone()));
                            ui.close_menu();
                        }
                    } else if !item.location.is_empty() && !is_phone_link {
                        ui.separator();
                        if ui.button("Свойства").clicked() {
                            actions.push(Action::ShellPathProperties(item.location.clone()));
                            ui.close_menu();
                        }
                    }
                });
            }
        });
    }
    toggled
}

#[allow(clippy::too_many_arguments)]
fn details_row(
    ui: &mut Ui,
    tab: &mut Tab,
    index: usize,
    row_width: f32,
    p: &Palette,
    cut_list: &[PathBuf],
    drag_paths: &[PathBuf],
    actions: &mut Vec<Action>,
    rename: &mut Option<RenameState>,
    rename_result: &mut Option<RenameEditResult>,
    marquee_targets: &mut Vec<(PathBuf, Rect)>,
) {
    let entry = &tab.list[index];
    let path = entry.path.clone();
    let name = entry.name.clone();
    let is_dir = entry.is_dir;
    let kind = entry.kind();
    let type_name = entry.type_name();
    let size_text = if is_dir {
        "—".to_string()
    } else {
        fs::format_size(entry.size)
    };
    let date_text = fs::format_time(entry.modified);
    let selected = tab.selection.contains(&path);
    let dim = cut_list.contains(&path);

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(row_width, 30.0), Sense::click_and_drag());
    if !ui.is_rect_visible(rect) {
        return;
    }
    marquee_targets.push((path.clone(), rect));
    if selected {
        ui.painter().rect_filled(
            rect.shrink2(egui::vec2(4.0, 1.0)),
            CornerRadius::same(4),
            p.selection,
        );
    } else if resp.hovered() {
        ui.painter().rect_filled(
            rect.shrink2(egui::vec2(4.0, 1.0)),
            CornerRadius::same(4),
            p.hover,
        );
    }

    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 22.0, rect.center().y),
        egui::vec2(18.0, 18.0),
    );
    icons::entry_icon(ui.painter(), icon_rect, kind, p);
    if dim {
        ui.painter().rect_filled(
            icon_rect,
            CornerRadius::same(3),
            p.card.gamma_multiply(0.55),
        );
    }

    let (name_rect, date_rect, kind_rect, size_rect) = column_rects(rect);
    let text_color = if dim { p.muted } else { p.text };
    let rename_active = rename.as_ref().is_some_and(|state| state.path == path);
    if rename_active {
        let edit_rect = Rect::from_min_size(
            egui::pos2(rect.left() + 34.0, rect.top() + 2.0),
            egui::vec2((name_rect.width() - 38.0).max(140.0), rect.height() - 4.0),
        );
        inline_rename_editor(ui, edit_rect, rename, &path, p, rename_result);
    } else {
        ui.painter().with_clip_rect(name_rect).text(
            egui::pos2(rect.left() + 38.0, rect.center().y),
            Align2::LEFT_CENTER,
            &name,
            FontId::proportional(13.5),
            text_color,
        );
    }
    let small = FontId::proportional(12.0);
    ui.painter().with_clip_rect(date_rect).text(
        date_rect.left_center(),
        Align2::LEFT_CENTER,
        &date_text,
        small.clone(),
        p.muted,
    );
    ui.painter().with_clip_rect(kind_rect).text(
        kind_rect.left_center(),
        Align2::LEFT_CENTER,
        &type_name,
        small.clone(),
        p.muted,
    );
    ui.painter().with_clip_rect(size_rect).text(
        size_rect.left_center(),
        Align2::LEFT_CENTER,
        &size_text,
        small,
        p.muted,
    );

    if !rename_active && resp.clicked() {
        handle_click(ui, tab, index, &path);
    }
    if !rename_active && resp.double_clicked() {
        actions.push(Action::Open(path.clone()));
    }
    if !rename_active && resp.middle_clicked() && is_dir {
        actions.push(Action::OpenNewTab(path.clone()));
    }
    if !rename_active && resp.secondary_clicked() && !tab.selection.contains(&path) {
        tab.selection.clear();
        tab.selection.insert(path.clone());
        tab.anchor = Some(index);
        tab.last_selected = Some(index);
    }
    if !rename_active && resp.secondary_clicked() {
        let sel: Vec<PathBuf> = tab.selection.iter().cloned().collect();
        actions.push(Action::ShellMenu(sel));
    }
    if !rename_active && resp.drag_started() {
        let paths = if tab.selection.contains(&path) {
            tab.selected_paths()
        } else {
            tab.selection.clear();
            tab.selection.insert(path.clone());
            tab.anchor = Some(index);
            tab.last_selected = Some(index);
            vec![path.clone()]
        };
        actions.push(Action::BeginDrag(paths));
    }
    if is_dir
        && !drag_paths.is_empty()
        && !drag_paths.iter().any(|p| fs::same_path(p, &path))
        && ui.rect_contains_pointer(rect)
    {
        drop_highlight(ui, rect.shrink2(egui::vec2(4.0, 1.0)), p.accent);
        if ui.input(|i| i.pointer.any_released()) {
            let copy = drop_copy_modifiers(ui, drag_paths, &path);
            actions.push(Action::DropFiles {
                paths: drag_paths.to_vec(),
                dest: path.clone(),
                copy,
            });
        }
    }
    let _ = resp.on_hover_text(path.display().to_string());

    if tab.scroll_to.as_ref() == Some(&path) {
        ui.scroll_to_rect(rect, Some(egui::Align::Center));
        tab.scroll_to = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn empty_folder_menu(
    ui: &mut Ui,
    actions: &mut Vec<Action>,
    path: &Path,
    has_clipboard: bool,
    view: ViewMode,
    sort: SortKey,
    asc: bool,
    group: GroupKey,
) {
    prepare_menu(ui);
    ui.menu_button("Вид", |ui| {
        for mode in ViewMode::ALL {
            if ui.selectable_label(view == mode, mode.label()).clicked() {
                actions.push(Action::SetView(mode));
                ui.close_menu();
            }
        }
    });
    ui.menu_button("Сортировка", |ui| {
        for key in SortKey::ALL {
            if ui.selectable_label(sort == key, key.label()).clicked() {
                actions.push(Action::SetSort(key, asc));
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.selectable_label(asc, "По возрастанию").clicked() {
            actions.push(Action::SetSort(sort, true));
            ui.close_menu();
        }
        if ui.selectable_label(!asc, "По убыванию").clicked() {
            actions.push(Action::SetSort(sort, false));
            ui.close_menu();
        }
    });
    ui.menu_button("Группировка", |ui| {
        for key in GroupKey::ALL {
            if ui.selectable_label(group == key, key.label()).clicked() {
                actions.push(Action::SetGroup(key));
                ui.close_menu();
            }
        }
    });
    ui.separator();
    if ui.button("Обновить").clicked() {
        actions.push(Action::Refresh);
        ui.close_menu();
    }
    if ui.button("Настроить папку…").clicked() {
        actions.push(Action::FolderPropertiesWindows(path.to_path_buf()));
        ui.close_menu();
    }
    ui.separator();
    if has_clipboard {
        if ui.button("Вставить").clicked() {
            actions.push(Action::Paste(path.to_path_buf()));
            ui.close_menu();
        }
        if ui.button("Вставить ярлык").clicked() {
            actions.push(Action::PasteShortcut(path.to_path_buf()));
            ui.close_menu();
        }
    }
    ui.separator();
    if ui.button("Открыть окно команд").clicked() {
        actions.push(Action::OpenTerminal(path.to_path_buf()));
        ui.close_menu();
    }
    if ui.button("Предоставить доступ к").clicked() {
        actions.push(Action::ShareFolder(path.to_path_buf()));
        ui.close_menu();
    }
    ui.separator();
    ui.menu_button("Создать", |ui| {
        if ui.button("Папку").clicked() {
            actions.push(Action::NewFolder);
            ui.close_menu();
        }
        if ui.button("Текстовый документ").clicked() {
            actions.push(Action::NewFile);
            ui.close_menu();
        }
    });
    ui.separator();
    if ui.button("Меню Windows").clicked() {
        actions.push(Action::BackgroundShellMenu(path.to_path_buf()));
        ui.close_menu();
    }
    if ui.button("Свойства").clicked() {
        actions.push(Action::Properties(path.to_path_buf()));
        ui.close_menu();
    }
}

fn handle_click(ui: &Ui, tab: &mut Tab, index: usize, path: &PathBuf) {
    let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.ctrl));
    if shift {
        let anchor = tab
            .anchor
            .or(tab.last_selected)
            .unwrap_or(index)
            .min(tab.list.len().saturating_sub(1));
        tab.anchor = Some(anchor);
        let (from, to) = (anchor.min(index), anchor.max(index));
        if !ctrl {
            tab.selection.clear();
        }
        for k in from..=to {
            if let Some(entry) = tab.list.get(k) {
                tab.selection.insert(entry.path.clone());
            }
        }
        tab.last_selected = Some(index);
    } else if ctrl {
        if !tab.selection.remove(path) {
            tab.selection.insert(path.clone());
        }
        tab.anchor = Some(index);
        tab.last_selected = Some(index);
    } else {
        tab.selection.clear();
        tab.selection.insert(path.clone());
        tab.anchor = Some(index);
        tab.last_selected = Some(index);
    }
}
