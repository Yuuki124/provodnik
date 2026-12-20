use std::io::Read;
use std::path::Path;

use eframe::egui::{self, Context, Ui};
use egui::{CornerRadius, RichText, Stroke};

use crate::app::{Action, App, PreviewData, PreviewKey};
use crate::fs;
use crate::model::{DriveInfo, FileKind};
use crate::theme::{self, Palette};
use crate::ui::icons;

impl App {
    pub fn preview_panel(&mut self, ctx: &Context) {
        if !self.show_preview {
            return;
        }
        let p = theme::palette(self.mode, self.accent);
        let frame = egui::Frame::NONE
            .fill(p.panel)
            .inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 12,
                bottom: 12,
            })
            .stroke(Stroke::new(1.0_f32, p.border));
        let mut close = false;
        let mut action: Option<Action> = None;
        let computer_view = self.tab().computer;

        egui::SidePanel::right("mt-preview")
            .resizable(true)
            .default_width(312.0)
            .width_range(230.0..=540.0)
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Просмотр")
                            .size(12.0)
                            .strong()
                            .color(p.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let resp = ui.add(
                            egui::Button::new(RichText::new("×").size(15.0)).frame(false),
                        );
                        if resp.clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(8.0);

                let selected = self.tab().selected_entry().map(|e| e.path.clone());
                let count = self.tab().selection.len();
                match selected {
                    Some(path) => {
                        if let Some(drive) = self.drive_for_path(&path).cloned() {
                            self.preview.key = None;
                            action = self.drive_preview_body(ui, &drive, &p);
                        } else {
                            self.ensure_preview(ctx, &path);
                            action = self.preview_body(ui, &path, &p);
                        }
                    }
                    None if count > 1 => {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(format!("Выбрано объектов: {count}"))
                                    .size(13.0)
                                    .color(p.muted),
                            );
                        });
                    }
                    None => {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(if computer_view {
                                    "Выберите диск или устройство, чтобы увидеть сведения"
                                } else {
                                    "Выберите файл, чтобы увидеть превью"
                                })
                                .size(12.0)
                                .color(p.muted),
                            );
                        });
                    }
                }
            });

        if close {
            self.show_preview = false;
        }
        if let Some(action) = action {
            self.apply_action(ctx, action);
        }
    }

    fn drive_preview_body(
        &mut self,
        ui: &mut Ui,
        drive: &DriveInfo,
        p: &Palette,
    ) -> Option<Action> {
        let mut action = None;
        ui.add_space(16.0);
        ui.vertical_centered(|ui| {
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(72.0, 72.0), egui::Sense::hover());
            icons::drive_icon(ui.painter(), rect, drive.kind, drive.available, p);
        });
        ui.add_space(8.0);
        ui.label(
            RichText::new(drive.display_name())
                .size(13.0)
                .strong()
                .color(p.text),
        );
        ui.add_space(2.0);
        let subtitle = if drive.file_system.is_empty() {
            drive.kind.label().to_string()
        } else {
            format!("{} · {}", drive.kind.label(), drive.file_system)
        };
        ui.label(RichText::new(subtitle).size(11.0).color(p.muted));
        if let Some(unc) = &drive.unc {
            ui.label(RichText::new(unc).size(10.5).color(p.muted));
        }
        if !drive.available {
            ui.label(RichText::new("Недоступен").size(11.5).color(p.danger));
        } else if !drive.ready {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Чтение…").size(10.5).color(p.muted));
            });
        }
        ui.add_space(10.0);
        if drive.total > 0 {
            let usage = drive.usage().clamp(0.0, 1.0);
            let (bar, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 7.0),
                egui::Sense::hover(),
            );
            ui.painter()
                .rect_filled(bar, CornerRadius::same(3), p.bg);
            if usage > 0.001 {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        bar.min,
                        egui::vec2(bar.width() * usage, bar.height()),
                    ),
                    CornerRadius::same(3),
                    if usage > 0.9 { p.danger } else { p.accent },
                );
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Свободно {} из {}",
                    fs::format_size(drive.free),
                    fs::format_size(drive.total)
                ))
                .size(10.5)
                .color(p.muted),
            );
            ui.label(
                RichText::new(format!("Занято {}", fs::format_size(drive.used())))
                    .size(10.5)
                    .color(p.muted),
            );
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(drive.path.display().to_string())
                .size(10.5)
                .color(p.muted),
        );
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        if ui
            .add(
                egui::Button::new(RichText::new("Открыть").size(12.0))
                    .fill(p.accent)
                    .corner_radius(CornerRadius::same(6))
                    .min_size(egui::vec2(ui.available_width(), 30.0)),
            )
            .clicked()
        {
            action = Some(Action::Open(drive.path.clone()));
        }
        action
    }

    fn ensure_preview(&mut self, ctx: &Context, path: &Path) {
        let md = std::fs::metadata(path).ok();
        let modified = md.as_ref().and_then(|m| m.modified().ok());
        let len = md.as_ref().map(|m| m.len()).unwrap_or(0);
        let same = self.preview.key.as_ref().is_some_and(|key| {
            key.path == path && key.modified == modified && key.len == len
        });
        if same {
            return;
        }
        self.preview.key = Some(PreviewKey {
            path: path.to_path_buf(),
            modified,
            len,
        });
        self.preview.data = load_preview(ctx, path, md.as_ref());
    }

    fn preview_body(&mut self, ui: &mut Ui, path: &Path, p: &Palette) -> Option<Action> {
        let meta = std::fs::metadata(path).ok();
        let is_dir = meta
            .as_ref()
            .map(|m| m.is_dir())
            .unwrap_or_else(|| path.is_dir());
        let mut action: Option<Action> = None;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        let kind = if is_dir {
            FileKind::Folder
        } else {
            FileKind::from_ext(
                &path
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .unwrap_or_default(),
            )
        };
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified = meta.as_ref().and_then(|m| m.modified().ok());

        match &self.preview.data {
            PreviewData::Image(texture, dimensions) => {
                let avail = ui.available_size();
                let w = dimensions[0] as f32;
                let h = dimensions[1] as f32;
                let max_h = (avail.y - 130.0).max(100.0);
                let scale = (avail.x / w).min(max_h / h).min(1.5);
                let image = egui::Image::new(egui::load::SizedTexture::new(
                    texture.id(),
                    egui::vec2(w * scale, h * scale),
                ))
                .sense(egui::Sense::click());
                let resp = ui.add(image);
                if resp.clicked() {
                    action = Some(Action::Open(path.to_path_buf()));
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("{} × {}", dimensions[0], dimensions[1]))
                        .size(11.0)
                        .color(p.muted),
                );
            }
            PreviewData::Table(sheet, rows) => {
                table_preview(ui, sheet, rows, p);
            }
            PreviewData::Document(title, text) => {
                ui.label(RichText::new(title).size(10.5).color(p.muted));
                ui.add_space(3.0);
                let max_h = (ui.available_height() - 130.0).max(120.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(max_h)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(text).size(12.0).color(p.text),
                            )
                            .selectable(true),
                        );
                    });
            }
            PreviewData::Text(text, truncated) => {
                let max_h = (ui.available_height() - 118.0).max(100.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(max_h)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(text)
                                    .monospace()
                                    .size(11.5)
                                    .color(p.text),
                            )
                            .selectable(true),
                        );
                    });
                if *truncated {
                    ui.label(
                        RichText::new("Показаны первые 64 КБ")
                            .size(10.5)
                            .color(p.muted),
                    );
                }
            }
            PreviewData::Meta | PreviewData::Empty => {
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(72.0, 72.0), egui::Sense::hover());
                    icons::entry_icon(ui.painter(), rect, kind, p);
                });
                ui.add_space(8.0);
                ui.label(RichText::new(&name).size(13.0).strong().color(p.text));
                ui.add_space(2.0);
                ui.label(
                    RichText::new(if is_dir {
                        "Папка с файлами".to_string()
                    } else {
                        FileKind::from_ext(
                            &path
                                .extension()
                                .map(|e| e.to_string_lossy().to_lowercase())
                                .unwrap_or_default(),
                        )
                        .label()
                        .to_string()
                    })
                    .size(11.0)
                    .color(p.muted),
                );
                ui.add_space(10.0);
                if !is_dir {
                    ui.label(
                        RichText::new(format!("Размер: {}", fs::format_size(size)))
                            .size(11.5)
                            .color(p.muted),
                    );
                } else {
                    let items = std::fs::read_dir(path).map(|it| it.count()).unwrap_or(0);
                    ui.label(
                        RichText::new(format!("Элементов: {items}"))
                            .size(11.5)
                            .color(p.muted),
                    );
                }
                ui.label(
                    RichText::new(format!("Изменён: {}", fs::format_time(modified)))
                        .size(11.5)
                        .color(p.muted),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(path.display().to_string())
                        .size(10.5)
                        .color(p.muted),
                );
            }
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);
        if ui
            .add(
                egui::Button::new(RichText::new(if is_dir {
                    "Открыть папку"
                } else {
                    "Открыть"
                })
                .size(12.0))
                .fill(p.accent)
                .corner_radius(CornerRadius::same(6))
                .min_size(egui::vec2(ui.available_width(), 30.0)),
            )
            .clicked()
        {
            action = Some(Action::Open(path.to_path_buf()));
        }
        ui.add_space(4.0);
        if is_dir {
            if ui
                .add(
                    egui::Button::new(RichText::new("Открыть в новой вкладке").size(11.5))
                        .fill(p.card)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(egui::vec2(ui.available_width(), 27.0)),
                )
                .clicked()
            {
                action = Some(Action::OpenNewTab(path.to_path_buf()));
            }
        } else if ui
            .add(
                egui::Button::new(RichText::new("Показать в папке").size(11.5))
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(egui::vec2(ui.available_width(), 27.0)),
            )
            .clicked()
        {
            action = Some(Action::Reveal(path.to_path_buf()));
        }

        action
    }
}

