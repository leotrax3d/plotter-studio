//! Zeichenfläche: Bett, Blatt, Linien, Auswahl mit der Maus.

use crate::app::{Stage, Studio, Tool};
use crate::{text, theme, widgets};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Key, Painter, PointerButton, Pos2, Sense, Shape,
    Stroke, StrokeKind, pos2, vec2,
};
use plotter_core::doc::snap;
use plotter_core::geom::{Point, Polyline, Rect, pt};
use plotter_core::raster::Brush;
use plotter_core::shape;

/// Laufendes Ziehen. Gerechnet wird immer vom Anfang aus, damit sich nichts aufsummiert.
#[derive(Debug, Clone)]
enum Drag {
    Move {
        grab: Point,
        bounds: Rect,
        ids: Vec<u32>,
        moved: Point,
    },
    Scale {
        center: Point,
        size: f64,
        ids: Vec<u32>,
        done: f64,
    },
    /// Auswahlrahmen
    Band { start: Point },
}

pub struct View {
    /// Bettpunkt in der Bildmitte
    center: Point,
    /// Bildpunkte je mm
    zoom: f64,
    fit: bool,
    drag: Option<Drag>,
    /// Zeiger auf dem Bett, für die Statusleiste
    cursor: Option<Point>,
}

const ZOOM_MIN: f64 = 0.2;
const ZOOM_MAX: f64 = 200.0;
/// Ein Schritt über Taste oder Menü
pub const ZOOM_STEP: f64 = 1.25;

impl Default for View {
    fn default() -> Self {
        Self {
            center: pt(125.0, 110.0),
            zoom: 2.0,
            fit: true,
            drag: None,
            cursor: None,
        }
    }
}

impl View {
    pub fn status(&self) -> (Option<Point>, f64) {
        (self.cursor, self.zoom)
    }

    /// Vergrößert um die Mitte der Ansicht.
    pub fn zoom_by(&mut self, factor: f64) {
        self.zoom = (self.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
        self.fit = false;
    }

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

const HEADER: f32 = 30.0;
const GAP: f32 = 2.0;

pub fn show(app: &mut Studio, ui: &mut egui::Ui) {
    let frame = egui::Frame::new().fill(theme::CANVAS);
    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        if app.panes.len() < 2 || app.stage == Stage::Calibrate {
            pane(app, ui);
        } else {
            split(app, ui);
        }
    });
}

fn split(app: &mut Studio, ui: &mut egui::Ui) {
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, theme::LINE);
    let n = app.panes.len();
    let width = (full.width() - GAP * (n - 1) as f32) / n as f32;
    let (mut activate, mut close, mut hovered) = (None, None, None);
    for i in 0..n {
        let left = full.left() + (width + GAP) * i as f32;
        let rect = egui::Rect::from_min_size(pos2(left, full.top()), vec2(width, full.height()));
        let head = egui::Rect::from_min_size(rect.min, vec2(width, HEADER));
        let body = egui::Rect::from_min_max(head.left_bottom(), rect.max);
        app.swap_pane(i);
        ui.push_id(("pane", i), |ui| {
            let builder = egui::UiBuilder::new().max_rect(head);
            ui.scope_builder(builder, |ui| {
                let (changed, closed) = header(app, ui, i == app.active);
                activate = activate.or(changed.then_some(i));
                close = close.or(closed.then_some(i));
            });
            let builder = egui::UiBuilder::new().max_rect(body);
            ui.scope_builder(builder, |ui| {
                ui.set_clip_rect(body.intersect(ui.clip_rect()));
                let r = pane(app, ui);
                if r.is_pointer_button_down_on() {
                    activate = Some(i);
                }
                if r.hovered() {
                    hovered = Some(i);
                }
            });
        });
        app.swap_pane(i);
    }
    if let Some(i) = activate {
        app.activate(i);
    }
    if app.linked {
        let from = hovered.unwrap_or(app.active);
        app.swap_pane(from);
        let (center, zoom) = (app.view.center, app.view.zoom);
        app.swap_pane(from);
        let others = app.panes.iter_mut().map(|p| &mut p.view);
        for v in others.chain([&mut app.view]) {
            (v.center, v.zoom) = (center, zoom);
        }
    }
    if let Some(i) = close {
        app.close_pane(i);
    }
}

