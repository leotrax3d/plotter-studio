//! Gestapelte Höhenprofile. Vordere Linien verdecken die hinteren.

use super::{Cancelled, Control, Field, simplify};
use crate::geom::{Polyline, pt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    pub spacing: f64,
    /// Höhe bei Schwarz, mm
    pub height: f64,
    /// Rundet die Berge ab, mm
    pub smooth: f64,
    /// Helles statt Dunkles anheben
    pub invert: bool,
    pub skip_white: bool,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            spacing: 2.0,
            height: 12.0,
            smooth: 1.0,
            invert: false,
            skip_white: false,
        }
    }
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    const STEP: f64 = 0.25;
    let half = f.size() * 0.5;
    let mut gray = f.gray.clone();
    gray.blur((p.smooth / f.mm_per_px) as f32);
    let soft = Field {
        gray: &gray,
        mm_per_px: f.mm_per_px,
    };
    let height = p.height.clamp(0.0, half.y);
    // Auch der höchste Berg der letzten Zeile bleibt im Bild.
    let depth = 2.0 * half.y - height;
    let rows = (depth / p.spacing.max(0.2)).floor() as usize;
    let columns = (2.0 * half.x / STEP).floor() as usize;
    let mut horizon = vec![f64::NEG_INFINITY; columns + 1];
    let mut lines = Vec::new();
    for row in 0..=rows {
        ctl.check()?;
        ctl.set_progress(row as f32 / rows.max(1) as f32);
        let share = row as f64 / rows.max(1) as f64;
        let base = -half.y + share * depth;
        let look = (-half.y + share * 2.0 * half.y).clamp(-half.y + 1e-6, half.y - 1e-6);
        let mut line: Polyline = Vec::new();
        for (i, top) in horizon.iter_mut().enumerate() {
            let x = -half.x + i as f64 * STEP;
            let dark = soft.darkness(pt(x, look));
            let up = if p.invert { 1.0 - dark } else { dark };
            let y = base + up * height;
            let seen = y > *top;
            *top = top.max(y);
            if seen && !(p.skip_white && dark < 0.03) {
                line.push(pt(x, y));
            } else if line.len() > 1 {
                lines.push(simplify(&line, 0.02));
                line.clear();
            } else {
                line.clear();
            }
        }
        if line.len() > 1 {
            lines.push(simplify(&line, 0.02));
        }
    }
    Ok(lines)
}
