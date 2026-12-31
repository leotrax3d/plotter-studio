//! Fährt den eingelesenen G-Code nach: Bewegungen, Striche, Zeiten.

use super::coords::nozzle_to_pen;
use super::parse::Command;
use super::stops::{HOME_POINT, Stop, TOUCH_COMMAND};
use crate::doc::Pen;
use crate::geom::{Point, Polyline, length, pt};
use crate::profile::{HeightMode, PRESS_WARN, Profile, TOUCH_Z};

/// Rundungsspielraum für Vergleiche von G-Code-Zahlen
pub const EPS: f64 = 0.002;

/// Z-Höhen eines Stifts, Korrektur eingerechnet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PenZ {
    pub contact: f64,
    pub down: f64,
    pub up: f64,
    /// Stift relativ zur Düse
    pub offset: Point,
}

impl PenZ {
    pub fn new(p: &Profile, pen: &Pen) -> Self {
        let z_offset = match p.height {
            // Jeder Stift misst sich selbst ein.
            HeightMode::Touch => 0.0,
            _ => pen.z_offset,
        };
        Self {
            contact: p.contact() + z_offset,
            down: p.contact() - pen.press.unwrap_or(p.press) + z_offset,
            up: p.z_up() + z_offset,
            offset: p.offset + pen.offset,
        }
    }

    pub fn press(&self) -> f64 {
        self.contact - self.down
    }

