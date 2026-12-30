//! Zeichenfläche: Bett, Blatt, Linien, Auswahl mit der Maus.

use crate::app::{Stage, Studio};
use crate::{text, theme};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Key, Painter, PointerButton, Pos2, Sense, Shape,
    Stroke, StrokeKind, vec2,
};
use plotter_core::geom::{Point, Polyline, Rect, pt};

#[derive(Debug, Clone, Copy)]
enum Drag {
    Move { grab: Point },
    Scale { start: Point, size: f64 },
}

pub struct View {
    /// Bettpunkt in der Bildmitte
    center: Point,
    /// Bildpunkte je mm
    zoom: f64,
    fit: bool,
    drag: Option<Drag>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            center: pt(125.0, 110.0),
            zoom: 2.0,
            fit: true,
            drag: None,
        }
    }
}

impl View {
    pub fn fit(&mut self) {
        self.fit = true;
    }
}

/// Umrechnung zwischen Bett (Y nach hinten) und Bildschirm (Y nach unten).
#[derive(Clone, Copy)]
struct Map {
    mid: Pos2,
    center: Point,
    zoom: f64,
}

impl Map {
    fn pos(&self, p: Point) -> Pos2 {
        self.mid
            + vec2(
                ((p.x - self.center.x) * self.zoom) as f32,
                ((self.center.y - p.y) * self.zoom) as f32,
            )
    }
    fn point(&self, p: Pos2) -> Point {
        let d = p - self.mid;
        pt(
            self.center.x + f64::from(d.x) / self.zoom,
            self.center.y - f64::from(d.y) / self.zoom,
        )
    }
    fn rect(&self, r: &Rect) -> egui::Rect {
        egui::Rect::from_two_pos(self.pos(r.min), self.pos(r.max))
    }
}

pub fn show(app: &mut Studio, ui: &mut egui::Ui) {
    let frame = egui::Frame::new().fill(theme::CANVAS);
    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let map = navigate(app, ui, &response);
        background(app, &painter, map);
        if app.stage == Stage::Image {
            edit(app, ui, &response, &painter, map);
        } else {
            preview(app, &painter, map);
        }
        overlay(app, ui, &response, &painter);
    });
}

fn navigate(app: &mut Studio, ui: &egui::Ui, r: &egui::Response) -> Map {
    let bed = app.project.profile.bed().union(&app.project.paper.rect());
    let v = &mut app.view;
    if v.fit && r.rect.width() > 50.0 {
        v.fit = false;
        v.center = bed.center();
        let (w, h) = (f64::from(r.rect.width()), f64::from(r.rect.height()));
        v.zoom = ((w - 60.0) / bed.width())
            .min((h - 60.0) / bed.height())
            .clamp(0.2, 200.0);
    }
    let mut map = Map {
        mid: r.rect.center(),
        center: v.center,
        zoom: v.zoom,
    };
    if let Some(p) = r.hover_pos() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
        let factor = f64::from(pinch) * (f64::from(scroll) * 0.004).exp();
        if (factor - 1.0).abs() > 1e-6 {
            // Der Punkt unter dem Zeiger bleibt stehen.
            let before = map.point(p);
            map.zoom = (map.zoom * factor).clamp(0.2, 200.0);
            map.center = map.center + (before - map.point(p));
        }
    }
    let space = ui.input(|i| i.key_down(Key::Space));
    if r.dragged_by(PointerButton::Middle) || (space && r.dragged_by(PointerButton::Primary)) {
        let d = r.drag_delta();
        let k = 1.0 / map.zoom;
        map.center = map.center + pt(-f64::from(d.x) * k, f64::from(d.y) * k);
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if space && r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    (v.center, v.zoom) = (map.center, map.zoom);
    map
}

