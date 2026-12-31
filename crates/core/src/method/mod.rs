//! Verfahren, die aus einem Graustufenbild Linien machen.

pub mod centerline;
pub mod contour;
pub mod curves;
pub mod dots;
pub mod effects;
pub mod flow;
pub mod halftone;
pub mod hatch;
pub mod letters;
pub mod loops;
pub mod mesh;
pub mod relief;
pub mod sketch;
pub mod spiral;
pub mod tiles;
mod tour;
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
    Spiral(spiral::Params),
    Halftone(halftone::Params),
    Relief(relief::Params),
    Loops(loops::Params),
    Mesh(mesh::Params),
    Tiles(tiles::Params),
    Letters(letters::Params),
    Curves(curves::Params),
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

impl Method {
    /// Strichabstand passend zur Strichbreite. Beim Standardstift mit 0,5 mm ergeben sich
    /// die Standardwerte der Verfahren.
    pub fn fit_pen(&mut self, width: f64) {
        let mm = |k: f64, lo: f64, hi: f64| ((width * k * 100.0).round() / 100.0).clamp(lo, hi);
        match self {
            Self::Sketch(p) => p.spacing = mm(1.2, 0.3, 5.0),
            Self::Hatch(p) => p.spacing = mm(3.0, 0.3, 8.0),
            Self::Waves(p) => {
                p.spacing = mm(5.0, 0.5, 10.0);
                p.wavelength = mm(3.2, 0.5, 10.0);
            }
            Self::Flow(p) => p.spacing = mm(1.6, 0.3, 5.0),
            Self::Spiral(p) => {
                p.spacing = mm(5.0, 0.5, 10.0);
                p.wavelength = mm(3.2, 0.5, 10.0);
            }
            Self::Halftone(p) => {
                p.spacing = mm(5.0, 0.5, 20.0);
                p.line = mm(1.0, 0.1, 5.0);
            }
            Self::Relief(p) => p.spacing = mm(4.0, 0.3, 10.0),
            Self::Loops(p) => {
                p.spacing = mm(6.0, 0.5, 15.0);
                p.pitch = mm(1.6, 0.2, 5.0);
            }
            Self::Tiles(p) => p.spacing = mm(2.0, 0.3, 10.0),
            // Wie viele Punkte es braucht, hängt auch vom Bild ab, das rechnet das Verfahren.
            Self::Dots(p) => p.line = width,
            Self::Mesh(p) => p.line = width,
            Self::Curves(p) => p.line = width,
            Self::Contour(_) | Self::Centerline(_) | Self::Letters(_) => {}
        }
    }

    pub fn has_spacing(&self) -> bool {
        !matches!(
            self,
            Self::Contour(_)
                | Self::Centerline(_)
                | Self::Dots(dots::Params { connect: false, .. })
                | Self::Letters(_)
        )
    }
}

