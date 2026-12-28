use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use eframe::egui::{self, Ui};
use egui::{CornerRadius, RichText, Stroke};

use crate::app::{Action, App, ConfirmState, PendingAction};
use crate::fs;
use crate::theme::Palette;
use crate::ui::dialogs::shorten;

impl App {
    pub fn duplicates_view(&mut self, ui: &mut Ui, p: &Palette) {
        let ctx = ui.ctx().clone();
        let mut start = false;
        let mut pick_folder = false;
        let mut mark_copies = false;
        let mut request_delete = false;
        let mut cancel_scan = false;
        let mut close_view = false;
        let mut actions: Vec<Action> = Vec::new();

        let checked_count = self.dup.checked.len();
        let checked_size: u64 = self
            .dup
            .groups
            .iter()
            .map(|group| {
                let count = group
                    .files
                    .iter()
                    .filter(|path| self.dup.checked.contains(*path))
                    .count();
                group.size * count as u64
            })
            .sum();
        let scanned = self.dup.scanned.load(Ordering::Relaxed);
        let scanning = self.dup.scanning;
        let groups_len = self.dup.groups.len();
        let extra_files: usize = self
            .dup
            .groups
            .iter()
            .map(|group| group.files.len().saturating_sub(1))
            .sum();
        let extra_size: u64 = self
            .dup
            .groups
            .iter()
            .map(|group| group.size * group.files.len().saturating_sub(1) as u64)
            .sum();
        let root_text = shorten(&self.dup.root.display().to_string(), 86);
        let error = self.dup.error.clone();

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Поиск дубликатов")
                    .size(16.0)
                    .strong()
                    .color(p.text),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("· {root_text}"))
                    .size(11.5)
                    .color(p.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Закрыть").size(11.0))
                            .frame(false),
                    )
                    .clicked()
                {
                    close_view = true;
                }
                if ui
                    .add_enabled(
                        !scanning,
                        egui::Button::new(RichText::new("Выбрать папку").size(11.0))
                            .frame(false),
                    )
                    .clicked()
                {
                    pick_folder = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let status = if scanning {
                format!("Идёт поиск… Просканировано файлов: {scanned}")
            } else if groups_len == 0 {
                "Дубликаты не найдены".to_string()
            } else {
                format!(
                    "Групп: {groups_len} · лишних копий: {extra_files} · можно освободить {}",
                    fs::format_size(extra_size)
                )
            };
            ui.label(RichText::new(status).size(11.5).color(p.muted));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if scanning {
                    if ui
                        .add(egui::Button::new(
                            RichText::new("Остановить").size(11.0),
                        ))
                        .clicked()
                    {
                        cancel_scan = true;
                    }
                } else if ui
                    .add(egui::Button::new(
                        RichText::new("Сканировать заново").size(11.0),
                    ))
                    .clicked()
                {
                    start = true;
                }
                ui.add_space(4.0);
                ui.add(
                    egui::DragValue::new(&mut self.dup.min_kb)
                        .range(1..=1_048_576)
                        .suffix(" КБ")
                        .speed(1.0),
                );
                ui.label(RichText::new("Мин. размер:").size(11.5).color(p.muted));
            });
        });

        if let Some(err) = &error {
            ui.add_space(2.0);
            ui.label(RichText::new(err).size(11.5).color(p.danger));
        }

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);

        let scroll_height = (ui.available_height() - 40.0).max(120.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height(scroll_height)
            .show(ui, |ui| {
                if groups_len == 0 {
                    ui.add_space(32.0);
                    ui.vertical_centered(|ui| {
                        let (title, hint) = if scanning {
                            (
                                "Идёт поиск дубликатов…".to_string(),
                                format!("Просканировано файлов: {scanned}"),
                            )
                        } else {
                            (
                                "Дубликаты не найдены".to_string(),
                                "Выберите другую папку или нажмите «Сканировать заново»"
                                    .to_string(),
                            )
                        };
                        ui.label(RichText::new(title).size(13.0).color(p.text));
                        ui.add_space(4.0);
                        ui.label(RichText::new(hint).size(11.0).color(p.muted));
                    });
                    return;
                }
                for index in 0..groups_len {
                    let (size, files) = {
                        let group = &self.dup.groups[index];
                        (group.size, group.files.clone())
                    };
                    egui::Frame::NONE
                        .fill(p.card)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} файлов · {}",
                                        files.len(),
                                        fs::format_size(size)
                                    ))
                                    .size(12.5)
                                    .strong()
                                    .color(p.text),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Открыть папку").size(10.5),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            if let Some(parent) = files[0].parent() {
                                                actions.push(Action::OpenNewTab(
                                                    parent.to_path_buf(),
                                                ));
                                            }
                                        }
                                    },
                                );
                            });
                            ui.add_space(4.0);
                            for file in &files {
                                ui.horizontal(|ui| {
                                    let mut on = self.dup.checked.contains(file);
                                    if ui.checkbox(&mut on, "").changed() {
                                        if on {
                                            self.dup.checked.insert(file.clone());
                                        } else {
                                            self.dup.checked.remove(file);
                                        }
                                    }
                                    ui.label(
                                        RichText::new(shorten(&file.display().to_string(), 140))
                                            .size(11.0)
                                            .color(p.muted),
                                    );
                                });
                            }
                        });
                    ui.add_space(6.0);
                }
            });

        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    groups_len > 0,
                    egui::Button::new(RichText::new("Отметить все копии").size(11.5)),
                )
                .clicked()
            {
                mark_copies = true;
            }
            if ui
                .add_enabled(
                    checked_count > 0,
                    egui::Button::new(
                        RichText::new(format!(
                            "Удалить отмеченные ({checked_count}) · {}",
                            fs::format_size(checked_size)
                        ))
                        .size(11.5)
                        .color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(0xa4, 0x26, 0x1c))
                    .corner_radius(CornerRadius::same(6)),
                )
                .clicked()
            {
                request_delete = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("Сравнение по BLAKE3")
                        .size(10.0)
                        .color(p.border),
                );
            });
        });

        if cancel_scan {
            self.dup.cancel.store(true, Ordering::Relaxed);
        }
        if pick_folder {
            self.open_folder_picker(self.dup.root.clone());
        }
        if close_view {
            self.close_duplicates_view();
        } else if start {
            self.open_duplicates();
        }
        if mark_copies {
            self.dup.mark_copies();
        }
        if request_delete {
            let paths = self.dup.checked_paths();
            if !paths.is_empty() {
                self.confirm = Some(ConfirmState {
                    title: "Удалить копии?".into(),
                    body: format!(
                        "{} файл(ов) будут перемещены в корзину. Оригиналы останутся на месте.",
                        paths.len()
                    ),
                    action: PendingAction::Duplicates(paths),
                });
            }
        }
        for action in actions {
            self.apply_action(&ctx, action);
        }
    }

    pub fn delete_dups(&mut self, paths: Vec<PathBuf>) {
        match trash::delete_all(&paths) {
            Ok(()) => {
                let removed: HashSet<PathBuf> = paths.iter().cloned().collect();
                for group in &mut self.dup.groups {
                    group.files.retain(|file| !removed.contains(file));
                }
                self.dup.groups.retain(|group| group.files.len() > 1);
                for path in &paths {
                    self.dup.checked.remove(path);
                }
                let hidden = self.show_hidden;
                self.tab_mut().reload(hidden);
                self.toast(format!("Перемещено в корзину: {}", paths.len()));
            }
            Err(err) => self.toast_error(format!("Не удалось удалить: {err}")),
        }
    }
}