fn background(app: &Studio, painter: &Painter, map: Map) {
    let profile = &app.project.profile;
    let bed = profile.bed();
    let bed_px = map.rect(&bed);
    painter.rect_filled(bed_px, 3.0, theme::BED);
    let grid = Stroke::new(1.0, theme::GRID);
    for i in 1..(bed.width() / 10.0).ceil() as i32 {
        painter.vline(
            map.pos(pt(f64::from(i) * 10.0, 0.0)).x,
            bed_px.y_range(),
            grid,
        );
    }
    for i in 1..(bed.height() / 10.0).ceil() as i32 {
        painter.hline(
            bed_px.x_range(),
            map.pos(pt(0.0, f64::from(i) * 10.0)).y,
            grid,
        );
    }

    let paper = map.rect(&app.project.paper.rect());
    painter.rect_filled(paper, 1.0, theme::PAPER);

    // Alles auf Bett und Blatt, was der Stift nicht erreicht, abdunkeln.
    let area = map.rect(&profile.drawing_area());
    let all = bed_px.union(paper);
    let shade = Color32::from_rgba_unmultiplied(120, 40, 35, 90);
    for r in [
        egui::Rect::from_min_max(all.min, egui::pos2(all.max.x, area.min.y)),
        egui::Rect::from_min_max(egui::pos2(all.min.x, area.max.y), all.max),
        egui::Rect::from_min_max(
            egui::pos2(all.min.x, area.min.y),
            egui::pos2(area.min.x, area.max.y),
        ),
        egui::Rect::from_min_max(
            egui::pos2(area.max.x, area.min.y),
            egui::pos2(all.max.x, area.max.y),
        ),
    ] {
        if r.is_positive() {
            painter.rect_filled(r, 0.0, shade);
        }
    }
    painter.rect_stroke(
        bed_px,
        3.0,
        Stroke::new(1.0, theme::MUTED),
        StrokeKind::Outside,
    );
    painter.rect_stroke(
        area,
        0.0,
        Stroke::new(1.5, theme::ACCENT),
        StrokeKind::Outside,
    );
}

/// Zeichnet einen Linienzug. Punkte, die am Bildschirm zusammenfallen, entfallen.
fn polyline(painter: &Painter, map: Map, line: &[Point], stroke: Stroke) {
    let mut out: Vec<Pos2> = Vec::with_capacity(line.len());
    for (i, &p) in line.iter().enumerate() {
        let q = map.pos(p);
        let near = out.last().is_some_and(|l| l.distance_sq(q) < 0.16);
        if !near || (i + 1 == line.len() && out.len() == 1) {
            out.push(q);
        } else if i + 1 == line.len()
            && let Some(l) = out.last_mut()
        {
            *l = q;
        }
    }
    let Some(b) = egui::Rect::from_points(&out)
        .is_finite()
        .then(|| egui::Rect::from_points(&out).expand(stroke.width))
    else {
        return;
    };
    if !painter.clip_rect().intersects(b) {
        return;
    }
    if out.len() == 1 {
        painter.circle_filled(out[0], stroke.width / 2.0, stroke.color);
    } else {
        painter.add(Shape::line(out, stroke));
    }
}

fn pen_stroke(color: [u8; 3], width: f64, map: Map) -> Stroke {
    let [r, g, b] = color;
    Stroke::new(
        ((width * map.zoom) as f32).max(1.0),
        Color32::from_rgb(r, g, b),
    )
}

fn hit(lines: &[Polyline], p: Point, radius: f64) -> bool {
    lines.iter().any(|l| {
        l.windows(2).any(|w| {
            let d = w[1] - w[0];
            let t = ((p - w[0]).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0);
            (w[0] + d * t).dist(p) <= radius
        }) || (l.len() == 1 && l[0].dist(p) <= radius)
    })
}

fn edit(app: &mut Studio, ui: &egui::Ui, r: &egui::Response, painter: &Painter, map: Map) {
    let placed: Vec<(u32, bool, Vec<Polyline>, Stroke)> = app
        .project
        .layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| {
            let pen = app.project.pens.iter().find(|p| p.id == l.pen);
            let (color, width) = pen.map_or(([0; 3], 0.5), |p| (p.color, p.width));
            (l.id, l.locked, l.placed(), pen_stroke(color, width, map))
        })
        .collect();
    for (_, _, lines, stroke) in &placed {
        for line in lines {
            polyline(painter, map, line, *stroke);
        }
    }

    let area = app.project.profile.drawing_area();
    let mut handles: Option<(egui::Rect, Point)> = None;
    if let Some((_, _, lines, _)) = placed.iter().find(|p| Some(p.0) == app.selected)
        && let Some(b) = plotter_core::geom::bounds(lines)
    {
        let color = if area.contains_rect(&b, 0.001) {
            theme::TRAVEL
        } else {
            theme::ERROR
        };
        let px = map.rect(&b).expand(4.0);
        painter.rect_stroke(px, 0.0, Stroke::new(1.5, color), StrokeKind::Middle);
        for c in corners(px) {
            let square = egui::Rect::from_center_size(c, vec2(9.0, 9.0));
            painter.rect_filled(square, 2.0, Color32::WHITE);
            painter.rect_stroke(square, 2.0, Stroke::new(1.5, color), StrokeKind::Inside);
        }
        handles = Some((px, b.center()));
    }

    let near_handle =
        |p: Pos2| handles.is_some_and(|(px, _)| corners(px).iter().any(|c| c.distance(p) < 10.0));
    if let Some(p) = r.hover_pos()
        && near_handle(p)
    {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeNwSe);
    }

    if ui.input(|i| i.key_down(Key::Space)) {
        app.view.drag = None;
        return;
    }
    let press = ui.input(|i| i.pointer.press_origin());
    let find = |p: Pos2| {
        let q = map.point(p);
        let hits = |l: &&(u32, bool, Vec<Polyline>, Stroke)| {
            !l.1 && hit(
                &l.2,
                q,
                6.0 / map.zoom + f64::from(l.3.width) / 2.0 / map.zoom,
            )
        };
        placed.iter().rev().find(hits).map(|l| l.0)
    };
    if r.clicked()
        && let Some(p) = r.interact_pointer_pos()
    {
        app.selected = find(p);
    }
    if r.drag_started_by(PointerButton::Primary)
        && let Some(p) = press
    {
        if near_handle(p)
            && let Some((_, center)) = handles
        {
            let start = app.selected_layer().map(|l| l.placement.scale);
            app.view.drag = start.map(|start| Drag::Scale {
                start,
                size: map.point(p).dist(center).max(0.01),
            });
        } else {
            let inside = handles.is_some_and(|(px, _)| px.contains(p));
            if !inside {
                app.selected = find(p);
            }
            let q = map.point(p);
            app.view.drag = app
                .selected_layer()
                .filter(|l| !l.locked)
                .map(|l| Drag::Move {
                    grab: q - l.placement.center,
                });
        }
    }
    if r.dragged_by(PointerButton::Primary)
        && let (Some(drag), Some(p)) = (app.view.drag, r.interact_pointer_pos())
        && let Some(l) = app.selected_layer()
    {
        let q = map.point(p);
        match drag {
            Drag::Move { grab } => l.placement.center = q - grab,
            Drag::Scale { start, size } => {
                let center = l.placed_bounds().map_or(l.placement.center, |b| b.center());
                l.placement.scale = start * (q.dist(center) / size).max(0.001);
            }
        }
        app.touch();
    }
    if r.drag_stopped() {
        app.view.drag = None;
    }
}

