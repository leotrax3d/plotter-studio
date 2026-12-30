//! Bausteine der Eigenschaftsleisten.

use crate::app::Tool;
use crate::{text, theme};
use eframe::egui::{
    self, Align2, Color32, DragValue, FontId, Pos2, Rect, Response, Sense, Shape, Slider, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use std::ops::RangeInclusive;

const LABEL: f32 = 92.0;
const HEIGHT: f32 = 21.0;

/// Einklappbarer Abschnitt mit durchgehender Kopfzeile.
pub fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(title);
    let mut open = ui.data_mut(|d| *d.get_temp_mut_or(id, true));
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, title));
    if r.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    let p = ui.painter();
    p.rect_filled(rect, 0.0, theme::HEADER);
    p.hline(rect.x_range(), rect.top(), Stroke::new(1.0, theme::LINE));
    let c = pos2(rect.left() + 12.0, rect.center().y);
    let arrow = if open {
        [vec2(-3.5, -2.0), vec2(3.5, -2.0), vec2(0.0, 2.5)]
    } else {
        [vec2(-2.0, -3.5), vec2(2.5, 0.0), vec2(-2.0, 3.5)]
    };
    let points = arrow.map(|v| c + v).to_vec();
    p.add(Shape::convex_polygon(points, theme::MUTED, Stroke::NONE));
    let at = pos2(rect.left() + 23.0, c.y);
    p.text(
        at,
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.5),
        theme::TEXT,
    );
    if open {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 5.0;
                add(ui);
            });
    }
}

/// Beschriftung links, Eingabe füllt den Rest.
pub fn row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(LABEL, HEIGHT), Sense::hover());
        let font = FontId::proportional(12.5);
        ui.painter().with_clip_rect(rect).text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            label,
            font,
            theme::MUTED,
        );
        ui.name_inputs(label, add)
    })
    .inner
}

pub struct Unit {
    pub suffix: &'static str,
    pub speed: f64,
    pub decimals: usize,
}

pub const MM: Unit = Unit {
    suffix: " mm",
    speed: 0.25,
    decimals: 2,
};
pub const FINE: Unit = Unit {
    suffix: " mm",
    speed: 0.01,
    decimals: 2,
};
pub const TIMES: Unit = Unit {
    suffix: "",
    speed: 0.02,
    decimals: 2,
};
pub const DEG: Unit = Unit {
    suffix: "°",
    speed: 0.5,
    decimals: 1,
};
pub const MM_S: Unit = Unit {
    suffix: " mm/s",
    speed: 0.5,
    decimals: 1,
};
pub const MM_S2: Unit = Unit {
    suffix: " mm/s²",
    speed: 25.0,
    decimals: 0,
};

fn comma(v: f64, decimals: RangeInclusive<usize>) -> String {
    let s = egui::emath::format_with_decimals_in_range(v, decimals);
    s.replace('.', ",")
}

fn field(ui: &mut Ui, w: f32, prefix: &str, v: &mut f64, r: RangeInclusive<f64>, u: &Unit) -> bool {
    let d = DragValue::new(v)
        .range(r)
        .speed(u.speed)
        .max_decimals(u.decimals)
        .custom_formatter(comma)
        .custom_parser(text::parse_number)
        .prefix(prefix)
        .suffix(u.suffix);
    ui.add_sized([w, HEIGHT], d).changed()
}

pub fn value(ui: &mut Ui, label: &str, v: &mut f64, r: RangeInclusive<f64>, u: &Unit) -> bool {
    row(ui, label, |ui| {
        let w = ui.available_width();
        field(ui, w, "", v, r, u)
    })
}

/// Zwei gleich breite Felder nebeneinander.
pub fn pair(
    ui: &mut Ui,
    label: &str,
    names: [&str; 2],
    v: [&mut f64; 2],
    r: RangeInclusive<f64>,
    u: &Unit,
) -> bool {
    row(ui, label, |ui| {
        let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        let mut changed = false;
        for (n, v) in names.into_iter().zip(v) {
            changed |= field(ui, w, &format!("{n}  "), v, r.clone(), u);
        }
        changed
    })
}

pub fn slider<N: egui::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    v: &mut N,
    range: RangeInclusive<N>,
    decimals: usize,
    suffix: &str,
) -> bool {
    row(ui, label, |ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 72.0).max(40.0);
        ui.spacing_mut().interact_size.x = 64.0;
        let s = Slider::new(v, range)
            .max_decimals(decimals)
            .custom_formatter(comma)
            .custom_parser(text::parse_number)
            .suffix(suffix);
        ui.add(s).changed()
    })
}

pub fn check(ui: &mut Ui, v: &mut bool, label: &str) -> bool {
    ui.checkbox(v, label).changed()
}

