use std::path::PathBuf;
use std::collections::HashSet;
use std::sync::atomic::Ordering;

use eframe::egui::{self, Context};
use egui::{CornerRadius, RichText, Stroke};

use crate::app::{Action, App, ConfirmState, PendingAction};
use crate::fs;
use crate::theme;
use crate::ui::dialogs::shorten;

impl App {
    pub fn duplicates_window(&mut self, ctx: &Context) {
        if !self.dup.open {
            return;
        }
        let p = theme::palette(self.mode, self.accent);
        let mut open = self.dup.open;
        let mut start = false;
        let mut pick_folder = false;
        let mut mark_copies = false;
        let mut request_delete = false;
        let mut cancel_scan = false;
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
        let root_text = shorten(&self.dup.root.display().to_string(), 74);

        egui::Window::new("Поиск дубликатов")
            .open(&mut open)
            .default_size([780.0, 580.0])
            .min_width(640.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Папка:").size(12.0).color(p.muted));
                    ui.label(RichText::new(&root_text).size(11.5).color(p.text));
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Обзор…").size(11.0))
                                .min_size(egui::vec2(64.0, 24.0)),
                        )
                        .clicked()
                    {
                        pick_folder = true;
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Мин. размер:").size(12.0).color(p.muted));
                    ui.add(
                        egui::DragValue::new(&mut self.dup.min_kb)
                            .range(1..=1_048_576)
                            .suffix(" КБ")
                            .speed(1.0),
                    );
                    ui.add_space(8.0);
                    if scanning {
                        ui.spinner();
                        ui.label(
                            RichText::new(format!("Просканировано файлов: {scanned}"))
                                .size(11.5)
                                .color(p.muted),
                        );
                        if ui.button(RichText::new("Остановить").size(11.0)).clicked() {
                            cancel_scan = true;
                        }
                    } else if ui
                        .add(
                            egui::Button::new(RichText::new("Сканировать").size(12.0))
                                .fill(p.accent)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(egui::vec2(110.0, 26.0)),
                        )
                        .clicked()
                    {
                        start = true;
                    }
                    if !scanning && groups_len > 0 {
                        ui.label(
                            RichText::new(format!("Найдено групп: {groups_len}"))
                                .size(11.5)
                                .color(p.muted),
                        );
                    }
                });

                if let Some(error) = &self.dup.error {
                    ui.label(RichText::new(error).size(11.5).color(p.danger));
                }

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(390.0)
                    .show(ui, |ui| {
                        if groups_len == 0 && !scanning {
                            ui.add_space(26.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("Дубликаты не найдены или скан не запущен")
                                        .size(12.5)
                                        .color(p.muted),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(
                                        "Выберите папку и нажмите «Сканировать» — поиск идёт по содержимому файлов",
                                    )
                                    .size(10.5)
                                    .color(p.muted),
                                );
                            });
                        }
                        for index in 0..groups_len {
                            let (size, files) = {
                                let group = &self.dup.groups[index];
                                (group.size, group.files.clone())
                            };
                            egui::Frame::NONE
                                .fill(p.card)
                                .stroke(Stroke::new(1.0_f32, p.border))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::same(8))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} файлов · {}",
                                                files.len(),
                                                fs::format_size(size)
                                            ))
                                            .size(12.0)
                                            .strong()
                                            .color(p.text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(
                                                egui::Align::Center,
                                            ),
                                            |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("Открыть папку")
                                                                .size(10.5),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    if let Some(parent) =
                                                        files[0].parent()
                                                    {
                                                        actions.push(
                                                            Action::OpenNewTab(
                                                                parent.to_path_buf(),
                                                            ),
                                                        );
                                                    }
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(2.0);
                                    for file in &files {
                                        ui.horizontal(|ui| {
                                            let mut on =
                                                self.dup.checked.contains(file);
                                            if ui.checkbox(&mut on, "").changed() {
                                                if on {
                                                    self.dup.checked.insert(file.clone());
                                                } else {
                                                    self.dup.checked.remove(file);
                                                }
                                            }
                                            let text = shorten(
                                                &file.display().to_string(),
                                                96,
                                            );
                                            ui.label(
                                                RichText::new(text)
                                                    .size(10.5)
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
                            egui::Button::new(
                                RichText::new("Отметить все копии").size(11.5),
                            ),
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
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new("Сравнение по BLAKE3")
                                    .size(10.0)
                                    .color(p.border),
                            );
                        },
                    );
                });
            });

        self.dup.open = open;
        if cancel_scan {
            self.dup.cancel.store(true, Ordering::Relaxed);
        }
        if pick_folder {
            if let Some(folder) = rfd::FileDialog::new()
                .set_directory(&self.dup.root)
                .pick_folder()
            {
                self.dup.root = folder;
                self.dup.groups.clear();
                self.dup.checked.clear();
            }
        }
        if start {
            self.start_dup_scan();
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
            self.apply_action(ctx, action);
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