/// Registerkarten eines Felds. Liefert, ob gewechselt und ob geschlossen wurde.
fn header(app: &mut Studio, ui: &mut egui::Ui, active: bool) -> (bool, bool) {
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0.0, theme::PANEL);
    if active {
        let line = Stroke::new(2.0, theme::ACCENT);
        ui.painter().hline(rect.x_range(), rect.top() + 1.0, line);
    }
    let inner = rect.shrink2(vec2(6.0, 3.0));
    let tabs = inner.with_max_x(inner.right() - 24.0);
    let mut stage = app.stage;
    let builder = egui::UiBuilder::new().max_rect(tabs);
    ui.scope_builder(builder, |ui| {
        if tabs.width() >= 340.0 {
            widgets::segments(ui, &mut stage, &text::STAGES);
        } else {
            // Schmal passen die Namen nicht nebeneinander.
            let name = text::STAGES.iter().find(|s| s.0 == stage);
            ui.name_inputs(text::VIEW, |ui| {
                egui::ComboBox::from_id_salt("stage")
                    .width(ui.available_width())
                    .selected_text(name.map_or("", |s| s.1))
                    .show_ui(ui, |ui| {
                        for (s, name) in text::STAGES {
                            ui.selectable_value(&mut stage, s, name);
                        }
                    });
            });
        }
    });
    let changed = stage != app.stage;
    app.stage = stage;
    let builder = egui::UiBuilder::new().max_rect(inner.with_min_x(inner.right() - 20.0));
    let closed = ui.scope_builder(builder, |ui| {
        widgets::icon(ui, widgets::Icon::Close, text::CLOSE_VIEW).clicked()
    });
    (changed, closed.inner)
}

/// Eine Zeichenfläche mit dem Schritt aus `app.stage`
fn pane(app: &mut Studio, ui: &mut egui::Ui) -> egui::Response {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let map = navigate(app, ui, &response);
    background(app, &painter, map);
    if app.stage.edits() {
        edit(app, ui, &response, &painter, map);
    } else {
        if app.stage == Stage::Preview
            && response.clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            app.seek(map.point(p), 8.0 / map.zoom);
        }
        preview(app, &painter, map);
    }
    rulers(&painter, map, response.rect, response.hover_pos());
    overlay(app, ui, &response, &painter, map);
    response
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
            .clamp(ZOOM_MIN, ZOOM_MAX);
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
            map.zoom = (map.zoom * factor).clamp(ZOOM_MIN, ZOOM_MAX);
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
    v.cursor = r.hover_pos().map(|p| map.point(p));
    map
}

fn background(app: &Studio, painter: &Painter, map: Map) {
    let profile = &app.project.profile;
    let bed = profile.bed();
    let bed_px = map.rect(&bed);
    painter.rect_filled(bed_px, 3.0, theme::BED);
    if map.zoom > 1.2 {
        let grid = Stroke::new(1.0, theme::GRID);
        for i in 1..(bed.width() / 10.0).ceil() as i32 {
            let x = map.pos(pt(f64::from(i) * 10.0, 0.0)).x;
            painter.vline(x, bed_px.y_range(), grid);
        }
        for i in 1..(bed.height() / 10.0).ceil() as i32 {
            let y = map.pos(pt(0.0, f64::from(i) * 10.0)).y;
            painter.hline(bed_px.x_range(), y, grid);
        }
    }

    let paper = map.rect(&app.project.paper.rect());
    painter.rect_filled(paper, 1.0, theme::PAPER);

    // Alles auf Bett und Blatt, was der Stift nicht erreicht, abdunkeln.
    let area = map.rect(&profile.drawing_area());
    let all = bed_px.union(paper);
    let shade = Color32::from_black_alpha(110);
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
    // Rand der Zeichenfläche gestrichelt, damit er sich von Auswahl und Blatt unterscheidet
    let c = [
        area.left_top(),
        area.right_top(),
        area.right_bottom(),
        area.left_bottom(),
    ];
    let outline = [c[0], c[1], c[2], c[3], c[0]];
    let stroke = Stroke::new(1.0, theme::MUTED);
    painter.extend(Shape::dashed_line(&outline, stroke, 6.0, 4.0));
}

