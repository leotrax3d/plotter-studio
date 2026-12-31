//! Bild aus Buchstaben: Für jede Stelle das Zeichen mit der passenden Strichmenge.

use super::{Cancelled, Control, Field};
use crate::font::{Font, Text};
use crate::geom::{Polyline, bounds, length, pt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    /// Schrifthöhe, mm
    pub size: f64,
    /// Zeichenabstand als Vielfaches der Höhe
    pub spacing: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            size: 2.5,
            spacing: 1.15,
        }
    }
}

const CHARACTERS: &str = ".-:+=/oxzscaXSZ%&#@MW8B";

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let size = p.size.max(0.5);
    let mut ramp: Vec<(f64, Vec<Polyline>)> = CHARACTERS
        .chars()
        .map(|c| {
            let text = Text {
                text: c.into(),
                font: Font::Sans,
                size,
                ..Text::default()
            };
            let mut lines = text.lines().0;
            let across = bounds(&lines).map_or(0.0, |b| b.center().x);
            for q in lines.iter_mut().flatten() {
                *q = *q - pt(across, size / 2.0);
            }
            (lines.iter().map(|l| length(l)).sum(), lines)
        })
        .collect();
    ramp.sort_by(|a, b| a.0.total_cmp(&b.0));
    let most = ramp.last().map_or(1.0, |r| r.0);

    let half = f.size() * 0.5;
    let step = pt(size, size * 1.2) * p.spacing.max(0.5);
    let count = |half: f64, step: f64| ((2.0 * half / step).floor() as usize).max(1);
    let (nx, ny) = (count(half.x, step.x), count(half.y, step.y));
    let mut out = Vec::new();
    for row in 0..ny {
        ctl.check()?;
        ctl.set_progress(row as f32 / ny as f32);
        for column in 0..nx {
            let x = (column as f64 - (nx - 1) as f64 / 2.0) * step.x;
            let y = ((ny - 1) as f64 / 2.0 - row as f64) * step.y;
            let dark = f.mean_darkness(pt(x, y), step.x);
            if dark < 0.03 {
                continue;
            }
            let i = ramp.partition_point(|r| r.0 < dark * most);
            let (_, lines) = &ramp[i.min(ramp.len() - 1)];
            let put = |l: &Polyline| -> Polyline {
                let to = |q: &crate::geom::Point| {
                    let q = *q + pt(x, y);
                    pt(q.x.clamp(-half.x, half.x), q.y.clamp(-half.y, half.y))
                };
                l.iter().map(to).collect()
            };
            out.extend(lines.iter().map(put));
        }
    }
    Ok(out)
}