fn load_preview(
    ctx: &Context,
    path: &Path,
    md: Option<&std::fs::Metadata>,
) -> PreviewData {
    let Some(md) = md else {
        return PreviewData::Meta;
    };
    if md.is_dir() {
        return PreviewData::Meta;
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let kind = FileKind::from_ext(&ext);
    if ext == "csv" {
        if let Some((sheet, rows)) = load_csv(path) {
            return PreviewData::Table(sheet, rows);
        }
    }
    if matches!(ext.as_str(), "xlsx" | "xls" | "xlsm" | "xlsb" | "ods") {
        if let Some((sheet, rows)) = load_table(path) {
            return PreviewData::Table(sheet, rows);
        }
        return PreviewData::Meta;
    }
    if ext == "pdf" {
        if let Some(text) = load_pdf(path) {
            return PreviewData::Document("Документ PDF".to_string(), text);
        }
        return PreviewData::Meta;
    }
    if ext == "docx" {
        if let Some(text) = load_docx(path) {
            return PreviewData::Document("Документ Word".to_string(), text);
        }
        return PreviewData::Meta;
    }
    if ext == "pptx" {
        if let Some(text) = load_pptx(path) {
            return PreviewData::Document("Презентация".to_string(), text);
        }
        return PreviewData::Meta;
    }
    if kind == FileKind::Image && ext != "svg" {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(image) = image::load_from_memory(&bytes) {
                let thumb = image.thumbnail(1800, 1800);
                let width = thumb.width() as usize;
                let height = thumb.height() as usize;
                let rgba = thumb.to_rgba8();
                let color =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], rgba.as_raw());
                let texture = ctx.load_texture(
                    format!("mt-preview-{}", path.display()),
                    color,
                    egui::TextureOptions::LINEAR,
                );
                return PreviewData::Image(texture, [width, height]);
            }
        }
        return PreviewData::Meta;
    }

    let text_ext = matches!(
        ext.as_str(),
        "txt" | "md" | "log" | "ini" | "cfg" | "toml" | "json" | "yaml" | "yml" | "xml" | "rs"
            | "py" | "js" | "ts" | "jsx" | "tsx" | "html" | "htm" | "css" | "sh" | "ps1" | "bat"
            | "cmd" | "c" | "h" | "cpp" | "hpp" | "go" | "java" | "kt" | "sql" | "csv" | "lock"
            | "gitignore" | "env"
    );
    if !text_ext && md.len() > 256 * 1024 {
        return PreviewData::Meta;
    }
    let Ok(mut file) = std::fs::File::open(path) else {
        return PreviewData::Meta;
    };
    let mut buf = vec![0u8; 64 * 1024];
    let read = file.read(&mut buf).unwrap_or(0);
    buf.truncate(read);
    if !text_ext {
        if buf.contains(&0) {
            return PreviewData::Meta;
        }
        match std::str::from_utf8(&buf) {
            Ok(_) => {}
            Err(_) => return PreviewData::Meta,
        }
    }
    let truncated = read == 64 * 1024;
    PreviewData::Text(String::from_utf8_lossy(&buf).to_string(), truncated)
}