/// Lineale oben und links mit Zeigermarke, in mm.
fn rulers(painter: &Painter, map: Map, r: egui::Rect, cursor: Option<Pos2>) {
    const SIZE: f32 = 18.0;
    let step = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0]
        .into_iter()
        .find(|s| s * map.zoom >= 45.0)
        .unwrap_or(500.0);
    let font = FontId::proportional(9.5);
    let tick = Stroke::new(1.0, Color32::from_gray(95));
    let top = egui::Rect::from_min_size(r.min, vec2(r.width(), SIZE));
    let left = egui::Rect::from_min_size(r.min, vec2(SIZE, r.height()));
    painter.rect_filled(left, 0.0, theme::RULER);
    painter.rect_filled(top, 0.0, theme::RULER);
    let (a, b) = (map.point(r.left_bottom()), map.point(r.right_top()));
    let small = step / 5.0;
    let ticks = |from: f64, to: f64| (from / small).ceil() as i64..=(to / small).floor() as i64;
    for i in ticks(a.x, b.x) {
        let x = map.pos(pt(i as f64 * small, 0.0)).x;
        let big = i % 5 == 0;
        let len = if big { SIZE } else { 4.0 };
        painter.vline(x, top.bottom() - len..=top.bottom(), tick);
        if big && x > r.left() + SIZE {
            let label = format!("{:.0}", i as f64 * small);
            let at = pos2(x + 3.0, top.top() + 1.0);
            painter.text(at, Align2::LEFT_TOP, label, font.clone(), theme::MUTED);
        }
    }
    for i in ticks(a.y, b.y) {
        let y = map.pos(pt(0.0, i as f64 * small)).y;
        let big = i % 5 == 0;
        let len = if big { SIZE } else { 4.0 };
        if y < top.bottom() {
            continue;
        }
        painter.hline(left.right() - len..=left.right(), y, tick);
        if big {
            let label = format!("{:.0}", i as f64 * small);
            let galley = painter.layout_no_wrap(label, font.clone(), theme::MUTED);
            let at = pos2(left.left() + 2.0, y - 2.0);
            let text = egui::epaint::TextShape::new(at, galley, theme::MUTED);
            painter.add(text.with_angle(-std::f32::consts::FRAC_PI_2));
        }
    }
    let corner = egui::Rect::from_min_size(r.min, vec2(SIZE, SIZE));
    painter.rect_filled(corner, 0.0, theme::RULER);
    if let Some(p) = cursor {
        let mark = Stroke::new(1.0, theme::ACCENT);
        painter.vline(p.x, top.y_range(), mark);
        painter.hline(left.x_range(), p.y, mark);
    }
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

struct Item {
    id: u32,
    locked: bool,
    lines: Vec<Polyline>,
    stroke: Stroke,
    /// Ecken eines Bildes, oben links beginnend im Uhrzeigersinn
    quad: Option<[Point; 4]>,
}

impl Item {
    fn hit(&self, p: Point, zoom: f64) -> bool {
        let inside = |q: &[Point; 4]| {
            let side = |i: usize| {
                let (a, b) = (q[i], q[(i + 1) % 4]);
                (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) <= 0.0
            };
            (0..4).all(side) || (0..4).all(|i| !side(i))
        };
        let radius = (6.0 + f64::from(self.stroke.width) / 2.0) / zoom;
        self.quad
            .as_ref()
            .map_or_else(|| hit(&self.lines, p, radius), inside)
    }
}

