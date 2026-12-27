use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{self, Context, TextStyle};
use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::app::{Action, App};
use crate::model::{GroupKey, SortKey, ViewMode};
use crate::theme::{self, ThemeMode};
use crate::ui::icons::{self, ActionIcon};
use crate::ui::{flat_button, nav_button};

impl App {
    pub fn toolbar(&mut self, ctx: &Context) {
        let p = theme::palette(self.mode, self.accent);
        let frame = egui::Frame::NONE
            .fill(p.panel)
            .inner_margin(Margin {
                left: 12,
                right: 12,
                top: 5,
                bottom: 6,
            });
        let mut nav_error: Option<String> = None;
        let mut nav_path: Option<PathBuf> = None;
        let mut refresh_drives = false;
        let mut refresh_network = false;
        let hidden = self.show_hidden;
        let unavailable_drives: Vec<PathBuf> = self
            .drives
            .iter()
            .filter(|drive| !drive.available)
            .map(|drive| drive.path.clone())
            .collect();

        egui::TopBottomPanel::top("mt-toolbar")
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let tab = &mut self.tabs[self.active];
                    if nav_button(ui, "←", tab.can_back()).clicked() {
                        tab.back(hidden);
                    }
                    if nav_button(ui, "→", tab.can_forward()).clicked() {
                        tab.forward(hidden);
                    }
                    if nav_button(ui, "↑", !tab.computer && tab.path.parent().is_some()).clicked()
                    {
                        tab.up(hidden);
                    }
                    if nav_button(ui, "↻", true).clicked() {
                        if tab.network {
                            refresh_drives = true;
                            refresh_network = true;
                        } else if tab.computer {
                            refresh_drives = true;
                        } else {
                            tab.reload(hidden);
                        }
                    }

                    ui.add_space(2.0);
                    let total = ui.available_width();
                    let search_w = 230.0;
                    let addr_w = (total - search_w - 142.0).max(150.0);

                    let address_resp = ui.add_sized(
                        [addr_w, 28.0],
                        egui::TextEdit::singleline(&mut tab.address)
                            .hint_text("Путь")
                            .font(TextStyle::Body)
                            .margin(Margin::symmetric(8, 4)),
                    );
                    if self.focus_address {
                        address_resp.request_focus();
                        self.focus_address = false;
                    }
                    if address_resp.has_focus() {
                        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let raw = tab.address.trim().trim_matches('"').to_string();
                            let path = PathBuf::from(&raw);
                            let current_label = if tab.network {
                                "Сеть"
                            } else if tab.computer {
                                "Этот компьютер"
                            } else {
                                ""
                            };
                            if !current_label.is_empty() && raw == current_label {
                            } else if unavailable_drives.iter().any(|drive| drive == &path) {
                                nav_error = Some(format!("Диск недоступен: {}", tab.address));
                            } else if path.exists() {
                                nav_path = Some(path);
                            } else {
                                nav_error = Some(format!("Путь не найден: {}", tab.address));
                            }
                            address_resp.surrender_focus();
                        }
                    } else {
                        let current = if tab.network {
                            "Сеть".to_string()
                        } else if tab.computer {
                            "Этот компьютер".to_string()
                        } else {
                            tab.path.display().to_string()
                        };
                        if tab.address != current {
                            tab.address = current;
                        }
                    }

