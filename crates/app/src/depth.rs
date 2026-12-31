//! Bild der Stiftspitzen im Papier: Ziehen stellt ein, wie tief jeder Stift drückt.

use crate::app::Studio;
use crate::widgets::section;
use crate::{text, theme};
use eframe::egui::{
    self, Align2, Color32, FontId, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use plotter_core::doc::Pen;
use plotter_core::gcode::trace::PenZ;

const SCALE: f32 = 20.0;
const ABOVE: f32 = 46.0;
const BELOW: f32 = 22.0;
/// Platz für die Skala links
const AXIS: f32 = 58.0;

/// Doppelklick nimmt wieder den Wert des Druckers.
pub fn depth(app: &mut Studio, ui: &mut Ui) {
    let mut changed = false;
    section(ui, text::DEPTH, |ui| {
        let profile = app.project.profile.clone();
        let max = |p: &Pen| {
            let z = PenZ::new(&profile, p);
            z.max_press(&profile)
        };
        let deepest = app.project.pens.iter().map(max).fold(1.0, f64::max).ceil() as f32;
        // Höhe der Spitze bei Leerfahrten, sehr große Werte nur angedeutet
        let lift = (profile.lift() as f32).clamp(0.0, 4.0) * SCALE;
        let above = ABOVE.max(lift + 14.0);
        let size = vec2(ui.available_width(), above + deepest * SCALE + BELOW);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter().with_clip_rect(rect);
        let top = rect.top() + above;
        let small = FontId::proportional(10.5);

        let sheet = Rect::from_min_max(
            pos2(rect.left() + AXIS, top),
            pos2(rect.right(), top + deepest * SCALE),
        );
        p.rect_filled(sheet, 0.0, theme::FIELD);
        for mm in 0..=deepest as i32 {
            let y = top + mm as f32 * SCALE;
            let color = if mm == 0 { theme::PAPER } else { theme::GRID };
            p.hline(sheet.x_range(), y, Stroke::new(1.0, color));
            let label = if mm == 0 {
                "0 mm".into()
            } else {
                mm.to_string()
            };
            let at = pos2(sheet.left() - 5.0, y);
            p.text(at, Align2::RIGHT_CENTER, label, small.clone(), theme::MUTED);
        }

        let y = top - lift;
        let dashes = Shape::dashed_line(
            &[pos2(sheet.left(), y), pos2(sheet.right(), y)],
            Stroke::new(1.0, theme::TRAVEL),
            5.0,
            4.0,
        );
        p.text(
            pos2(sheet.left() - 5.0, y),
            Align2::RIGHT_CENTER,
            format!("{} {}", text::TRAVEL_HEIGHT, text::depth(profile.lift())),
            small.clone(),
            theme::TRAVEL,
        );

        let n = app.project.pens.len().max(1);
        let w = sheet.width() / n as f32;
        for (i, pen) in app.project.pens.iter_mut().enumerate() {
            let column = Rect::from_min_max(
                pos2(sheet.left() + w * i as f32, rect.top()),
                pos2(sheet.left() + w * (i + 1) as f32, rect.bottom()),
            );
            let limit = max(pen);
            let before = PenZ::new(&profile, pen).press();
            let r = ui.interact(
                column,
                ui.scope_id().with(("tiefe", pen.id)),
                Sense::click_and_drag(),
            );
            r.widget_info(|| {
                egui::WidgetInfo::slider(true, before, format!("{} {}", text::DEPTH, pen.name))
            });
            if r.clicked() || r.drag_started() {
                app.selected_pen = Some(pen.id);
            }
            if r.double_clicked() {
                changed |= pen.press.take().is_some();
            } else if r.dragged()
                && let Some(at) = r.interact_pointer_pos()
            {
                let v = f64::from((at.y - top) / SCALE).clamp(0.0, limit);
                let v = ((v * 20.0).round() / 20.0).min(limit);
                if (v - before).abs() > 1e-9 {
                    pen.press = Some(v);
                    changed = true;
                }
            }
            let r = r.on_hover_cursor(egui::CursorIcon::ResizeVertical);

            let on = app.selected_pen == Some(pen.id);
            if on || r.hovered() {
                p.rect_filled(
                    column,
                    2.0,
                    Color32::from_white_alpha(if on { 14 } else { 7 }),
                );
            }
            let press = PenZ::new(&profile, pen).press();
            let x = column.center().x;
            let tip = top + press as f32 * SCALE;
            let half = (w * 0.3).min(7.0);
            let [red, g, b] = pen.color;
            let fill = Color32::from_rgb(red, g, b);
            let edge = Stroke::new(1.0, Color32::from_gray(150));
            // Die Hülle folgt der Spitze und wird oben vom Rand abgeschnitten.
            let shoulder = tip - 16.0;
            let body =
                Rect::from_min_max(pos2(x - half, rect.top() - 4.0), pos2(x + half, shoulder));
            p.rect_filled(body, 0.0, fill);
            p.rect_stroke(body, 0.0, edge, StrokeKind::Inside);
            let cone = vec![
                pos2(x - half, shoulder),
                pos2(x + half, shoulder),
                pos2(x, tip),
            ];
            p.add(Shape::convex_polygon(cone, fill, edge));

            let color = if press > limit + 1e-9 {
                theme::ERROR
            } else if on {
                theme::TEXT
            } else {
                theme::MUTED
            };
            if w > 24.0 || on {
                let at = pos2(x, rect.bottom() - 9.0);
                p.text(
                    at,
                    Align2::CENTER_CENTER,
                    text::depth(press),
                    small.clone(),
                    color,
                );
            }
        }
        // Über den Stiften, sonst verdecken sie die Linie.
        p.extend(dashes);
    });
    if changed {
        app.touch();
    }
}