fn items(app: &Studio, map: Map) -> Vec<Item> {
    let visible = app.project.layers.iter().filter(|l| l.visible);
    visible
        .map(|l| {
            let pen = app.project.pens.iter().find(|p| p.id == l.pen);
            let (color, width) = pen.map_or(([0; 3], 0.5), |p| (p.color, p.width));
            let quad = l.image.as_ref().map(|i| {
                let h = i.size() * 0.5;
                [pt(-h.x, h.y), pt(h.x, h.y), pt(h.x, -h.y), pt(-h.x, -h.y)]
                    .map(|p| l.placement.apply(p))
            });
            Item {
                id: l.id,
                locked: l.locked,
                lines: l.placed(),
                stroke: pen_stroke(color, width, map),
                quad,
            }
        })
        .collect()
}

fn image(app: &Studio, painter: &Painter, map: Map, item: &Item, tint: Color32) {
    let (Some(quad), Some(texture)) = (item.quad, app.texture(item.id)) else {
        return;
    };
    let mut mesh = egui::Mesh::with_texture(texture.id());
    let uv = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    for (p, (u, v)) in quad.into_iter().zip(uv) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: map.pos(p),
            uv: pos2(u, v),
            color: tint,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

fn edit(app: &mut Studio, ui: &egui::Ui, r: &egui::Response, painter: &Painter, map: Map) {
    let items = items(app, map);
    for item in &items {
        let as_image = item.quad.is_some() && app.stage == Stage::Image;
        if as_image {
            image(app, painter, map, item, Color32::WHITE);
            continue;
        }
        if app.show_image {
            image(app, painter, map, item, Color32::from_white_alpha(70));
        }
        for line in &item.lines {
            polyline(painter, map, line, item.stroke);
        }
    }

    let area = app.project.profile.drawing_area();
    let ids = app.selection();
    let free = app.movable();
    // Mehrere Ebenen: jede dünn umrandet, dazu der gemeinsame Rahmen
    if ids.len() > 1 {
        let thin = Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.5));
        for id in &ids {
            if let Some(b) = app.bounds_of(&[*id]) {
                painter.rect_stroke(map.rect(&b), 0.0, thin, StrokeKind::Outside);
            }
        }
    }
    let shown = app.project.layers.iter().any(|l| {
        let on = ids.contains(&l.id);
        on && l.visible
    });
    let bounds = app.bounds_of(&ids).filter(|_| shown);
    let handles = bounds.and_then(|b| {
        let color = if area.contains_rect(&b, 0.001) {
            theme::ACCENT
        } else {
            theme::ERROR
        };
        let px = map.rect(&b);
        painter.rect_stroke(px, 0.0, Stroke::new(1.0, color), StrokeKind::Outside);
        if free.is_empty() || app.tool == Tool::Brush {
            return None;
        }
        for c in corners(px) {
            let square = egui::Rect::from_center_size(c, vec2(7.0, 7.0));
            painter.rect_filled(square, 0.0, Color32::WHITE);
            painter.rect_stroke(square, 0.0, Stroke::new(1.0, color), StrokeKind::Outside);
        }
        Some(px)
    });

    if app.tool == Tool::Brush {
        paint(app, ui, r, painter, map);
        return;
    }
    if app.tool != Tool::Select {
        draw(app, ui, r, painter, map);
        return;
    }

    let near_handle =
        |p: Pos2| handles.is_some_and(|px| corners(px).iter().any(|c| c.distance(p) < 9.0));
    if let Some(p) = r.hover_pos()
        && let Some(px) = handles
        && near_handle(p)
    {
        let d = p - px.center();
        ui.ctx().set_cursor_icon(if d.x * d.y > 0.0 {
            CursorIcon::ResizeNwSe
        } else {
            CursorIcon::ResizeNeSw
        });
    }

    if ui.input(|i| i.key_down(Key::Space)) {
        app.view.drag = None;
        return;
    }
    let find = |p: Pos2| {
        let q = map.point(p);
        let mut top = items.iter().rev();
        top.find(|i| !i.locked && i.hit(q, map.zoom)).map(|i| i.id)
    };
    let more = ui.input(|i| i.modifiers.command || i.modifiers.shift);
    if r.clicked()
        && let Some(p) = r.interact_pointer_pos()
    {
        match (find(p), more) {
            (Some(id), true) => app.toggle_selected(id),
            (None, true) => {}
            (id, false) => app.selected = id,
        }
    }
    if r.drag_started_by(PointerButton::Primary)
        && let Some(p) = ui.input(|i| i.pointer.press_origin())
    {
        let q = map.point(p);
        if near_handle(p)
            && let Some(b) = app.bounds_of(&free)
        {
            app.view.drag = Some(Drag::Scale {
                center: b.center(),
                size: q.dist(b.center()).max(0.01),
                ids: free,
                done: 1.0,
            });
        } else {
            let inside = !more && handles.is_some_and(|px| px.contains(p));
            let hit = find(p);
            match (inside, hit, more) {
                (true, ..) | (_, None, true) => {}
                (_, Some(id), true) if !ids.contains(&id) => app.toggle_selected(id),
                (_, Some(_), true) => {}
                (_, id, false) => app.selected = id,
            }
            let ids = app.movable();
            let bounds = app.bounds_of(&ids);
            app.view.drag = match bounds.filter(|_| inside || hit.is_some()) {
                Some(bounds) => Some(Drag::Move {
                    grab: q,
                    bounds,
                    ids,
                    moved: pt(0.0, 0.0),
                }),
                None => Some(Drag::Band { start: q }),
            };
        }
    }
    let mut drag = app.view.drag.take();
    if let (Some(drag), Some(p)) = (&mut drag, r.interact_pointer_pos()) {
        let q = map.point(p);
        match drag {
            Drag::Move {
                grab,
                bounds,
                ids,
                moved,
            } if r.dragged_by(PointerButton::Primary) => {
                let mut to = q - *grab;
                let b = Rect {
                    min: bounds.min + to,
                    max: bounds.max + to,
                };
                let sheet = app.snap.then(|| app.project.paper.rect());
                to = to + snap(&b, sheet.as_ref(), app.grid, 6.0 / map.zoom);
                app.move_by(ids, to - *moved);
                *moved = to;
            }
            Drag::Scale {
                center,
                size,
                ids,
                done,
            } if r.dragged_by(PointerButton::Primary) => {
                let k = (q.dist(*center) / *size).max(0.001);
                app.scale_by(ids, *center, k / *done);
                *done = k;
            }
            Drag::Band { start } => {
                let band = Rect::around([*start, q]).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
                let px = map.rect(&band);
                painter.rect_filled(px, 0.0, theme::ACCENT.gamma_multiply(0.12));
                let edge = Stroke::new(1.0, theme::ACCENT);
                painter.rect_stroke(px, 0.0, edge, StrokeKind::Inside);
                if r.drag_stopped() {
                    let inside = app.project.layers.iter().filter(|l| {
                        let b = l.placed_bounds();
                        l.visible && !l.locked && b.is_some_and(|b| band.contains_rect(&b, 0.0))
                    });
                    let mut found: Vec<u32> = inside.map(|l| l.id).collect();
                    if more {
                        found.extend(app.selection());
                    }
                    app.select_all(found);
                }
            }
            _ => {}
        }
    }
    app.view.drag = drag.filter(|_| !r.drag_stopped());
}

