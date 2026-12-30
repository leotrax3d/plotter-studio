//! Gefüllte Flächen aus Vektorgrafiken schraffieren.

use crate::geom::{Point, Polyline, pt};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Eine gefüllte Fläche. Ringe gelten als geschlossen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub rings: Arc<Vec<Polyline>>,
    pub even_odd: bool,
    /// Eigene Fläche oder eine fremde, die darüberliegt und verdeckt
    pub own: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fill {
    /// In Malreihenfolge, unten zuerst
    pub areas: Arc<Vec<Area>>,
    /// Linien ohne Schraffur
    pub outline: Arc<Vec<Polyline>>,
    pub on: bool,
    pub show_outline: bool,
    /// Linienabstand auf dem Papier in mm
    pub spacing: f64,
    /// Abstand aus der Strichbreite ableiten
    pub fit: bool,
    /// Deckung 0 bis 1, gilt nur mit `fit`
    pub density: f64,
    /// Grad
    pub angle: f64,
    pub cross: bool,
    /// Stand, zu dem die Linien der Ebene gehören
    #[serde(skip)]
    pub(crate) built: Option<Key>,
}

/// Alles, wovon die Schraffur abhängt, samt Maßstab der Ebene
pub(crate) type Key = (bool, bool, f64, f64, bool, f64);

impl Fill {
    pub fn new(areas: Vec<Area>, outline: Vec<Polyline>, density: f64) -> Self {
        Self {
            areas: Arc::new(areas),
            outline: Arc::new(outline),
            on: true,
            show_outline: true,
            spacing: 0.6,
            fit: true,
            density: density.clamp(0.1, 1.0),
            angle: 45.0,
            cross: false,
            built: None,
        }
    }

    pub(crate) fn key(&self, scale: f64) -> Key {
        (
            self.on,
            self.show_outline,
            self.spacing,
            self.angle,
            self.cross,
            scale,
        )
    }

    /// Gleiche Einstellungen und Flächen?
    pub fn same(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.areas, &o.areas)
            && self.key(1.0) == o.key(1.0)
            && (self.fit, self.density) == (o.fit, o.density)
    }

    /// Eigene Flächen, für den Umriss der Ebene
    pub(crate) fn points(&self) -> impl Iterator<Item = &Point> {
        let own = self.areas.iter().filter(|a| a.own);
        own.flat_map(|a| a.rings.iter()).flatten()
    }

    /// Linien in Objektkoordinaten. `scale` ist die spätere Vergrößerung.
    pub(crate) fn lines(&self, scale: f64) -> Vec<Polyline> {
        let mut out = Vec::new();
        if self.show_outline || !self.on {
            out.extend(self.outline.iter().cloned());
        }
        if self.on {
            let spacing = self.spacing.max(0.1) / scale.max(1e-6);
            hatch(&mut out, &self.areas, spacing, self.angle);
            if self.cross {
                hatch(&mut out, &self.areas, spacing, self.angle + 90.0);
            }
        }
        out
    }
}

type Spans = Vec<(f64, f64)>;

