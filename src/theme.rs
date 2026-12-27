use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
}

pub const ACCENTS: [(&str, Color32); 8] = [
    ("Синий", Color32::from_rgb(0, 120, 212)),
    ("Голубой", Color32::from_rgb(0, 153, 204)),
    ("Бирюзовый", Color32::from_rgb(0, 153, 153)),
    ("Зелёный", Color32::from_rgb(16, 137, 62)),
    ("Оранжевый", Color32::from_rgb(202, 80, 16)),
    ("Красный", Color32::from_rgb(196, 43, 28)),
    ("Розовый", Color32::from_rgb(227, 0, 140)),
    ("Фиолетовый", Color32::from_rgb(136, 23, 152)),
];

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub input: Color32,
    pub hover: Color32,
    pub active: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub on_accent: Color32,
    pub folder: Color32,
    pub selection: Color32,
    pub danger: Color32,
}

pub fn palette(mode: ThemeMode, accent: Color32) -> Palette {
    match mode {
        ThemeMode::Dark => Palette {
            bg: Color32::from_rgb(0x1b, 0x1b, 0x1b),
            panel: Color32::from_rgb(0x20, 0x20, 0x20),
            card: Color32::from_rgb(0x27, 0x27, 0x27),
            input: Color32::from_rgb(0x2d, 0x2d, 0x2d),
            hover: Color32::from_rgb(0x34, 0x34, 0x34),
            active: Color32::from_rgb(0x3d, 0x3d, 0x3d),
            border: Color32::from_rgb(0x3a, 0x3a, 0x3a),
            text: Color32::from_rgb(0xf3, 0xf3, 0xf3),
            muted: Color32::from_rgb(0xa0, 0xa0, 0xa0),
            accent,
            accent_text: lighten(accent, 0.45),
            on_accent: Color32::from_rgb(0x10, 0x10, 0x10),
            folder: Color32::from_rgb(0xf2, 0xc1, 0x4e),
            selection: accent.gamma_multiply(0.22),
            danger: Color32::from_rgb(0xff, 0x99, 0x99),
        },
        ThemeMode::Light => Palette {
            bg: Color32::from_rgb(0xe8, 0xe8, 0xe8),
            panel: Color32::from_rgb(0xf3, 0xf3, 0xf3),
            card: Color32::from_rgb(0xfb, 0xfb, 0xfb),
            input: Color32::from_rgb(0xff, 0xff, 0xff),
            hover: Color32::from_rgb(0xee, 0xee, 0xee),
            active: Color32::from_rgb(0xe2, 0xe2, 0xe2),
            border: Color32::from_rgb(0xdd, 0xdd, 0xdd),
            text: Color32::from_rgb(0x1a, 0x1a, 0x1a),
            muted: Color32::from_rgb(0x64, 0x64, 0x64),
            accent,
            accent_text: darken(accent, 0.12),
            on_accent: Color32::WHITE,
            folder: Color32::from_rgb(0xe8, 0xae, 0x3d),
            selection: accent.gamma_multiply(0.16),
            danger: Color32::from_rgb(0xa4, 0x26, 0x1c),
        },
    }
}

fn lighten(color: Color32, amount: f32) -> Color32 {
    let mix = |c: u8| (c as f32 + (255.0 - c as f32) * amount).round() as u8;
    Color32::from_rgb(mix(color.r()), mix(color.g()), mix(color.b()))
}

fn darken(color: Color32, amount: f32) -> Color32 {
    let mix = |c: u8| (c as f32 * (1.0 - amount)).round() as u8;
    Color32::from_rgb(mix(color.r()), mix(color.g()), mix(color.b()))
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut loaded_sans = false;
    for (key, path) in [
        ("segoe", "C:\\Windows\\Fonts\\segoeui.ttf"),
        ("segoe", "C:\\Windows\\Fonts\\arial.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(key.to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .insert(0, key.to_owned());
            loaded_sans = true;
            break;
        }
    }
    let _ = loaded_sans;
    if let Ok(bytes) = std::fs::read("C:\\Windows\\Fonts\\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), FontData::from_owned(bytes).into());
        fonts
            .families
            .get_mut(&FontFamily::Monospace)
            .unwrap()
            .insert(0, "consolas".to_owned());
    }
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context, mode: ThemeMode, accent: Color32) {
    crate::shell_menu::set_dark_theme(matches!(mode, ThemeMode::Dark));
    let p = palette(mode, accent);
    let mut style = (*ctx.style()).clone();
    let mut visuals = match mode {
        ThemeMode::Dark => Visuals::dark(),
        ThemeMode::Light => Visuals::light(),
    };

    visuals.panel_fill = p.panel;
    visuals.window_fill = p.card;
    visuals.extreme_bg_color = p.input;
    visuals.faint_bg_color = p.card;
    visuals.override_text_color = Some(p.text);
    visuals.hyperlink_color = p.accent_text;
    visuals.selection.bg_fill = p.selection;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent_text);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);

    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(6);
    }
    visuals.widgets.noninteractive.bg_fill = p.panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.bg_fill = p.input;
    visuals.widgets.inactive.weak_bg_fill = p.card;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.bg_fill = p.hover;
    visuals.widgets.hovered.weak_bg_fill = p.hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.active.bg_fill = p.active;
    visuals.widgets.active.weak_bg_fill = p.active;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent.gamma_multiply(0.6));
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.open.bg_fill = p.hover;
    visuals.widgets.open.weak_bg_fill = p.hover;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text);

    style.visuals = visuals;
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 7.0;
    style.spacing.scroll.bar_inner_margin = 3.0;
    style.spacing.scroll.bar_outer_margin = 0.0;
    style.spacing.scroll.handle_min_length = 28.0;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size = egui::vec2(30.0, 28.0);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.spacing.window_margin = egui::Margin::same(12);
    style.animation_time = 0.12;

    for (text_style, size) in [
        (TextStyle::Body, 14.0),
        (TextStyle::Button, 14.0),
        (TextStyle::Heading, 19.0),
        (TextStyle::Small, 11.0),
    ] {
        style.text_styles.insert(text_style, FontId::proportional(size));
    }
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(12.5));

    ctx.set_style(style);
}

pub fn paint_swatch(ui: &mut egui::Ui, color: Color32, selected: bool) -> egui::Response {
    let size = egui::vec2(26.0, 26.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let p = ui.painter();
    p.circle_filled(rect.center(), 9.0, color);
    if selected {
        p.circle_stroke(rect.center(), 12.0, Stroke::new(2.0_f32, color));
    } else if response.hovered() {
        p.circle_stroke(rect.center(), 12.0, Stroke::new(1.0_f32, color.gamma_multiply(0.6)));
    }
    response
}
