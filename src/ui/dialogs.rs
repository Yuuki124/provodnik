use eframe::egui::{self, Align2, Color32, Context};
use egui::{CornerRadius, RichText};

use crate::app::{App, ConflictAction, PendingAction, PropertyTab};
use crate::fs;
use crate::model::{FileKind, QuickIcon};
use crate::theme::{self, Palette};
use crate::ui::icons;

impl App {
    pub fn dialogs(&mut self, ctx: &Context) {
        self.paste_conflict_dialog(ctx);
        self.network_dialog(ctx);
        self.confirm_dialog(ctx);
        self.properties_window(ctx);
        self.settings_dialog(ctx);
        self.update_dialog(ctx);
        self.folder_picker_dialog(ctx);
    }

    fn paste_conflict_dialog(&mut self, ctx: &Context) {
        let Some(mut job) = self.paste_job.take() else {
            return;
        };
        let Some(src) = job.current.clone() else {
            self.paste_job = Some(job);
            return;
        };
        let p = theme::palette(self.mode, self.accent);
        let existing_name = job
            .existing
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default();
        let dest_text = job.dest.display().to_string();
        let src_text = src.display().to_string();
        let width = centered_width(ctx, 480.0);
        let mut choice: Option<ConflictAction> = None;
        let mut cancel = false;
        egui::Window::new("Файл уже существует")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(width);
                ui.set_max_width(width);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "В папке «{}» уже есть объект с именем «{}».",
                            shorten(&dest_text, 46),
                            shorten(&existing_name, 32)
                        ))
                        .size(12.0)
                        .color(p.text),
                    )
                    .wrap(),
                )
                .on_hover_text(format!("{dest_text}\\{existing_name}"));
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Вставляется: {}", shorten(&src_text, 56)))
                            .size(10.5)
                            .color(p.muted),
                    )
                    .wrap(),
                )
                .on_hover_text(&src_text);
                ui.add_space(6.0);
                ui.checkbox(
                    &mut job.apply_all_checked,
                    RichText::new("Применить действие ко всем конфликтам").size(11.0),
                );
                ui.add_space(6.0);
                ui.label(RichText::new("Новое имя для «Переименовать»:").size(11.0).color(p.muted));
                let response = ui.add(
                    egui::TextEdit::singleline(&mut job.rename)
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(8, 5)),
                );
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    choice = Some(ConflictAction::Rename);
                }
                if let Some(error) = &job.rename_error {
                    ui.add(
                        egui::Label::new(RichText::new(error).size(11.0).color(p.danger))
                            .wrap(),
                    );
                }
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Заменить").size(11.5))
                                .min_size(egui::vec2(96.0, 28.0)),
                        )
                        .clicked()
                    {
                        choice = Some(ConflictAction::Replace);
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Пропустить").size(11.5))
                                .min_size(egui::vec2(100.0, 28.0)),
                        )
                        .clicked()
                    {
                        choice = Some(ConflictAction::Skip);
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Оставить оба").size(11.5))
                                .min_size(egui::vec2(110.0, 28.0)),
                        )
                        .clicked()
                    {
                        choice = Some(ConflictAction::KeepBoth);
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Переименовать").size(11.5))
                                .fill(p.accent)
                                .min_size(egui::vec2(120.0, 28.0)),
                        )
                        .clicked()
                    {
                        choice = Some(ConflictAction::Rename);
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Отмена").size(11.5))
                                .min_size(egui::vec2(82.0, 28.0)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        if cancel {
            self.paste_job = Some(job);
            self.cancel_transfer();
        } else if let Some(action) = choice {
            self.commit_conflict(job, action);
        } else {
            self.paste_job = Some(job);
        }
    }

    fn network_dialog(&mut self, ctx: &Context) {
        let Some(mut state) = self.network_dialog.take() else {
            return;
        };
        let p = theme::palette(self.mode, self.accent);
        let width = centered_width(ctx, 440.0);
        let mut connect = false;
        let mut cancel = false;
        egui::Window::new("Подключить сетевой ресурс")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(width);
                ui.set_max_width(width);
                ui.label(RichText::new("Сетевой путь").size(11.0).color(p.muted));
                let path_response = ui.add(
                    egui::TextEdit::singleline(&mut state.path)
                        .hint_text("\\\\сервер\\ресурс")
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(8, 5)),
                );
                if state.focus {
                    path_response.request_focus();
                    state.focus = false;
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Буква диска (необязательно, например Z:)")
                        .size(11.0)
                        .color(p.muted),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.letter)
                        .hint_text("Z:")
                        .desired_width(120.0)
                        .margin(egui::Margin::symmetric(8, 5)),
                );
                ui.add_space(4.0);
                ui.checkbox(
                    &mut state.persistent,
                    RichText::new("Восстанавливать при входе в Windows").size(11.5),
                );
                if let Some(error) = &state.error {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(RichText::new(error).size(11.0).color(p.danger))
                            .wrap(),
                    );
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Подключить").size(12.0))
                                .fill(p.accent)
                                .min_size(egui::vec2(118.0, 28.0)),
                        )
                        .clicked()
                    {
                        connect = true;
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
        if connect {
            match self.connect_network(&state.path, &state.letter, state.persistent) {
                Ok(()) => {}
                Err(error) => {
                    state.error = Some(error);
                    state.focus = false;
                    self.network_dialog = Some(state);
                }
            }
        } else if !cancel {
            self.network_dialog = Some(state);
        }
    }

    fn properties_window(&mut self, ctx: &Context) {
        let Some(mut state) = self.properties.take() else {
            return;
        };
        let p = theme::palette(self.mode, self.accent);
        let mut close = false;
        let mut attrs_changed = false;
        let mut rename_requested = false;
        let mut delete_requested = false;
        let (outer, monitor) = ctx.input(|i| {
            let viewport = i.viewport();
            (viewport.outer_rect, viewport.monitor_size)
        });
        let outer = outer.unwrap_or_else(|| {
            egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1180.0, 740.0))
        });
        let monitor = monitor.unwrap_or_else(|| egui::vec2(1920.0, 1080.0));
        let width = 470.0_f32.min((monitor.x - 40.0).max(400.0));
        let height = 400.0_f32.min((monitor.y - 80.0).max(320.0));
        let center = outer.center();
        let pos = egui::pos2(
            (center.x - width / 2.0).clamp(0.0, (monitor.x - width).max(0.0)),
            (center.y - height / 2.0).clamp(0.0, (monitor.y - height - 40.0).max(0.0)),
        );
        let viewport_id = egui::ViewportId::from_hash_of("mt-properties");
        let builder = egui::ViewportBuilder::default()
            .with_title("Свойства")
            .with_app_id("provodnik-properties")
            .with_inner_size([width, height])
            .with_min_inner_size([400.0_f32.min(width), 320.0_f32.min(height)])
            .with_position(pos)
            .with_resizable(true);
        ctx.show_viewport_immediate(viewport_id, builder, |ctx, _class| {
            if ctx.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(p.card)
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                    if state.computer {
                        icons::quick_icon(
                            ui.painter(),
                            rect,
                            QuickIcon::Computer,
                            p.muted,
                            &p,
                        );
                    } else if let Some(drive) = &state.drive {
                        icons::drive_icon(
                            ui.painter(),
                            rect,
                            drive.kind,
                            drive.available,
                            &p,
                        );
                    } else {
                        let kind = if state.is_dir {
                            FileKind::Folder
                        } else {
                            FileKind::from_ext(
                                &state
                                    .path
                                    .extension()
                                    .map(|ext| ext.to_string_lossy().to_lowercase())
                                    .unwrap_or_default(),
                            )
                        };
                        icons::entry_icon(ui.painter(), rect, kind, &p);
                    }
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(shorten(&state.name, 46))
                                .size(12.5)
                                .strong()
                                .color(p.text),
                        )
                        .on_hover_text(&state.name);
                        ui.label(RichText::new(&state.type_name).size(10.5).color(p.muted));
                    });
                });
                ui.add_space(4.0);
                if !state.computer {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        property_tab(ui, &p, &mut state.tab, PropertyTab::General, "Общие");
                        property_tab(ui, &p, &mut state.tab, PropertyTab::Access, "Доступ");
                        property_tab(
                            ui,
                            &p,
                            &mut state.tab,
                            PropertyTab::Security,
                            "Безопасность",
                        );
                    });
                }
                ui.separator();
                ui.add_space(3.0);
                if state.tab == PropertyTab::Access && !state.share_checked {
                    state.share_unc = fs::share_path(&state.path);
                    state.share_checked = true;
                }
                if state.tab == PropertyTab::Security && state.security.is_none() {
                    state.security = Some(fs::security_entries(&state.path));
                }
                match state.tab {
                    PropertyTab::General => {
                        egui::Grid::new("mt-props-grid")
                            .num_columns(2)
                            .spacing([12.0, 4.0])
                            .min_col_width(92.0)
                            .min_row_height(16.0)
                            .show(ui, |ui| {
                                if state.computer {
                                    for (label, value) in &state.info {
                                        prop_row(ui, &p, label, value);
                                    }
                                } else if let Some(drive) = &state.drive {
                                    if !drive.label.is_empty() {
                                        prop_row(ui, &p, "Метка тома", &drive.label);
                                    }
                                    prop_row(ui, &p, "Тип", &state.type_name);
                                    prop_row(
                                        ui,
                                        &p,
                                        "Файловая система",
                                        if drive.file_system.is_empty() {
                                            "—".to_string()
                                        } else {
                                            drive.file_system.clone()
                                        },
                                    );
                                    if drive.total > 0 {
                                        prop_row(
                                            ui,
                                            &p,
                                            "Общий размер",
                                            fs::format_size(drive.total),
                                        );
                                        prop_row(
                                            ui,
                                            &p,
                                            "Занято",
                                            fs::format_size(drive.used()),
                                        );
                                        prop_row(
                                            ui,
                                            &p,
                                            "Свободно",
                                            fs::format_size(drive.free),
                                        );
                                    }
                                    if let Some(unc) = &drive.unc {
                                        prop_row(ui, &p, "Сеть", unc);
                                    }
                                    prop_row(
                                        ui,
                                        &p,
                                        "Состояние",
                                        if drive.available {
                                            "Доступен"
                                        } else {
                                            "Недоступен"
                                        },
                                    );
                                } else {
                                    prop_row(ui, &p, "Тип", &state.type_name);
                                    if !state.is_dir {
                                        prop_row(
                                            ui,
                                            &p,
                                            "Размер",
                                            fs::format_size(state.size),
                                        );
                                    }
                                    if let Some(parent) = state.path.parent() {
                                        path_row(ui, &p, "Расположение", parent);
                                    }
                                    prop_row(
                                        ui,
                                        &p,
                                        "Создан",
                                        fs::format_time(state.created),
                                    );
                                    prop_row(
                                        ui,
                                        &p,
                                        "Изменён",
                                        fs::format_time(state.modified),
                                    );
                                    prop_row(
                                        ui,
                                        &p,
                                        "Доступ",
                                        fs::format_time(state.accessed),
                                    );
                                }
                            });
                        if state.computer {
                            ui.add_space(4.0);
                        } else if let Some(drive) = &state.drive {
                            if drive.total > 0 {
                                ui.add_space(7.0);
                                drive_usage(ui, &p, drive.used(), drive.total);
                            }
                        } else {
                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(4.0);
                            let widgets = &mut ui.style_mut().visuals.widgets;
                            widgets.inactive.bg_stroke =
                                egui::Stroke::new(1.0_f32, p.muted);
                            widgets.inactive.weak_bg_fill = p.input;
                            widgets.hovered.bg_stroke =
                                egui::Stroke::new(1.0_f32, p.text);
                            widgets.active.bg_stroke =
                                egui::Stroke::new(1.0_f32, p.accent);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Атрибуты:").size(10.5).color(p.muted),
                                );
                                ui.add_space(2.0);
                                let readonly = ui.checkbox(
                                    &mut state.readonly,
                                    RichText::new("Только для чтения").size(10.5),
                                );
                                if readonly.changed() {
                                    attrs_changed = true;
                                }
                                if state.is_dir {
                                    let _ = readonly
                                        .on_hover_text("Применимо только к файлам в папке");
                                }
                                if ui
                                    .checkbox(
                                        &mut state.hidden,
                                        RichText::new("Скрытый").size(10.5),
                                    )
                                    .changed()
                                {
                                    attrs_changed = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Другие...").size(10.0),
                                        )
                                        .min_size(egui::vec2(0.0, 20.0)),
                                    )
                                    .clicked()
                                {
                                    state.show_advanced = !state.show_advanced;
                                }
                            });
                            if state.show_advanced {
                                ui.horizontal(|ui| {
                                    ui.add_space(66.0);
                                    if ui
                                        .checkbox(
                                            &mut state.archive,
                                            RichText::new("Архивный").size(10.5),
                                        )
                                        .changed()
                                    {
                                        attrs_changed = true;
                                    }
                                    if ui
                                        .checkbox(
                                            &mut state.system,
                                            RichText::new("Системный").size(10.5),
                                        )
                                        .changed()
                                    {
                                        attrs_changed = true;
                                    }
                                });
                            }
                        }
                    }
                    PropertyTab::Access => {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(if state.share_unc.is_some() {
                                "Есть общий доступ"
                            } else {
                                "Нет общего доступа"
                            })
                            .size(11.5)
                            .strong()
                            .color(p.text),
                        );
                        ui.add_space(4.0);
                        if let Some(unc) = &state.share_unc {
                            egui::Grid::new("mt-props-share")
                                .num_columns(2)
                                .spacing([12.0, 4.0])
                                .min_col_width(92.0)
                                .min_row_height(16.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("Сетевой путь")
                                            .size(11.0)
                                            .color(p.muted),
                                    );
                                    ui.label(
                                        RichText::new(shorten(unc, 46))
                                            .size(11.0)
                                            .color(p.text),
                                    )
                                    .on_hover_text(unc);
                                    ui.end_row();
                                });
                        }
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let _ = ui
                                .add_enabled(
                                    false,
                                    egui::Button::new(
                                        RichText::new("Общий доступ...").size(10.5),
                                    )
                                    .min_size(egui::vec2(0.0, 24.0)),
                                )
                                .on_hover_text(
                                    "Управление общим доступом пока не поддерживается",
                                );
                            if let Some(unc) = &state.share_unc {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Копировать путь").size(10.5),
                                        )
                                        .min_size(egui::vec2(0.0, 24.0)),
                                    )
                                    .clicked()
                                {
                                    ui.ctx().copy_text(unc.clone());
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Расширенная настройка общего доступа")
                                .size(10.5)
                                .strong()
                                .color(p.text),
                        );
                        ui.label(
                            RichText::new(
                                "Позволяет задать разрешения, создать общие папки и другие параметры.",
                            )
                            .size(10.0)
                            .color(p.muted),
                        );
                        ui.add_space(3.0);
                        let _ = ui
                            .add_enabled(
                                false,
                                egui::Button::new(
                                    RichText::new("Расширенная настройка...").size(10.5),
                                )
                                .min_size(egui::vec2(0.0, 24.0)),
                            )
                            .on_hover_text(
                                "Управление общим доступом пока не поддерживается",
                            );
                    }
                    PropertyTab::Security => {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Разрешения")
                                .size(11.5)
                                .strong()
                                .color(p.text),
                        );
                        ui.add_space(3.0);
                        let entries = state.security.as_deref().unwrap_or(&[]);
                        if entries.is_empty() {
                            ui.label(
                                RichText::new("Не удалось получить список разрешений")
                                    .size(10.5)
                                    .color(p.muted),
                            );
                        } else {
                            egui::ScrollArea::vertical()
                                .max_height(110.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    for line in entries {
                                        ui.label(
                                            RichText::new(line)
                                                .size(10.0)
                                                .monospace()
                                                .color(p.text),
                                        );
                                    }
                                });
                        }
                        ui.add_space(6.0);
                        let _ = ui
                            .add_enabled(
                                false,
                                egui::Button::new(
                                    RichText::new("Дополнительно...").size(10.5),
                                )
                                .min_size(egui::vec2(0.0, 24.0)),
                            )
                            .on_hover_text(
                                "Управление разрешениями пока не поддерживается",
                            );
                    }
                }
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let can_modify = state.drive.is_none() && !state.computer;
                    if can_modify
                        && ui
                            .add(
                                egui::Button::new(RichText::new("Переименовать").size(11.0))
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(egui::vec2(110.0, 26.0)),
                            )
                            .clicked()
                    {
                        rename_requested = true;
                        close = true;
                    }
                    if can_modify
                        && ui
                            .add(
                                egui::Button::new(RichText::new("Удалить").size(11.0))
                                    .corner_radius(CornerRadius::same(5))
                                    .min_size(egui::vec2(84.0, 26.0)),
                            )
                            .clicked()
                    {
                        delete_requested = true;
                        close = true;
                    }
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("ОК").size(11.5))
                                        .corner_radius(CornerRadius::same(5))
                                        .min_size(egui::vec2(72.0, 26.0)),
                                )
                                .clicked()
                            {
                                close = true;
                            }
                        },
                    );
                });
                });
        });
        if close && attrs_changed && state.drive.is_none() && !state.computer {
            self.apply_file_attributes(
                &state.path,
                state.readonly,
                state.hidden,
                state.archive,
                state.system,
            );
        }
        if close {
            self.properties = None;
            ctx.send_viewport_cmd_to(viewport_id, egui::ViewportCommand::Close);
            if rename_requested {
                self.start_rename(state.path.clone());
            } else if delete_requested {
                self.confirm_delete(vec![state.path.clone()]);
            }
        } else {
            self.properties = Some(state);
        }
    }
    #[allow(dead_code)]
    fn rename_dialog(&mut self, ctx: &Context) {
        let Some(mut state) = self.rename.take() else {
            return;
        };
        let p = theme::palette(self.mode, self.accent);
        let width = centered_width(ctx, 380.0);
        let path_text = state.path.display().to_string();
        let mut apply = false;
        let mut cancel = false;
        egui::Window::new("Переименовать")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(width);
                ui.set_max_width(width);
                ui.add(
                    egui::Label::new(
                        RichText::new(shorten(&path_text, 52))
                            .size(10.5)
                            .color(p.muted),
                    )
                    .truncate(),
                )
                .on_hover_text(&path_text);
                ui.add_space(6.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut state.name)
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(8, 5)),
                );
                if state.focus {
                    resp.request_focus();
                    state.focus = false;
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    apply = true;
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Переименовать").size(12.0))
                                .fill(p.accent)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(egui::vec2(130.0, 28.0)),
                        )
                        .clicked()
                    {
                        apply = true;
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
        if apply {
            self.do_rename(&state.path, &state.name);
        } else if !cancel {
            self.rename = Some(state);
        }
    }

    fn update_dialog(&mut self, ctx: &Context) {
        let Some(info) = self.update.popup.clone() else {
            return;
        };
        let p = theme::palette(self.mode, self.accent);
        let pkg_version = env!("CARGO_PKG_VERSION");
        let downloading = self.update.downloading.clone();
        let is_downloading = downloading.is_some();
        let width = centered_width(ctx, 480.0);
        let notes_height = (ctx.screen_rect().height() - 300.0).clamp(70.0, 200.0);
        let mut action: Option<u8> = None;
        egui::Window::new("Доступно обновление")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(width);
                ui.set_max_width(width);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Вышла новая версия Проводника: {}",
                            info.version
                        ))
                        .size(13.0)
                        .strong()
                        .color(p.text),
                    )
                    .wrap(),
                );
                let mut meta = format!("Установлена версия {pkg_version}");
                if !info.title.is_empty() {
                    meta.push_str(&format!(" · {}", info.title));
                }
                if let Some(date) = crate::update::format_date(&info.published_at) {
                    meta.push_str(&format!(" · опубликовано {date}"));
                }
                ui.add(
                    egui::Label::new(RichText::new(meta).size(10.5).color(p.muted))
                        .wrap(),
                );
                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(p.panel)
                    .stroke(egui::Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        egui::ScrollArea::vertical()
                            .max_height(notes_height)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(crate::update::clean_notes(&info.notes))
                                        .size(11.0)
                                        .color(p.text),
                                );
                            });
                    });
                if let Some(err) = &self.update.download_error {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(RichText::new(err).size(11.0).color(p.danger))
                            .wrap(),
                    );
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if let Some(version) = &downloading {
                        ui.spinner();
                        ui.label(
                            RichText::new(format!("Загрузка установщика {version}…"))
                                .size(11.5)
                                .color(p.accent_text),
                        );
                    } else if info.installer_url.is_some() {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Обновить сейчас").size(11.5),
                                )
                                .fill(p.accent)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(egui::vec2(130.0, 28.0)),
                            )
                            .clicked()
                        {
                            action = Some(0);
                        }
                    } else if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Открыть страницу релиза").size(11.5),
                            )
                            .fill(p.accent)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(egui::vec2(160.0, 28.0)),
                        )
                        .clicked()
                    {
                        action = Some(2);
                    }
                    if ui
                        .add_enabled(
                            !is_downloading,
                            egui::Button::new(RichText::new("Позже").size(11.5))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(egui::vec2(90.0, 28.0)),
                        )
                        .clicked()
                    {
                        action = Some(1);
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.link(RichText::new("Репозиторий на GitHub").size(11.0)).clicked() {
                        let _ = opener::open(crate::update::REPO_URL);
                    }
                    if info.installer_url.is_some()
                        && ui
                            .link(
                                RichText::new(format!("Страница релиза {}", info.tag))
                                    .size(11.0),
                            )
                            .clicked()
                    {
                        let _ = opener::open(&info.page_url);
                    }
                });
            });
        match action {
            Some(0) => self.start_update_download(ctx, info),
            Some(1) => {
                if self.update.downloading.is_none() {
                    self.update.popup = None;
                }
            }
            Some(2) => {
                let _ = opener::open(&info.page_url);
                self.update.popup = None;
            }
            _ => {}
        }
        if is_downloading {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn confirm_dialog(&mut self, ctx: &Context) {
        let Some(state) = self.confirm.take() else {
            return;
        };
        let p = theme::palette(self.mode, self.accent);
        let width = centered_width(ctx, 380.0);
        let mut confirmed = false;
        let mut cancel = false;
        egui::Window::new(&state.title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(width);
                ui.set_max_width(width);
                ui.add(
                    egui::Label::new(RichText::new(&state.body).size(12.5).color(p.text))
                        .wrap(),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Удалить").size(12.0).color(Color32::WHITE),
                            )
                            .fill(Color32::from_rgb(0xc4, 0x2b, 0x1c))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(egui::vec2(110.0, 28.0)),
                        )
                        .clicked()
                    {
                        confirmed = true;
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
        if confirmed {
            match state.action {
                PendingAction::Trash(paths) => self.delete_to_trash(paths),
                PendingAction::Permanent(paths) => self.delete_permanently(paths),
                PendingAction::Duplicates(paths) => self.delete_dups(paths),
            }
        } else if !cancel {
            self.confirm = Some(state);
        }
    }
}

fn property_tab(
    ui: &mut egui::Ui,
    p: &Palette,
    current: &mut PropertyTab,
    tab: PropertyTab,
    label: &str,
) {
    let selected = *current == tab;
    let resp = ui.add(
        egui::Button::new(
            RichText::new(label)
                .size(10.5)
                .color(if selected { p.text } else { p.muted }),
        )
        .frame(false)
        .min_size(egui::vec2(0.0, 20.0)),
    );
    if resp.clicked() {
        *current = tab;
    }
    if selected {
        let rect = resp.rect;
        ui.painter().line_segment(
            [
                egui::pos2(rect.left(), rect.bottom()),
                egui::pos2(rect.right(), rect.bottom()),
            ],
            egui::Stroke::new(1.5_f32, p.accent),
        );
    }
}

fn prop_row(ui: &mut egui::Ui, p: &Palette, label: &str, value: impl std::fmt::Display) {
    ui.label(RichText::new(label).size(11.0).color(p.muted));
    ui.label(RichText::new(value.to_string()).size(11.0).color(p.text));
    ui.end_row();
}

fn path_row(ui: &mut egui::Ui, p: &Palette, label: &str, path: &std::path::Path) {
    let full = path.display().to_string();
    ui.label(RichText::new(label).size(11.0).color(p.muted));
    ui.label(RichText::new(shorten(&full, 48)).size(11.0).color(p.text))
        .on_hover_text(full);
    ui.end_row();
}

fn drive_usage(ui: &mut egui::Ui, p: &Palette, used: u64, total: u64) {
    let frac = (used as f32 / total as f32).clamp(0.0, 1.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 5.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(3), p.input);
    let filled = egui::Rect::from_min_size(
        rect.min,
        egui::vec2((width * frac).max(2.0), rect.height()),
    );
    ui.painter()
        .rect_filled(filled, CornerRadius::same(3), p.accent);
    ui.add_space(3.0);
    ui.label(
        RichText::new(format!(
            "Использовано {} из {}",
            fs::format_size(used),
            fs::format_size(total)
        ))
        .size(10.5)
        .color(p.muted),
    );
}

fn centered_width(ctx: &Context, preferred: f32) -> f32 {
    let screen = ctx.screen_rect();
    preferred.min((screen.width() - 40.0).max(280.0))
}

pub fn shorten(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_string();
    }
    let keep = max.saturating_sub(3);
    let head_len = keep.div_ceil(2);
    let tail_len = keep - head_len;
    let head: String = chars.iter().take(head_len).collect();
    let tail: String = chars.iter().skip(chars.len() - tail_len).collect();
    format!("{head}…{tail}")
}
