use eframe::egui::{self, Context};
use egui::{pos2, vec2, Align2, CornerRadius, FontId, Rect, Sense, Stroke, ViewportCommand};

use crate::app::App;
use crate::model::FileKind;
use crate::theme;
use crate::ui::{close_cross, icons};

const BAR_HEIGHT: f32 = 40.0;
const BRAND_WIDTH: f32 = 112.0;
const PLUS_WIDTH: f32 = 30.0;
const CAPTION_WIDTH: f32 = 46.0;
const MIN_DRAG_WIDTH: f32 = 44.0;
const CLOSE_HOVER: egui::Color32 = egui::Color32::from_rgb(0xc4, 0x2b, 0x1c);

#[derive(Clone, Copy, PartialEq, Eq)]
enum CaptionKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn caption_button(
    ui: &egui::Ui,
    rect: Rect,
    id: &'static str,
    kind: CaptionKind,
    p: &theme::Palette,
) -> egui::Response {
    let resp = ui.interact(rect, egui::Id::new(id), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let fill = if kind == CaptionKind::Close && (hovered || pressed) {
        CLOSE_HOVER
    } else if pressed {
        p.active
    } else if hovered {
        p.hover
    } else {
        p.bg
    };
    if hovered || pressed {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
    }
    let color = if kind == CaptionKind::Close && (hovered || pressed) {
        egui::Color32::WHITE
    } else {
        p.text
    };
    let c = rect.center();
    let stroke = Stroke::new(1.1_f32, color);
    let painter = ui.painter();
    match kind {
        CaptionKind::Minimize => {
            painter.line_segment(
                [pos2(c.x - 5.0, c.y), pos2(c.x + 5.0, c.y)],
                stroke,
            );
        }
        CaptionKind::Maximize => {
            let r = Rect::from_center_size(c, vec2(10.0, 10.0));
            painter.rect_stroke(r, CornerRadius::ZERO, stroke, egui::StrokeKind::Inside);
        }
        CaptionKind::Restore => {
            let back = Rect::from_min_max(pos2(c.x - 3.0, c.y - 5.0), pos2(c.x + 5.0, c.y + 3.0));
            let front =
                Rect::from_min_max(pos2(c.x - 5.0, c.y - 3.0), pos2(c.x + 3.0, c.y + 5.0));
            painter.rect_stroke(back, CornerRadius::ZERO, stroke, egui::StrokeKind::Inside);
            painter.rect_filled(front, CornerRadius::ZERO, fill);
            painter.rect_stroke(front, CornerRadius::ZERO, stroke, egui::StrokeKind::Inside);
        }
        CaptionKind::Close => {
            let d = 5.0;
            painter.line_segment(
                [pos2(c.x - d, c.y - d), pos2(c.x + d, c.y + d)],
                stroke,
            );
            painter.line_segment(
                [pos2(c.x - d, c.y + d), pos2(c.x + d, c.y - d)],
                stroke,
            );
        }
    }
    resp
}

impl App {
    pub fn tabs_bar(&mut self, ctx: &Context) {
        let p = theme::palette(self.mode, self.accent);
        self.tab_rects.clear();
        let mut drag_started = None;
        let mut close: Option<usize> = None;
        let mut open_new_tab = false;
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let tab_widths: Vec<f32> = self
            .tabs
            .iter()
            .map(|tab| {
                let title = tab.title();
                (title.chars().count() as f32 * 8.2 + 58.0).clamp(124.0, 238.0)
            })
            .collect();
        let total_tabs_w = tab_widths.iter().sum::<f32>()
            + 2.0 * self.tabs.len().saturating_sub(1) as f32;

        let frame = egui::Frame::NONE.fill(p.bg);

        egui::TopBottomPanel::top("mt-tabs")
            .exact_height(BAR_HEIGHT)
            .frame(frame)
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                let captions_left = bar.right() - CAPTION_WIDTH * 3.0;
                let brand_rect = Rect::from_min_size(
                    pos2(bar.left(), bar.top()),
                    vec2(BRAND_WIDTH, bar.height()),
                );

                let icon_rect = Rect::from_center_size(
                    pos2(brand_rect.left() + 20.0, brand_rect.center().y),
                    vec2(16.0, 16.0),
                );
                icons::entry_icon(ui.painter(), icon_rect, FileKind::Folder, &p);
                ui.painter().text(
                    pos2(icon_rect.right() + 7.0, brand_rect.center().y),
                    Align2::LEFT_CENTER,
                    "Проводник",
                    FontId::proportional(13.0),
                    p.text,
                );
                ui.painter().line_segment(
                    [
                        pos2(brand_rect.right() - 2.0, brand_rect.center().y - 9.0),
                        pos2(brand_rect.right() - 2.0, brand_rect.center().y + 9.0),
                    ],
                    Stroke::new(1.0_f32, p.border),
                );
                let brand_resp = ui.interact(
                    brand_rect,
                    egui::Id::new("mt-title-brand"),
                    Sense::click_and_drag(),
                );
                if brand_resp.drag_started() {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                if brand_resp.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                }

                let content_left = brand_rect.right() + 2.0;
                let available_tabs_w =
                    (captions_left - content_left - PLUS_WIDTH - MIN_DRAG_WIDTH - 2.0).max(60.0);
                let tabs_view_w = (total_tabs_w + 2.0).min(available_tabs_w);
                let tabs_rect = Rect::from_min_size(
                    pos2(content_left, bar.top() + 4.5),
                    vec2(tabs_view_w, bar.height() - 4.5),
                );

                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(tabs_rect)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        egui::ScrollArea::horizontal()
                            .scroll_bar_visibility(
                                egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                            )
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    for i in 0..self.tabs.len() {
                                        let title = self.tabs[i].title();
                                        let tab_id = self.tabs[i].id;
                                        let full_path = self.tabs[i].path.display().to_string();
                                        let active = i == self.active;
                                        let width = tab_widths[i];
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
                                            painter.rect_filled(
                                                rect,
                                                CornerRadius::same(7),
                                                p.hover,
                                            );
                                        }

                                        let close_rect = Rect::from_center_size(
                                            pos2(rect.right() - 15.0, rect.center().y),
                                            egui::vec2(22.0, 22.0),
                                        );
                                        let text_rect = Rect::from_min_max(
                                            rect.min + egui::vec2(11.0, 0.0),
                                            pos2(close_rect.left() - 3.0, rect.max.y),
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
                    },
                );

                let plus_rect = Rect::from_min_size(
                    pos2(tabs_rect.right() + 2.0, bar.top() + 4.5),
                    vec2(PLUS_WIDTH, 31.0),
                );
                let plus_resp = ui.interact(
                    plus_rect,
                    egui::Id::new("mt-new-tab"),
                    Sense::click(),
                );
                if plus_resp.hovered() {
                    ui.painter()
                        .rect_filled(plus_rect, CornerRadius::same(6), p.hover);
                }
                let c = plus_rect.center();
                ui.painter().line_segment(
                    [pos2(c.x - 5.0, c.y), pos2(c.x + 5.0, c.y)],
                    Stroke::new(1.5_f32, p.text),
                );
                ui.painter().line_segment(
                    [pos2(c.x, c.y - 5.0), pos2(c.x, c.y + 5.0)],
                    Stroke::new(1.5_f32, p.text),
                );
                if plus_resp
                    .on_hover_text("Новая вкладка (Ctrl+T)")
                    .clicked()
                {
                    open_new_tab = true;
                }

                let drag_rect = Rect::from_min_max(
                    pos2((plus_rect.right() + 2.0).min(captions_left), bar.top()),
                    pos2(captions_left, bar.bottom()),
                );
                if drag_rect.width() > 1.0 {
                    let drag_resp = ui.interact(
                        drag_rect,
                        egui::Id::new("mt-title-drag"),
                        Sense::click_and_drag(),
                    );
                    if drag_resp.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    if drag_resp.double_clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                    }
                }

                let min_rect = Rect::from_min_size(
                    pos2(captions_left, bar.top()),
                    vec2(CAPTION_WIDTH, bar.height()),
                );
                let max_rect = min_rect.translate(vec2(CAPTION_WIDTH, 0.0));
                let close_btn_rect = max_rect.translate(vec2(CAPTION_WIDTH, 0.0));

                let min_resp =
                    caption_button(ui, min_rect, "mt-caption-min", CaptionKind::Minimize, &p);
                if min_resp.on_hover_text("Свернуть").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }

                let (max_kind, max_tip) = if is_maximized {
                    (CaptionKind::Restore, "Восстановить")
                } else {
                    (CaptionKind::Maximize, "Развернуть")
                };
                let max_resp =
                    caption_button(ui, max_rect, "mt-caption-max", max_kind, &p);
                if max_resp.on_hover_text(max_tip).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized));
                }

                let close_resp =
                    caption_button(ui, close_btn_rect, "mt-caption-close", CaptionKind::Close, &p);
                if close_resp.on_hover_text("Закрыть").clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }

                let bottom = bar.bottom();
                ui.painter().line_segment(
                    [pos2(bar.left(), bottom), pos2(bar.right(), bottom)],
                    Stroke::new(1.0_f32, p.border),
                );
            });

        if let Some(index) = close {
            self.close_tab(index);
        }
        if open_new_tab {
            let path = self.tab().path.clone();
            self.add_tab(path);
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