fn hatch(out: &mut Vec<Polyline>, areas: &[Area], spacing: f64, angle: f64) {
    /// Mehr Zeilen hat keine sinnvolle Zeichnung.
    const MAX_ROWS: f64 = 20_000.0;
    let (s, c) = angle.to_radians().sin_cos();
    let turn = |p: Point| pt(p.x * c + p.y * s, p.y * c - p.x * s);
    let back = |p: Point| pt(p.x * c - p.y * s, p.x * s + p.y * c);
    let own = areas.iter().filter(|a| a.own);
    let ys = own
        .flat_map(|a| a.rings.iter())
        .flatten()
        .map(|&p| turn(p).y);
    let (lo, hi) = ys.fold((f64::MAX, f64::MIN), |(a, b), y| (a.min(y), b.max(y)));
    if !(hi > lo && hi.is_finite() && lo.is_finite()) {
        return;
    }
    let spacing = spacing.max((hi - lo) / MAX_ROWS);
    // Zeilen liegen fest im Raster, so passen benachbarte Flächen zusammen.
    let first = (lo / spacing).floor() as i64;
    let rows = ((hi / spacing).ceil() as i64 - first).max(1) as usize;
    let y_of = |row: usize| ((first + row as i64) as f64 + 0.5) * spacing;
    let mut covered: Vec<Spans> = vec![Vec::new(); rows];
    for a in areas {
        let mut hits: Vec<Vec<(f64, i32)>> = vec![Vec::new(); rows];
        for ring in a.rings.iter().filter(|r| r.len() > 2) {
            for i in 0..ring.len() {
                let (p, q) = (turn(ring[i]), turn(ring[(i + 1) % ring.len()]));
                let (a, b, way) = if p.y < q.y { (p, q, 1) } else { (q, p, -1) };
                let row = |y: f64| (y / spacing - 0.5).ceil() as i64 - first;
                let from = row(a.y).max(0);
                for k in from..row(b.y).min(rows as i64) {
                    let t = (y_of(k as usize) - a.y) / (b.y - a.y);
                    hits[k as usize].push((a.x + (b.x - a.x) * t, way));
                }
            }
        }
        for (have, mut hits) in covered.iter_mut().zip(hits) {
            if hits.is_empty() {
                continue;
            }
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut spans: Spans = Vec::new();
            let mut wind = 0;
            for w in hits.windows(2) {
                wind += if a.even_odd { 1 } else { w[0].1 };
                let inside = if a.even_odd { wind % 2 != 0 } else { wind != 0 };
                if inside {
                    match spans.last_mut() {
                        Some(l) if l.1 >= w[0].0 => l.1 = w[1].0,
                        _ => spans.push((w[0].0, w[1].0)),
                    }
                }
            }
            *have = if a.own {
                union(have, &spans)
            } else {
                subtract(have, &spans)
            };
        }
    }
    for (row, spans) in covered.iter().enumerate() {
        let y = y_of(row);
        let long = spans.iter().filter(|s| s.1 - s.0 > spacing * 0.3);
        let mut lines: Vec<Polyline> = long
            .map(|&(a, b)| vec![back(pt(a, y)), back(pt(b, y))])
            .collect();
        // Jede zweite Zeile rückwärts, das spart Leerwege.
        if row % 2 == 1 {
            lines.reverse();
            lines.iter_mut().for_each(|l| l.reverse());
        }
        out.extend(lines);
    }
}

fn union(a: &Spans, b: &Spans) -> Spans {
    let mut all: Spans = a.iter().chain(b).copied().collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Spans = Vec::new();
    for s in all {
        match out.last_mut() {
            Some(l) if l.1 >= s.0 => l.1 = l.1.max(s.1),
            _ => out.push(s),
        }
    }
    out
}

fn subtract(a: &Spans, b: &Spans) -> Spans {
    let mut out = Vec::new();
    for &(mut from, to) in a {
        for &(x, y) in b {
            if y <= from || x >= to {
                continue;
            }
            if x > from {
                out.push((from, x));
            }
            from = y;
        }
        if from < to {
            out.push((from, to));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::length;

    fn square(x: f64, y: f64, w: f64) -> Polyline {
        vec![
            pt(x, y),
            pt(x + w, y),
            pt(x + w, y + w),
            pt(x, y + w),
            pt(x, y),
        ]
    }

    fn area(rings: Vec<Polyline>, even_odd: bool, own: bool) -> Area {
        Area {
            rings: Arc::new(rings),
            even_odd,
            own,
        }
    }

    /// Bedeckte Fläche in mm²
    fn cover(areas: Vec<Area>, angle: f64) -> f64 {
        let mut out = Vec::new();
        hatch(&mut out, &areas, 0.1, angle);
        out.iter().map(|l| length(l)).sum::<f64>() * 0.1
    }

    #[test]
    fn loch_und_verdeckung() {
        let near = |a: f64, b: f64| assert!((a - b).abs() < b * 0.02, "{a} {b}");
        for angle in [0.0, 45.0, 90.0, 17.0] {
            let ring = vec![square(0.0, 0.0, 20.0), square(5.0, 5.0, 10.0)];
            near(cover(vec![area(ring.clone(), true, true)], angle), 300.0);
            // Gleicher Umlaufsinn: Bei „nonzero“ ist das innere Quadrat kein Loch.
            near(cover(vec![area(ring, false, true)], angle), 400.0);
            let below = area(vec![square(0.0, 0.0, 20.0)], false, true);
            let above = area(vec![square(10.0, 0.0, 20.0)], false, false);
            near(cover(vec![below.clone(), above.clone()], angle), 200.0);
            // Liegt die fremde Fläche darunter, verdeckt sie nichts.
            near(cover(vec![above, below.clone()], angle), 400.0);
            // Überlappende eigene Flächen werden nicht doppelt schraffiert.
            let other = area(vec![square(10.0, 0.0, 20.0)], false, true);
            near(cover(vec![below, other], angle), 600.0);
        }
    }
}
