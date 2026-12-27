use std::path::{Path, PathBuf};

use eframe::egui::{self, Context, Id, Response, Sense, Ui};
use egui::{Align2, CornerRadius, FontId, Rect, RichText, Stroke};

use crate::app::{Action, App};
use crate::model::{DriveInfo, DriveKind, FileKind, QuickIcon, QuickLink};
use crate::theme::{self, Palette};
use crate::ui::{close_cross, drop_copy_modifiers, drop_highlight, icons, prepare_menu};

impl App {
    pub fn sidebar(&mut self, ctx: &Context) {
        let p = theme::palette(self.mode, self.accent);
        let frame = egui::Frame::NONE
            .fill(p.panel)
            .inner_margin(egui::Margin {
                left: 10,
                right: 10,
                top: 12,
                bottom: 10,
            });
        let quick = self.quick.clone();
        let quick_expanded = self.quick_expanded;
        let pinned = self.pinned.clone();
        let pinned_expanded = self.pinned_expanded;
        let recent_visible: Vec<PathBuf> = self
            .recent
            .iter()
            .filter(|path| path.exists())
            .take(5)
            .cloned()
            .collect();
        let drives = self.drives.clone();
        let pinned_links: Vec<QuickLink> = pinned
            .iter()
            .map(|path| {
                let label = drives
                    .iter()
                    .find(|drive| drive.path == *path)
                    .map(|drive| drive.display_name())
                    .unwrap_or_else(|| {
                        path.file_name()
                            .map(|name| name.to_string_lossy().to_string())
                            .filter(|name| !name.is_empty())
                            .unwrap_or_else(|| path.display().to_string())
                    });
                QuickLink::new(&label, path.clone(), QuickIcon::Folder)
            })
            .collect();
        let current = self.tab().path.clone();
        let is_network = self.tab().network;
        let is_computer = self.tab().computer && !is_network;
        let is_folder = !self.tab().computer;
        let expanded = self.this_pc_expanded;
        let networks_expanded = self.networks_expanded;
        let loading = self.drives_loading;
        let local_drives: Vec<DriveInfo> = drives
            .iter()
            .filter(|drive| drive.kind != DriveKind::Network)
            .cloned()
            .collect();
        let network_drives: Vec<DriveInfo> = drives
            .iter()
            .filter(|drive| drive.kind == DriveKind::Network)
            .cloned()
            .collect();
        let mut goto: Option<PathBuf> = None;
        let mut new_tab: Option<PathBuf> = None;
        let mut open_computer = false;
        let mut open_computer_tab = false;
        let mut open_network = false;
        let mut open_network_tab = false;
        let mut toggle_quick = false;
        let mut toggle_pinned = false;
        let mut toggle_computer = false;
        let mut open_phone = false;
        let mut toggle_networks = false;
        let mut remove_recent: Option<PathBuf> = None;
        let mut blocked: Option<String> = None;
        let mut actions: Vec<Action> = Vec::new();
        let drag_paths: Option<Vec<PathBuf>> = self
            .drag_payload
            .as_ref()
            .map(|payload| payload.paths.clone());

        egui::SidePanel::left("mt-sidebar")
            .resizable(true)
            .default_width(232.0)
            .width_range(196.0..=340.0)
            .frame(frame)
            .show(ctx, |ui| {
                let max_height = (ui.available_height() - 54.0).max(96.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(max_height)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let header = collapsible_header(
                            ui,
                            "БЫСТРЫЙ ДОСТУП",
                            quick_expanded,
                            &p,
                        );
                        if header.clicked() {
                            toggle_quick = true;
                        }
                        if quick_expanded {
                            ui.add_space(2.0);
                            for link in &quick {
                                let is_file = link.path.is_file();
                                let selected = is_folder && link.path == current;
                                let resp = sidebar_item(ui, link, selected, &p);
                                if resp.clicked() {
                                    if is_file {
                                        actions.push(Action::Open(link.path.clone()));
                                    } else {
                                        goto = Some(link.path.clone());
                                    }
                                }
                                if resp.middle_clicked() && !is_file {
                                    new_tab = Some(link.path.clone());
                                }
                                resp.context_menu(|ui| {
                                    prepare_menu(ui);
                                    if ui.button("Открыть").clicked() {
                                        if is_file {
                                            actions.push(Action::Open(link.path.clone()));
                                        } else {
                                            goto = Some(link.path.clone());
                                        }
                                        ui.close_menu();
                                    }
                                    if !is_file
                                        && ui.button("Открыть в новой вкладке").clicked()
                                    {
                                        new_tab = Some(link.path.clone());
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
                                if let Some(paths) = &drag_paths {
                                    if !is_file
                                        && link.path.is_dir()
                                        && ui.rect_contains_pointer(resp.rect)
                                    {
                                        drop_highlight(ui, resp.rect, p.accent);
                                        if ui.input(|i| i.pointer.any_released()) {
                                            let copy =
                                                drop_copy_modifiers(ui, paths, &link.path);
                                            actions.push(Action::DropFiles {
                                                paths: paths.clone(),
                                                dest: link.path.clone(),
                                                copy,
                                            });
                                        }
                                    }
                                }
                            }
                        }

                        ui.add_space(8.0);
                        let pinned_header = collapsible_header(
                            ui,
                            "ЗАКРЕПЛЕНО",
                            pinned_expanded,
                            &p,
                        );
                        if pinned_header.clicked() {
                            toggle_pinned = true;
                        }
                        if pinned_expanded {
                            ui.add_space(2.0);
                            if pinned_links.is_empty() {
                                ui.label(
                                    RichText::new("Пока пусто")
                                        .size(10.5)
                                        .color(p.muted),
                                );
                            } else {
                                for link in &pinned_links {
                                    let is_file = link.path.is_file();
                                    let selected = is_folder
                                        && !is_file
                                        && crate::fs::same_path(&link.path, &current);
                                    let resp = sidebar_item(ui, link, selected, &p);
                                    if resp.clicked() {
                                        if is_file {
                                            actions.push(Action::Open(link.path.clone()));
                                        } else {
                                            goto = Some(link.path.clone());
                                        }
                                    }
                                    if resp.middle_clicked() && !is_file {
                                        new_tab = Some(link.path.clone());
                                    }
                                    resp.context_menu(|ui| {
                                        prepare_menu(ui);
                                        if ui.button("Открыть").clicked() {
                                            if is_file {
                                                actions.push(Action::Open(link.path.clone()));
                                            } else {
                                                goto = Some(link.path.clone());
                                            }
                                            ui.close_menu();
                                        }
                                        if !is_file
                                            && ui.button("Открыть в новой вкладке").clicked()
                                        {
                                            new_tab = Some(link.path.clone());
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
                                        ui.separator();
                                        if ui.button("Открепить").clicked() {
                                            actions.push(Action::Unpin(link.path.clone()));
                                            ui.close_menu();
                                        }
                                    });
                                    if let Some(paths) = &drag_paths {
                                        if !is_file
                                            && link.path.is_dir()
                                            && ui.rect_contains_pointer(resp.rect)
                                        {
                                            drop_highlight(ui, resp.rect, p.accent);
                                            if ui.input(|i| i.pointer.any_released()) {
                                                let copy =
                                                    drop_copy_modifiers(ui, paths, &link.path);
                                                actions.push(Action::DropFiles {
                                                    paths: paths.clone(),
                                                    dest: link.path.clone(),
                                                    copy,
                                                });
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        ui.add_space(8.0);
                        section_label(ui, "НЕДАВНЕЕ", &p);
                        ui.add_space(2.0);
                        if recent_visible.is_empty() {
                            ui.label(RichText::new("Пока пусто").size(10.5).color(p.muted));
                        } else {
                            for path in &recent_visible {
                                let is_file = path.is_file();
                                let selected = is_folder
                                    && !is_file
                                    && crate::fs::same_path(path, &current);
                                let (resp, remove) = recent_item(ui, path, selected, &p);
                                if remove {
                                    remove_recent = Some(path.clone());
                                } else if resp.clicked() {
                                    if is_file {
                                        actions.push(Action::Open(path.clone()));
                                    } else {
                                        goto = Some(path.clone());
                                    }
                                }
                                if !remove && resp.middle_clicked() && !is_file {
                                    new_tab = Some(path.clone());
                                }
                                resp.context_menu(|ui| {
                                    prepare_menu(ui);
                                    if ui.button("Открыть").clicked() {
                                        if is_file {
                                            actions.push(Action::Open(path.clone()));
                                        } else {
                                            goto = Some(path.clone());
                                        }
                                        ui.close_menu();
                                    }
                                    if !is_file
                                        && ui.button("Открыть в новой вкладке").clicked()
                                    {
                                        new_tab = Some(path.clone());
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Удалить из недавних").clicked() {
                                        remove_recent = Some(path.clone());
                                        ui.close_menu();
                                    }
                                });
                            }
                        }

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        let (computer_resp, chevron_clicked) =
                            computer_node(ui, &p, is_computer, expanded);
                        if chevron_clicked {
                            toggle_computer = true;
                        } else if computer_resp.clicked() {
                            open_computer = true;
                        }
                        if computer_resp.middle_clicked() {
                            open_computer_tab = true;
                        }
                        computer_resp.context_menu(|ui| {
                            prepare_menu(ui);
                            if ui.button("Открыть").clicked() {
                                open_computer = true;
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Свойства").clicked() {
                                actions.push(Action::ComputerProperties);
                                ui.close_menu();
                            }
                            if ui.button("Обновить").clicked() {
                                actions.push(Action::Refresh);
                                ui.close_menu();
                            }
                        });

                        if expanded {
                            if local_drives.is_empty() {
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(if loading {
                                        "Поиск устройств…"
                                    } else {
                                        "Устройства не найдены"
                                    })
                                    .size(10.5)
                                    .color(p.muted),
                                );
                            }
                            for drive in &local_drives {
                                let selected = is_folder && drive.path == current;
                                let resp = drive_item(ui, drive, selected, &p);
                                if resp.clicked() {
                                    if drive.available {
                                        goto = Some(drive.path.clone());
                                    } else {
                                        blocked = Some(drive.display_name());
                                    }
                                }
                                if resp.middle_clicked() {
                                    new_tab = Some(drive.path.clone());
                                }
                                resp.context_menu(|ui| {
                                    prepare_menu(ui);
                                    if ui
                                        .add_enabled(
                                            drive.available,
                                            egui::Button::new("Открыть"),
                                        )
                                        .clicked()
                                    {
                                        goto = Some(drive.path.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Открыть в новой вкладке").clicked() {
                                        new_tab = Some(drive.path.clone());
                                        ui.close_menu();
                                    }
                                    let is_pinned = pinned
                                        .iter()
                                        .any(|path| crate::fs::same_path(path, &drive.path));
                                    if ui
                                        .button(if is_pinned { "Открепить" } else { "Закрепить" })
                                        .clicked()
                                    {
                                        if is_pinned {
                                            actions.push(Action::Unpin(drive.path.clone()));
                                        } else {
                                            actions.push(Action::Pin(drive.path.clone()));
                                        }
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Копировать путь").clicked() {
                                        actions.push(Action::CopyPath(drive.path.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Свойства").clicked() {
                                        actions.push(Action::Properties(drive.path.clone()));
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Обновить").clicked() {
                                        actions.push(Action::Refresh);
                                        ui.close_menu();
                                    }
                                });
                                if let Some(paths) = &drag_paths {
                                    if drive.available && ui.rect_contains_pointer(resp.rect) {
                                        drop_highlight(ui, resp.rect, p.accent);
                                        if ui.input(|i| i.pointer.any_released()) {
                                            let copy =
                                                drop_copy_modifiers(ui, paths, &drive.path);
                                            actions.push(Action::DropFiles {
                                                paths: paths.clone(),
                                                dest: drive.path.clone(),
                                                copy,
                                            });
                                        }
                                    }
                                }
                            }
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        let (network_resp, network_chevron) =
                            network_node(ui, &p, is_network, networks_expanded);
                        if network_chevron {
                            toggle_networks = true;
                        } else if network_resp.clicked() {
                            open_network = true;
                        }
                        if network_resp.middle_clicked() {
                            open_network_tab = true;
                        }
                        network_resp.context_menu(|ui| {
                            prepare_menu(ui);
                            if ui.button("Открыть").clicked() {
                                open_network = true;
                                ui.close_menu();
                            }
                            if ui.button("Открыть в новой вкладке").clicked() {
                                open_network_tab = true;
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Добавить сетевой ресурс…").clicked() {
                                actions.push(Action::AddNetworkResource);
                                ui.close_menu();
                            }
                            if ui.button("Обновить").clicked() {
                                actions.push(Action::RefreshNetwork);
                                ui.close_menu();
                            }
                        });
                        if networks_expanded {
                            if network_drives.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Нет сетевых дисков")
                                        .size(10.5)
                                        .color(p.muted),
                                );
                            }
                            for drive in &network_drives {
                                let selected = is_folder && drive.path == current;
                                let resp = drive_item(ui, drive, selected, &p);
                                if resp.clicked() {
                                    if drive.available {
                                        goto = Some(drive.path.clone());
                                    } else {
                                        blocked = Some(drive.display_name());
                                    }
                                }
                                if resp.middle_clicked() {
                                    new_tab = Some(drive.path.clone());
                                }
                                resp.context_menu(|ui| {
                                    prepare_menu(ui);
                                    if ui
                                        .add_enabled(
                                            drive.available,
                                            egui::Button::new("Открыть"),
                                        )
                                        .clicked()
                                    {
                                        goto = Some(drive.path.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Открыть в новой вкладке").clicked() {
                                        new_tab = Some(drive.path.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button("Копировать путь").clicked() {
                                        actions.push(Action::CopyPath(drive.path.clone()));
                                        ui.close_menu();
                                    }
                                    if ui.button("Свойства").clicked() {
                                        actions.push(Action::Properties(drive.path.clone()));
                                        ui.close_menu();
                                    }
                                    ui.separator();
                                    if ui.button("Добавить сетевой ресурс…").clicked() {
                                        actions.push(Action::AddNetworkResource);
                                        ui.close_menu();
                                    }
                                    if ui.button("Обновить").clicked() {
                                        actions.push(Action::Refresh);
                                        ui.close_menu();
                                    }
                                });
                                if let Some(paths) = &drag_paths {
                                    if drive.available && ui.rect_contains_pointer(resp.rect) {
                                        drop_highlight(ui, resp.rect, p.accent);
                                        if ui.input(|i| i.pointer.any_released()) {
                                            let copy =
                                                drop_copy_modifiers(ui, paths, &drive.path);
                                            actions.push(Action::DropFiles {
                                                paths: paths.clone(),
                                                dest: drive.path.clone(),
                                                copy,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    });

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(2.0);
                    let resp_phone = ui.add(
                        egui::Button::new(RichText::new("Обмен с телефоном").size(12.0))
                            .fill(p.card)
                            .stroke(Stroke::new(1.0_f32, p.border))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(egui::vec2(ui.available_width(), 28.0)),
                    );
                    if resp_phone.clicked() {
                        open_phone = true;
                    }
                });
            });

        if toggle_quick {
            self.quick_expanded = !self.quick_expanded;
        }
        if toggle_pinned {
            self.pinned_expanded = !self.pinned_expanded;
        }
        if let Some(path) = remove_recent {
            self.remove_recent(&path);
        }
        if toggle_computer {
            self.this_pc_expanded = !self.this_pc_expanded;
        }
        if toggle_networks {
            self.networks_expanded = !self.networks_expanded;
        }
        if open_computer {
            let hidden = self.show_hidden;
            self.tab_mut().show_computer(hidden);
        }
        if open_network {
            let hidden = self.show_hidden;
            self.tab_mut().show_network(hidden);
            self.refresh_drives();
            self.refresh_network();
        }
        if open_network_tab {
            self.add_network_tab();
            self.refresh_drives();
            self.refresh_network();
        }
        if let Some(path) = goto {
            self.note_recent(path.clone());
            let hidden = self.show_hidden;
            self.tab_mut().navigate(path, hidden);
        }
        if let Some(path) = new_tab {
            self.note_recent(path.clone());
            self.add_tab(path);
        }
        if open_computer_tab {
            self.add_computer_tab();
        }
        if open_phone {
            self.open_phone_view();
        }
        for action in actions {
            self.apply_action(ctx, action);
        }
        if let Some(name) = blocked {
            self.toast_error(format!("{name}: диск недоступен"));
        }
    }
}

fn collapsible_header(
    ui: &mut Ui,
    label: &str,
    expanded: bool,
    p: &Palette,
) -> Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 24.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(5), p.hover);
    }
    let center = egui::pos2(rect.left() + 9.0, rect.center().y);
    let stroke = Stroke::new(1.2_f32, p.muted);
    if expanded {
        ui.painter().line_segment(
            [
                egui::pos2(center.x - 3.5, center.y - 1.5),
                egui::pos2(center.x, center.y + 2.0),
            ],
            stroke,
        );
        ui.painter().line_segment(
            [
                egui::pos2(center.x, center.y + 2.0),
                egui::pos2(center.x + 3.5, center.y - 1.5),
            ],
            stroke,
        );
    } else {
        ui.painter().line_segment(
            [
                egui::pos2(center.x - 1.5, center.y - 3.5),
                egui::pos2(center.x + 2.0, center.y),
            ],
            stroke,
        );
        ui.painter().line_segment(
            [
                egui::pos2(center.x + 2.0, center.y),
                egui::pos2(center.x - 1.5, center.y + 3.5),
            ],
            stroke,
        );
    }
    ui.painter().text(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(10.0),
        p.muted,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn section_label(ui: &mut Ui, label: &str, p: &Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 22.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().text(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(10.0),
        p.muted,
    );
}

fn recent_item(
    ui: &mut Ui,
    path: &Path,
    selected: bool,
    p: &Palette,
) -> (Response, bool) {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 31.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return (resp, false);
    }
    paint_row_bg(ui, rect, resp.hovered(), selected, p);
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    if path.is_dir() {
        icons::quick_icon(
            ui.painter(),
            icon_rect,
            QuickIcon::Folder,
            if selected { p.accent_text } else { p.muted },
            p,
        );
    } else {
        let ext = path
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        icons::entry_icon(ui.painter(), icon_rect, FileKind::from_ext(&ext), p);
    }
    let delete_rect = Rect::from_center_size(
        egui::pos2(rect.right() - 14.0, rect.center().y),
        egui::vec2(24.0, 24.0),
    );
    let label = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.display().to_string());
    let text_left = rect.left() + 38.0;
    let text_clip = Rect::from_min_max(
        egui::pos2(text_left, rect.top()),
        egui::pos2(delete_rect.left() - 2.0, rect.bottom()),
    );
    ui.painter().with_clip_rect(text_clip).text(
        egui::pos2(text_left, rect.center().y),
        Align2::LEFT_CENTER,
        fit_text(&label, text_clip.width().max(20.0)),
        FontId::proportional(12.5),
        p.text,
    );
    let del_resp = ui.interact(delete_rect, Id::new(("mt-recent-del", path)), Sense::click());
    if del_resp.hovered() {
        ui.painter()
            .rect_filled(delete_rect, CornerRadius::same(4), p.hover);
    }
    close_cross(
        ui,
        delete_rect,
        if del_resp.hovered() { p.text } else { p.muted },
    );
    let resp = resp.on_hover_text(path.display().to_string());
    (resp, del_resp.clicked())
}

fn computer_node(ui: &mut Ui, p: &Palette, selected: bool, expanded: bool) -> (Response, bool) {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return (resp, false);
    }
    if selected {
        ui.painter().rect_filled(rect, CornerRadius::same(6), p.selection);
        ui.painter().rect_filled(
            Rect::from_min_size(
                rect.min + egui::vec2(0.0, 7.0),
                egui::vec2(3.0, rect.height() - 14.0),
            ),
            CornerRadius::same(2),
            p.accent,
        );
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(6), p.hover);
    }

    let toggle_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::vec2(20.0, 22.0),
    );
    let toggle = ui.interact(toggle_rect, Id::new("mt-pc-toggle"), Sense::click());
    if toggle.hovered() {
        ui.painter()
            .rect_filled(toggle_rect, CornerRadius::same(4), p.hover);
    }
    let color = if selected { p.accent_text } else { p.muted };
    let center = toggle_rect.center();
    if expanded {
        ui.painter().line_segment(
            [
                egui::pos2(center.x - 4.0, center.y - 1.5),
                egui::pos2(center.x, center.y + 2.5),
            ],
            Stroke::new(1.3_f32, color),
        );
        ui.painter().line_segment(
            [
                egui::pos2(center.x, center.y + 2.5),
                egui::pos2(center.x + 4.0, center.y - 1.5),
            ],
            Stroke::new(1.3_f32, color),
        );
    } else {
        ui.painter().line_segment(
            [
                egui::pos2(center.x - 1.5, center.y - 4.0),
                egui::pos2(center.x + 2.5, center.y),
            ],
            Stroke::new(1.3_f32, color),
        );
        ui.painter().line_segment(
            [
                egui::pos2(center.x + 2.5, center.y),
                egui::pos2(center.x - 1.5, center.y + 4.0),
            ],
            Stroke::new(1.3_f32, color),
        );
    }

    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 34.0, rect.center().y),
        egui::vec2(17.0, 17.0),
    );
    icons::quick_icon(
        ui.painter(),
        icon_rect,
        crate::model::QuickIcon::Computer,
        if selected { p.accent_text } else { p.muted },
        p,
    );
    ui.painter()
        .with_clip_rect(Rect::from_min_max(
            egui::pos2(rect.left() + 50.0, rect.top()),
            egui::pos2(rect.right() - 8.0, rect.bottom()),
        ))
        .text(
            egui::pos2(rect.left() + 50.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Этот компьютер",
            FontId::proportional(12.5),
            p.text,
        );
    (resp, toggle.clicked())
}

fn network_node(
    ui: &mut Ui,
    p: &Palette,
    selected: bool,
    expanded: bool,
) -> (Response, bool) {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 32.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return (resp, false);
    }
    if selected {
        ui.painter().rect_filled(rect, CornerRadius::same(6), p.selection);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(6), p.hover);
    }
    let toggle_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::vec2(20.0, 22.0),
    );
    let toggle = ui.interact(toggle_rect, Id::new("mt-net-toggle"), Sense::click());
    if toggle.hovered() {
        ui.painter()
            .rect_filled(toggle_rect, CornerRadius::same(4), p.hover);
    }
    let center = toggle_rect.center();
    if expanded {
        ui.painter().line_segment(
            [
                egui::pos2(center.x - 4.0, center.y - 1.5),
                egui::pos2(center.x, center.y + 2.5),
            ],
            Stroke::new(1.3_f32, p.muted),
        );
        ui.painter().line_segment(
            [
                egui::pos2(center.x, center.y + 2.5),
                egui::pos2(center.x + 4.0, center.y - 1.5),
            ],
            Stroke::new(1.3_f32, p.muted),
        );
    } else {
        ui.painter().line_segment(
            [
                egui::pos2(center.x - 1.5, center.y - 4.0),
                egui::pos2(center.x + 2.5, center.y),
            ],
            Stroke::new(1.3_f32, p.muted),
        );
        ui.painter().line_segment(
            [
                egui::pos2(center.x + 2.5, center.y),
                egui::pos2(center.x - 1.5, center.y + 4.0),
            ],
            Stroke::new(1.3_f32, p.muted),
        );
    }
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 34.0, rect.center().y),
        egui::vec2(17.0, 17.0),
    );
    icons::quick_icon(
        ui.painter(),
        icon_rect,
        crate::model::QuickIcon::Computer,
        p.muted,
        p,
    );
    ui.painter()
        .with_clip_rect(Rect::from_min_max(
            egui::pos2(rect.left() + 50.0, rect.top()),
            egui::pos2(rect.right() - 8.0, rect.bottom()),
        ))
        .text(
            egui::pos2(rect.left() + 50.0, rect.center().y),
            Align2::LEFT_CENTER,
            "Сеть",
            FontId::proportional(12.5),
            p.text,
        );
    (resp, toggle.clicked())
}

fn sidebar_item(ui: &mut Ui, link: &QuickLink, selected: bool, p: &Palette) -> Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 31.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    paint_row_bg(ui, rect, resp.hovered(), selected, p);
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    if link.path.is_file() {
        let ext = link
            .path
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        icons::entry_icon(ui.painter(), icon_rect, FileKind::from_ext(&ext), p);
    } else {
        icons::quick_icon(
            ui.painter(),
            icon_rect,
            link.icon,
            if selected { p.accent_text } else { p.muted },
            p,
        );
    }
    let text_left = rect.left() + 38.0;
    let text_clip = Rect::from_min_max(
        egui::pos2(text_left, rect.top()),
        egui::pos2(rect.right() - 8.0, rect.bottom()),
    );
    ui.painter()
        .with_clip_rect(text_clip)
        .text(
            egui::pos2(text_left, rect.center().y),
            Align2::LEFT_CENTER,
            fit_text(&link.label, (rect.width() - 46.0).max(20.0)),
            FontId::proportional(12.5),
            p.text,
        );
    resp
}

fn fit_text(text: &str, max_width: f32) -> String {
    let max_chars = (max_width / 6.3).floor().max(4.0) as usize;
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn drive_item(ui: &mut Ui, drive: &DriveInfo, selected: bool, p: &Palette) -> Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 31.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    paint_row_bg(ui, rect, resp.hovered(), selected, p);
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        egui::vec2(17.0, 17.0),
    );
    icons::drive_icon(ui.painter(), icon_rect, drive.kind, drive.available, p);
    let color = if drive.available { p.text } else { p.muted };
    let text_left = rect.left() + 56.0;
    let text_clip = Rect::from_min_max(
        egui::pos2(text_left, rect.top()),
        egui::pos2(rect.right() - 8.0, rect.bottom()),
    );
    ui.painter()
        .with_clip_rect(text_clip)
        .text(
            egui::pos2(text_left, rect.center().y),
            Align2::LEFT_CENTER,
            fit_text(&drive.display_name(), (rect.width() - 64.0).max(20.0)),
            FontId::proportional(12.0),
            color,
        );
    resp.on_hover_text(if drive.total > 0 {
        format!(
            "{}\nСвободно {} из {}",
            drive.path.display(),
            crate::fs::format_size(drive.free),
            crate::fs::format_size(drive.total)
        )
    } else {
        drive.path.display().to_string()
    })
}

fn paint_row_bg(ui: &Ui, rect: Rect, hovered: bool, selected: bool, p: &Palette) {
    if selected {
        ui.painter().rect_filled(rect, CornerRadius::same(6), p.selection);
        ui.painter().rect_filled(
            Rect::from_min_size(
                rect.min + egui::vec2(0.0, 7.0),
                egui::vec2(3.0, rect.height() - 14.0),
            ),
            CornerRadius::same(2),
            p.accent,
        );
    } else if hovered {
        ui.painter().rect_filled(rect, CornerRadius::same(6), p.hover);
    }
}
