//! Farben und Abstände.

use eframe::egui::{self, Color32, CornerRadius, Stroke};

pub const ACCENT: Color32 = Color32::from_rgb(232, 121, 60);
pub const ERROR: Color32 = Color32::from_rgb(235, 87, 87);
pub const WARN: Color32 = Color32::from_rgb(230, 178, 76);
pub const OK: Color32 = Color32::from_rgb(110, 190, 130);
pub const CANVAS: Color32 = Color32::from_rgb(24, 25, 28);
pub const PANEL: Color32 = Color32::from_rgb(33, 35, 39);
pub const BED: Color32 = Color32::from_rgb(44, 47, 52);
pub const GRID: Color32 = Color32::from_rgb(54, 57, 63);
pub const LINE: Color32 = Color32::from_rgb(58, 61, 68);
pub const PAPER: Color32 = Color32::from_rgb(250, 249, 246);
pub const TRAVEL: Color32 = Color32::from_rgb(90, 150, 220);
pub const MUTED: Color32 = Color32::from_rgb(150, 154, 163);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 7.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.interact_size.y = 24.0;
        s.text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
        let v = &mut s.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.extreme_bg_color = Color32::from_rgb(25, 26, 30);
        v.selection.bg_fill = Color32::from_rgb(122, 66, 36);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = ACCENT;
        v.warn_fg_color = WARN;
        v.error_fg_color = ERROR;
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.noninteractive.fg_stroke.color = Color32::from_rgb(208, 211, 217);
        w.inactive.fg_stroke.color = Color32::from_rgb(222, 224, 229);
        w.inactive.bg_fill = Color32::from_rgb(50, 53, 59);
        w.inactive.weak_bg_fill = Color32::from_rgb(50, 53, 59);
        w.hovered.weak_bg_fill = Color32::from_rgb(62, 66, 73);
        w.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(92, 97, 107));
        for x in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            x.corner_radius = CornerRadius::same(5);
        }
    });
}
