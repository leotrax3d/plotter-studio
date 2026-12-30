//! Flowfield: Linien folgen einem weichen Zufallsfeld, im Dunkeln liegen sie dichter.

use super::{Cancelled, Control, Field, Random, simplify};
use crate::geom::{Point, Polyline, length, pt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    /// Abstand bei Schwarz, mm
    pub spacing: f64,
    /// Größe der Wirbel, mm
    pub scale: f64,
    /// Wie stark sich die Richtung ändert
    pub twist: f64,
    pub max_length: f64,
    pub min_length: f64,
    pub seed: u32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            spacing: 0.8,
            scale: 45.0,
            twist: 1.0,
            max_length: 60.0,
            min_length: 2.0,
            seed: 1,
        }
    }
}

/// Weiches Rauschen zwischen 0 und 1
fn noise(x: f64, y: f64, seed: u32) -> f64 {
    let corner = |i: i64, j: i64| {
        let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ u64::from(seed).wrapping_mul(0x1656_67B1_9E37_79F9);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((h ^ (h >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    };
    let (i, j) = (x.floor(), y.floor());
    let ease = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (ease(x - i), ease(y - j));
    let (i, j) = (i as i64, j as i64);
    let mix = |a: f64, b: f64, t: f64| a + (b - a) * t;
    mix(
        mix(corner(i, j), corner(i + 1, j), u),
        mix(corner(i, j + 1), corner(i + 1, j + 1), u),
        v,
    )
}

/// Schon gezeichnete Punkte im Raster
struct Taken {
    cells: Vec<Vec<Point>>,
    nx: i64,
    ny: i64,
    size: f64,
    half: Point,
}

impl Taken {
    fn cell(&self, p: Point) -> (i64, i64) {
        let d = (p + self.half) * (1.0 / self.size);
        (
            (d.x as i64).clamp(0, self.nx - 1),
            (d.y as i64).clamp(0, self.ny - 1),
        )
    }
    fn free(&self, p: Point, d: f64) -> bool {
        let (cx, cy) = self.cell(p);
        let r = (d / self.size).ceil() as i64;
        for y in (cy - r).max(0)..=(cy + r).min(self.ny - 1) {
            for x in (cx - r).max(0)..=(cx + r).min(self.nx - 1) {
                let cell = &self.cells[(y * self.nx + x) as usize];
                if cell.iter().any(|q| q.dist(p) < d) {
                    return false;
                }
            }
        }
        true
    }
    fn add(&mut self, p: Point) {
        let (x, y) = self.cell(p);
        self.cells[(y * self.nx + x) as usize].push(p);
    }
}

pub(super) struct Streams {
    pub half: Point,
    pub spacing: f64,
    pub max_length: f64,
    pub min_length: f64,
    pub seed: u32,
    /// Vorhandene Linien, zu denen `clearance` Abstand bleibt
    pub avoid: Vec<Polyline>,
    pub clearance: f64,
}

/// Legt Linien entlang eines Richtungsfelds. `gap` ist der nötige Abstand an einer Stelle
/// oder `None`, wo nichts hingehört. Das Vorzeichen der Richtung ist egal.
pub(super) fn streamlines(
    p: &Streams,
    gap: impl Fn(Point) -> Option<f64>,
    direction: impl Fn(Point) -> Point,
    ctl: &Control,
) -> Result<Vec<Polyline>, Cancelled> {
    let (spacing, half) = (p.spacing, p.half);
    let size = half * 2.0;
    let step = (spacing * 0.5).min(0.4);
    let empty = || Taken {
        nx: (size.x / spacing) as i64 + 1,
        ny: (size.y / spacing) as i64 + 1,
        cells: vec![
            Vec::new();
            ((size.x / spacing) as usize + 1) * ((size.y / spacing) as usize + 1)
        ],
        size: spacing,
        half,
    };
    let (mut taken, mut walls) = (empty(), empty());
    for w in p.avoid.iter().flat_map(|l| l.windows(2)) {
        let n = (w[0].dist(w[1]) / (spacing * 0.4)).ceil().max(1.0) as usize;
        for k in 0..=n {
            walls.add(w[0] + (w[1] - w[0]) * (k as f64 / n as f64));
        }
    }
    let open = |q: Point| p.avoid.is_empty() || walls.free(q, p.clearance);

    let mut random = Random::new(p.seed);
    let mut seeds: Vec<Point> = (0..taken.nx * taken.ny)
        .map(|i| {
            let (x, y) = ((i % taken.nx) as f64, (i / taken.nx) as f64);
            pt(x + random.next(), y + random.next()) * spacing - half
        })
        .collect();
    for i in (1..seeds.len()).rev() {
        seeds.swap(i, (random.next() * (i + 1) as f64) as usize);
    }

    let steps = (p.max_length / step / 2.0).max(2.0) as usize;
    let mut out = Vec::new();
    for (n, &seed) in seeds.iter().enumerate() {
        if n % 64 == 0 {
            ctl.check()?;
            ctl.set_progress(n as f32 / seeds.len() as f32);
        }
        if !gap(seed).is_some_and(|d| taken.free(seed, d)) || !open(seed) {
            continue;
        }
        let trace = |sign: f64| {
            let mut line = Vec::new();
            let mut at = seed;
            let mut heading = direction(seed) * sign;
            // Weiter in die Richtung, die zur bisherigen passt
            let follow = |q: Point, heading: Point| {
                let d = direction(q);
                if d.dot(heading) < 0.0 { d * -1.0 } else { d }
            };
            for _ in 0..steps {
                let mid = at + follow(at, heading) * (step / 2.0);
                let next = follow(mid, heading);
                // An Knicken im Feld endet der Strich.
                if next.dot(heading) < 0.7 {
                    break;
                }
                at = at + next * step;
                heading = next;
                // Entlang der Linie darf es etwas enger werden, sonst reißt sie ständig ab.
                if !gap(at).is_some_and(|d| taken.free(at, d * 0.6)) || !open(at) {
                    break;
                }
                line.push(at);
            }
            line
        };
        let mut line = trace(-1.0);
        line.reverse();
        line.push(seed);
        line.extend(trace(1.0));
        if length(&line) >= p.min_length.max(step) {
            line.iter().for_each(|&q| taken.add(q));
            out.push(simplify(&line, 0.02));
        }
    }
    Ok(out)
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let half = f.size() * 0.5;
    let streams = Streams {
        half,
        spacing: p.spacing.max(0.2),
        max_length: p.max_length,
        min_length: p.min_length,
        seed: p.seed,
        avoid: Vec::new(),
        clearance: 0.0,
    };
    let gap = |q: Point| {
        let dark = 1.0 - f64::from(f.brightness(q));
        let inside = q.x.abs() <= half.x && q.y.abs() <= half.y;
        (inside && dark > 0.04).then(|| streams.spacing / dark.max(0.12))
    };
    let direction = |q: Point| {
        let s = p.scale.max(1.0);
        let n = noise(q.x / s, q.y / s, p.seed)
            + 0.35 * noise(q.x / s * 2.3, q.y / s * 2.3, p.seed ^ 0x5bd1);
        let a = n * std::f64::consts::TAU * p.twist;
        pt(a.cos(), a.sin())
    };
    streamlines(&streams, gap, direction, ctl)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::Gray;

    #[test]
    fn dichte_und_grenzen() {
        let gray = Gray::new(100, 50, |x, _| if x < 50 { 0.0 } else { 0.7 });
        let f = Field {
            gray: &gray,
            mm_per_px: 1.0,
        };
        let l = run(&Params::default(), &f, &Control::default()).unwrap();
        assert!(
            l.iter()
                .flatten()
                .all(|p| p.x.abs() <= 50.0 && p.y.abs() <= 25.0)
        );
        let side = |left: bool| -> f64 {
            let w = l.iter().flat_map(|l| l.windows(2));
            let w = w.filter(|w| (w[0].x < 0.0) == left);
            w.map(|w| w[0].dist(w[1])).sum()
        };
        assert!(
            side(true) > 2.0 * side(false),
            "{} {}",
            side(true),
            side(false)
        );
        assert_eq!(l, run(&Params::default(), &f, &Control::default()).unwrap());
    }
}
