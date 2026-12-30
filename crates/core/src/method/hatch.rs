//! Schraffur und Kreuzschraffur: Je dunkler, desto mehr Lagen.

use super::{Cancelled, Control, Field};
use crate::geom::{Polyline, pt};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    /// Linienabstand einer Lage in mm
    pub spacing: f64,
    /// Grad
    pub angle: f64,
    /// Zahl der Lagen
    pub levels: u32,
    /// Lagen gegeneinander drehen statt versetzen
    pub cross: bool,
    pub min_length: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            spacing: 1.5,
            angle: 45.0,
            levels: 4,
            cross: true,
            min_length: 0.8,
        }
    }
}

/// Drehung je Lage bei Kreuzschraffur
const TURNS: [f64; 4] = [0.0, 90.0, 45.0, 135.0];

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let spacing = p.spacing.max(0.1);
    let levels = p.levels.clamp(1, 8);
    let radius = f.size().len() / 2.0;
    let count = (radius / spacing).ceil() as i32 + 1;
    let step = (f.mm_per_px * 0.5).clamp(0.05, 0.5);

    let rows: Vec<(u32, i32)> = (0..levels)
        .flat_map(|l| (-count..=count).map(move |i| (l, i)))
        .collect();
    let done = AtomicUsize::new(0);
    let parts: Result<Vec<Vec<Polyline>>, Cancelled> = rows
        .par_iter()
        .map(|&(level, i)| {
            ctl.check()?;
            let (turn, shift) = if p.cross {
                // Ab der fünften Lage dieselben Richtungen, um halben Abstand versetzt
                (TURNS[level as usize % 4], f64::from(level / 4) * 0.5)
            } else {
                (0.0, interleave(level))
            };
            let (s, c) = (p.angle + turn).to_radians().sin_cos();
            let offset = (f64::from(i) + shift) * spacing;
            let at = |t: f64| pt(c * t - s * offset, s * t + c * offset);
            // Lage 0 deckt alles außer Weiß ab, die letzte nur fast Schwarzes.
            let limit = 1.0 - (level as f32 + 0.5) / levels as f32;
            let mut lines = Vec::new();
            let mut start: Option<f64> = None;
            let n = (2.0 * radius / step).ceil() as i32;
            for k in 0..=n + 1 {
                let t = -radius + f64::from(k) * step;
                let dark = k <= n && f.brightness(at(t)) < limit;
                match (dark, start) {
                    (true, None) => start = Some(t),
                    (false, Some(a)) => {
                        let b = t - step;
                        if b - a >= p.min_length.max(step) {
                            lines.push(vec![at(a), at(b)]);
                        }
                        start = None;
                    }
                    _ => {}
                }
            }
            // Jede zweite Zeile rückwärts, das spart Leerwege.
            if i % 2 != 0 {
                lines.reverse();
                lines.iter_mut().for_each(|l| l.reverse());
            }
            let d = done.fetch_add(1, Ordering::Relaxed) + 1;
            ctl.set_progress(d as f32 / rows.len() as f32);
            Ok(lines)
        })
        .collect();
    Ok(parts?.concat())
}

/// Versatz, bei dem jede neue Lage in die größte Lücke fällt: 0, 1/2, 1/4, 3/4, 1/8 …
fn interleave(level: u32) -> f64 {
    f64::from(level.reverse_bits()) / 2f64.powi(32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::length;
    use crate::raster::Gray;

    fn total(v: f32, p: &Params) -> f64 {
        let gray = Gray::new(100, 80, |_, _| v);
        let f = Field {
            gray: &gray,
            mm_per_px: 0.5,
        };
        let lines = run(p, &f, &Control::default()).unwrap();
        for q in lines.iter().flatten() {
            assert!(q.x.abs() <= 25.001 && q.y.abs() <= 20.001);
        }
        lines.iter().map(|l| length(l)).sum()
    }

    #[test]
    fn dunkler_heisst_mehr_strich() {
        for cross in [false, true] {
            let p = Params {
                cross,
                ..Params::default()
            };
            let t = [1.0, 0.7, 0.4, 0.0].map(|v| total(v, &p));
            assert_eq!(t[0], 0.0);
            assert!(t.windows(2).all(|w| w[1] > w[0]), "{t:?}");
            // Schwarz: vier Lagen, Fläche / Abstand je Lage
            let expect = 4.0 * 50.0 * 40.0 / p.spacing;
            assert!((t[3] / expect - 1.0).abs() < 0.05, "{} {expect}", t[3]);
        }
    }

    #[test]
    fn versatz_der_lagen() {
        assert_eq!([0, 1, 2, 3].map(interleave), [0.0, 0.5, 0.25, 0.75]);
    }
}