fn load_table(path: &Path) -> Option<(String, Vec<Vec<String>>)> {
    use calamine::{open_workbook_auto, Reader};
    let mut workbook = open_workbook_auto(path).ok()?;
    let sheet = workbook.sheet_names().first()?.clone();
    let range = workbook.worksheet_range(&sheet).ok()?;
    let mut rows = Vec::new();
    for row in range.rows().take(60) {
        let mut cells = Vec::new();
        for cell in row.iter().take(12) {
            let text = cell.to_string().replace(['\n', '\r'], " ");
            cells.push(text.chars().take(80).collect());
        }
        rows.push(cells);
    }
    if rows.iter().all(|row| row.iter().all(String::is_empty)) {
        return None;
    }
    Some((sheet, rows))
}

fn load_pdf(path: &Path) -> Option<String> {
    let text = std::panic::catch_unwind(|| pdf_extract::extract_text(path))
        .ok()?
        .ok()?;
    let text = text.replace('\r', "");
    if text.trim().is_empty() {
        return None;
    }
    Some(text.chars().take(200_000).collect())
}

fn load_docx(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let mut entry = archive.by_name("word/document.xml").ok()?;
    let mut xml = String::new();
    entry.read_to_string(&mut xml).ok()?;
    let text = xml_paragraphs(&xml);
    (!text.trim().is_empty()).then_some(text)
}

