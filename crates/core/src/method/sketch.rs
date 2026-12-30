//! Zeichnung: Umrisse und geschwungene Striche, die der Form folgen.

use super::centerline::{Mask, trace};
use super::flow::{Streams, streamlines};
use super::{Cancelled, Control, Field};
use crate::geom::{Point, Polyline, pt};
use crate::raster::Gray;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub outline: bool,
    /// 0 nur starke Kanten, 1 auch schwache
    pub sensitivity: f32,
    /// Kleinere Einzelheiten werden geglättet, mm
    pub detail: f64,
    pub shading: bool,
    /// Strichabstand bei Schwarz, mm
    pub spacing: f64,
    /// Helleres bleibt frei
    pub light: f32,
    /// Quer zur Form statt an ihr entlang
    pub across: bool,
    /// Zweite Lage in den Schatten
    pub cross: bool,
    pub max_length: f64,
    pub min_length: f64,
    pub seed: u32,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            outline: true,
            sensitivity: 0.5,
            detail: 0.4,
            shading: true,
            spacing: 0.6,
            light: 0.85,
            across: false,
            cross: true,
            max_length: 45.0,
            min_length: 2.0,
            seed: 1,
        }
    }
}

/// Feinere Bildpunkte bringen beim Zeichnen nichts, mm.
const WORK: f64 = 0.15;

fn shrink(g: &Gray, n: usize) -> Gray {
    Gray::new(g.width.div_ceil(n), g.height.div_ceil(n), |x, y| {
        let (mut sum, mut count) = (0.0, 0.0);
        for sy in y * n..((y + 1) * n).min(g.height) {
            for sx in x * n..((x + 1) * n).min(g.width) {
                sum += g.at(sx, sy);
                count += 1.0;
            }
        }
        sum / count
    })
}

/// Ableitung nach rechts und nach unten
fn gradient(g: &Gray) -> (Gray, Gray) {
    let at = |x: isize, y: isize| {
        g.at(
            x.clamp(0, g.width as isize - 1) as usize,
            y.clamp(0, g.height as isize - 1) as usize,
        )
    };
    let sobel = |x: usize, y: usize, across: bool| {
        let (x, y) = (x as isize, y as isize);
        let d = |k: isize| {
            if across {
                at(x + 1, y + k) - at(x - 1, y + k)
            } else {
                at(x + k, y + 1) - at(x + k, y - 1)
            }
        };
        (d(-1) + 2.0 * d(0) + d(1)) / 8.0
    };
    (
        Gray::new(g.width, g.height, |x, y| sobel(x, y, true)),
        Gray::new(g.width, g.height, |x, y| sobel(x, y, false)),
    )
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let n = ((WORK / f.mm_per_px).floor() as usize).max(1);
    let small = shrink(f.gray, n);
    // Auch wenn sich die Größe nicht glatt teilen lässt, bleibt die Breite gleich.
    let work = Field {
        mm_per_px: f.size().x / small.width as f64,
        gray: &small,
    };
    let px = (p.detail / work.mm_per_px).max(1.0) as f32;
    let mut soft = small.clone();
    let sigma = soft.blur(px);
    ctl.check()?;
    let (gx, gy) = gradient(&soft);

    let mut lines = Vec::new();
    if p.outline {
        lines = outlines(p, &work, &gx, &gy, sigma, ctl)?;
    }
    ctl.set_progress(0.3);
    if p.shading {
        shading(p, &work, &soft, &gx, &gy, ctl, &mut lines)?;
    }
    Ok(lines)
}

/// Kanten nach Canny
fn outlines(
    p: &Params,
    f: &Field,
    gx: &Gray,
    gy: &Gray,
    sigma: f32,
    ctl: &Control,
) -> Result<Vec<Polyline>, Cancelled> {
    let (w, h) = (gx.width, gx.height);
    // Umgerechnet auf den Helligkeitssprung, den eine Kante hat
    let k = (sigma * sigma + 0.5).sqrt() * 2.507;
    let strength = Gray::new(w, h, |x, y| gx.at(x, y).hypot(gy.at(x, y)) * k);
    let high = 0.45 * (1.0 - p.sensitivity.clamp(0.0, 1.0)).powi(2) + 0.04;
    let low = high * 0.4;
    let mut mask = Mask::new(w, h);
    let mut strong = Vec::new();
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let s = strength.at(x, y);
            if s < low {
                continue;
            }
            // Nur der Grat zählt: beide Nachbarn quer zur Kante sind schwächer.
            let (dx, dy) = (gx.at(x, y) * k / s, gy.at(x, y) * k / s);
            let at = |t: f32| {
                let (u, v) = (x as f32 + 0.5 + dx * t, y as f32 + 0.5 + dy * t);
                strength.sample(f64::from(u), f64::from(v))
            };
            if s >= at(1.0) && s > at(-1.0) {
                mask.set(x, y);
                if s >= high {
                    strong.push((x, y));
                }
            }
        }
    }
    // Schwache Kanten bleiben nur, wo sie an starken hängen.
    mask.keep_connected(&strong);
    mask.thin(ctl)?;
    trace(&mask, f, 0.05, p.min_length, ctl)
}

