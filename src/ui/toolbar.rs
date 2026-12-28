use std::path::PathBuf;
use std::time::Instant;

use eframe::egui::{self, Context, TextStyle};
use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::app::{Action, App};
use crate::model::{GroupKey, SortKey, ViewMode};
use crate::theme;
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
        let mut open_settings = false;
        let mut hidden_changed = false;
        let mut preview_toggle = false;
        let mut search_dups = false;
        let dup_scanning = self.dup.scanning;
        let dup_open = self.dup.open;
        let mut new_view = self.tabs[self.active].view;
        let mut new_sort = self.tabs[self.active].sort;
        let mut new_asc = self.tabs[self.active].asc;
        let mut new_group = self.tabs[self.active].group;
        let mut new_hidden = self.show_hidden;
        let show_preview = self.show_preview;
        let has_clipboard = self.clipboard.is_some();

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
                        false,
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
                        false,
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
                        false,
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
                        false,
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
                        false,
                        "Удалить (Delete)",
                        &p,
                    )
                    .clicked()
                    {
                        pending.push(Action::Delete(selection.clone()));
                    }
                    if action_icon_button(
                        ui,
                        ActionIcon::Preview,
                        true,
                        show_preview,
                        if show_preview {
                            "Скрыть просмотр"
                        } else {
                            "Просмотр"
                        },
                        &p,
                    )
                    .clicked()
                    {
                        preview_toggle = true;
                    }
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                    let dup_enabled = !dup_scanning && !is_computer && !tab_network;
                    if ui
                        .add_enabled(
                            dup_enabled,
                            egui::Button::new(
                                RichText::new("Поиск дубликатов")
                                    .size(12.0)
                                    .color(if dup_enabled { p.on_accent } else { p.muted }),
                            )
                            .fill(if dup_enabled { p.accent } else { p.card })
                            .stroke(if dup_enabled {
                                Stroke::NONE
                            } else {
                                Stroke::new(1.0_f32, p.border)
                            })
                            .corner_radius(CornerRadius::same(6))
                            .min_size(egui::vec2(0.0, 26.0)),
                        )
                        .on_hover_text("Найти дубликаты в текущей папке")
                        .clicked()
                    {
                        search_dups = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if settings_button(ui, &p).clicked() {
                            open_settings = true;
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
            if !is_computer && !tab_network && folder_path.is_dir() {
                self.dup.root = folder_path.clone();
                self.dup.root_input = folder_path.display().to_string();
                self.dup.custom_root = false;
            }
            self.open_duplicates();
        }
        if open_settings {
            self.settings.open = true;
        }
        for action in pending {
            self.apply_action(ctx, action);
        }
    }
}

fn settings_button(ui: &mut egui::Ui, p: &theme::Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 26.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            let fill = if response.is_pointer_button_down_on() {
                p.active
            } else {
                p.hover
            };
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), fill);
        }
        let color = if response.hovered() {
            p.accent_text
        } else {
            p.text
        };
        let icon_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(17.0, 17.0));
        icons::settings_icon(ui.painter(), icon_rect, color);
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Настройки")
    });
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Настройки")
}

fn action_icon_button(
    ui: &mut egui::Ui,
    icon: ActionIcon,
    enabled: bool,
    active: bool,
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
        if enabled {
            let fill = if response.is_pointer_button_down_on() {
                Some(p.active)
            } else if response.hovered() {
                Some(p.hover)
            } else if active {
                Some(p.selection)
            } else {
                None
            };
            if let Some(fill) = fill {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(6), fill);
            }
        }
        let color = if !enabled {
            p.muted.gamma_multiply(0.45)
        } else if active || response.hovered() {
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