fn load_pptx(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut archive = zip::ZipArchive::new(file).ok()?;
    let mut slides: Vec<String> = archive
        .file_names()
        .filter_map(|name| name.ok().map(|name| name.to_string()))
        .filter(|name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
        .collect();
    slides.sort_by_key(|name| {
        name.trim_start_matches("ppt/slides/slide")
            .trim_end_matches(".xml")
            .parse::<usize>()
            .unwrap_or(0)
    });
    let mut out = String::new();
    for (index, name) in slides.iter().enumerate() {
        let Ok(mut entry) = archive.by_name(name) else {
            continue;
        };
        let mut xml = String::new();
        if entry.read_to_string(&mut xml).is_err() {
            continue;
        }
        let text = xml_paragraphs(&xml);
        if text.trim().is_empty() {
            continue;
        }
        out.push_str(&format!("Слайд {}\n", index + 1));
        out.push_str(&text);
        out.push_str("\n\n");
    }
    (!out.trim().is_empty()).then_some(out)
}

fn xml_paragraphs(xml: &str) -> String {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let mut out = String::new();
    let mut in_text = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                if event.local_name().as_ref() == "t" {
                    in_text = true;
                }
            }
            Ok(Event::Text(event)) if in_text => {
                let raw = event.as_ref();
                match quick_xml::escape::unescape(raw) {
                    Ok(text) => out.push_str(&text),
                    Err(_) => out.push_str(raw),
                }
            }
            Ok(Event::End(event)) => match event.local_name().as_ref() {
                "t" => in_text = false,
                "p" => out.push('\n'),
                _ => {}
            },
            Ok(Event::Empty(event)) => match event.local_name().as_ref() {
                "br" => out.push('\n'),
                "tab" => out.push('\t'),
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn load_csv(path: &Path) -> Option<(String, Vec<Vec<String>>)> {
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let delimiter = if text.matches(';').count() > text.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut rows = Vec::new();
    for line in text.lines().take(60) {
        rows.push(
            split_csv_line(line, delimiter)
                .into_iter()
                .take(12)
                .map(|cell| cell.chars().take(80).collect())
                .collect(),
        );
    }
    if rows.is_empty() {
        return None;
    }
    Some(("CSV".to_string(), rows))
}

fn split_csv_line(line: &str, delimiter: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if quoted && chars.peek() == Some(&'"') {
                current.push('"');
                chars.next();
            } else {
                quoted = !quoted;
            }
        } else if ch == delimiter && !quoted {
            out.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    out.push(current.trim().to_string());
    out
}

fn table_preview(ui: &mut Ui, sheet: &str, rows: &[Vec<String>], p: &Palette) {
    ui.label(
        RichText::new(format!("Лист: {sheet}"))
            .size(10.5)
            .color(p.muted),
    );
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0).min(10);
    if cols == 0 {
        ui.label(RichText::new("Нет данных").size(11.0).color(p.muted));
        return;
    }
    let max_h = (ui.available_height() - 140.0).max(110.0);
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .max_height(max_h)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            egui::Grid::new("mt-sheet-preview")
                .spacing([0.0, 0.0])
                .show(ui, |ui| {
                    table_cell(ui, "", 26.0, true, p);
                    for col in 0..cols {
                        table_cell(ui, &column_name(col), 68.0, true, p);
                    }
                    ui.end_row();
                    for (index, row) in rows.iter().take(60).enumerate() {
                        table_cell(ui, &(index + 1).to_string(), 26.0, true, p);
                        for col in 0..cols {
                            let text = row.get(col).map(String::as_str).unwrap_or("");
                            table_cell(ui, text, 68.0, false, p);
                        }
                        ui.end_row();
                    }
                });
        });
    ui.add_space(2.0);
    ui.label(
        RichText::new(format!("{} строк × {} столбцов", rows.len(), cols))
            .size(10.0)
            .color(p.muted),
    );
}

fn table_cell(ui: &mut Ui, text: &str, width: f32, header: bool, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::hover());
    ui.painter().rect_filled(
        rect,
        0,
        if header { p.panel } else { p.card },
    );
    ui.painter().rect_stroke(
        rect,
        0,
        Stroke::new(0.6_f32, p.border),
        egui::StrokeKind::Inside,
    );
    if !text.is_empty() {
        ui.painter()
            .with_clip_rect(rect.shrink2(egui::vec2(3.0, 0.0)))
            .text(
                egui::pos2(rect.left() + 3.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                text,
                egui::FontId::proportional(9.5),
                if header { p.muted } else { p.text },
            );
    }
}

fn column_name(index: usize) -> String {
    let mut value = index + 1;
    let mut name = String::new();
    while value > 0 {
        let rem = (value - 1) % 26;
        name.insert(0, (b'A' + rem as u8) as char);
        value = (value - 1) / 26;
    }
    name
}
