//! Verfahren, die aus einem Graustufenbild Linien machen.

pub mod centerline;
pub mod contour;
pub mod dots;
pub mod flow;
pub mod hatch;
pub mod sketch;
pub mod waves;

use crate::geom::{Point, Polyline, length, pt};
use crate::raster::Gray;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Method {
    Sketch(sketch::Params),
    Contour(contour::Params),
    Hatch(hatch::Params),
    Centerline(centerline::Params),
    Waves(waves::Params),
    Dots(dots::Params),
    Flow(flow::Params),
}

impl Method {
    /// Folgt das Verfahren Kanten im Bild? Nur dann gibt es Treppen zu glätten.
    pub fn follows_edges(&self) -> bool {
        matches!(
            self,
            Self::Sketch(_) | Self::Contour(_) | Self::Centerline(_)
        )
    }
}

impl Default for Method {
    fn default() -> Self {
        Self::Sketch(sketch::Params::default())
    }
}

/// Wiederholbarer Zufall (SplitMix64). Gleicher Startwert, gleiche Zeichnung.
pub(crate) struct Random(u64);

impl Random {
    pub fn new(seed: u32) -> Self {
        Self(u64::from(seed))
    }
    /// 0 bis unter 1
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Abbruch und Fortschritt einer laufenden Berechnung.
#[derive(Debug, Clone, Default)]
pub struct Control {
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
}

/// Die Berechnung wurde abgebrochen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl Control {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn check(&self) -> Result<(), Cancelled> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }
    /// 0 bis 1
    pub fn set_progress(&self, p: f32) {
        self.progress.store((p * 1000.0) as u32, Ordering::Relaxed);
    }
    pub fn progress(&self) -> f32 {
        self.progress.load(Ordering::Relaxed) as f32 / 1000.0
    }
}

/// Bild mit Maßstab. Der Ursprung liegt in der Bildmitte, Y zeigt nach oben.
pub struct Field<'a> {
    pub gray: &'a Gray,
    pub mm_per_px: f64,
}

impl Field<'_> {
    pub fn size(&self) -> Point {
        pt(self.gray.width as f64, self.gray.height as f64) * self.mm_per_px
    }
    /// Bildpunkte in mm
    pub fn to_mm(&self, x: f64, y: f64) -> Point {
        let s = self.size();
        pt(
            x * self.mm_per_px - s.x / 2.0,
            s.y / 2.0 - y * self.mm_per_px,
        )
    }
    /// Helligkeit an einer Stelle in mm, außerhalb weiß
    pub fn brightness(&self, p: Point) -> f32 {
        let s = self.size();
        let (x, y) = (p.x + s.x / 2.0, s.y / 2.0 - p.y);
        self.gray.sample(x / self.mm_per_px, y / self.mm_per_px)
    }
}

pub fn run(method: &Method, field: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    ctl.check()?;
    match method {
        Method::Sketch(p) => sketch::run(p, field, ctl),
        Method::Contour(p) => contour::run(p, field, ctl),
        Method::Hatch(p) => hatch::run(p, field, ctl),
        Method::Centerline(p) => centerline::run(p, field, ctl),
        Method::Waves(p) => waves::run(p, field, ctl),
        Method::Dots(p) => dots::run(p, field, ctl),
        Method::Flow(p) => flow::run(p, field, ctl),
    }
}

/// Entfernt Punkte, die höchstens `tol` neben der verbleibenden Linie liegen (Douglas-Peucker).
pub fn simplify(line: &[Point], tol: f64) -> Polyline {
    if line.len() < 3 {
        return line.to_vec();
    }
    let mut keep = vec![false; line.len()];
    keep[0] = true;
    keep[line.len() - 1] = true;
    let mut stack = vec![(0, line.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let (p, d) = (line[a], line[b] - line[a]);
        let mut far = (0.0, a);
        for (i, &q) in line.iter().enumerate().take(b).skip(a + 1) {
            let t = ((q - p).dot(d) / d.dot(d).max(1e-18)).clamp(0.0, 1.0);
            let dist = (p + d * t).dist(q);
            if dist > far.0 {
                far = (dist, i);
            }
        }
        if far.0 > tol {
            keep[far.1] = true;
            stack.extend([(a, far.1), (far.1, b)]);
        }
    }
    let kept = line.iter().zip(keep).filter(|(_, k)| *k);
    kept.map(|(p, _)| *p).collect()
}

pub(crate) fn drop_short(lines: &mut Vec<Polyline>, min: f64) {
    lines.retain(|l| length(l) >= min);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vereinfachen_haelt_die_toleranz() {
        let line: Polyline = (0..=1000)
            .map(|i| {
                let t = f64::from(i) * 0.01;
                pt(t * 3.0, t.sin() * 5.0)
            })
            .collect();
        let s = simplify(&line, 0.05);
        assert!(s.len() < 60 && s[0] == line[0] && s.last() == line.last());
        for p in &line {
            let near = s.windows(2).any(|w| {
                let d = w[1] - w[0];
                let t = ((*p - w[0]).dot(d) / d.dot(d)).clamp(0.0, 1.0);
                (w[0] + d * t).dist(*p) <= 0.0501
            });
            assert!(near);
        }
    }
}
