use std::path::PathBuf;

use eframe::egui::{self, Align2, Context, FontId, Rect, Ui};
use egui::{CornerRadius, Margin, RichText, Sense, Stroke};

use crate::app::App;
use crate::theme::{self, Palette, ThemeMode};
use crate::update;
use crate::ui::close_cross;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    Appearance,
    StartFolder,
    Updates,
}

pub struct SettingsState {
    pub open: bool,
    pub category: SettingsCategory,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            open: false,
            category: SettingsCategory::Appearance,
        }
    }
}

#[derive(Default)]
struct SettingsActions {
    close: bool,
    theme: Option<ThemeMode>,
    accent: Option<usize>,
    pick_start_folder: bool,
    reset_start_folder: bool,
    check_updates: bool,
    show_update: bool,
    open_repo: bool,
}

const CATEGORIES: [(SettingsCategory, &str, &str); 3] = [
    (
        SettingsCategory::Appearance,
        "Тема и акцент",
        "Оформление",
    ),
    (
        SettingsCategory::StartFolder,
        "Начальная папка",
        "При запуске",
    ),
    (
        SettingsCategory::Updates,
        "Обновления",
        "Изменения и GitHub",
    ),
];

impl App {
    pub fn settings_dialog(&mut self, ctx: &Context) {
        if !self.settings.open || self.folder_picker.is_some() {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.update.popup.is_none() {
            self.settings.open = false;
            return;
        }

        let p = theme::palette(self.mode, self.accent);
        let screen = ctx.screen_rect();
        let width = 660.0_f32.min((screen.width() - 40.0).max(460.0));
        let category = self.settings.category;
        let mut next_category: Option<SettingsCategory> = None;
        let mut actions = SettingsActions::default();

        let frame = egui::Frame::window(&ctx.style()).inner_margin(Margin {
            left: 12,
            right: 12,
            top: 8,
            bottom: 12,
        });
        egui::Window::new("Настройки")
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_min_width(width);
                ui.set_max_width(width);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Настройки")
                            .size(14.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(26.0, 22.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter().rect_filled(
                                    rect,
                                    CornerRadius::same(5),
                                    p.hover,
                                );
                            }
                            close_cross(
                                ui,
                                rect,
                                if resp.hovered() { p.text } else { p.muted },
                            );
                            resp.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    true,
                                    "Закрыть",
                                )
                            });
                            let resp = resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Закрыть");
                            if resp.clicked() {
                                actions.close = true;
                            }
                        },
                    );
                });
                ui.separator();
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(182.0);
                        ui.set_min_height(360.0);
                        for (kind, label, hint) in CATEGORIES {
                            if category_button(ui, label, hint, category == kind, &p)
                                .clicked()
                            {
                                next_category = Some(kind);
                            }
                        }
                    });
                    ui.separator();
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        let content_width = (width - 182.0 - 48.0).max(240.0);
                        ui.set_width(content_width);
                        ui.set_min_height(360.0);
                        match category {
                            SettingsCategory::Appearance => {
                                self.settings_appearance(ui, &p, &mut actions)
                            }
                            SettingsCategory::StartFolder => {
                                self.settings_start_folder(ui, &p, &mut actions)
                            }
                            SettingsCategory::Updates => {
                                self.settings_updates(ui, &p, &mut actions)
                            }
                        }
                    });
                });
            });

        if let Some(kind) = next_category {
            self.settings.category = kind;
        }
        if actions.close {
            self.settings.open = false;
            return;
        }
        if let Some(mode) = actions.theme {
            self.set_theme(ctx, mode);
        }
        if let Some(index) = actions.accent {
            self.set_accent(ctx, index);
        }
        if actions.reset_start_folder {
            self.start_folder = None;
            self.persist_settings();
            self.toast("Начальная папка сброшена");
        }
        if actions.pick_start_folder {
            let start = self
                .start_folder
                .clone()
                .filter(|path| path.is_dir())
                .or_else(|| Some(self.tab().path.clone()).filter(|path| path.is_dir()))
                .unwrap_or_else(home_folder);
            self.open_start_folder_picker(start);
        }
        if actions.check_updates {
            self.start_update_check(ctx, true);
        }
        if actions.show_update {
            self.update.popup = self.update.latest.clone();
        }
        if actions.open_repo {
            let _ = opener::open(update::REPO_URL);
        }
    }

    fn settings_appearance(&self, ui: &mut Ui, p: &Palette, actions: &mut SettingsActions) {
        settings_heading(ui, "Тема и акцент", p);
        settings_description(
            ui,
            "Оформление интерфейса Проводника. Выбранные параметры сохраняются.",
            p,
        );
        ui.add_space(14.0);

        ui.label(RichText::new("Тема").size(11.0).color(p.muted));
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (mode, label) in [
                (ThemeMode::Dark, "Тёмная"),
                (ThemeMode::Light, "Светлая"),
            ] {
                let selected = self.mode == mode;
                let response = ui.add(
                    egui::Button::new(
                        RichText::new(label)
                            .size(12.5)
                            .color(if selected { p.accent_text } else { p.text }),
                    )
                    .fill(if selected { p.selection } else { p.card })
                    .stroke(Stroke::new(
                        1.0_f32,
                        if selected { p.accent } else { p.border },
                    ))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(egui::vec2(136.0, 34.0)),
                );
                if response.clicked() && !selected {
                    actions.theme = Some(mode);
                }
            }
        });

        ui.add_space(18.0);
        ui.label(RichText::new("Акцент").size(11.0).color(p.muted));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for (index, (name, color)) in theme::ACCENTS.iter().enumerate() {
                let response = theme::paint_swatch(ui, *color, self.accent_index == index);
                if response.on_hover_text(*name).clicked() {
                    actions.accent = Some(index);
                }
            }
        });
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!(
                "Выбранный акцент: {}",
                theme::ACCENTS[self.accent_index].0
            ))
            .size(10.5)
            .color(p.muted),
        );
    }

    fn settings_start_folder(&self, ui: &mut Ui, p: &Palette, actions: &mut SettingsActions) {
        settings_heading(ui, "Начальная папка", p);
        settings_description(
            ui,
            "Папка, которая будет открываться при запуске Проводника.",
            p,
        );
        ui.add_space(14.0);

        let folder = self.start_folder.as_ref();
        let folder_ok = folder.map_or(true, |path| path.is_dir());
        let folder_text = match folder {
            Some(path) => path.display().to_string(),
            None => "По умолчанию — открывается «Этот компьютер»".to_string(),
        };
        ui.label(
            RichText::new("Текущая начальная папка")
                .size(11.0)
                .color(p.muted),
        );
        ui.add_space(4.0);
        egui::Frame::NONE
            .fill(p.panel)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let shown = crate::ui::dialogs::shorten(&folder_text, 68);
                ui.add(
                    egui::Label::new(RichText::new(shown).size(12.0).color(p.text))
                        .truncate(),
                )
                .on_hover_text(&folder_text);
                if !folder_ok {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Папка не найдена — при запуске откроется «Этот компьютер».",
                            )
                            .size(10.5)
                            .color(p.danger),
                        )
                        .wrap(),
                    );
                }
            });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Выбрать папку…")
                            .size(12.0)
                            .color(p.on_accent),
                    )
                    .fill(p.accent)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6))
                    .min_size(egui::vec2(144.0, 30.0)),
                )
                .clicked()
            {
                actions.pick_start_folder = true;
            }
            if ui
                .add_enabled(
                    folder.is_some(),
                    egui::Button::new(RichText::new("По умолчанию").size(12.0))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(egui::vec2(120.0, 30.0)),
                )
                .on_hover_text("Открывать при запуске «Этот компьютер»")
                .clicked()
            {
                actions.reset_start_folder = true;
            }
        });
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(
                RichText::new("Изменение вступит в силу при следующем запуске Проводника.")
                    .size(10.5)
                    .color(p.muted),
            )
            .wrap(),
        );
    }

    fn settings_updates(&self, ui: &mut Ui, p: &Palette, actions: &mut SettingsActions) {
        settings_heading(ui, "Обновления", p);
        settings_description(
            ui,
            "Проверка новых версий, список изменений и ссылка на репозиторий.",
            p,
        );
        ui.add_space(12.0);

        let latest = self.update.latest.clone();
        let downloading = self.update.downloading.clone();
        let error = self.update.error.clone();
        let newer = latest
            .as_ref()
            .is_some_and(|info| update::is_newer(update::CURRENT_VERSION, &info.version));

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Установлена версия {}",
                    update::CURRENT_VERSION
                ))
                .size(12.0)
                .color(p.text),
            );
            if ui
                .add_enabled(
                    !self.update.checking,
                    egui::Button::new(
                        RichText::new(if self.update.checking {
                            "Проверка обновлений…"
                        } else {
                            "Проверить обновления"
                        })
                        .size(11.5),
                    )
                    .corner_radius(CornerRadius::same(6))
                    .min_size(egui::vec2(0.0, 28.0)),
                )
                .clicked()
            {
                actions.check_updates = true;
            }
        });

        if let Some(version) = &downloading {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(format!("Загрузка установщика {version}…"))
                        .size(11.0)
                        .color(p.accent_text),
                );
            });
        } else if let Some(info) = &latest {
            if newer {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Доступно обновление {}", info.version))
                            .size(12.0)
                            .strong()
                            .color(p.accent_text),
                    )
                    .wrap(),
                );
                let summary = update::brief_summary(&info.notes, 3, 420);
                if !summary.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(summary)
                                .size(10.5)
                                .color(p.text),
                        )
                        .wrap(),
                    );
                }
                if ui
                    .button(RichText::new("Подробнее и установка").size(11.5))
                    .clicked()
                {
                    actions.show_update = true;
                }
            } else {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Установлена последняя версия")
                        .size(11.0)
                        .color(p.muted),
                );
            }
        }
        if let Some(err) = &error {
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(RichText::new(err).size(10.5).color(p.danger)).wrap(),
            );
        }

        ui.add_space(12.0);
        let (changes_version, changes_text) = match &latest {
            Some(info) if newer && !info.notes.trim().is_empty() => (
                info.version.clone(),
                update::clean_notes(&info.notes),
            ),
            Some(info)
                if info.version.trim_start_matches(['v', 'V']) == update::CURRENT_VERSION
                    && !info.notes.trim().is_empty() =>
            {
                (
                    update::CURRENT_VERSION.to_string(),
                    update::clean_notes(&info.notes),
                )
            }
            _ => (
                update::CURRENT_VERSION.to_string(),
                update::clean_notes(update::CURRENT_CHANGES),
            ),
        };
        ui.label(
            RichText::new(format!("Что нового в {changes_version}"))
                .size(11.5)
                .strong()
                .color(p.text),
        );
        ui.add_space(4.0);
        egui::Frame::NONE
            .fill(p.panel)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .max_height(138.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(changes_text).size(10.8).color(p.text),
                            )
                            .wrap(),
                        );
                    });
            });

        ui.add_space(10.0);
        ui.label(RichText::new("Репозиторий").size(11.0).color(p.muted));
        let repo = ui
            .add(
                egui::Label::new(
                    RichText::new(update::REPO_URL)
                        .size(11.0)
                        .color(p.accent_text)
                        .underline(),
                )
                .sense(Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Открыть репозиторий в браузере");
        if repo.clicked() {
            actions.open_repo = true;
        }
    }
}

fn settings_heading(ui: &mut Ui, text: &str, p: &Palette) {
    ui.label(RichText::new(text).size(15.0).strong().color(p.text));
    ui.add_space(2.0);
}

fn settings_description(ui: &mut Ui, text: &str, p: &Palette) {
    ui.add(
        egui::Label::new(RichText::new(text).size(11.0).color(p.muted)).wrap(),
    );
}

fn category_button(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    selected: bool,
    p: &Palette,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 46.0), Sense::click());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    if selected {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), p.selection);
        ui.painter().rect_filled(
            Rect::from_min_size(
                rect.min + egui::vec2(0.0, 9.0),
                egui::vec2(3.0, rect.height() - 18.0),
            ),
            CornerRadius::same(2),
            p.accent,
        );
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), p.hover);
    }
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.top() + 16.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        if selected { p.accent_text } else { p.text },
    );
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.top() + 32.0),
        Align2::LEFT_CENTER,
        hint,
        FontId::proportional(10.0),
        p.muted,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn home_folder() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .unwrap_or_else(|| PathBuf::from("C:\\"))
}