/// Gespeicherte Einstellungen eines Verfahrens
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub method: Method,
    pub smooth: crate::smooth::Settings,
    /// Abstände an die Strichbreite anpassen
    pub fit: bool,
    #[serde(default)]
    pub effects: effects::Effects,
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
    /// 0 weiß, 1 schwarz
    pub(crate) fn darkness(&self, p: Point) -> f64 {
        1.0 - f64::from(self.brightness(p))
    }
    /// Mittel über ein Quadrat um `p`
    pub(crate) fn mean_darkness(&self, p: Point, side: f64) -> f64 {
        let n = ((side / self.mm_per_px).ceil() as i32).clamp(2, 12);
        let at = |k: i32| ((f64::from(k) + 0.5) / f64::from(n) - 0.5) * side;
        let sum: f64 = (0..n * n)
            .map(|k| self.darkness(p + pt(at(k % n), at(k / n))))
            .sum();
        sum / f64::from(n * n)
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
        Method::Spiral(p) => spiral::run(p, field, ctl),
        Method::Halftone(p) => halftone::run(p, field, ctl),
        Method::Relief(p) => relief::run(p, field, ctl),
        Method::Loops(p) => loops::run(p, field, ctl),
        Method::Mesh(p) => mesh::run(p, field, ctl),
        Method::Tiles(p) => tiles::run(p, field, ctl),
        Method::Letters(p) => letters::run(p, field, ctl),
        Method::Curves(p) => curves::run(p, field, ctl),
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

/// Behält nur, was `open` erlaubt, geprüft alle `step` mm. Kurze Reste entfallen.
pub(crate) fn clip(lines: Vec<Polyline>, step: f64, open: impl Fn(Point) -> bool) -> Vec<Polyline> {
    const LEAST: f64 = 0.8;
    let mut out = Vec::new();
    for line in lines {
        let Some(&first) = line.first() else {
            continue;
        };
        let mut part = if open(first) { vec![first] } else { Vec::new() };
        let mut whole = !part.is_empty();
        for w in line.windows(2) {
            let n = (w[0].dist(w[1]) / step).ceil().max(1.0) as usize;
            let mut before = w[0];
            for i in 1..=n {
                let p = w[0] + (w[1] - w[0]) * (i as f64 / n as f64);
                match (open(p), part.is_empty()) {
                    (true, true) => part.push(p),
                    (false, false) => {
                        part.push(before);
                        whole = false;
                        let done = std::mem::take(&mut part);
                        out.extend((length(&done) >= LEAST).then_some(done));
                    }
                    _ => {}
                }
                before = p;
            }
            if !part.is_empty() && part.last() != Some(&w[1]) {
                part.push(w[1]);
            }
        }
        if whole || length(&part) >= LEAST {
            out.extend((!part.is_empty()).then_some(part));
        }
    }
    out
}

pub(crate) fn drop_short(lines: &mut Vec<Polyline>, min: f64) {
    lines.retain(|l| length(l) >= min);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neue_verfahren_folgen_der_helligkeit() {
        let all = [
            Method::Spiral(spiral::Params {
                skip_white: true,
                ..Default::default()
            }),
            Method::Spiral(spiral::Params {
                skip_white: true,
                rings: true,
                ..Default::default()
            }),
            Method::Halftone(halftone::Params::default()),
            Method::Halftone(halftone::Params {
                fill: true,
                shape: halftone::Shape::Square,
                ..Default::default()
            }),
            Method::Relief(relief::Params {
                skip_white: true,
                ..Default::default()
            }),
            Method::Loops(loops::Params::default()),
            Method::Mesh(mesh::Params::default()),
            Method::Mesh(mesh::Params {
                style: mesh::Style::Cells,
                ..Default::default()
            }),
            Method::Mesh(mesh::Params {
                style: mesh::Style::Tree,
                ..Default::default()
            }),
            Method::Tiles(tiles::Params::default()),
            Method::Tiles(tiles::Params {
                style: tiles::Style::Squares,
                ..Default::default()
            }),
            Method::Letters(letters::Params::default()),
            Method::Mesh(mesh::Params {
                line: 0.5,
                ..Default::default()
            }),
            Method::Halftone(halftone::Params {
                free: true,
                ..Default::default()
            }),
        ];
        // Oben weiß, unten von links nach rechts immer dunkler
        let gray = Gray::new(160, 120, |x, y| match (x, y) {
            (_, 0..60) => 1.0,
            (0..80, _) => 0.7,
            _ => 0.1,
        });
        let f = Field {
            gray: &gray,
            mm_per_px: 0.5,
        };
        for m in all {
            let lines = run(&m, &f, &Control::default()).unwrap();
            assert_eq!(lines, run(&m, &f, &Control::default()).unwrap());
            let (mut light, mut dark, mut white) = (0.0, 0.0, 0.0);
            for l in &lines {
                for p in l {
                    assert!(p.x.abs() <= 40.0001 && p.y.abs() <= 30.0001, "{m:?} {p:?}");
                }
                for w in l.windows(2) {
                    let c = (w[0] + w[1]) * 0.5;
                    let part = match (c.x, c.y) {
                        (_, 14.0..) => &mut white,
                        (..0.0, _) => &mut light,
                        _ => &mut dark,
                    };
                    *part += w[0].dist(w[1]);
                }
            }
            if !matches!(m, Method::Relief(_)) {
                assert!(dark > 1.2 * light && light > 0.0, "{m:?} {light} {dark}");
                assert_eq!(white, 0.0, "{m:?}");
            }
            assert!(!lines.is_empty(), "{m:?}");
            // Ganz weiß heißt leer, winzige Bilder dürfen nichts umwerfen.
            for (w, h, v) in [(50, 40, 1.0), (1, 1, 0.0), (3, 90, 0.2)] {
                let gray = Gray::new(w, h, |_, _| v);
                let f = Field {
                    gray: &gray,
                    mm_per_px: 0.5,
                };
                let lines = run(&m, &f, &Control::default()).unwrap();
                assert!(v < 1.0 || lines.is_empty(), "{m:?}");
                assert!(lines.iter().flatten().all(|p| p.is_finite()));
            }
        }
    }

    #[test]
    fn linienlaenge_trifft_den_tonwert() {
        let connect = |line| {
            Method::Dots(dots::Params {
                connect: true,
                line,
                ..Default::default()
            })
        };
        let mesh = |style| {
            Method::Mesh(mesh::Params {
                style,
                line: 0.3,
                ..Default::default()
            })
        };
        let all = [
            connect(0.3),
            mesh(mesh::Style::Triangles),
            mesh(mesh::Style::Cells),
            Method::Halftone(halftone::Params {
                free: true,
                line: 0.3,
                shape: halftone::Shape::Square,
                ..Default::default()
            }),
            Method::Curves(curves::Params {
                line: 0.3,
                ..Default::default()
            }),
        ];
        let mut bad = Vec::new();
        for m in all {
            for dark in [0.2, 0.5, 0.8] {
                let gray = Gray::new(120, 100, |_, _| 1.0 - dark);
                let f = Field {
                    gray: &gray,
                    mm_per_px: 0.5,
                };
                let lines = run(&m, &f, &Control::default()).unwrap();
                let ink = lines.iter().map(|l| length(l)).sum::<f64>() * 0.3 / 3000.0;
                // Skizzenlinien überdecken sich, die brauchen im Dunklen mehr.
                let want = match m {
                    Method::Curves(_) => -(1.0 - 0.88 * f64::from(dark)).ln(),
                    _ => f64::from(dark),
                };
                let ratio = ink / want;
                if !(0.8..1.2).contains(&ratio) {
                    bad.push(format!("{m:?} {dark} {ratio}"));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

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
