#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use plotter_studio::{app::Studio, text, theme};

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"));
    let icon = icon.unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(text::APP)
            .with_app_id("plotter-studio")
            .with_icon(icon)
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        text::APP,
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(Studio::with_config(
                plotter_core::store::config_dir(),
            )))
        }),
    );
    if let Err(e) = &result {
        // Unter Windows gibt es keine Konsole, dort bliebe der Fehler sonst unsichtbar.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(text::APP)
            .set_description(format!("{}\n\n{e}", text::START_FAILED))
            .show();
    }
    result
}
