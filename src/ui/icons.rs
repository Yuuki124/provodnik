use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Stroke, Vec2};

use crate::model::{DriveKind, FileKind, QuickIcon};
use crate::theme::Palette;

fn lighten(color: Color32, amount: f32) -> Color32 {
    let mix = |c: u8| (c as f32 + (255.0 - c as f32) * amount).round() as u8;
    Color32::from_rgb(mix(color.r()), mix(color.g()), mix(color.b()))
}

pub fn entry_icon(painter: &Painter, rect: Rect, kind: FileKind, p: &Palette) {
    if kind == FileKind::Folder {
        folder(painter, rect, p.folder);
    } else {
        page(painter, rect, kind, p);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActionIcon {
    Copy,
    Cut,
    Paste,
    Rename,
    Delete,
    Preview,
}

pub fn action_icon(painter: &Painter, rect: Rect, kind: ActionIcon, color: Color32) {
    let r = rect.shrink(0.5);
    let pt = |x: f32, y: f32| {
        Pos2::new(
            r.left() + r.width() * x,
            r.top() + r.height() * y,
        )
    };
    let stroke = Stroke::new(1.25_f32, color);
    let thin = Stroke::new(1.0_f32, color);
    match kind {
        ActionIcon::Copy => {
            painter.line_segment([pt(0.14, 0.16), pt(0.68, 0.16)], stroke);
            painter.line_segment([pt(0.14, 0.16), pt(0.14, 0.78)], stroke);
            painter.rect_stroke(
                Rect::from_min_max(pt(0.30, 0.30), pt(0.88, 0.88)),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        ActionIcon::Cut => {
            painter.circle_stroke(pt(0.28, 0.26), r.width() * 0.14, stroke);
            painter.circle_stroke(pt(0.28, 0.74), r.width() * 0.14, stroke);
            painter.line_segment([pt(0.41, 0.34), pt(0.90, 0.80)], stroke);
            painter.line_segment([pt(0.41, 0.66), pt(0.90, 0.20)], stroke);
        }
        ActionIcon::Paste => {
            painter.rect_stroke(
                Rect::from_min_max(pt(0.14, 0.18), pt(0.86, 0.92)),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            let clip = Rect::from_min_max(pt(0.34, 0.06), pt(0.66, 0.28));
            painter.rect_filled(clip, CornerRadius::same(1), color.gamma_multiply(0.25));
            painter.rect_stroke(
                clip,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([pt(0.30, 0.52), pt(0.70, 0.52)], thin);
            painter.line_segment([pt(0.30, 0.70), pt(0.70, 0.70)], thin);
        }
        ActionIcon::Rename => {
            painter.line_segment([pt(0.26, 0.64), pt(0.68, 0.22)], stroke);
            painter.line_segment([pt(0.38, 0.76), pt(0.80, 0.34)], stroke);
            painter.line_segment([pt(0.68, 0.22), pt(0.80, 0.34)], stroke);
            painter.line_segment([pt(0.26, 0.64), pt(0.16, 0.88)], stroke);
            painter.line_segment([pt(0.16, 0.88), pt(0.38, 0.76)], stroke);
            painter.line_segment([pt(0.61, 0.29), pt(0.73, 0.41)], thin);
        }
        ActionIcon::Delete => {
            painter.line_segment([pt(0.16, 0.26), pt(0.84, 0.26)], stroke);
            painter.line_segment([pt(0.38, 0.26), pt(0.38, 0.14)], stroke);
            painter.line_segment([pt(0.38, 0.14), pt(0.62, 0.14)], stroke);
            painter.line_segment([pt(0.62, 0.14), pt(0.62, 0.26)], stroke);
            painter.line_segment([pt(0.24, 0.38), pt(0.30, 0.88)], stroke);
            painter.line_segment([pt(0.76, 0.38), pt(0.70, 0.88)], stroke);
            painter.line_segment([pt(0.30, 0.88), pt(0.70, 0.88)], stroke);
            painter.line_segment([pt(0.24, 0.38), pt(0.76, 0.38)], stroke);
            painter.line_segment([pt(0.42, 0.50), pt(0.44, 0.76)], thin);
            painter.line_segment([pt(0.58, 0.50), pt(0.56, 0.76)], thin);
        }
        ActionIcon::Preview => {
            let arc = |from: (f32, f32), control: (f32, f32), to: (f32, f32)| {
                let mut points = Vec::with_capacity(13);
                for step in 0..=12 {
                    let t = step as f32 / 12.0;
                    let u = 1.0 - t;
                    let x = u * u * from.0 + 2.0 * u * t * control.0 + t * t * to.0;
                    let y = u * u * from.1 + 2.0 * u * t * control.1 + t * t * to.1;
                    points.push(pt(x, y));
                }
                points
            };
            let mut outline = arc((0.08, 0.50), (0.50, 0.08), (0.92, 0.50));
            outline.extend(arc((0.92, 0.50), (0.50, 0.92), (0.08, 0.50)).into_iter().skip(1));
            painter.add(egui::Shape::line(outline, stroke));
            painter.circle_stroke(pt(0.50, 0.50), r.width() * 0.16, stroke);
            painter.circle_filled(pt(0.50, 0.50), r.width() * 0.055, color);
        }
    }
}

pub fn settings_icon(painter: &Painter, rect: Rect, color: Color32) {
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.5;
    let tooth = Stroke::new(2.1_f32, color);
    for index in 0..8 {
        let angle =
            std::f32::consts::TAU * index as f32 / 8.0 + std::f32::consts::FRAC_PI_8;
        let direction = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment(
            [
                center + direction * (radius * 0.58),
                center + direction * (radius * 0.95),
            ],
            tooth,
        );
    }
    painter.circle_stroke(center, radius * 0.52, Stroke::new(1.5_f32, color));
    painter.circle_stroke(center, radius * 0.20, Stroke::new(1.4_f32, color));
}

fn folder(painter: &Painter, rect: Rect, color: Color32) {
    let r = rect.shrink(rect.width() * 0.03);
    let tab_h = r.height() * 0.2;
    let tab = Rect::from_min_size(
        Pos2::new(r.left() + r.width() * 0.05, r.top()),
        Vec2::new(r.width() * 0.46, tab_h + 3.0),
    );
    painter.rect_filled(
        tab,
        CornerRadius {
            nw: 3,
            ne: 3,
            sw: 0,
            se: 0,
        },
        color,
    );
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + tab_h), r.max);
    painter.rect_filled(body, CornerRadius::same(2), color);
    let face = Rect::from_min_max(
        body.min + Vec2::new(1.5, 2.5),
        Pos2::new(body.max.x - 1.5, body.min.y + body.height() * 0.42),
    );
    painter.rect_filled(face, CornerRadius::same(2), lighten(color, 0.24));
}

fn page(painter: &Painter, rect: Rect, kind: FileKind, p: &Palette) {
    let dark = p.card.r() < 120;
    let page_color = if dark {
        Color32::from_rgb(0x3c, 0x42, 0x4b)
    } else {
        Color32::from_rgb(0xe5, 0xe8, 0xed)
    };
    let ink = if dark {
        Color32::from_rgb(0xd0, 0xd6, 0xdf)
    } else {
        Color32::from_rgb(0x5a, 0x62, 0x70)
    };
    let r = rect.shrink(rect.width() * 0.09);
    let page = Rect::from_min_max(
        Pos2::new(r.left() + r.width() * 0.08, r.top()),
        Pos2::new(r.right() - r.width() * 0.08, r.bottom()),
    );
    painter.rect_filled(page, CornerRadius::same(2), page_color);
    let fold = (r.width() * 0.22).clamp(3.0, 7.0);
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(page.right() - fold, page.top()),
            Pos2::new(page.right(), page.top() + fold),
            Pos2::new(page.right() - fold, page.top() + fold),
        ],
        ink.gamma_multiply(0.3),
        Stroke::NONE,
    ));

    let badge = match kind {
        FileKind::Image => Color32::from_rgb(0x35, 0xa8, 0x77),
        FileKind::Text => Color32::from_rgb(0x6f, 0x7d, 0x90),
        FileKind::Code => Color32::from_rgb(0x8a, 0x67, 0xd4),
        FileKind::Sheet => Color32::from_rgb(0x21, 0x73, 0x46),
        FileKind::Audio => Color32::from_rgb(0xdb, 0x92, 0x2f),
        FileKind::Video => Color32::from_rgb(0xd1, 0x4c, 0x4c),
        FileKind::Archive => Color32::from_rgb(0xa9, 0x78, 0x40),
        FileKind::Exe => Color32::from_rgb(0x2f, 0x93, 0xa3),
        _ => ink,
    };
    let radius = page.width() * 0.27;
    let center = Pos2::new(page.right() - radius * 0.7, page.bottom() - radius * 0.7);
    painter.circle_filled(center, radius, badge);
    painter.circle_stroke(center, radius, Stroke::new(1.2_f32, page_color));
    glyph(painter, center, radius * 0.62, kind);
}

fn glyph(painter: &Painter, center: Pos2, size: f32, kind: FileKind) {
    let white = Color32::from_rgb(0xf7, 0xf7, 0xf7);
    let line = Stroke::new(1.2_f32, white);
    let s = size;
    match kind {
        FileKind::Image => {
            painter.circle_filled(Pos2::new(center.x - s * 0.35, center.y - s * 0.35), s * 0.2, white);
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x - s * 0.8, center.y + s * 0.6),
                    Pos2::new(center.x - s * 0.1, center.y - s * 0.1),
                    Pos2::new(center.x + s * 0.45, center.y + s * 0.6),
                ],
                white,
                Stroke::NONE,
            ));
        }
        FileKind::Text => {
            for i in 0..3 {
                let y = center.y - s * 0.55 + i as f32 * s * 0.55;
                painter.line_segment(
                    [
                        Pos2::new(center.x - s * 0.65, y),
                        Pos2::new(center.x + s * 0.55, y),
                    ],
                    Stroke::new(1.1_f32, white),
                );
            }
        }
        FileKind::Code => {
            painter.line_segment(
                [
                    Pos2::new(center.x - s * 0.25, center.y - s * 0.5),
                    Pos2::new(center.x - s * 0.7, center.y),
                ],
                line,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - s * 0.7, center.y),
                    Pos2::new(center.x - s * 0.25, center.y + s * 0.5),
                ],
                line,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + s * 0.25, center.y - s * 0.5),
                    Pos2::new(center.x + s * 0.7, center.y),
                ],
                line,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + s * 0.7, center.y),
                    Pos2::new(center.x + s * 0.25, center.y + s * 0.5),
                ],
                line,
            );
        }
        FileKind::Sheet => {
            let grid = Rect::from_center_size(center, egui::vec2(s * 1.35, s * 1.35));
            painter.rect_stroke(
                grid,
                CornerRadius::same(1),
                Stroke::new(1.0_f32, white),
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(grid.center().x, grid.top()),
                    Pos2::new(grid.center().x, grid.bottom()),
                ],
                Stroke::new(0.9_f32, white),
            );
            painter.line_segment(
                [
                    Pos2::new(grid.left(), grid.center().y),
                    Pos2::new(grid.right(), grid.center().y),
                ],
                Stroke::new(0.9_f32, white),
            );
        }
        FileKind::Audio => {
            painter.line_segment(
                [
                    Pos2::new(center.x + s * 0.35, center.y - s * 0.7),
                    Pos2::new(center.x + s * 0.35, center.y + s * 0.35),
                ],
                line,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + s * 0.35, center.y - s * 0.7),
                    Pos2::new(center.x + s * 0.8, center.y - s * 0.55),
                ],
                line,
            );
            painter.circle_filled(
                Pos2::new(center.x + s * 0.12, center.y + s * 0.45),
                s * 0.28,
                white,
            );
        }
        FileKind::Video => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(center.x - s * 0.4, center.y - s * 0.6),
                    Pos2::new(center.x + s * 0.65, center.y),
                    Pos2::new(center.x - s * 0.4, center.y + s * 0.6),
                ],
                white,
                Stroke::NONE,
            ));
        }
        FileKind::Archive => {
            painter.rect_filled(
                Rect::from_center_size(center, Vec2::splat(s * 1.2)),
                CornerRadius::same(1),
                white,
            );
            painter.rect_filled(
                Rect::from_center_size(center, Vec2::new(s * 0.35, s * 1.2)),
                CornerRadius::same(1),
                Color32::from_black_alpha(60),
            );
        }
        FileKind::Exe => {
            painter.line_segment(
                [
                    Pos2::new(center.x - s * 0.6, center.y - s * 0.45),
                    Pos2::new(center.x + s * 0.6, center.y - s * 0.45),
                ],
                line,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - s * 0.6, center.y - s * 0.45),
                    Pos2::new(center.x - s * 0.6, center.y + s * 0.55),
                ],
                line,
            );
            painter.circle_filled(
                Pos2::new(center.x - s * 0.25, center.y + s * 0.1),
                s * 0.14,
                white,
            );
            painter.circle_filled(
                Pos2::new(center.x + s * 0.15, center.y + s * 0.1),
                s * 0.14,
                white,
            );
        }
        _ => {
            painter.circle_filled(center, s * 0.32, white);
        }
    }
}

