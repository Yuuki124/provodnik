#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod clipboard;
mod fs;
mod model;
mod ole_drag;
mod phone_link;
mod shell_menu;
mod theme;
mod ui;
mod update;

use std::sync::Arc;

use app::App;
use eframe::egui;

fn main() -> eframe::Result<()> {
    // Режим темы нативных меню нужно задать до создания первого окна.
    shell_menu::set_dark_theme(true);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 740.0])
            .with_min_inner_size([940.0, 580.0])
            .with_title("Проводник")
            .with_decorations(false)
            .with_icon(Arc::new(folder_icon())),
        ..Default::default()
    };
    eframe::run_native(
        "Проводник",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

fn folder_icon() -> egui::IconData {
    let size = 64usize;
    let mut rgba = vec![0u8; size * size * 4];
    let body = [232, 184, 75, 255];
    let tab = [209, 160, 55, 255];
    let face = [246, 205, 104, 255];
    fill_rect(&mut rgba, size, 10, 13, 34, 22, tab);
    fill_rect(&mut rgba, size, 6, 18, 58, 53, body);
    fill_rect(&mut rgba, size, 10, 22, 54, 31, face);
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

fn fill_rect(
    rgba: &mut [u8],
    size: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    color: [u8; 4],
) {
    for y in y0..y1.min(size) {
        for x in x0..x1.min(size) {
            let index = (y * size + x) * 4;
            rgba[index..index + 4].copy_from_slice(&color);
        }
    }
}
