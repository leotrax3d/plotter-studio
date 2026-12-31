//! Schlaufen wie beim Kritzeln: Je dunkler, desto größer und enger.

use super::{Cancelled, Control, Field, simplify};
use crate::geom::{Polyline, pt};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub spacing: f64,
    /// Abstand der Schlaufen bei Schwarz, mm
    pub pitch: f64,
    /// Durchmesser bei Schwarz als Vielfaches des Zeilenabstands
    pub size: f64,
    pub angle: f64,
    pub skip_white: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            spacing: 3.0,
            pitch: 0.8,
            size: 1.2,
            angle: 0.0,
            skip_white: true,
        }
    }
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    const STEPS: f64 = 16.0;
    let spacing = p.spacing.max(0.3);
    let half = f.size() * 0.5;
    let radius = half.len();
    let n = (radius / spacing).ceil() as i32;
    let (s, c) = p.angle.to_radians().sin_cos();
    let rows: Result<Vec<Vec<Polyline>>, Cancelled> = (-n..=n)
        .into_par_iter()
        .map(|i| {
            ctl.check()?;
            let v = f64::from(i) * spacing;
            let (mut t, mut turn) = (-radius, 0.0f64);
            let mut lines = Vec::new();
            let mut line: Polyline = Vec::new();
            while t <= radius {
                let base = pt(c * t - s * v, s * t + c * v);
                let dark = f.darkness(base);
                let inside = base.x.abs() <= half.x && base.y.abs() <= half.y;
                let pitch = p.pitch.max(0.1) + (1.0 - dark) * spacing;
                t += pitch / STEPS;
                turn += TAU / STEPS;
                if !inside || (p.skip_white && dark < 0.03) {
                    if line.len() > 1 {
                        lines.push(simplify(&line, 0.01));
                    }
                    line.clear();
                    continue;
                }
                let q = base + pt(turn.cos(), turn.sin()) * (spacing / 2.0 * p.size * dark);
                line.push(pt(q.x.clamp(-half.x, half.x), q.y.clamp(-half.y, half.y)));
            }
            if line.len() > 1 {
                lines.push(simplify(&line, 0.01));
            }
            if i % 2 != 0 {
                lines.reverse();
                lines.iter_mut().for_each(|l| l.reverse());
            }
            Ok(lines)
        })
        .collect();
    Ok(rows?.concat())
}
