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
            Ok(count) => self.toast(format!(
                "Файлы добавлены в очередь отправки: {count}. Они отправятся, когда устройство будет на связи"
            )),
            Err(err) => self.toast_error(err),
        }
    }

    pub fn phone_view(&mut self, ui: &mut Ui, p: &Palette) {
        let ctx = ui.ctx().clone();
        self.phone.refresh_qr(&ctx);
        let snapshot = self.phone.snapshot();
        let mut close = false;
        let mut pick_for: Option<String> = None;
        let mut pick_any = false;
        let mut remove_item: Option<u64> = None;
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
                            RichText::new(
                                "1. Компьютер и телефон могут находиться в любых сетях — достаточно интернета.",
                            )
                            .size(11.5)
                            .color(p.muted),
                        );
                        ui.label(
                            RichText::new(
                                "2. Отсканируйте QR-код в приложении «Проводник» для Android или введите адрес, логин и пароль вручную:",
                            )
                            .size(11.5)
                            .color(p.muted),
                        );
                        ui.add_space(4.0);
                        let shown_url = snapshot
                            .public_url
                            .as_deref()
                            .unwrap_or(&snapshot.local_url);
                        ui.label(
                            RichText::new(format!("Адрес: {shown_url}"))
                                .size(12.5)
                                .strong()
                                .color(p.text),
                        );
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Логин: {}", snapshot.login))
                                    .size(12.0)
                                    .color(p.accent_text),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("Пароль: {}", snapshot.password))
                                    .size(12.0)
                                    .color(p.accent_text),
                            );
                        });
                        ui.label(
                            RichText::new(format!("Отпечаток сертификата: {}", snapshot.fingerprint))
                                .size(10.0)
                                .color(p.muted),
                        );
                        if snapshot.public_url.is_some() && !snapshot.local_url.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "В локальной сети: {}",
                                    snapshot.local_url
                                ))
                                .size(10.5)
                                .color(p.muted),
                            );
                        }
                        if snapshot.upnp_ok {
                            ui.label(
                                RichText::new("Порт для подключения через интернет открыт автоматически (UPnP).")
                                    .size(10.5)
                                    .color(p.accent_text),
                            );
                        } else if let Some(err) = &snapshot.upnp_error {
                            ui.label(
                                RichText::new(err)
                                    .size(10.5)
                                    .color(p.danger),
                            );
                        } else {
                            ui.label(
                                RichText::new("Определяется внешний адрес и проброс порта…")
                                    .size(10.5)
                                    .color(p.muted),
                            );
                        }
                        ui.add_space(4.0);
                        if ui
                            .button(RichText::new("Скопировать ссылку-приглашение").size(11.0))
                            .clicked()
                        {
                            copy_link = true;
                        }
                        ui.label(
                            RichText::new(
                                "Соединение защищено TLS с проверкой отпечатка сертификата; без логина и пароля телефона доступ закрыт. При подключении через интернет разрешите Проводнику входящие подключения в брандмауэре Windows.",
                            )
                            .size(10.0)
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
                RichText::new("Телефон пока не подключался. Откройте приложение «Проводник» на телефоне и отсканируйте QR-код или введите адрес, логин и пароль.")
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
                                .button(RichText::new("Отправить файлы…").size(11.0))
                                .on_hover_text(
                                    "Файлы встанут в очередь и отправятся, когда устройство появится в сети",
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
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Очередь отправки на телефон")
                    .size(14.0)
                    .strong()
                    .color(p.text),
            );
            ui.label(
                RichText::new(format!("· {}", snapshot.pending))
                    .size(12.0)
                    .color(p.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(RichText::new("Выбрать файлы…").size(11.0))
                    .on_hover_text(
                        "Можно добавлять файлы без подключённого телефона — они отправятся при подключении",
                    )
                    .clicked()
                {
                    pick_any = true;
                }
            });
        });
        if snapshot.queued.is_empty() {
            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    "Очередь пуста. Файлы можно добавить сейчас, даже если телефон не в сети: они сохранятся и отправятся при подключении.",
                )
                .size(11.0)
                .color(p.muted),
            );
        } else {
            ui.add_space(4.0);
            for item in &snapshot.queued {
                let frame = egui::Frame::NONE
                    .fill(p.input)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(7));
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&item.name).size(12.0).strong().color(p.text),
                            );
                            let target = if item.target_online {
                                format!(
                                    "{} · {} · устройство в сети",
                                    crate::fs::format_size(item.size),
                                    item.target
                                )
                            } else {
                                format!(
                                    "{} · {} · ждёт подключения",
                                    crate::fs::format_size(item.size),
                                    item.target
                                )
                            };
                            ui.label(RichText::new(target).size(10.5).color(p.muted));
                        });
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .button(RichText::new("Убрать").size(10.5))
                                    .clicked()
                                {
                                    remove_item = Some(item.id);
                                }
                            },
                        );
                    });
                });
                ui.add_space(3.0);
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(
                        "Файлы из очереди отдаются автоматически, когда устройство подключается и запрашивает входящие.",
                    )
                    .size(10.5)
                    .color(p.muted),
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
            ctx.copy_text(self.phone.link_url());
            self.toast("Ссылка скопирована");
        }
        if open_receive {
            let dir = self.phone.receive_dir.clone();
            let _ = std::fs::create_dir_all(&dir);
            self.apply_action(&ctx, Action::OpenNewTab(dir));
        }
        if let Some(id) = remove_item {
            if self.phone.remove_outbox_item(id) {
                self.toast("Файл убран из очереди");
            }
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
        if pick_any {
            if let Some(paths) = rfd::FileDialog::new()
                .set_directory(&self.phone.receive_dir)
                .pick_files()
            {
                self.queue_paths_to_phone(paths, None);
            }
        }
        if close {
            self.close_phone_view();
        }
    }
}