pub fn quick_icon(painter: &Painter, rect: Rect, icon: QuickIcon, color: Color32, p: &Palette) {
    let r = rect.shrink(1.0);
    let stroke = Stroke::new(1.4_f32, color);
    let fill = color.gamma_multiply(0.22);
    match icon {
        QuickIcon::Home => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(r.left(), r.top() + r.height() * 0.45),
                    Pos2::new(r.center().x, r.top() + r.height() * 0.1),
                    Pos2::new(r.right(), r.top() + r.height() * 0.45),
                ],
                fill,
                stroke,
            ));
            painter.rect_stroke(
                Rect::from_min_max(
                    Pos2::new(r.left() + r.width() * 0.2, r.top() + r.height() * 0.4),
                    Pos2::new(r.right() - r.width() * 0.2, r.bottom()),
                ),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        QuickIcon::Desktop => {
            painter.rect_stroke(
                Rect::from_min_max(
                    r.min + Vec2::new(0.0, r.height() * 0.1),
                    Pos2::new(r.right(), r.top() + r.height() * 0.72),
                ),
                CornerRadius::same(2),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(r.center().x, r.top() + r.height() * 0.72),
                    Pos2::new(r.center().x, r.bottom() - 1.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(r.center().x - r.width() * 0.25, r.bottom() - 1.0),
                    Pos2::new(r.center().x + r.width() * 0.25, r.bottom() - 1.0),
                ],
                stroke,
            );
        }
        QuickIcon::Computer => {
            let screen = Rect::from_min_max(
                Pos2::new(r.left(), r.top() + r.height() * 0.08),
                Pos2::new(
                    r.left() + r.width() * 0.66,
                    r.top() + r.height() * 0.62,
                ),
            );
            painter.rect_filled(screen, CornerRadius::same(1), fill);
            painter.rect_stroke(
                screen,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(screen.center().x, screen.bottom()),
                    Pos2::new(screen.center().x, r.bottom() - 2.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(
                        screen.center().x - r.width() * 0.15,
                        r.bottom() - 2.0,
                    ),
                    Pos2::new(
                        screen.center().x + r.width() * 0.15,
                        r.bottom() - 2.0,
                    ),
                ],
                stroke,
            );
            let tower = Rect::from_min_max(
                Pos2::new(r.left() + r.width() * 0.76, r.top() + r.height() * 0.28),
                Pos2::new(r.right(), r.bottom() - 1.0),
            );
            painter.rect_filled(tower, CornerRadius::same(1), fill);
            painter.rect_stroke(
                tower,
                CornerRadius::same(1),
                stroke,
                egui::StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    Pos2::new(tower.left() + 1.5, tower.top() + 3.0),
                    Pos2::new(tower.right() - 1.5, tower.top() + 3.0),
                ],
                Stroke::new(1.1_f32, color),
            );
            painter.circle_filled(
                Pos2::new(tower.center().x, tower.bottom() - 3.0),
                1.1,
                color,
            );
        }
        QuickIcon::Folder => {
            let tab = Rect::from_min_size(
                r.min + Vec2::new(r.width() * 0.02, r.height() * 0.18),
                Vec2::new(r.width() * 0.5, r.height() * 0.22),
            );
            painter.rect_filled(tab, CornerRadius::same(1), fill);
            painter.rect_stroke(tab, CornerRadius::same(1), stroke, egui::StrokeKind::Inside);
            let body = Rect::from_min_max(
                Pos2::new(r.left(), r.top() + r.height() * 0.3),
                r.max,
            );
            painter.rect_filled(body, CornerRadius::same(2), fill);
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
        }
        QuickIcon::Downloads => {
            painter.line_segment(
                [
                    Pos2::new(r.center().x, r.top() + r.height() * 0.05),
                    Pos2::new(r.center().x, r.top() + r.height() * 0.62),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(r.center().x - r.width() * 0.22, r.top() + r.height() * 0.42),
                    Pos2::new(r.center().x, r.top() + r.height() * 0.64),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(r.center().x + r.width() * 0.22, r.top() + r.height() * 0.42),
                    Pos2::new(r.center().x, r.top() + r.height() * 0.64),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(r.left(), r.bottom() - 1.5),
                    Pos2::new(r.right(), r.bottom() - 1.5),
                ],
                stroke,
            );
        }
        QuickIcon::Documents | QuickIcon::Pictures | QuickIcon::Music | QuickIcon::Videos => {
            painter.rect_filled(r, CornerRadius::same(2), fill);
            painter.rect_stroke(r, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            match icon {
                QuickIcon::Pictures => {
                    painter.circle_filled(
                        Pos2::new(r.left() + r.width() * 0.32, r.top() + r.height() * 0.32),
                        r.width() * 0.09,
                        color,
                    );
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(r.left() + r.width() * 0.15, r.bottom() - r.height() * 0.18),
                            Pos2::new(r.left() + r.width() * 0.5, r.top() + r.height() * 0.45),
                            Pos2::new(r.right() - r.width() * 0.1, r.bottom() - r.height() * 0.18),
                        ],
                        color,
                        Stroke::NONE,
                    ));
                }
                QuickIcon::Music => {
                    painter.line_segment(
                        [
                            Pos2::new(r.right() - r.width() * 0.3, r.top() + r.height() * 0.2),
                            Pos2::new(r.right() - r.width() * 0.3, r.bottom() - r.height() * 0.25),
                        ],
                        stroke,
                    );
                    painter.circle_filled(
                        Pos2::new(r.right() - r.width() * 0.42, r.bottom() - r.height() * 0.22),
                        r.width() * 0.12,
                        color,
                    );
                }
                QuickIcon::Videos => {
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(r.left() + r.width() * 0.35, r.top() + r.height() * 0.25),
                            Pos2::new(r.right() - r.width() * 0.25, r.center().y),
                            Pos2::new(r.left() + r.width() * 0.35, r.bottom() - r.height() * 0.25),
                        ],
                        color,
                        Stroke::NONE,
                    ));
                }
                _ => {
                    for i in 0..3 {
                        let y = r.top() + r.height() * (0.3 + 0.18 * i as f32);
                        painter.line_segment(
                            [
                                Pos2::new(r.left() + r.width() * 0.22, y),
                                Pos2::new(r.right() - r.width() * 0.22, y),
                            ],
                            Stroke::new(1.2_f32, color),
                        );
                    }
                }
            }
        }
    }
    let _ = p;
}

