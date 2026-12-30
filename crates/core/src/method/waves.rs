//! Zeilen, deren Ausschlag der Helligkeit folgt.

use super::{Cancelled, Control, Field};
use crate::geom::{Polyline, pt};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    /// Zeilenabstand, mm
    pub spacing: f64,
    /// Länge einer Welle, mm
    pub wavelength: f64,
    /// Ausschlag bei Schwarz als Anteil des halben Zeilenabstands
    pub amplitude: f64,
    pub angle: f64,
    /// In Weiß absetzen statt gerade weiterzeichnen
    pub skip_white: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            spacing: 2.5,
            wavelength: 1.6,
            amplitude: 0.9,
            angle: 0.0,
            skip_white: true,
        }
    }
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let spacing = p.spacing.max(0.2);
    let wavelength = p.wavelength.max(0.2);
    let size = f.size();
    let radius = size.len() / 2.0;
    let count = (radius / spacing).ceil() as i32;
    let step = wavelength / 12.0;
    let n = (2.0 * radius / step).ceil() as i32;
    let (s, c) = p.angle.to_radians().sin_cos();
    let half = size * 0.5;
    let rows: Result<Vec<Vec<Polyline>>, Cancelled> = (-count..=count)
        .into_par_iter()
        .map(|i| {
            ctl.check()?;
            let v = f64::from(i) * spacing;
            let mut lines = Vec::new();
            let mut line: Polyline = Vec::new();
            for k in 0..=n {
                let t = -radius + f64::from(k) * step;
                let base = pt(c * t - s * v, s * t + c * v);
                let inside = base.x.abs() <= half.x && base.y.abs() <= half.y;
                let dark = 1.0 - f64::from(f.brightness(base));
                if !inside || (p.skip_white && dark < 0.03) {
                    if line.len() > 1 {
                        lines.push(std::mem::take(&mut line));
                    }
                    line.clear();
                    continue;
                }
                let swing = dark * p.amplitude * spacing / 2.0;
                let d = swing * (std::f64::consts::TAU * f64::from(k) / 12.0).sin();
                // Am Bildrand gekappt, damit nichts übers Bild hinausragt
                line.push(pt(
                    (base.x - s * d).clamp(-half.x, half.x),
                    (base.y + c * d).clamp(-half.y, half.y),
                ));
            }
            if line.len() > 1 {
                lines.push(line);
            }
            if i % 2 != 0 {
                lines.reverse();
                lines.iter_mut().for_each(|l| l.reverse());
            }
            Ok(lines)
        })
        .collect();
    let mut lines = rows?.concat();
    for l in &mut lines {
        *l = super::simplify(l, 0.01);
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::length;
    use crate::raster::Gray;

    #[test]
    fn dunkler_schlaegt_weiter_aus() {
        let sum = |v: f32| {
            let gray = Gray::new(50, 40, |_, _| v);
            let f = Field {
                gray: &gray,
                mm_per_px: 1.0,
            };
            let l = run(&Params::default(), &f, &Control::default()).unwrap();
            assert!(
                l.iter()
                    .flatten()
                    .all(|p| p.x.abs() <= 25.0 && p.y.abs() <= 20.0)
            );
            l.iter().map(|l| length(l)).sum::<f64>()
        };
        assert_eq!(sum(1.0), 0.0);
        assert!(sum(0.0) > 1.5 * sum(0.7));
    }
}