fn shading(
    p: &Params,
    f: &Field,
    soft: &Gray,
    gx: &Gray,
    gy: &Gray,
    ctl: &Control,
    lines: &mut Vec<Polyline>,
) -> Result<(), Cancelled> {
    // Strukturtensor: Mittelt Richtungen, ohne dass sich Gegenrichtungen aufheben.
    let (w, h) = (gx.width, gx.height);
    let part = |f: &dyn Fn(f32, f32) -> f32| {
        Gray::new(w, h, |x, y| {
            let (a, b) = (gx.at(x, y), gy.at(x, y));
            f(a, b) / (a.hypot(b) + 1e-4)
        })
    };
    let mut c = part(&|a, b| a * a - b * b);
    let mut s = part(&|a, b| 2.0 * a * b);
    // Nah zählt am meisten, in glatten Flächen übernimmt die weitere Umgebung.
    let (mut cs, mut ss) = (Gray::new(w, h, |_, _| 0.0), Gray::new(w, h, |_, _| 0.0));
    for (radius, weight) in [(1.5, 1.0), (5.0, 0.5), (15.0, 0.2)] {
        ctl.check()?;
        let r = (radius / f.mm_per_px) as f32;
        c.blur(r);
        s.blur(r);
        for i in 0..w * h {
            cs.data[i] += weight * c.data[i];
            ss.data[i] += weight * s.data[i];
        }
    }
    let half = f.size() * 0.5;
    let pixel = |q: Point| ((q.x + half.x) / f.mm_per_px, (half.y - q.y) / f.mm_per_px);
    let inside = |q: Point| q.x.abs() < half.x && q.y.abs() < half.y;
    let light = p.light.clamp(0.05, 1.0);
    let tone = |q: Point| {
        let (x, y) = pixel(q);
        (soft.sample(x, y) / light).min(1.0)
    };
    let along = |q: Point, turn: f64| {
        if !inside(q) {
            return pt(1.0, 0.0);
        }
        let (x, y) = pixel(q);
        let a = 0.5 * f64::from(ss.sample(x, y)).atan2(f64::from(cs.sample(x, y)));
        // Senkrecht zum Verlauf, dabei zeigt Y in der Zeichnung nach oben
        let a = -(a + std::f64::consts::FRAC_PI_2) + turn;
        pt(a.cos(), a.sin())
    };
    let turn = if p.across {
        std::f64::consts::FRAC_PI_2
    } else {
        0.0
    };
    let mut streams = Streams {
        half,
        spacing: p.spacing.max(0.2),
        max_length: p.max_length,
        min_length: p.min_length,
        seed: p.seed,
        avoid: lines.clone(),
        clearance: p.spacing.max(0.2) * 1.4,
    };
    let spacing = streams.spacing;
    let gap = |q: Point| {
        let dark = 1.0 - f64::from(tone(q));
        // Überproportional: Lichter öffnen sich deutlich, Schatten werden dicht.
        (inside(q) && dark > 0.05).then(|| spacing / (1.3 * dark.powf(1.4)).clamp(0.12, 1.0))
    };
    lines.extend(streamlines(&streams, gap, |q| along(q, turn), ctl)?);
    if p.cross {
        let gap = |q: Point| {
            let deep = 1.0 - f64::from(tone(q)) / 0.5;
            (inside(q) && deep > 0.0).then(|| 1.2 * spacing / deep.clamp(0.4, 1.0))
        };
        let turn = turn + 50f64.to_radians();
        streams.min_length = p.min_length.max(5.0);
        lines.extend(streamlines(&streams, gap, |q| along(q, turn), ctl)?);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::length;

    /// Kugel, oben links beleuchtet, vor Weiß
    fn ball() -> Gray {
        Gray::new(300, 300, |x, y| {
            let (x, y) = (x as f32 - 150.0, y as f32 - 150.0);
            if x.hypot(y) < 100.0 {
                (1.0 - (x + 40.0).hypot(y + 40.0) / 150.0).clamp(0.0, 0.9)
            } else {
                1.0
            }
        })
    }

    #[test]
    fn umriss_und_schatten() {
        let gray = ball();
        let f = Field {
            gray: &gray,
            mm_per_px: 0.3,
        };
        let only = Params {
            shading: false,
            ..Params::default()
        };
        let edge = run(&only, &f, &Control::default()).unwrap();
        // Der Umriss ist ein Kreis mit 30 mm Radius
        let round: f64 = edge
            .iter()
            .filter(|l| l.iter().all(|p| (p.len() - 30.0).abs() < 0.5))
            .map(|l| length(l))
            .sum();
        assert!((round / 188.5 - 1.0).abs() < 0.1, "{round}");

        let only = Params {
            outline: false,
            cross: false,
            ..Params::default()
        };
        let l = run(&only, &f, &Control::default()).unwrap();
        assert!(l.iter().flatten().all(|p| p.len() < 31.0));
        // Unten rechts liegt der Schatten.
        let sum = |dark: bool| -> f64 {
            let w = l.iter().flat_map(|l| l.windows(2));
            w.filter(|w| (w[0].x - w[0].y > 0.0) == dark)
                .map(|w| w[0].dist(w[1]))
                .sum()
        };
        assert!(sum(true) > 1.5 * sum(false), "{} {}", sum(true), sum(false));
        // Die Striche biegen sich mit der Form.
        let bent = l.iter().filter(|l| {
            let direct = l[0].dist(l[l.len() - 1]);
            length(l) > 8.0 && length(l) > 1.02 * direct
        });
        assert!(bent.count() > 5);
    }
}
