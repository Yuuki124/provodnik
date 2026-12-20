use std::time::Instant;

use eframe::egui::{self, Align2, Context};
use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::app::App;
use crate::theme;

impl App {
    pub fn toast_ui(&mut self, ctx: &Context) {
        let Some(toast) = &self.toast else {
            return;
        };
        if Instant::now() >= toast.until {
            return;
        }
        let p = theme::palette(self.mode, self.accent);
        let color = if toast.error { p.danger } else { p.text };
        let accent = if toast.error { p.danger } else { p.accent };
        egui::Area::new(egui::Id::new("mt-toast"))
            .anchor(Align2::RIGHT_BOTTOM, [-18.0, -46.0])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(14, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.painter().circle_filled(
                                ui.cursor().left_center() + egui::vec2(3.0, 0.0),
                                3.0,
                                accent,
                            );
                            ui.add_space(10.0);
                            ui.label(RichText::new(&toast.text).size(12.0).color(color));
                        });
                    });
            });
    }
}
