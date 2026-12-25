use std::path::PathBuf;

use eframe::egui::{self, Ui};
use egui::{CornerRadius, RichText, Stroke};

use crate::app::{Action, App};
use crate::theme::Palette;
use crate::ui::dialogs::shorten;

impl App {
    pub fn open_phone_view(&mut self) {
        if self.dup.open {
            self.close_duplicates_view();
        }
        self.phone.open = true;
        let marker = {
            let tab = self.tab();
            (tab.id, tab.path.clone(), tab.computer, tab.network)
        };
        self.phone.view_marker = Some(marker);
    }

    pub fn close_phone_view(&mut self) {
        self.phone.open = false;
        self.phone.view_marker = None;
    }

    pub fn sync_phone_state(&mut self) {
        if !self.phone.open {
            return;
        }
        let marker = {
            let tab = self.tab();
            (tab.id, tab.path.clone(), tab.computer, tab.network)
        };
        if self.phone.view_marker.as_ref() != Some(&marker) {
            self.close_phone_view();
        }
    }

    fn queue_paths_to_phone(&mut self, paths: Vec<PathBuf>, device_id: Option<String>) {
        match self.phone.queue_files(&paths, device_id.as_deref()) {
            Ok(count) => self.toast(format!("Файлы подготовлены к отправке на телефон: {count}")),
            Err(err) => self.toast_error(err),
        }
    }

    pub fn phone_view(&mut self, ui: &mut Ui, p: &Palette) {
        let ctx = ui.ctx().clone();
        let snapshot = self.phone.snapshot();
        let mut close = false;
        let mut pick_for: Option<String> = None;
        let mut clear_outbox = false;
        let mut open_receive = false;
        let mut copy_link = false;

        ui.horizontal(|ui| {
            ui.label(RichText::new("Обмен с телефоном").size(16.0).strong().color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(RichText::new("Закрыть").size(11.0)).frame(false))
                    .clicked()
                {
                    close = true;
                }
            });
        });
        ui.add_space(6.0);

        if let Some(err) = &self.phone.error {
            ui.label(RichText::new(err).size(12.0).color(p.danger));
        } else {
            let frame = egui::Frame::NONE
                .fill(p.card)
                .stroke(Stroke::new(1.0_f32, p.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(12));
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(tex) = &self.phone.qr {
                        ui.add(egui::Image::new(egui::load::SizedTexture::new(
                            tex.id(),
                            egui::vec2(156.0, 156.0),
                        )));
                        ui.add_space(8.0);
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(format!("Компьютер: {}", self.phone.pc_name))
                                .size(13.0)
                                .strong()
                                .color(p.text),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("1. Подключите телефон к той же сети Wi-Fi.")
                                .size(11.5)
                                .color(p.muted),
                        );
                        ui.label(
                            RichText::new("2. Отсканируйте QR-код в приложении «Проводник» для Android или откройте адрес в браузере телефона:")
                                .size(11.5)
                                .color(p.muted),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&self.phone.base_url)
                                    .size(14.0)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!("код: {}", self.phone.token))
                                    .size(12.0)
                                    .color(p.accent_text),
                            );
                        });
                        ui.add_space(4.0);
                        if ui
                            .button(RichText::new("Скопировать ссылку").size(11.0))
                            .clicked()
                        {
                            copy_link = true;
                        }
                        if self.phone.loopback_only {
                            ui.label(
                                RichText::new(
                                    "Не удалось определить адрес в локальной сети — проверьте Wi-Fi.",
                                )
                                .size(11.0)
                                .color(p.danger),
                            );
                        }
                        ui.label(
                            RichText::new(
                                "Если телефон не подключается, разрешите доступ в брандмауэре Windows для частных сетей.",
                            )
                            .size(10.5)
                            .color(p.muted),
                        );
                    });
                });
            });
        }

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Подключённые устройства").size(14.0).strong().color(p.text));
            let online = snapshot.devices.iter().filter(|device| device.online).count();
            ui.label(RichText::new(format!("· {online}")).size(12.0).color(p.muted));
        });
        if snapshot.devices.is_empty() {
            ui.add_space(4.0);
            ui.label(
                RichText::new("Телефон пока не подключался. Откройте приложение «Проводник» на телефоне и отсканируйте QR-код или введите код.")
                    .size(11.5)
                    .color(p.muted),
            );
        } else {
            ui.add_space(4.0);
            for device in &snapshot.devices {
                let frame = egui::Frame::NONE
                    .fill(p.input)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(8));
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot_rect.center(),
                            4.0,
                            if device.online { p.accent } else { p.muted },
                        );
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&device.name).size(12.5).strong().color(p.text));
                            let status = if device.online {
                                format!(
                                    "в сети · {} · обновлено {} с назад",
                                    device.ip, device.seen_secs
                                )
                            } else {
                                format!(
                                    "не в сети · {} · {} с назад",
                                    device.ip, device.seen_secs
                                )
                            };
                            ui.label(RichText::new(status).size(10.5).color(p.muted));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    device.online,
                                    egui::Button::new(
                                        RichText::new("Отправить файлы…").size(11.0),
                                    ),
                                )
                                .clicked()
                            {
                                pick_for = Some(device.id.clone());
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Папка загрузок с телефона:").size(11.5).color(p.muted));
            ui.label(
                RichText::new(shorten(&self.phone.receive_dir.display().to_string(), 70))
                    .size(11.5)
                    .color(p.text),
            );
            if ui.button(RichText::new("Открыть").size(11.0)).clicked() {
                open_receive = true;
            }
        });
        if snapshot.pending > 0 {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Ожидают скачивания на телефоне: {}",
                        snapshot.pending
                    ))
                    .size(11.5)
                    .color(p.accent_text),
                );
                if ui.button(RichText::new("Очистить").size(11.0)).clicked() {
                    clear_outbox = true;
                }
            });
        }

        if !snapshot.log.is_empty() {
            ui.add_space(10.0);
            ui.label(RichText::new("Последние операции").size(13.0).strong().color(p.text));
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(180.0)
                .show(ui, |ui| {
                    for event in &snapshot.log {
                        let ago = if event.ago_secs < 3 {
                            "только что".to_string()
                        } else {
                            format!("{} с назад", event.ago_secs)
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(ago).size(10.5).color(p.muted));
                            ui.label(
                                RichText::new(&event.text).size(11.5).color(if event.error {
                                    p.danger
                                } else {
                                    p.text
                                }),
                            );
                        });
                    }
                });
        }

        if copy_link {
            ctx.copy_text(self.phone.url.clone());
            self.toast("Ссылка скопирована");
        }
        if open_receive {
            let dir = self.phone.receive_dir.clone();
            let _ = std::fs::create_dir_all(&dir);
            self.apply_action(&ctx, Action::OpenNewTab(dir));
        }
        if clear_outbox {
            self.phone.clear_outbox();
            self.toast("Очередь отправки очищена");
        }
        if let Some(device_id) = pick_for {
            if let Some(paths) = rfd::FileDialog::new()
                .set_directory(&self.phone.receive_dir)
                .pick_files()
            {
                self.queue_paths_to_phone(paths, Some(device_id));
            }
        }
        if close {
            self.close_phone_view();
        }
    }
}