/// Pinsel: blendet Teile eines Bildes aus oder lässt sie dichter zeichnen.
fn paint(app: &mut Studio, ui: &egui::Ui, r: &egui::Response, painter: &Painter, map: Map) {
    let ready = app
        .selected_layer()
        .is_some_and(|l| l.image.is_some() && l.visible && !l.locked);
    if !ready {
        if r.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::NotAllowed);
        }
        return;
    }
    if ui.input(|i| i.key_down(Key::Space)) {
        app.draft.clear();
        return;
    }
    let color = match app.brush {
        Brush::Hide => theme::ERROR,
        Brush::Dense | Brush::Second => theme::ACCENT,
        Brush::Restore | Brush::First => theme::OK,
    };
    let radius = app.brush_size / 2.0;
    let px = (radius * map.zoom) as f32;
    if let Some(p) = r.hover_pos() {
        ui.ctx().set_cursor_icon(CursorIcon::None);
        painter.circle_stroke(
            p,
            px + 1.0,
            Stroke::new(1.0, Color32::from_black_alpha(120)),
        );
        painter.circle_stroke(p, px, Stroke::new(1.5, color));
    }
    if r.drag_started_by(PointerButton::Primary)
        && let Some(p) = ui.input(|i| i.pointer.press_origin())
    {
        app.draft = vec![map.point(p)];
    }
    if r.dragged_by(PointerButton::Primary) {
        app.draft.extend(pointer_path(ui, map));
    } else if r.clicked()
        && let Some(p) = r.interact_pointer_pos()
    {
        app.draft = vec![map.point(p)];
    }
    let stroke = Stroke::new(2.0 * px, color.gamma_multiply(0.35));
    polyline(painter, map, &app.draft, stroke);
    if (r.drag_stopped() || r.clicked()) && !app.draft.is_empty() {
        let path = std::mem::take(&mut app.draft);
        let brush = app.brush;
        if let Some(l) = app.selected_layer() {
            let place = l.placement;
            let path: Vec<Point> = path.into_iter().map(|p| place.invert(p)).collect();
            if let Some(image) = &mut l.image {
                image.paint(&path, radius / place.scale.x.abs().max(1e-6), brush);
            }
        }
        app.touch();
    }
}