fn corners(r: egui::Rect) -> [Pos2; 4] {
    [
        r.left_top(),
        r.right_top(),
        r.left_bottom(),
        r.right_bottom(),
    ]
}

/// Zeigt, was der eingelesene G-Code tut.
fn preview(app: &Studio, painter: &Painter, map: Map) {
    let Some(e) = app.last_export() else {
        return;
    };
    // Dieselbe Auswahl wie im G-Code: Stifte mit sichtbaren Linien, der Reihe nach
    let pens: Vec<_> = app
        .project
        .pens
        .iter()
        .filter(|p| {
            let mut layers = app.project.layers.iter();
            layers.any(|l| l.visible && l.pen == p.id && l.lines.iter().any(|l| !l.is_empty()))
        })
        .collect();
    for s in &e.trace.strokes {
        let (color, width) = pens
            .get(s.pen)
            .map_or(([0; 3], 0.5), |p| (p.color, p.width));
        polyline(painter, map, &s.points, pen_stroke(color, width, map));
    }
    if app.show_travel {
        for &(a, b) in &e.trace.travels {
            painter.line_segment([map.pos(a), map.pos(b)], Stroke::new(1.0, theme::TRAVEL));
        }
    }
    // Kreise helfen beim Suchen, viele davon verdecken nur.
    let few = e.report.marks.len() <= 20;
    for &(a, b) in &e.report.marks {
        let (a, b) = (map.pos(a), map.pos(b));
        painter.line_segment([a, b], Stroke::new(3.0, theme::ERROR));
        if few {
            painter.circle_stroke(b, 7.0, Stroke::new(2.0, theme::ERROR));
        }
    }
}

fn overlay(app: &Studio, ui: &egui::Ui, r: &egui::Response, painter: &Painter) {
    if ui.input(|i| !i.raw.hovered_files.is_empty()) {
        let inner = r.rect.shrink(12.0);
        painter.rect_filled(inner, 8.0, Color32::from_black_alpha(170));
        painter.rect_stroke(
            inner,
            8.0,
            Stroke::new(2.0, theme::ACCENT),
            StrokeKind::Inside,
        );
        let font = FontId::proportional(22.0);
        painter.text(
            inner.center(),
            Align2::CENTER_CENTER,
            text::DROP_HERE,
            font,
            Color32::WHITE,
        );
    } else if app.project.layers.is_empty() {
        let font = FontId::proportional(15.0);
        let at = r.rect.center();
        let galley = painter.layout_no_wrap(text::NO_LAYERS.into(), font, Color32::from_gray(235));
        let rect = Align2::CENTER_CENTER.anchor_size(at, galley.size());
        painter.rect_filled(rect.expand2(vec2(16.0, 10.0)), 6.0, theme::PANEL);
        painter.galley(rect.min, galley, Color32::WHITE);
    }
}
