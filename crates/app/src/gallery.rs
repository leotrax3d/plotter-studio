//! Auswahl des Verfahrens über kleine, echt berechnete Beispiele.

use crate::{text, theme};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2,
};
use plotter_core::geom::Polyline;
use plotter_core::method::*;
use plotter_core::raster::Gray;
use std::sync::OnceLock;

const COLUMNS: usize = 4;
/// Beispielbild in mm
const WIDTH: f64 = 40.0;
const HEIGHT: f64 = 28.0;

/// Alle Verfahren mit Standardwerten
pub fn kinds() -> [Method; 15] {
    [
        Method::Sketch(Default::default()),
        Method::Contour(Default::default()),
        Method::Centerline(Default::default()),
        Method::Hatch(Default::default()),
        Method::Waves(Default::default()),
        Method::Dots(Default::default()),
        Method::Flow(Default::default()),
        Method::Spiral(Default::default()),
        Method::Halftone(Default::default()),
        Method::Relief(Default::default()),
        Method::Loops(Default::default()),
        Method::Mesh(Default::default()),
        Method::Tiles(Default::default()),
        Method::Letters(Default::default()),
        Method::Curves(Default::default()),
    ]
}

/// Weniger Punkte und größere Zeichen, damit man im Kleinen etwas erkennt
fn sample(i: usize) -> Method {
    let mut m = kinds()[i];
    match &mut m {
        Method::Dots(p) => p.count = 350,
        Method::Mesh(p) => p.count = 130,
        Method::Relief(p) => p.height = 9.0,
        Method::Tiles(p) => p.spacing = 1.2,
        Method::Letters(p) => p.size = 3.6,
        Method::Loops(p) => p.spacing = 4.0,
        Method::Halftone(p) => p.spacing = 3.0,
        Method::Flow(p) => p.spacing = 1.2,
        _ => {}
    }
    m
}

fn samples() -> Option<&'static [Vec<Polyline>]> {
    static LINES: OnceLock<Vec<Vec<Polyline>>> = OnceLock::new();
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        std::thread::spawn(|| {
            let _ = LINES.set((0..kinds().len()).map(example).collect());
        });
    });
    LINES.get().map(Vec::as_slice)
}

/// Kugel mit Schatten
fn example(i: usize) -> Vec<Polyline> {
    let line = matches!(kinds()[i], Method::Centerline(_));
    let gray = Gray::new(200, 140, |x, y| {
        let (x, y) = ((x as f32 - 100.0) / 60.0, (y as f32 - 68.0) / 60.0);
        let r = x.hypot(y);
        if line {
            // Mittellinien brauchen Striche, keine Flächen.
            let ring = (r - 0.8).abs() < 0.07 || (x - y).abs() < 0.09 && r < 0.8;
            return if ring { 0.0 } else { 1.0 };
        }
        if r > 1.0 {
            return 1.0;
        }
        let z = (1.0 - r * r).sqrt();
        let light = -0.5 * x - 0.6 * y + 0.62 * z;
        (0.08 + 0.85 * light.max(0.0)).min(0.92)
    });
    let f = Field {
        gray: &gray,
        mm_per_px: WIDTH / 200.0,
    };
    let lines = run(&sample(i), &f, &Control::default()).unwrap_or_default();
    lines.iter().map(|l| simplify(l, 0.12)).collect()
}

/// Liefert das neu gewählte Verfahren.
pub fn gallery(ui: &mut Ui, now: &Method) -> Option<Method> {
    let samples = samples();
    if samples.is_none() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
    let mut chosen = None;
    const GAP: f32 = 4.0;
    let w = (ui.available_width() - GAP * (COLUMNS - 1) as f32) / COLUMNS as f32;
    let picture = w * (HEIGHT / WIDTH) as f32;
    let size = vec2(w, picture + 15.0);
    let kinds = kinds();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        for (row, methods) in kinds.chunks(COLUMNS).enumerate() {
            ui.horizontal(|ui| {
                for (k, method) in methods.iter().enumerate() {
                    let i = row * COLUMNS + k;
                    let name = text::METHODS[i];
                    let on = std::mem::discriminant(method) == std::mem::discriminant(now);
                    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
                    r.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, on, name)
                    });
                    if r.clicked() && !on {
                        chosen = Some(*method);
                    }
                    if ui.is_rect_visible(rect) {
                        let lines = samples.map(|s| s[i].as_slice());
                        tile(ui, rect, picture, name, lines, on, r.hovered());
                    }
                }
            });
        }
    });
    chosen
}

fn tile(
    ui: &Ui,
    rect: Rect,
    picture: f32,
    name: &str,
    lines: Option<&[Polyline]>,
    on: bool,
    hovered: bool,
) {
    let area = Rect::from_min_size(rect.min, vec2(rect.width(), picture));
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(area, 2.0, theme::PAPER);
    let k = area.width() / WIDTH as f32;
    let at = |q: &plotter_core::geom::Point| -> Pos2 {
        area.center() + vec2(q.x as f32, -q.y as f32) * k
    };
    let ink = Color32::from_gray(40);
    for l in lines.unwrap_or_default() {
        if let [q] = l.as_slice() {
            p.circle_filled(at(q), 0.7, ink);
        } else {
            p.add(Shape::line(
                l.iter().map(at).collect(),
                Stroke::new(0.6, ink),
            ));
        }
    }
    let edge = match (on, hovered) {
        (true, _) => Stroke::new(2.0, theme::ACCENT),
        (_, true) => Stroke::new(1.0, theme::TEXT),
        _ => Stroke::new(1.0, theme::LINE),
    };
    p.rect_stroke(area, 2.0, edge, StrokeKind::Inside);
    p.text(
        pos2(rect.center().x, rect.bottom() - 6.0),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(10.5),
        if on { theme::TEXT } else { theme::MUTED },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jedes_verfahren_hat_ein_beispiel() {
        for (i, name) in text::METHODS.iter().enumerate() {
            assert!(!example(i).is_empty(), "{name}");
        }
    }
}
