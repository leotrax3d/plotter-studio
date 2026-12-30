//! Farben und Maße. Neutrales Grau, damit nur die Zeichnung Farbe hat.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle};

const fn gray(v: u8) -> Color32 {
    Color32::from_gray(v)
}

pub const ACCENT: Color32 = Color32::from_rgb(64, 140, 240);
pub const ERROR: Color32 = Color32::from_rgb(240, 98, 92);
pub const WARN: Color32 = Color32::from_rgb(226, 176, 72);
pub const OK: Color32 = Color32::from_rgb(98, 186, 120);

pub const CANVAS: Color32 = gray(28);
pub const PANEL: Color32 = gray(43);
pub const HEADER: Color32 = gray(52);
pub const FIELD: Color32 = gray(32);
pub const LINE: Color32 = gray(24);
pub const BED: Color32 = gray(58);
pub const GRID: Color32 = gray(66);
pub const RULER: Color32 = gray(38);
pub const PAPER: Color32 = gray(252);
pub const TRAVEL: Color32 = Color32::from_rgb(64, 140, 240);
pub const TEXT: Color32 = gray(214);
pub const MUTED: Color32 = gray(148);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        for (style, size) in [
            (TextStyle::Body, 12.5),
            (TextStyle::Button, 12.5),
            (TextStyle::Small, 11.0),
            (TextStyle::Heading, 14.0),
        ] {
            s.text_styles.insert(style, FontId::proportional(size));
        }
        s.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(12.0));
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
        s.spacing.interact_size = egui::vec2(32.0, 21.0);
        s.spacing.icon_width = 14.0;
        s.spacing.slider_rail_height = 3.0;
        let v = &mut s.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.window_stroke = Stroke::new(1.0, gray(80));
        v.window_corner_radius = CornerRadius::same(4);
        v.menu_corner_radius = CornerRadius::same(3);
        v.extreme_bg_color = FIELD;
        v.selection.bg_fill = Color32::from_rgb(40, 92, 160);
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.slider_trailing_fill = true;
        v.warn_fg_color = WARN;
        v.error_fg_color = ERROR;
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        w.noninteractive.fg_stroke.color = TEXT;
        w.inactive.fg_stroke.color = TEXT;
        w.inactive.bg_fill = gray(78);
        w.inactive.weak_bg_fill = gray(62);
        w.hovered.weak_bg_fill = gray(74);
        w.hovered.bg_stroke = Stroke::new(1.0, gray(100));
        w.active.weak_bg_fill = gray(54);
        for x in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            x.corner_radius = CornerRadius::same(3);
            x.expansion = 0.0;
        }
    });
}
