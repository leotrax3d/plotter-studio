//! Geschwungene Skizzenlinien: Jeder Zug beginnt an einer dunklen Stelle, folgt dem, was
//! noch fehlt, und zieht seine Tinte vom Bild ab.

use super::{Cancelled, Control, Field, Random, simplify};
use crate::geom::{Point, Polyline, pt};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    /// Strichbreite, bestimmt die nötige Linienlänge
    pub line: f64,
    pub density: f64,
    /// Weite eines Schwungs, mm
    pub reach: f64,
    /// 0 frei geschwungen, 1 bleibt streng im Dunklen
    pub clarity: f64,
    /// Lagen übereinander: mehr wirkt wilder
    pub layers: f64,
    pub max_length: f64,
    pub seed: u32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            line: 0.5,
            density: 1.0,
            reach: 5.0,
            clarity: 0.6,
            layers: 1.3,
            max_length: 300.0,
            seed: 1,
        }
    }
}

struct Paper {
    /// Was noch fehlt
    rest: Vec<f32>,
    /// Halbe Breite, auf der ein Strich hier wirkt
    reach: Vec<f32>,
    nx: usize,
    ny: usize,
    cell: f64,
    half: Point,
}

impl Paper {
    fn index(&self, p: Point) -> Option<(usize, usize)> {
        let (x, y) = (
            (p.x + self.half.x) / self.cell,
            (p.y + self.half.y) / self.cell,
        );
        let ok = x >= 0.0 && y >= 0.0 && x < self.nx as f64 && y < self.ny as f64;
        ok.then_some((x as usize, y as usize))
    }

    /// Mittel über eine Strecke, außerhalb zählt voll dagegen
    fn along(&self, a: Point, b: Point) -> f64 {
        let n = (a.dist(b) / self.cell).ceil().max(1.0) as usize;
        let mut sum = 0.0;
        for k in 1..=n {
            let p = a + (b - a) * (k as f64 / n as f64);
            sum += match self.index(p) {
                Some((x, y)) => f64::from(self.rest[y * self.nx + x]),
                None => -4.0,
            };
        }
        sum / n as f64
    }

