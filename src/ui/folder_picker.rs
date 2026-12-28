use std::path::PathBuf;

use eframe::egui::{self, Align2, Context};
use egui::{CornerRadius, FontId, Margin, RichText, Sense, Stroke};

use crate::app::App;
use crate::fs;
use crate::model::{Entry, SortKey};
use crate::theme::{self, Palette};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FolderPickerPurpose {
    Duplicates,
    StartFolder,
}

pub struct FolderPickerState {
    pub current: PathBuf,
    pub path_input: String,
    pub entries: Vec<Entry>,
    pub selected: Option<PathBuf>,
    pub error: Option<String>,
    pub purpose: FolderPickerPurpose,
}

impl FolderPickerState {
    pub fn new(start: PathBuf, purpose: FolderPickerPurpose) -> Self {
        let current = if start.is_dir() {
            start
        } else {
            home_dir()
        };
        let mut state = Self {
            path_input: current.display().to_string(),
            current,
            entries: Vec::new(),
            selected: None,
            error: None,
            purpose,
        };
        state.reload();
        state
    }

    fn reload(&mut self) {
        match fs::read_dir(&self.current) {
            Ok(entries) => {
                let mut dirs: Vec<Entry> = entries
                    .into_iter()
                    .filter(|entry| entry.is_dir && !entry.hidden)
                    .collect();
                fs::sort_entries(&mut dirs, SortKey::Name, true);
                self.entries = dirs;
                self.error = None;
            }
            Err(err) => {
                self.entries.clear();
                self.error = Some(format!("Не удалось открыть папку: {err}"));
            }
        }
        self.selected = None;
        self.path_input = self.current.display().to_string();
    }

    fn navigate(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.current = path;
            self.reload();
        } else {
            self.error = Some(format!("Папка не найдена: {}", path.display()));
        }
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.current.parent() {
            let parent = if parent.as_os_str().is_empty() {
                PathBuf::from("C:\\")
            } else {
                parent.to_path_buf()
            };
            if parent != self.current {
                self.navigate(parent);
            }
        }
    }

    fn go_typed(&mut self) {
        let raw = self.path_input.trim().trim_matches('"').to_string();
        if raw.is_empty() {
            self.error = Some("Введите путь к папке".into());
            return;
        }
        let path = PathBuf::from(&raw);
        if path.is_dir() {
            self.navigate(path);
        } else {
            self.error = Some(format!("Папка не найдена: {raw}"));
        }
    }
}

fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .unwrap_or_else(|| PathBuf::from("C:\\"))
}

impl App {
    pub fn open_folder_picker(&mut self, start: PathBuf) {
        self.folder_picker = Some(FolderPickerState::new(start, FolderPickerPurpose::Duplicates));
    }

    pub fn open_start_folder_picker(&mut self, start: PathBuf) {
        self.folder_picker = Some(FolderPickerState::new(start, FolderPickerPurpose::StartFolder));
    }