    /// Größter Andruck ohne Warnung und Sperre
    pub fn max_press(&self, p: &Profile) -> f64 {
        let spring = (p.press_limit() - 0.1).min(PRESS_WARN);
        (self.contact - p.min_z()).min(spring).max(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pos {
    /// Düse
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// Eine Bewegung. Unbekannte Startachsen (nach dem Homing) sind `NaN`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    /// Index in der Befehlsliste
    pub command: usize,
    pub line: usize,
    pub rapid: bool,
    pub from: Pos,
    pub to: Pos,
    /// mm/s
    pub feed: f64,
    /// Zahl der bisherigen Bedienhinweise (`M0`)
    pub pauses: usize,
    pub start_time: f64,
    pub duration: f64,
}

impl Move {
    pub fn moves_xy(&self) -> bool {
        differs(self.from.x, self.to.x) || differs(self.from.y, self.to.y)
    }
    pub fn moves_z(&self) -> bool {
        differs(self.from.z, self.to.z)
    }
}

/// Unbekannt nach unbekannt ist keine Bewegung, unbekannt nach bekannt schon.
fn differs(a: f64, b: f64) -> bool {
    a.is_nan() != b.is_nan() || (a - b).abs() >= 1e-9
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    /// Index des Stifts in Zeichenreihenfolge
    pub pen: usize,
    pub points: Polyline,
    /// Zeitpunkt, zu dem jeder Punkt erreicht ist
    pub times: Vec<f64>,
    /// Tiefste Düsenhöhe
    pub z: f64,
    pub line: usize,
}

impl Stroke {
    /// Rest des Strichs ab einem Zeitpunkt, `None`, wenn er dann fertig ist
    pub fn after(&self, time: f64) -> Option<Polyline> {
        let done = self.times.partition_point(|&t| t <= time);
        if done == 0 {
            return Some(self.points.clone());
        }
        let (&b, &to) = self.points.get(done).zip(self.times.get(done))?;
        let (a, from) = (self.points[done - 1], self.times[done - 1]);
        let mut line = vec![a + (b - a) * ((time - from) / (to - from).max(1e-9))];
        line.extend(&self.points[done..]);
        Some(line)
    }
}

/// Kennzahlen einer Datei
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stats {
    /// mm
    pub draw: f64,
    pub travel: f64,
    pub lifts: usize,
    /// Sekunden, ohne Wartezeit beim Kassettenwechsel
    pub time: f64,
}

#[derive(Debug, Clone, Default)]
pub struct Trace {
    pub moves: Vec<Move>,
    /// In Stiftkoordinaten
    pub strokes: Vec<Stroke>,
    pub travels: Vec<(Point, Point)>,
    /// Beginn und Ende jeder Leerfahrt
    pub travel_times: Vec<(f64, f64)>,
    /// Lage jedes Stifts relativ zur Düse
    offsets: Vec<Point>,
}

impl Trace {
    /// `stops`: welche Hinweise der Reihe nach erwartet werden
    pub fn new(commands: &[Command], profile: &Profile, pen_z: &[PenZ], stops: &[Stop]) -> Self {
        let mut t = Trace {
            moves: moves(commands),
            offsets: pen_z.iter().map(|z| z.offset).collect(),
            ..Trace::default()
        };
        plan_times(&mut t.moves, profile.accel.max(1.0));
        // Nur ein Kassettenhinweis wechselt den Stift, Einstellen und Testlauf nicht.
        let same: Vec<bool> = stops.iter().map(|s| !s.changes_pen()).collect();
        for m in &mut t.moves {
            m.pauses -= same.iter().take(m.pauses).filter(|s| **s).count();
        }
        t.collect_strokes(pen_z);
        t
    }

    pub fn total_time(&self) -> f64 {
        self.moves.last().map_or(0.0, |m| m.start_time + m.duration)
    }

    pub fn stats(&self) -> Stats {
        Stats {
            draw: self.strokes.iter().map(|s| length(&s.points)).sum(),
            travel: self.travels.iter().map(|(a, b)| a.dist(*b)).sum(),
            lifts: self.strokes.len(),
            time: self.total_time(),
        }
    }

    /// Beginn und Dauer je Stift, ab dem Einsetzen seiner Kassette
    pub fn pen_times(&self, pens: usize) -> Vec<(f64, f64)> {
        let at = |pauses: usize| {
            let i = self.moves.partition_point(|m| m.pauses < pauses);
            let next = self.moves.get(i).map(|m| m.start_time);
            next.unwrap_or_else(|| self.total_time())
        };
        (1..=pens).map(|i| (at(i), at(i + 1) - at(i))).collect()
    }

    /// Düse zu einem Zeitpunkt. `None`, solange die Lage nach dem Homing unbekannt ist.
    pub fn position(&self, time: f64) -> Option<Pos> {
        let i = self.moves.partition_point(|m| m.start_time <= time);
        let m = self.moves.get(i.checked_sub(1)?)?;
        let t = if m.duration > 0.0 {
            ((time - m.start_time) / m.duration).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let mix = |a: f64, b: f64| if a.is_finite() { a + (b - a) * t } else { b };
        let p = Pos {
            x: mix(m.from.x, m.to.x),
            y: mix(m.from.y, m.to.y),
            z: mix(m.from.z, m.to.z),
        };
        (p.x.is_finite() && p.y.is_finite()).then_some(p)
    }

    /// Stiftspitze zu einem Zeitpunkt
    pub fn pen_position(&self, time: f64) -> Option<Point> {
        let p = self.position(time)?;
        let i = self.moves.partition_point(|m| m.start_time <= time);
        let pen = self.moves.get(i.checked_sub(1)?)?.pauses.saturating_sub(1);
        let offset = self.offsets.get(pen).or(self.offsets.last())?;
        Some(nozzle_to_pen(pt(p.x, p.y), *offset))
    }

    /// Zeitpunkt, zu dem der Stift einer Stelle am nächsten kommt, höchstens `reach` entfernt.
    /// Liegen mehrere Striche übereinander, zählt der letzte.
    pub fn time_at(&self, p: Point, reach: f64) -> Option<f64> {
        let mut best = (reach, None);
        for s in &self.strokes {
            for (w, t) in s.points.windows(2).zip(s.times.windows(2)) {
                let d = w[1] - w[0];
                let k = ((p - w[0]).dot(d) / d.dot(d).max(1e-12)).clamp(0.0, 1.0);
                let dist = (w[0] + d * k).dist(p);
                if dist <= best.0 {
                    best = (dist, Some(t[0] + (t[1] - t[0]) * k));
                }
            }
        }
        best.1
    }

    fn collect_strokes(&mut self, pen_z: &[PenZ]) {
        let mut current: Option<Stroke> = None;
        for m in &self.moves {
            let Some(pen) = m.pauses.checked_sub(1) else {
                continue;
            };
            let Some(z) = pen_z.get(pen).or(pen_z.last()) else {
                continue;
            };
            let pen_at = |p: Pos| nozzle_to_pen(pt(p.x, p.y), z.offset);
            let lowered = m.to.z < z.up - EPS;
            if lowered && current.is_none() {
                current = Some(Stroke {
                    pen,
                    points: vec![pen_at(m.from)],
                    times: vec![m.start_time],
                    z: m.to.z,
                    line: m.line,
                });
            }
            if let Some(s) = &mut current
                && lowered
            {
                s.z = s.z.min(m.to.z);
            }
            if m.moves_xy() {
                match &mut current {
                    Some(s) => {
                        s.points.push(pen_at(m.to));
                        s.times.push(m.start_time + m.duration);
                    }
                    None if m.from.x.is_finite() && m.from.y.is_finite() => {
                        self.travels.push((pen_at(m.from), pen_at(m.to)));
                        self.travel_times
                            .push((m.start_time, m.start_time + m.duration));
                    }
                    None => {}
                }
            }
            if !lowered {
                self.strokes.extend(current.take());
            }
        }
        self.strokes.extend(current);
    }
}

fn moves(commands: &[Command]) -> Vec<Move> {
    let mut pos = Pos {
        x: f64::NAN,
        y: f64::NAN,
        z: f64::NAN,
    };
    let mut feed = f64::NAN;
    let mut taster = pt(0.0, 0.0);
    let mut pauses = 0;
    let mut out = Vec::new();
    for (i, c) in commands.iter().enumerate() {
        if c.is('M', 0) || c.is('M', 1) {
            pauses += 1;
        } else if c.is('M', 851) {
            taster = pt(
                c.word('X').unwrap_or(taster.x),
                c.word('Y').unwrap_or(taster.y),
            );
        } else if c.raw == TOUCH_COMMAND {
            // Nur Z: Die Firmware fährt zum festen Punkt, verschoben um den Taster.
            let n = HOME_POINT - taster;
            pos = Pos {
                x: n.x,
                y: n.y,
                z: TOUCH_Z,
            };
        } else if c.is('G', 28) || c.is('G', 29) {
            // Wo der Kopf danach genau steht, legt die Firmware fest.
            pos = Pos {
                x: f64::NAN,
                y: f64::NAN,
                z: f64::NAN,
            };
        } else if c.is('G', 0) || c.is('G', 1) {
            if let Some(f) = c.word('F') {
                feed = f / 60.0;
            }
            let to = Pos {
                x: c.word('X').unwrap_or(pos.x),
                y: c.word('Y').unwrap_or(pos.y),
                z: c.word('Z').unwrap_or(pos.z),
            };
            if ['X', 'Y', 'Z'].iter().any(|&w| c.word(w).is_some()) {
                out.push(Move {
                    command: i,
                    line: c.line,
                    rapid: c.is('G', 0),
                    from: pos,
                    to,
                    feed,
                    pauses,
                    start_time: 0.0,
                    duration: 0.0,
                });
            }
            pos = to;
        }
    }
    out
}

/// Schätzt Zeiten mit Beschleunigung und Abbremsen an Ecken.
fn plan_times(moves: &mut [Move], accel: f64) {
    let delta = |m: &Move| {
        let d = |a: f64, b: f64| if a.is_finite() { b - a } else { 0.0 };
        [
            d(m.from.x, m.to.x),
            d(m.from.y, m.to.y),
            d(m.from.z, m.to.z),
        ]
    };
    let len = |d: [f64; 3]| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let speed = |m: &Move| if m.feed > 0.0 { m.feed } else { 1.0 };
    let n = moves.len();
    // Tempo an der Grenze vor Bewegung i
    let mut v = vec![0.0f64; n + 1];
    for i in 1..n {
        let (a, b) = (delta(&moves[i - 1]), delta(&moves[i]));
        let (la, lb) = (len(a), len(b));
        if la > 1e-9 && lb > 1e-9 && moves[i].pauses == moves[i - 1].pauses {
            let cos = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (la * lb);
            v[i] = speed(&moves[i - 1]).min(speed(&moves[i])) * cos.max(0.0);
        }
    }
    for i in 0..n {
        let reach = (v[i] * v[i] + 2.0 * accel * len(delta(&moves[i]))).sqrt();
        v[i + 1] = v[i + 1].min(reach);
    }
    for i in (0..n).rev() {
        let reach = (v[i + 1] * v[i + 1] + 2.0 * accel * len(delta(&moves[i]))).sqrt();
        v[i] = v[i].min(reach);
    }
    let mut time = 0.0;
    for (i, m) in moves.iter_mut().enumerate() {
        let (l, (v0, v1)) = (len(delta(m)), (v[i], v[i + 1]));
        let peak = speed(m)
            .min((accel * l + (v0 * v0 + v1 * v1) / 2.0).sqrt())
            .max(v0)
            .max(v1)
            .max(1e-6);
        let ramps = (2.0 * peak * peak - v0 * v0 - v1 * v1) / (2.0 * accel);
        m.start_time = time;
        m.duration = (2.0 * peak - v0 - v1) / accel + (l - ramps).max(0.0) / peak;
        time += m.duration;
    }
}