/// Umschalter mit gleich breiten Feldern.
pub fn segments<T: PartialEq + Copy>(ui: &mut Ui, v: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        let w = (ui.available_width() - options.len() as f32 + 1.0) / options.len() as f32;
        for (o, label) in options {
            let b = egui::Button::new(*label)
                .selected(*v == *o)
                .corner_radius(2)
                .truncate();
            if ui.add_sized([w, 23.0], b).clicked() && *v != *o {
                *v = *o;
                changed = true;
            }
        }
    });
    changed
}

pub fn wide_button(ui: &mut Ui, label: &str, primary: bool, enabled: bool) -> Response {
    let mut b = egui::Button::new(label);
    if primary && enabled {
        b = b.fill(ui.visuals().selection.bg_fill);
    }
    let size = [ui.available_width(), 26.0];
    ui.add_enabled_ui(enabled, |ui| ui.add_sized(size, b)).inner
}

/// Farbfeld, etwa vor einem Stift- oder Ebenennamen
pub fn swatch(ui: &mut Ui, color: [u8; 3]) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, HEIGHT), Sense::hover());
    let r = Rect::from_center_size(rect.center(), vec2(11.0, 11.0));
    let [red, g, b] = color;
    ui.painter()
        .rect_filled(r, 2.0, Color32::from_rgb(red, g, b));
    let edge = Stroke::new(1.0, Color32::from_gray(110));
    ui.painter().rect_stroke(r, 2.0, edge, StrokeKind::Inside);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Eye(bool),
    Lock(bool),
    Trash,
    Copy,
    Up,
    Down,
    Plus,
    Close,
    Panes(usize),
    Link,
    Tool(Tool),
    Play,
    Pause,
    /// Senkrecht? und Lage 0, 1, 2
    Align(bool, usize),
}

/// Kleiner gezeichneter Knopf. `name` ist Hinweis und Name für Bildschirmleser.
pub fn icon(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(20.0, HEIGHT), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let dim = matches!(icon, Icon::Eye(false) | Icon::Lock(false));
    let color = match (r.hovered(), dim) {
        (true, _) => Color32::WHITE,
        (_, true) => Color32::from_gray(90),
        _ => theme::MUTED,
    };
    draw_icon(ui.painter(), rect.center(), icon, Stroke::new(1.3, color));
    r.on_hover_text(name)
}

/// Werkzeugknopf mit Auswahlzustand
pub fn tool(ui: &mut Ui, kind: Tool, name: &str, key: &str, on: bool) -> Response {
    toggle(ui, Icon::Tool(kind), name, on).on_hover_text(format!("{name}  {key}"))
}

/// Gezeichneter Knopf mit Auswahlzustand
pub fn toggle(ui: &mut Ui, icon: Icon, name: &str, on: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, name));
    let fill = match (on, r.hovered()) {
        (true, _) => ui.visuals().selection.bg_fill,
        (_, true) => ui.visuals().widgets.hovered.weak_bg_fill,
        _ => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, 3.0, fill);
    let color = if on { Color32::WHITE } else { theme::TEXT };
    let stroke = Stroke::new(1.4, color);
    draw_icon(ui.painter(), rect.center(), icon, stroke);
    r
}

fn draw_tool(p: &egui::Painter, c: Pos2, tool: Tool, s: Stroke) {
    let line = |points: &[(f32, f32)]| {
        let points = points.iter().map(|&(x, y)| c + vec2(x, y));
        p.line(points.collect(), s);
    };
    match tool {
        Tool::Select => line(&[
            (-4.0, -7.0),
            (-4.0, 5.0),
            (-1.0, 2.3),
            (1.2, 6.8),
            (3.0, 6.0),
            (0.9, 1.6),
            (4.8, 1.4),
            (-4.0, -7.0),
        ]),
        Tool::Freehand => {
            let wave = |i: i32| {
                let t = i as f32 / 16.0;
                (-7.0 + 14.0 * t, 5.0 * (t * 9.0).sin() * (0.4 + 0.6 * t))
            };
            line(&(0..=16).map(wave).collect::<Vec<_>>());
        }
        Tool::Line => line(&[(-6.0, 6.0), (6.0, -6.0)]),
        Tool::Rectangle => {
            let r = Rect::from_center_size(c, vec2(13.0, 10.0));
            p.rect_stroke(r, 0.0, s, StrokeKind::Middle);
        }
        Tool::Ellipse => {
            p.add(egui::epaint::EllipseShape::stroke(c, vec2(7.0, 5.0), s));
        }
        Tool::Text => {
            line(&[(-5.0, -4.0), (-5.0, -6.0), (5.0, -6.0), (5.0, -4.0)]);
            line(&[(0.0, -6.0), (0.0, 6.0)]);
            line(&[(-2.0, 6.0), (2.0, 6.0)]);
        }
        Tool::Brush => {
            line(&[(6.5, -6.5), (0.5, 0.5)]);
            line(&[
                (0.5, 0.5),
                (-3.0, 0.8),
                (-4.2, 4.5),
                (-6.5, 6.0),
                (-2.0, 6.0),
                (0.8, 3.6),
                (0.5, 0.5),
            ]);
        }
    }
}

