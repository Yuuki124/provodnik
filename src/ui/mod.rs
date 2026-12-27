use std::path::{Path, PathBuf};

use eframe::egui::{self, Context, Response, Ui};
use egui::{RichText, Stroke};

use crate::app::App;
use crate::fs;
use crate::theme;

pub mod dialogs;
pub mod duplicates;
pub mod folder_picker;
pub mod icons;
pub mod list;
pub mod phone;
pub mod preview;
pub mod settings;
pub mod sidebar;
pub mod tabs;
pub mod toast;
pub mod toolbar;

pub fn prepare_menu(ui: &mut Ui) {
    ui.set_min_width(214.0);
    ui.spacing_mut().button_padding = egui::vec2(12.0, 7.0);
    ui.spacing_mut().item_spacing.y = 2.0;
}
pub fn drop_copy_modifiers(ui: &Ui, paths: &[PathBuf], dest: &Path) -> bool {
    ui.input(|input| {
        if input.modifiers.ctrl {
            true
        } else if input.modifiers.shift {
            false
        } else {
            !paths.iter().all(|path| fs::same_volume(path, dest))
        }
    })
}

pub fn drop_highlight(ui: &Ui, rect: egui::Rect, color: egui::Color32) {
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(6),
        color.gamma_multiply(0.14),
    );
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(6),
        egui::Stroke::new(1.5_f32, color),
        egui::StrokeKind::Inside,
    );
}

pub fn flat_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let base = ui.visuals().widgets.inactive.fg_stroke.color;
    let color = if enabled {
        base
    } else {
        base.gamma_multiply(0.45)
    };
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).size(13.0).color(color))
            .frame(true)
            .corner_radius(egui::CornerRadius::same(6))
            .min_size(egui::vec2(0.0, 26.0)),
    )
}

pub fn nav_button(ui: &mut Ui, glyph: &str, enabled: bool) -> Response {
    let response = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(glyph).size(16.0))
            .frame(false)
            .min_size(egui::vec2(30.0, 28.0)),
    );
    response
}

pub fn close_cross(ui: &Ui, rect: egui::Rect, color: egui::Color32) {
    let painter = ui.painter();
    let c = rect.center();
    let d = 4.0;
    painter.line_segment(
        [egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)],
        Stroke::new(1.4_f32, color),
    );
    painter.line_segment(
        [egui::pos2(c.x - d, c.y + d), egui::pos2(c.x + d, c.y - d)],
        Stroke::new(1.4_f32, color),
    );
}

impl App {
    pub fn status_bar(&mut self, ctx: &Context) {
    let p = theme::palette(self.mode, self.accent);
    let frame = egui::Frame::NONE
        .fill(p.bg)
        .inner_margin(egui::Margin {
            left: 12,
            right: 12,
            top: 4,
            bottom: 4,
        })
        .stroke(Stroke::new(1.0_f32, p.border));
    egui::TopBottomPanel::bottom("mt-status")
        .exact_height(28.0)
        .frame(frame)
        .show(ctx, |ui| {
            let tab = self.tab();
            let count = tab.list.len();
            let selected = tab.selection.len();
            let selected_size: u64 = if selected > 0 {
                tab.list
                    .iter()
                    .filter(|e| tab.selection.contains(&e.path))
                    .map(|e| e.size)
                    .sum()
            } else {
                0
            };
            let search_active = !tab.filter.trim().is_empty() && tab.recursive;

            ui.horizontal(|ui| {
                let left = if search_active {
                    format!("Найдено: {count}")
                } else {
                    format!("Элементов: {count}")
                };
                ui.label(RichText::new(left).size(11.5).color(p.muted));
                if selected > 0 {
                    ui.label(
                        RichText::new("•")
                            .size(11.5)
                            .color(p.border),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Выбрано: {selected} ({})",
                            crate::fs::format_size(selected_size)
                        ))
                        .size(11.5)
                        .color(p.muted),
                    );
                }
                if let Some(clip) = &self.clipboard {
                    ui.label(RichText::new("•").size(11.5).color(p.border));
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            if clip.cut { "Вырезано:" } else { "Скопировано:" },
                            clip.paths.len()
                        ))
                        .size(11.5)
                        .color(p.accent_text),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tab.search_job.is_some() {
                        ui.spinner();
                        ui.label(RichText::new("Поиск…").size(11.5).color(p.muted));
                    } else if let Some(err) = &tab.error {
                        ui.label(RichText::new(err).size(11.5).color(p.danger));
                    } else {
                        ui.label(
                            RichText::new(if tab.network {
                                "Сеть".to_string()
                            } else if tab.computer {
                                "Этот компьютер".to_string()
                            } else {
                                tab.path.display().to_string()
                            })
                            .size(11.5)
                            .color(p.muted),
                        );
                    }
                });
            });
        });
    }
}