/// Alle Zwischenpunkte der Maus seit dem letzten Bild, nicht nur der letzte
fn pointer_path(ui: &egui::Ui, map: Map) -> Vec<Point> {
    ui.input(|i| {
        let all = i.events.iter().filter_map(|e| match e {
            egui::Event::PointerMoved(p) => Some(map.point(*p)),
            _ => None,
        });
        all.collect()
    })
}

/// Rückt einen Punkt an Blattkanten, Blattmitte oder aufs Raster.
fn snap_point(app: &Studio, p: Point, reach: f64) -> Point {
    let sheet = app.project.paper.rect();
    let axis = |v: f64, edges: [f64; 3]| {
        let near = edges
            .into_iter()
            .filter(|e| app.snap && (e - v).abs() <= reach);
        let near = near.min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()));
        near.unwrap_or(if app.grid > 0.0 {
            (v / app.grid).round() * app.grid
        } else {
            v
        })
    };
    let c = sheet.center();
    pt(
        axis(p.x, [sheet.min.x, c.x, sheet.max.x]),
        axis(p.y, [sheet.min.y, c.y, sheet.max.y]),
    )
}

/// Zeichenwerkzeuge: ziehen legt eine Form an, bei Text genügt ein Klick.
fn draw(app: &mut Studio, ui: &egui::Ui, r: &egui::Response, painter: &Painter, map: Map) {
    if r.hovered() {
        ui.ctx().set_cursor_icon(if app.tool == Tool::Text {
            CursorIcon::Text
        } else {
            CursorIcon::Crosshair
        });
    }
    if ui.input(|i| i.key_down(Key::Space)) {
        app.draft.clear();
        return;
    }
    let tool = app.tool;
    let reach = 6.0 / map.zoom;
    if tool == Tool::Text {
        if r.clicked()
            && let Some(p) = r.interact_pointer_pos()
        {
            app.add_text(snap_point(app, map.point(p), reach));
        }
        return;
    }
    let free = tool == Tool::Freehand;
    if r.drag_started_by(PointerButton::Primary)
        && let Some(p) = ui.input(|i| i.pointer.press_origin())
    {
        let p = map.point(p);
        app.draft = vec![if free { p } else { snap_point(app, p, reach) }];
    }
    if r.dragged_by(PointerButton::Primary)
        && let Some(&start) = app.draft.first()
        && let Some(p) = r.interact_pointer_pos()
    {
        if free {
            app.draft.extend(pointer_path(ui, map));
        } else {
            let p = snap_point(app, map.point(p), reach);
            let p = match (ui.input(|i| i.modifiers.shift), tool) {
                (false, _) => p,
                (_, Tool::Line) => shape::straight(start, p),
                _ => shape::square(start, p),
            };
            app.draft = vec![start, p];
        }
    }
    let line = match (tool, app.draft.as_slice()) {
        (Tool::Rectangle, &[a, b]) => shape::rectangle(a, b),
        (Tool::Ellipse, &[a, b]) => shape::ellipse(a, b, 0.02),
        (_, points) => points.to_vec(),
    };
    let pen = app.project.pens.iter().find(|p| p.id == app.drawing_pen());
    if let Some(pen) = pen {
        polyline(painter, map, &line, pen_stroke(pen.color, pen.width, map));
    }
    if r.drag_stopped() {
        app.draft.clear();
        let line = if free {
            plotter_core::method::simplify(&line, 0.05)
        } else {
            line
        };
        // Ein verrutschter Klick ist keine Form.
        if plotter_core::geom::length(&line) * map.zoom > 4.0 {
            let name = text::TOOLS.iter().find(|t| t.0 == tool).map_or("", |t| t.1);
            app.add_shape(name, vec![line], free);
            if !free {
                app.tool = Tool::Select;
            }
        }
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
    let until = app.player.time.filter(|_| app.stage == Stage::Preview);
    let end = until.unwrap_or(f64::INFINITY);
    let here = until.and_then(|t| e.trace.position(t));
    let pen_at = until.and_then(|t| e.trace.pen_position(t));
    for s in &e.trace.strokes {
        let done = s.times.partition_point(|&t| t <= end);
        if done == 0 {
            break;
        }
        let (color, width) = e
            .pens
            .get(s.pen)
            .map_or(([0; 3], 0.5), |p| (p.color, p.width));
        let stroke = pen_stroke(color, width, map);
        if done == s.points.len() {
            polyline(painter, map, &s.points, stroke);
        } else {
            let mut part = s.points[..done].to_vec();
            part.extend(pen_at);
            polyline(painter, map, &part, stroke);
        }
    }
    if app.show_travel {
        for (&(a, b), &(from, to)) in e.trace.travels.iter().zip(&e.trace.travel_times) {
            if from > end {
                break;
            }
            let b = if to > end { pen_at.unwrap_or(b) } else { b };
            painter.line_segment([map.pos(a), map.pos(b)], Stroke::new(1.0, theme::TRAVEL));
        }
    }
    if let (Some(p), Some(pen)) = (here, pen_at) {
        // Gefüllt heißt abgesenkt. Das Kreuz ist die Düse.
        let at = map.pos(pen);
        let ring = Stroke::new(2.0, theme::ACCENT);
        if p.z < app.project.profile.z_up() - 0.5 {
            painter.circle_filled(at, 5.0, theme::ACCENT);
        }
        painter.circle_stroke(at, 7.0, ring);
        let n = map.pos(pt(p.x, p.y));
        let thin = Stroke::new(1.0, theme::MUTED);
        painter.line_segment([n - vec2(6.0, 0.0), n + vec2(6.0, 0.0)], thin);
        painter.line_segment([n - vec2(0.0, 6.0), n + vec2(0.0, 6.0)], thin);
    }
    if until.is_some() {
        return;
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

fn overlay(app: &Studio, ui: &egui::Ui, r: &egui::Response, painter: &Painter, map: Map) {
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
    } else if app.project.layers.is_empty() && app.stage != Stage::Calibrate {
        let paper = app.project.paper.rect();
        let at = map.pos(paper.center());
        let font = FontId::proportional(14.0);
        painter.text(
            at,
            Align2::CENTER_CENTER,
            text::EMPTY,
            font,
            Color32::from_gray(150),
        );
    }
}