fn draw_icon(p: &egui::Painter, c: Pos2, icon: Icon, s: Stroke) {
    match icon {
        Icon::Eye(on) => {
            let arc = |k: f32| {
                let q = |i: i32| {
                    let t = i as f32 / 8.0 * 2.0 - 1.0;
                    c + vec2(t * 6.5, k * 4.2 * (1.0 - t * t))
                };
                (0..=8).map(q).collect::<Vec<_>>()
            };
            p.line(arc(-1.0), s);
            p.line(arc(1.0), s);
            if on {
                p.circle_filled(c, 2.0, s.color);
            } else {
                p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], s);
            }
        }
        Icon::Lock(on) => {
            let body = Rect::from_center_size(c + vec2(0.0, 2.0), vec2(9.0, 6.5));
            p.rect_stroke(body, 1.0, s, StrokeKind::Middle);
            // Offen steht der Bügel nach rechts versetzt.
            let x = if on { 0.0 } else { 4.5 };
            let arc = (0..=8).map(|i| {
                let t = std::f32::consts::PI * i as f32 / 8.0;
                c + vec2(x - 2.8 * t.cos(), -2.6 - 3.0 * t.sin())
            });
            let mut points = vec![c + vec2(x - 2.8, -1.2)];
            points.extend(arc);
            points.push(c + vec2(x + 2.8, if on { -1.2 } else { -2.6 }));
            p.line(points, s);
        }
        Icon::Copy => {
            for d in [-1.6, 1.6] {
                let r = Rect::from_center_size(c + vec2(d, d), vec2(7.0, 8.0));
                if d > 0.0 {
                    p.rect_filled(r, 1.0, theme::PANEL);
                }
                p.rect_stroke(r, 1.0, s, StrokeKind::Middle);
            }
        }
        Icon::Up | Icon::Down => {
            let k = if matches!(icon, Icon::Up) { 1.0 } else { -1.0 };
            p.line_segment([c + vec2(0.0, 4.5 * k), c + vec2(0.0, -4.5 * k)], s);
            let tip = [vec2(-3.5, -1.0), vec2(0.0, -4.5), vec2(3.5, -1.0)];
            p.line(tip.map(|v| c + vec2(v.x, v.y * k)).to_vec(), s);
        }
        Icon::Tool(tool) => draw_tool(p, c, tool, s),
        Icon::Play => {
            let tip = [vec2(-3.5, -5.0), vec2(5.0, 0.0), vec2(-3.5, 5.0)];
            let points = tip.map(|v| c + v).to_vec();
            p.add(Shape::convex_polygon(points, s.color, Stroke::NONE));
        }
        Icon::Pause => {
            for x in [-2.8, 2.8] {
                let bar = Rect::from_center_size(c + vec2(x, 0.0), vec2(2.8, 10.0));
                p.rect_filled(bar, 0.5, s.color);
            }
        }
        Icon::Close => {
            p.line_segment([c - vec2(3.8, 3.8), c + vec2(3.8, 3.8)], s);
            p.line_segment([c + vec2(-3.8, 3.8), c + vec2(3.8, -3.8)], s);
        }
        Icon::Panes(n) => {
            let r = Rect::from_center_size(c, vec2(15.0, 11.0));
            p.rect_stroke(r, 1.0, s, StrokeKind::Middle);
            for i in 1..n {
                let x = r.left() + r.width() * i as f32 / n as f32;
                p.vline(x, r.y_range(), s);
            }
        }
        Icon::Link => {
            for x in [-3.4, 3.4] {
                let r = Rect::from_center_size(c + vec2(x, 0.0), vec2(7.6, 5.6));
                p.rect_stroke(r, 2.8, s, StrokeKind::Middle);
            }
        }
        Icon::Plus => {
            p.line_segment([c - vec2(4.5, 0.0), c + vec2(4.5, 0.0)], s);
            p.line_segment([c - vec2(0.0, 4.5), c + vec2(0.0, 4.5)], s);
        }
        Icon::Align(vertical, at) => {
            let turn = |x: f32, y: f32| c + if vertical { vec2(y, x) } else { vec2(x, y) };
            let edge = [-6.0, 0.0, 6.0][at];
            p.line_segment([turn(edge, -6.5), turn(edge, 6.5)], s);
            for (y, len) in [(-2.8, 10.0), (2.8, 6.0)] {
                let from = [-4.5, -len / 2.0, 4.5 - len][at];
                let bar = Rect::from_two_pos(turn(from, y - 1.3), turn(from + len, y + 1.3));
                p.rect_filled(bar, 0.5, s.color);
            }
        }
        Icon::Trash => {
            let body = Rect::from_center_size(c + vec2(0.0, 1.5), vec2(7.0, 8.0));
            p.rect_stroke(body, 1.0, s, StrokeKind::Middle);
            p.line_segment([c + vec2(-5.5, -4.0), c + vec2(5.5, -4.0)], s);
            p.line_segment([c + vec2(-1.8, -5.8), c + vec2(1.8, -5.8)], s);
        }
    }
}
