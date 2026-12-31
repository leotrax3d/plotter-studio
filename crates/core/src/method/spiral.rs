//! Spirale oder Ringe um einen wählbaren Mittelpunkt, dunkle Stellen schlagen aus.

use super::{Cancelled, Control, Field, simplify};
use crate::geom::{Polyline, pt};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub spacing: f64,
    pub wavelength: f64,
    /// Ausschlag bei Schwarz als Anteil des halben Abstands
    pub amplitude: f64,
    /// Mittelpunkt als Anteil der halben Bildgröße, -1 bis 1
    pub x: f64,
    pub y: f64,
    /// Geschlossene Ringe statt einer Spirale
    pub rings: bool,
    pub skip_white: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            spacing: 2.5,
            wavelength: 1.6,
            amplitude: 0.9,
            x: 0.0,
            y: 0.0,
            rings: false,
            skip_white: false,
        }
    }
}

/// Schritte je Welle
const STEPS: f64 = 12.0;

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let spacing = p.spacing.max(0.2);
    let wavelength = p.wavelength.max(0.2);
    let half = f.size() * 0.5;
    let c = pt(p.x * half.x, p.y * half.y);
    let radius = pt(c.x.abs() + half.x, c.y.abs() + half.y).len();
    let mut lines = Vec::new();
    let mut line: Polyline = Vec::new();
    let mut add = |angle: f64, r: f64, wave: f64, line: &mut Polyline| {
        let dir = pt(angle.cos(), angle.sin());
        let base = c + dir * r;
        let dark = f.darkness(base);
        let inside = base.x.abs() <= half.x && base.y.abs() <= half.y;
        if !inside || (p.skip_white && dark < 0.03) {
            if line.len() > 1 {
                lines.push(simplify(line, 0.01));
            }
            line.clear();
            return;
        }
        let q = base + dir * (dark * p.amplitude * spacing / 2.0 * wave.sin());
        line.push(pt(q.x.clamp(-half.x, half.x), q.y.clamp(-half.y, half.y)));
    };
    if p.rings {
        for i in 1..=(radius / spacing).ceil() as usize {
            ctl.check()?;
            let r = i as f64 * spacing;
            ctl.set_progress((r / radius) as f32);
            // Ganze Wellen, damit sich der Ring schließt
            let n = ((TAU * r / wavelength).round().max(3.0) * STEPS) as usize;
            for k in 0..=n {
                let a = TAU * (k % n) as f64 / n as f64;
                add(a, r, TAU * k as f64 / STEPS, &mut line);
            }
            // Außerhalb des Bildes absetzen, das beendet den Ring.
            add(0.0, 4.0 * radius, 0.0, &mut line);
        }
    } else {
        let step = wavelength / STEPS;
        let (mut a, mut k) = (0.0f64, 0u64);
        loop {
            let r = spacing * a / TAU;
            if r > radius {
                break;
            }
            if k.is_multiple_of(4096) {
                ctl.check()?;
                ctl.set_progress(((r / radius).powi(2)) as f32);
            }
            add(a, r, TAU * k as f64 / STEPS, &mut line);
            a += step / r.max(spacing / 4.0);
            k += 1;
        }
        add(0.0, 4.0 * radius, 0.0, &mut line);
    }
    Ok(lines)
}
