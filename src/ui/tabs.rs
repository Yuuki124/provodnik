use eframe::egui::{self, Context};
use egui::{Align2, CornerRadius, FontId, Rect, Sense, Stroke};

use crate::app::App;
use crate::theme;
use crate::ui::close_cross;

impl App {
    pub fn tabs_bar(&mut self, ctx: &Context) {
        let p = theme::palette(self.mode, self.accent);
        self.tab_rects.clear();
        let frame = egui::Frame::NONE
            .fill(p.bg)
            .inner_margin(egui::Margin {
                left: 8,
                right: 8,
                top: 5,
                bottom: 0,
            });
        let mut drag_started = None;
        let mut close: Option<usize> = None;

        egui::TopBottomPanel::top("mt-tabs")
            .exact_height(41.0)
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    egui::ScrollArea::horizontal()
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        )
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for i in 0..self.tabs.len() {
                                    let title = self.tabs[i].title();
                                    let tab_id = self.tabs[i].id;
                                    let full_path = self.tabs[i].path.display().to_string();
                                    let active = i == self.active;
                                    let width = (title.chars().count() as f32 * 8.2 + 58.0)
                                        .clamp(124.0, 238.0);
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(width, 31.0),
                                        Sense::click_and_drag(),
                                    );
                                    let hovered = resp.hovered();
                                    let painter = ui.painter();
                                    if active {
                                        painter.rect_filled(
                                            rect,
                                            CornerRadius {
                                                nw: 8,
                                                ne: 8,
                                                sw: 0,
                                                se: 0,
                                            },
                                            p.card,
                                        );
                                    } else if hovered {
                                        painter.rect_filled(rect, CornerRadius::same(7), p.hover);
                                    }

                                    let close_rect = Rect::from_center_size(
                                        egui::pos2(rect.right() - 15.0, rect.center().y),
                                        egui::vec2(22.0, 22.0),
                                    );
                                    let text_rect = Rect::from_min_max(
                                        rect.min + egui::vec2(11.0, 0.0),
                                        egui::pos2(close_rect.left() - 3.0, rect.max.y),
                                    );
                                    painter.with_clip_rect(text_rect).text(
                                        text_rect.left_center(),
                                        Align2::LEFT_CENTER,
                                        &title,
                                        FontId::proportional(13.0),
                                        if active { p.text } else { p.muted },
                                    );
                                    if active || hovered {
                                        close_cross(
                                            ui,
                                            close_rect,
                                            if hovered { p.text } else { p.muted },
                                        );
                                    }
                                    let close_resp = ui.interact(
                                        close_rect,
                                        egui::Id::new(("mt-tab-close", tab_id)),
                                        Sense::click(),
                                    );
                                    if close_resp.clicked() {
                                        close = Some(i);
                                    }
                                    let clicked = resp.clicked();
                                    let dragged = resp.drag_started();
                                    let middle = resp.middle_clicked();
                                    let _ = resp.on_hover_text(full_path);
                                    if clicked {
                                        self.active = i;
                                        self.preview.key = None;
                                    }
                                    if middle {
                                        close = Some(i);
                                    }
                                    if dragged {
                                        drag_started = Some(tab_id);
                                    }
                                    self.tab_rects.push((tab_id, rect));
                                }
                            });
                        });

                    let (plus_rect, plus_resp) =
                        ui.allocate_exact_size(egui::vec2(30.0, 31.0), Sense::click());
                    if plus_resp.hovered() {
                        ui.painter()
                            .rect_filled(plus_rect, CornerRadius::same(6), p.hover);
                    }
                    let c = plus_rect.center();
                    ui.painter().line_segment(
                        [egui::pos2(c.x - 5.0, c.y), egui::pos2(c.x + 5.0, c.y)],
                        Stroke::new(1.5_f32, p.text),
                    );
                    ui.painter().line_segment(
                        [egui::pos2(c.x, c.y - 5.0), egui::pos2(c.x, c.y + 5.0)],
                        Stroke::new(1.5_f32, p.text),
                    );
                    if plus_resp
                        .on_hover_text("Новая вкладка (Ctrl+T)")
                        .clicked()
                    {
                        let path = self.tab().path.clone();
                        self.add_tab(path);
                    }
                });
                let bottom = ui.max_rect().bottom();
                ui.painter().line_segment(
                    [
                        egui::pos2(ui.max_rect().left(), bottom),
                        egui::pos2(ui.max_rect().right(), bottom),
                    ],
                    Stroke::new(1.0_f32, p.border),
                );
            });

        if let Some(index) = close {
            self.close_tab(index);
        }
        if let Some(id) = drag_started {
            self.drag_tab = Some(id);
        }
        if let Some(id) = self.drag_tab {
            if ctx.input(|i| i.pointer.any_released()) {
                if let Some(pos) = ctx.pointer_latest_pos() {
                    let source = self.tab_rects.iter().position(|(tab_id, _)| *tab_id == id);
                    let target = self
                        .tab_rects
                        .iter()
                        .enumerate()
                        .min_by(|(_, a), (_, b)| {
                            let da = (a.1.center().x - pos.x).abs();
                            let db = (b.1.center().x - pos.x).abs();
                            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                        })
                        .map(|(index, _)| index);
                    if let (Some(source), Some(target)) = (source, target) {
                        if source != target {
                            let tab = self.tabs.remove(source);
                            self.tabs.insert(target, tab);
                            self.active = target;
                        }
                    }
                }
                self.drag_tab = None;
            }
        }
    }
}