    pub fn folder_picker_dialog(&mut self, ctx: &Context) {
        let Some(mut state) = self.folder_picker.take() else {
            return;
        };
        let p = theme::palette(self.mode, self.accent);
        let dialog_title = match state.purpose {
            FolderPickerPurpose::Duplicates => "Выбор папки",
            FolderPickerPurpose::StartFolder => "Выбор начальной папки",
        };
        let screen = ctx.screen_rect();
        let width = 620.0_f32.min((screen.width() - 40.0).max(320.0));
        let list_h = (screen.height() - 460.0).clamp(110.0, 270.0);
        let quick: Vec<(String, PathBuf)> = self
            .quick
            .iter()
            .filter(|link| link.path.is_dir())
            .take(8)
            .map(|link| (link.label.clone(), link.path.clone()))
            .collect();
        let drives: Vec<(String, PathBuf, bool)> = self
            .drives
            .iter()
            .map(|drive| (drive.display_name(), drive.path.clone(), drive.available))
            .collect();
        let mut confirm = false;
        let mut cancel = false;
        let mut go_up = false;
        let mut go_typed = false;
        let mut goto: Option<PathBuf> = None;
        let mut enter: Option<PathBuf> = None;

        let frame = egui::Frame::window(&ctx.style()).inner_margin(Margin {
            left: 12,
            right: 12,
            top: 8,
            bottom: 10,
        });
        egui::Window::new("Выбор папки")
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_min_width(width);
                ui.set_max_width(width);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(dialog_title)
                            .size(13.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(26.0, 22.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(5),
                                    p.hover,
                                );
                            }
                            crate::ui::close_cross(
                                ui,
                                rect,
                                if resp.hovered() { p.text } else { p.muted },
                            );
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    true,
                                    "Закрыть",
                                )
                            });
                            let resp = resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Закрыть");
                            if resp.clicked() {
                                cancel = true;
                            }
                        },
                    );
                });
                ui.separator();
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    for (label, path) in &quick {
                        if compact_place_button(ui, label, &p).clicked() {
                            goto = Some(path.clone());
                        }
                    }
                });
                if !drives.is_empty() {
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                        for (label, path, available) in &drives {
                            if ui
                                .add_enabled(
                                    *available,
                                    egui::Button::new(
                                        RichText::new(label).size(10.5).color(p.text),
                                    )
                                    .fill(p.card)
                                    .stroke(Stroke::new(1.0_f32, p.border))
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(egui::vec2(0.0, 24.0)),
                                )
                                .clicked()
                            {
                                goto = Some(path.clone());
                            }
                        }
                    });
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("↑").size(14.0))
                                .min_size(egui::vec2(30.0, 26.0)),
                        )
                        .on_hover_text("На уровень выше")
                        .clicked()
                    {
                        go_up = true;
                    }
                    let edit_w = (ui.available_width() - 72.0).max(80.0);
                    let edit = ui.add_sized(
                        [edit_w, 26.0],
                        egui::TextEdit::singleline(&mut state.path_input)
                            .font(egui::TextStyle::Body)
                            .margin(Margin::symmetric(8, 4)),
                    );
                    if edit.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        go_typed = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Перейти").size(11.5))
                                .min_size(egui::vec2(64.0, 26.0)),
                        )
                        .clicked()
                    {
                        go_typed = true;
                    }
                });
                ui.add_space(2.0);
                let current_text = state.current.display().to_string();
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Текущая папка: {}",
                            crate::ui::dialogs::shorten(&current_text, 64)
                        ))
                        .size(10.5)
                        .color(p.muted),
                    )
                    .truncate(),
                )
                .on_hover_text(&current_text);
                ui.add_space(6.0);
                egui::Frame::NONE
                    .fill(p.panel)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(4))
                    .show(ui, |ui| {
                        ui.set_min_height(list_h);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .max_height(list_h)
                            .min_scrolled_height(list_h)
                            .show(ui, |ui| {
                                if state.entries.is_empty() {
                                    ui.add_space((list_h * 0.5 - 20.0).max(8.0));
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new("Подпапок нет")
                                                .size(12.0)
                                                .color(p.muted),
                                        );
                                    });
                                }
                                for entry in &state.entries {
                                    let selected =
                                        state.selected.as_ref() == Some(&entry.path);
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(ui.available_width(), 28.0),
                                        Sense::click(),
                                    );
                                    if !ui.is_rect_visible(rect) {
                                        continue;
                                    }
                                    if selected {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(5),
                                            p.selection,
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(5),
                                            p.hover,
                                        );
                                    }
                                    let icon_rect = egui::Rect::from_center_size(
                                        egui::pos2(rect.left() + 16.0, rect.center().y),
                                        egui::vec2(16.0, 16.0),
                                    );
                                    crate::ui::icons::entry_icon(
                                        ui.painter(),
                                        icon_rect,
                                        crate::model::FileKind::Folder,
                                        &p,
                                    );
                                    let text_rect = egui::Rect::from_min_max(
                                        egui::pos2(rect.left() + 32.0, rect.top()),
                                        egui::pos2(rect.right() - 8.0, rect.bottom()),
                                    );
                                    ui.painter().with_clip_rect(text_rect).text(
                                        text_rect.left_center(),
                                        Align2::LEFT_CENTER,
                                        &entry.name,
                                        FontId::proportional(12.0),
                                        p.text,
                                    );
                                    if resp.double_clicked() {
                                        state.selected = Some(entry.path.clone());
                                        enter = Some(entry.path.clone());
                                    } else if resp.clicked() {
                                        state.selected = Some(entry.path.clone());
                                    }
                                }
                            });
                    });
                if let Some(err) = &state.error {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(RichText::new(err).size(11.0).color(p.danger))
                            .wrap(),
                    );
                }
                let chosen = state
                    .selected
                    .clone()
                    .unwrap_or_else(|| state.current.clone());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Выбрано:")
                            .size(10.5)
                            .color(p.muted),
                    );
                    let label = egui::Label::new(
                        RichText::new(crate::ui::dialogs::shorten(
                            &chosen.display().to_string(),
                            62,
                        ))
                        .size(10.5)
                        .color(p.accent_text),
                    )
                    .truncate();
                    ui.add(label).on_hover_text(chosen.display().to_string());
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Выбрать папку")
                                    .size(12.0)
                                    .color(p.on_accent),
                            )
                            .fill(p.accent)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(egui::vec2(140.0, 28.0)),
                        )
                        .clicked()
                    {
                        confirm = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Отмена").size(12.0))
                                .min_size(egui::vec2(90.0, 28.0)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });

        if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.folder_picker = None;
            return;
        }
        if go_up {
            state.go_up();
        }
        if let Some(path) = goto {
            state.navigate(path);
        }
        if go_typed {
            state.go_typed();
        }
        if let Some(path) = enter {
            state.navigate(path);
        }
        if confirm {
            let chosen = state
                .selected
                .clone()
                .unwrap_or_else(|| state.current.clone());
            if !chosen.is_dir() {
                state.error = Some("Выберите существующую папку".into());
                self.folder_picker = Some(state);
                return;
            }
            match state.purpose {
                FolderPickerPurpose::Duplicates => {
                    let text = chosen.display().to_string();
                    self.dup.root = chosen;
                    self.dup.root_input = text;
                    self.dup.custom_root = true;
                    self.dup.groups.clear();
                    self.dup.checked.clear();
                    self.dup.error = None;
                    self.open_duplicates();
                }
                FolderPickerPurpose::StartFolder => {
                    self.start_folder = Some(chosen);
                    self.persist_settings();
                    self.toast("Начальная папка сохранена");
                }
            }
            self.folder_picker = None;
        } else {
            self.folder_picker = Some(state);
        }
    }
}

fn compact_place_button(ui: &mut egui::Ui, label: &str, p: &Palette) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(10.5).color(p.text))
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .min_size(egui::vec2(0.0, 24.0)),
    )
}