pub fn drive_icon(painter: &Painter, rect: Rect, kind: DriveKind, available: bool, p: &Palette) {
    let r = rect.shrink(rect.width() * 0.04);
    let color = if available { p.muted } else { p.danger };
    let fill = color.gamma_multiply(0.18);
    let stroke = Stroke::new(1.3_f32, color);
    let unit = r.width().min(r.height());
    match kind {
        DriveKind::CdRom => {
            let center = r.center();
            painter.circle_filled(center, unit * 0.4, fill);
            painter.circle_stroke(center, unit * 0.4, stroke);
            painter.circle_filled(center, unit * 0.12, color);
            painter.circle_stroke(
                center,
                unit * 0.26,
                Stroke::new(1.0_f32, color.gamma_multiply(0.5)),
            );
        }
        DriveKind::Network => {
            let body = Rect::from_min_max(
                Pos2::new(r.left(), r.top() + r.height() * 0.3),
                Pos2::new(r.left() + r.width() * 0.74, r.top() + r.height() * 0.84),
            );
            painter.rect_filled(body, CornerRadius::same(2), fill);
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(body.left() + 1.5, body.top() + body.height() * 0.62),
                    Pos2::new(body.right() - 1.5, body.top() + body.height() * 0.62),
                ],
                Stroke::new(1.1_f32, color),
            );
            let globe = Pos2::new(r.right() - unit * 0.18, r.top() + unit * 0.2);
            painter.circle_filled(globe, unit * 0.17, fill);
            painter.circle_stroke(globe, unit * 0.17, Stroke::new(1.1_f32, color));
            painter.line_segment(
                [
                    Pos2::new(globe.x - unit * 0.17, globe.y),
                    Pos2::new(globe.x + unit * 0.17, globe.y),
                ],
                Stroke::new(0.9_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(globe.x, globe.y - unit * 0.17),
                    Pos2::new(globe.x, globe.y + unit * 0.17),
                ],
                Stroke::new(0.9_f32, color),
            );
        }
        DriveKind::Removable => {
            let body = Rect::from_min_max(
                Pos2::new(r.left() + r.width() * 0.16, r.top() + r.height() * 0.32),
                Pos2::new(r.right(), r.top() + r.height() * 0.74),
            );
            painter.rect_filled(body, CornerRadius::same(2), fill);
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            let plug = Rect::from_min_max(
                Pos2::new(r.left() + r.width() * 0.02, r.top() + r.height() * 0.43),
                Pos2::new(r.left() + r.width() * 0.18, r.top() + r.height() * 0.63),
            );
            painter.rect_filled(plug, CornerRadius::same(1), color);
        }
        _ => {
            let body = Rect::from_min_max(
                Pos2::new(r.left(), r.top() + r.height() * 0.26),
                Pos2::new(r.right(), r.top() + r.height() * 0.84),
            );
            painter.rect_filled(body, CornerRadius::same(2), fill);
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            painter.line_segment(
                [
                    Pos2::new(body.left() + 1.5, body.top() + body.height() * 0.6),
                    Pos2::new(body.right() - 1.5, body.top() + body.height() * 0.6),
                ],
                Stroke::new(1.1_f32, color),
            );
            painter.circle_filled(
                Pos2::new(body.right() - 3.0, body.bottom() - 3.0),
                (unit * 0.06).max(1.0),
                color,
            );
        }
    }
    if !available {
        let c = Pos2::new(r.right() - 1.0, r.bottom() - 1.0);
        let d = (unit * 0.18).max(2.5);
        painter.line_segment(
            [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
            Stroke::new(1.6_f32, p.danger),
        );
        painter.line_segment(
            [Pos2::new(c.x - d, c.y + d), Pos2::new(c.x + d, c.y - d)],
            Stroke::new(1.6_f32, p.danger),
        );
    }
}