                    ui.add_space(2.0);
                    let search_resp = ui.add_sized(
                        [search_w, 28.0],
                        egui::TextEdit::singleline(&mut tab.filter)
                            .hint_text("Поиск")
                            .font(TextStyle::Body)
                            .margin(Margin::symmetric(8, 4)),
                    );
                    if search_resp.changed() {
                        tab.results = None;
                        tab.search_job = None;
                        tab.last_search_start = Instant::now();
                        tab.refresh_list(hidden);
                    }
                    if !tab.filter.is_empty() {
                        let clear = ui.add(
                            egui::Button::new(RichText::new("×").size(15.0))
                                .frame(false)
                                .min_size(egui::vec2(18.0, 20.0)),
                        );
                        if clear.on_hover_text("Очистить").clicked() {
                            tab.clear_search(hidden);
                        }
                    }
                    let recursive = ui.add_enabled(
                        !tab.computer,
                        egui::Button::new(
                            RichText::new("В подпапках")
                                .size(11.5)
                                .color(if tab.recursive { p.on_accent } else { p.muted }),
                        )
                        .fill(if tab.recursive { p.accent } else { p.card })
                        .stroke(if tab.recursive {
                            Stroke::NONE
                        } else {
                            Stroke::new(1.0_f32, p.border)
                        })
                        .corner_radius(CornerRadius::same(6))
                        .min_size(egui::vec2(74.0, 24.0)),
                    );
                    if recursive.clicked() {
                        tab.recursive = !tab.recursive;
                        tab.results = None;
                        tab.search_job = None;
                        tab.last_search_start = Instant::now();
                        tab.refresh_list(hidden);
                    }
                    if tab.search_job.is_some() {
                        ui.spinner();
                    }
                });
            });

        if let Some(error) = nav_error {
            self.toast_error(error);
        }
        if let Some(path) = nav_path {
            self.note_recent(path.clone());
            let hidden = self.show_hidden;
            self.tab_mut().navigate(path, hidden);
        }
        if refresh_drives {
            self.refresh_drives();
        }
        if refresh_network {
            self.refresh_network();
        }
    }

    pub fn command_bar(&mut self, ctx: &Context) {
        let p = theme::palette(self.mode, self.accent);
        let frame = egui::Frame::NONE
            .fill(p.card)
            .inner_margin(Margin {
                left: 12,
                right: 12,
                top: 4,
                bottom: 4,
            })
            .stroke(Stroke::new(1.0_f32, p.border));

        let mut pending: Vec<Action> = Vec::new();
        let mut theme_change: Option<ThemeMode> = None;
        let mut accent_change: Option<usize> = None;
        let mut check_updates = false;
        let mut open_repo = false;
        let mut show_update = false;
        let mut hidden_changed = false;
        let mut preview_toggle = false;
        let mut search_dups = false;
        let mut pick_dup_folder = false;
        let mut dup_path = self.dup.root_input.clone();
        let dup_scanning = self.dup.scanning;
        let dup_open = self.dup.open;
        let mut new_view = self.tabs[self.active].view;
        let mut new_sort = self.tabs[self.active].sort;
        let mut new_asc = self.tabs[self.active].asc;
        let mut new_group = self.tabs[self.active].group;
        let mut new_hidden = self.show_hidden;
        let mode = self.mode;
        let active_accent = self.accent_index;
        let show_preview = self.show_preview;
        let has_clipboard = self.clipboard.is_some();
        let update_checking = self.update.checking;
        let update_error = self.update.error.clone();
        let update_latest = self.update.latest.clone();
        let update_downloading = self.update.downloading.clone();

        let tab = &self.tabs[self.active];
        let selection = tab.selected_paths();
        let has_selection = !selection.is_empty();
        let single_file = selection.len() == 1;
        let copy_target = tab.path.clone();
        let tab_view = tab.view;
        let tab_sort = tab.sort;
        let tab_asc = tab.asc;
        let tab_group = tab.group;
        let is_computer = tab.computer;
        let tab_network = tab.network;
        let folder_path = tab.path.clone();
        let can_file_action = !is_computer && !dup_open;
        let has_selection_action = has_selection && can_file_action;
        let single_action = single_file && can_file_action;
        let properties_enabled = !dup_open && !tab_network;

        egui::TopBottomPanel::top("mt-commands")
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add_enabled_ui(can_file_action, |ui| {
                        ui.menu_button(RichText::new("Создать").size(13.0), |ui| {
                            if ui.button("Папку").clicked() {
                                pending.push(Action::NewFolder);
                                ui.close_menu();
                            }
                            if ui.button("Текстовый документ").clicked() {
                                pending.push(Action::NewFile);
                                ui.close_menu();
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                    if action_icon_button(
                        ui,
                        ActionIcon::Copy,
                        has_selection_action,
                        "Копировать (Ctrl+C)",
                        &p,
                    )
                    .clicked()
                    {
                        pending.push(Action::Copy(selection.clone()));
                    }
                    if action_icon_button(
                        ui,
                        ActionIcon::Cut,
                        has_selection_action,
                        "Вырезать (Ctrl+X)",
                        &p,
                    )
                    .clicked()
                    {
                        pending.push(Action::Cut(selection.clone()));
                    }
                    if action_icon_button(
                        ui,
                        ActionIcon::Paste,
                        has_clipboard && can_file_action,
                        "Вставить (Ctrl+V)",
                        &p,
                    )
                    .clicked()
                    {
                        pending.push(Action::Paste(copy_target.clone()));
                    }
                    if action_icon_button(
                        ui,
                        ActionIcon::Rename,
                        single_action,
                        "Переименовать (F2)",
                        &p,
                    )
                    .clicked()
                    {
                        pending.push(Action::Rename(selection[0].clone()));
                    }
                    if action_icon_button(
                        ui,
                        ActionIcon::Delete,
                        has_selection_action,
                        "Удалить (Delete)",
                        &p,
                    )
                    .clicked()
                    {
                        pending.push(Action::Delete(selection.clone()));
                    }
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.add_space(2.0);
                    let remaining = ui.available_width();
                    let path_w = (remaining - 428.0).clamp(140.0, 280.0);
                    let search_enabled = !dup_scanning;
                    let field_frame = egui::Frame::NONE
                        .fill(if search_enabled { p.input } else { p.card })
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin {
                            left: 6,
                            right: 2,
                            top: 1,
                            bottom: 1,
                        });
                    ui.add_enabled_ui(search_enabled, |ui| {
                        field_frame.show(ui, |ui| {
                            ui.set_width(path_w - 10.0);
                            ui.set_height(24.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                let edit_w = (path_w - 10.0 - 26.0).max(40.0);
                                let edit = ui.add_sized(
                                    [edit_w, 24.0],
                                    egui::TextEdit::singleline(&mut dup_path)
                                        .hint_text("Путь к папке для дублей")
                                        .font(TextStyle::Body)
                                        .frame(false)
                                        .margin(Margin::symmetric(4, 3)),
                                );
                                if edit.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    search_dups = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("…").size(14.0))
                                            .frame(false)
                                            .min_size(egui::vec2(24.0, 24.0)),
                                    )
                                    .on_hover_text("Выбрать папку для поиска дубликатов")
                                    .clicked()
                                {
                                    pick_dup_folder = true;
                                }
                            });
                        });
                    });
                    if ui
                        .add_enabled(
                            search_enabled,
                            egui::Button::new(
                                RichText::new("Поиск").size(11.5).color(p.on_accent),
                            )
                            .fill(p.accent)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(egui::vec2(62.0, 26.0)),
                        )
                        .on_hover_text("Найти дубликаты в указанной папке")
                        .clicked()
                    {
                        search_dups = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button(RichText::new("Меню").size(13.0), |ui| {
                            ui.set_min_width(280.0);
                            ui.label(RichText::new("Тема").size(11.0).color(p.muted));
                            if ui
                                .selectable_label(mode == ThemeMode::Dark, "Тёмная")
                                .clicked()
                            {
                                theme_change = Some(ThemeMode::Dark);
                                ui.close_menu();
                            }
                            if ui
                                .selectable_label(mode == ThemeMode::Light, "Светлая")
                                .clicked()
                            {
                                theme_change = Some(ThemeMode::Light);
                                ui.close_menu();
                            }
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Акцент").size(11.0).color(p.muted));
                                for (index, (name, color)) in
                                    theme::ACCENTS.iter().enumerate()
                                {
                                    let response =
                                        theme::paint_swatch(ui, *color, active_accent == index);
                                    if response.on_hover_text(*name).clicked() {
                                        accent_change = Some(index);
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.separator();
                            ui.label(
                                RichText::new(format!(
                                    "Версия {}",
                                    crate::update::CURRENT_VERSION
                                ))
                                .size(11.0)
                                .color(p.muted),
                            );
                            if ui
                                .add_enabled(
                                    !update_checking,
                                    egui::Button::new(
                                        RichText::new(if update_checking {
                                            "Проверка обновлений…"
                                        } else {
                                            "Проверить обновления"
                                        })
                                        .size(12.0),
                                    )
                                    .min_size(egui::vec2(0.0, 26.0)),
                                )
                                .clicked()
                            {
                                check_updates = true;
                                ui.close_menu();
                            }
                            if let Some(version) = &update_downloading {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new(format!(
                                            "Загрузка установщика {version}…"
                                        ))
                                        .size(11.0)
                                        .color(p.accent_text),
                                    );
                                });
                            } else if let Some(info) = &update_latest {
                                if crate::update::is_newer(
                                    crate::update::CURRENT_VERSION,
                                    &info.version,
                                ) {
                                    ui.label(
                                        RichText::new(format!(
                                            "Доступно обновление {}",
                                            info.version
                                        ))
                                        .size(12.0)
                                        .strong()
                                        .color(p.accent_text),
                                    );
                                    ui.label(
                                        RichText::new(crate::update::brief_summary(
                                            &info.notes, 4, 280,
                                        ))
                                        .size(10.5)
                                        .color(p.text),
                                    );
                                    if ui
                                        .button(RichText::new("Подробнее и установка").size(11.0))
                                        .clicked()
                                    {
                                        show_update = true;
                                        ui.close_menu();
                                    }
                                } else {
                                    ui.label(
                                        RichText::new("Установлена последняя версия")
                                            .size(11.0)
                                            .color(p.muted),
                                    );
                                }
                            }
                            if let Some(err) = &update_error {
                                ui.label(
                                    RichText::new(crate::ui::dialogs::shorten(err, 60))
                                        .size(10.5)
                                        .color(p.danger),
                                );
                            }
                            ui.separator();
                            ui.label(RichText::new("Репозиторий").size(11.0).color(p.muted));
                            let link = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(crate::update::REPO_URL)
                                            .size(10.5)
                                            .color(p.accent_text)
                                            .underline(),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if link.clicked() {
                                open_repo = true;
                                ui.close_menu();
                            }
                        });

                        if flat_button(
                            ui,
                            if show_preview {
                                "Скрыть просмотр"
                            } else {
                                "Просмотр"
                            },
                            true,
                        )
                        .clicked()
                        {
                            preview_toggle = true;
                        }

                        ui.menu_button(RichText::new("Вид").size(13.0), |ui| {
                            for view in ViewMode::ALL {
                                if ui
                                    .selectable_label(tab_view == view, view.label())
                                    .clicked()
                                {
                                    new_view = view;
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            ui.menu_button("Сортировка", |ui| {
                                for key in SortKey::ALL {
                                    if ui
                                        .selectable_label(tab_sort == key, key.label())
                                        .clicked()
                                    {
                                        new_sort = key;
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                if ui
                                    .selectable_label(tab_asc, "По возрастанию")
                                    .clicked()
                                {
                                    new_asc = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .selectable_label(!tab_asc, "По убыванию")
                                    .clicked()
                                {
                                    new_asc = false;
                                    ui.close_menu();
                                }
                            });
                            ui.menu_button("Группировка", |ui| {
                                for key in GroupKey::ALL {
                                    if ui
                                        .selectable_label(tab_group == key, key.label())
                                        .clicked()
                                    {
                                        new_group = key;
                                        ui.close_menu();
                                    }
                                }
                            });
                            ui.separator();
                            if ui.checkbox(&mut new_hidden, "Скрытые файлы").changed() {
                                hidden_changed = true;
                            }
                        });

                        if flat_button(ui, "Свойства", properties_enabled).clicked() {
                            if is_computer {
                                pending.push(Action::ComputerProperties);
                            } else if let Some(path) = selection.first() {
                                pending.push(Action::Properties(path.clone()));
                            } else {
                                pending.push(Action::Properties(folder_path.clone()));
                            }
                        }
                    });
                });
            });

        if dup_path != self.dup.root_input {
            self.dup.root_input = dup_path;
            self.dup.custom_root = true;
        }
        if pick_dup_folder {
            let typed = PathBuf::from(self.dup.root_input.trim().trim_matches('"'));
            let start = if typed.is_dir() {
                typed
            } else {
                self.dup.root.clone()
            };
            self.open_folder_picker(start);
        }
        if hidden_changed {
            self.show_hidden = new_hidden;
            self.refresh_all();
        }
        let active = self.active;
        let mut needs_refresh = false;
        {
            let tab = &mut self.tabs[active];
            if tab.view != new_view {
                tab.view = new_view;
            }
            if tab.sort != new_sort {
                tab.sort = new_sort;
                needs_refresh = true;
            }
            if tab.asc != new_asc {
                tab.asc = new_asc;
                needs_refresh = true;
            }
            if tab.group != new_group {
                tab.group = new_group;
                needs_refresh = true;
            }
        }
        if needs_refresh {
            let hidden = self.show_hidden;
            self.tabs[active].refresh_list(hidden);
        }
        if preview_toggle {
            self.show_preview = !self.show_preview;
        }
        if search_dups {
            self.open_duplicates();
        }
        if let Some(mode) = theme_change {
            self.set_theme(ctx, mode);
        }
        if let Some(index) = accent_change {
            self.set_accent(ctx, index);
        }
        if check_updates {
            self.start_update_check(ctx, true);
        }
        if open_repo {
            let _ = opener::open(crate::update::REPO_URL);
        }
        if show_update {
            self.update.popup = self.update.latest.clone();
        }
        for action in pending {
            self.apply_action(ctx, action);
        }
    }
}

fn action_icon_button(
    ui: &mut egui::Ui,
    icon: ActionIcon,
    enabled: bool,
    tip: &str,
    p: &theme::Palette,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 26.0), sense);
    if ui.is_rect_visible(rect) {
        if enabled && response.hovered() {
            let fill = if response.is_pointer_button_down_on() {
                p.active
            } else {
                p.hover
            };
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), fill);
        }
        let color = if !enabled {
            p.muted.gamma_multiply(0.45)
        } else if response.hovered() {
            p.accent_text
        } else {
            p.text
        };
        let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(16.0, 16.0));
        icons::action_icon(ui.painter(), icon_rect, icon, color);
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, tip)
    });
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };
    response.on_hover_text(tip)
}