    /// Verteilt die Tinte eines Strichs auf seine Umgebung.
    fn draw(&mut self, a: Point, b: Point, line: f64) {
        let d = a.dist(b);
        let n = (d / self.cell).ceil().max(1.0) as usize;
        let ink = line * d / n as f64;
        for k in 1..=n {
            let p = a + (b - a) * (k as f64 / n as f64);
            let Some((cx, cy)) = self.index(p) else {
                continue;
            };
            let r = f64::from(self.reach[cy * self.nx + cx]);
            let m = (r / self.cell).ceil() as usize;
            let (x0, x1) = (cx.saturating_sub(m), (cx + m).min(self.nx - 1));
            let (y0, y1) = (cy.saturating_sub(m), (cy + m).min(self.ny - 1));
            let hit = |x: usize, y: usize| {
                let (dx, dy) = (x as f64 - cx as f64, y as f64 - cy as f64);
                dx.hypot(dy) * self.cell <= r
            };
            // Nur wo noch etwas fehlt, sonst verschwinden helle Ränder neben dunklen Flächen.
            let mut cells = Vec::new();
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if hit(x, y) && self.rest[y * self.nx + x] > 0.0 || (x, y) == (cx, cy) {
                        cells.push(y * self.nx + x);
                    }
                }
            }
            let part = ink / (cells.len() as f64 * self.cell * self.cell);
            for i in cells {
                self.rest[i] -= part as f32;
            }
        }
    }
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    const TILE: usize = 6;
    /// Darunter gilt eine Stelle als fertig.
    const DONE: f64 = 0.04;
    let line = p.line.clamp(0.05, 5.0);
    let size = f.size();
    let half = size * 0.5;
    let cell = (line * 0.6).max((size.x * size.y / 1_500_000.0).sqrt());
    let nx = (size.x / cell).ceil().max(1.0) as usize;
    let ny = (size.y / cell).ceil().max(1.0) as usize;
    let clarity = p.clarity.clamp(0.0, 1.0);
    let mut paper = Paper {
        rest: Vec::with_capacity(nx * ny),
        reach: Vec::with_capacity(nx * ny),
        nx,
        ny,
        cell,
        half,
    };
    let mut ink = 0.0;
    for i in 0..nx * ny {
        let at = pt((i % nx) as f64 + 0.5, (i / nx) as f64 + 0.5) * cell - half;
        let dark = f.mean_darkness(at, cell);
        // Striche liegen zufällig übereinander. Für den Tonwert braucht es deshalb mehr
        // Tinte, als die Fläche fassen würde, bei Schwarz ein Vielfaches.
        let want = -(1.0 - 0.88 * dark).ln() * p.density.clamp(0.05, 3.0);
        ink += want * cell * cell;
        // Weiß stößt ab, je heller, desto mehr.
        let white = clarity * 1.5 * (1.0 - dark / 0.08).max(0.0);
        paper.rest.push((want - white) as f32);
        let r = line * p.layers.clamp(1.0, 8.0) / (2.0 * want.clamp(0.02, 1.0));
        paper.reach.push(r.clamp(cell * 0.5, 5.0) as f32);
    }
    let budget = ink / line;
    let (tx, ty) = (nx.div_ceil(TILE), ny.div_ceil(TILE));
    let tile = |paper: &Paper, t: usize| -> f64 {
        let (x0, y0) = ((t % tx) * TILE, (t / tx) * TILE);
        let (mut sum, mut n) = (0.0, 0);
        for y in y0..(y0 + TILE).min(ny) {
            for x in x0..(x0 + TILE).min(nx) {
                sum += f64::from(paper.rest[y * nx + x]);
                n += 1;
            }
        }
        sum / f64::from(n.max(1))
    };
    let mut random = Random::new(p.seed);
    let mut open: Vec<usize> = (0..tx * ty).filter(|&t| tile(&paper, t) > DONE).collect();
    let mut lines = Vec::new();
    let mut drawn = 0.0;
    let reach = p.reach.max(2.0 * line);
    let mut idle = 0;
    while !open.is_empty() && drawn < budget && idle < 20_000 {
        ctl.check()?;
        ctl.set_progress((drawn / budget) as f32);
        // Die dunkelste aus einer Stichprobe, das streut die Züge übers Bild.
        let mut best = (DONE, None);
        for _ in 0..40 {
            if open.is_empty() {
                break;
            }
            let k = (random.next() * open.len() as f64) as usize;
            let v = tile(&paper, open[k]);
            if v <= DONE {
                open.swap_remove(k);
            } else if v > best.0 {
                best = (v, Some(open[k]));
            }
        }
        let Some(t) = best.1 else {
            continue;
        };
        let (x0, y0) = ((t % tx) * TILE, (t / tx) * TILE);
        let mut at = (f32::MIN, pt(0.0, 0.0));
        for y in y0..(y0 + TILE).min(ny) {
            for x in x0..(x0 + TILE).min(nx) {
                let v = paper.rest[y * nx + x];
                if v > at.0 {
                    at = (v, pt(x as f64 + 0.5, y as f64 + 0.5) * cell - half);
                }
            }
        }
        let start = at.1;
        let mut points = vec![start];
        let mut heading = random.next() * TAU;
        let mut total = 0.0;
        while total < p.max_length.max(reach) {
            let from = points[points.len() - 1];
            let turn = if points.len() == 1 { PI } else { 1.35 };
            let mut choice = (DONE * 0.7, None);
            for _ in 0..40 {
                let a = heading + (random.next() * 2.0 - 1.0) * turn;
                let l = reach * (0.4 + 0.6 * random.next());
                let to = from + pt(a.cos(), a.sin()) * l;
                // Lange Schwünge leicht bevorzugt, sonst zittert die Linie.
                let v = paper.along(from, to) * (0.75 + 0.25 * l / reach);
                if v > choice.0 {
                    choice = (v, Some((to, a, l)));
                }
            }
            let Some((to, a, l)) = choice.1 else {
                break;
            };
            paper.draw(from, to, line);
            points.push(to);
            heading = a;
            total += l;
        }
        if points.len() < 2 {
            // Zu klein für einen Schwung: als erledigt abhaken
            idle += 1;
            open.retain(|&o| o != t);
            continue;
        }
        drawn += total;
        lines.push(swing(&points, half));
    }
    Ok(lines)
}

/// Runder Zug durch alle Punkte (Catmull-Rom)
fn swing(p: &[Point], half: Point) -> Polyline {
    let mut out = vec![p[0]];
    for i in 1..p.len() {
        let (b, c) = (p[i - 1], p[i]);
        let a = if i > 1 { p[i - 2] } else { b };
        let d = p.get(i + 1).copied().unwrap_or(c);
        let n = (b.dist(c) / 0.4).ceil().clamp(2.0, 60.0) as usize;
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let (t2, t3) = (t * t, t * t * t);
            let q = b * 2.0
                + (c - a) * t
                + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2
                + (b * 3.0 - a - c * 3.0 + d) * t3;
            let q = q * 0.5;
            out.push(pt(q.x.clamp(-half.x, half.x), q.y.clamp(-half.y, half.y)));
        }
    }
    simplify(&out, 0.03)
}
