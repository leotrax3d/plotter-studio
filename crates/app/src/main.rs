#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use plotter_studio::{app::Studio, text, theme};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(text::APP)
            .with_app_id("plotter-studio")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        text::APP,
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(Studio::with_config(
                plotter_core::store::config_dir(),
            )))
        }),
    )
}
