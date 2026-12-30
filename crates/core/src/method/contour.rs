//! Höhenlinien der Helligkeit (Marching Squares).

use super::{Cancelled, Control, Field, drop_short, simplify};
use crate::geom::{Point, Polyline};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Params {
    /// Zahl der Helligkeitsstufen
    pub levels: u32,
    /// Vereinfachung in mm
    pub simplify: f64,
    /// Kürzere Linien entfallen, mm
    pub min_length: f64,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            levels: 3,
            simplify: 0.08,
            min_length: 2.0,
        }
    }
}

pub fn run(p: &Params, f: &Field, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    let n = p.levels.clamp(1, 32);
    let parts: Result<Vec<_>, Cancelled> = (1..=n)
        .into_par_iter()
        .map(|i| {
            let mut lines = isolines(f, i as f32 / (n + 1) as f32, ctl)?;
            for l in &mut lines {
                *l = simplify(l, p.simplify.max(0.001));
            }
            drop_short(&mut lines, p.min_length);
            ctl.set_progress(i as f32 / n as f32);
            Ok(lines)
        })
        .collect();
    Ok(parts?.concat())
}

/// Kante im Gitter: waagrecht oder senkrecht ab Gitterpunkt
type Edge = (u32, u32, bool);

fn isolines(f: &Field, level: f32, ctl: &Control) -> Result<Vec<Polyline>, Cancelled> {
    // Rundherum ein weißer Rand, damit jede Linie geschlossen ist.
    let (w, h) = (f.gray.width + 2, f.gray.height + 2);
    let at = |x: usize, y: usize| {
        if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
            1.0
        } else {
            f.gray.at(x - 1, y - 1)
        }
    };
    let point = |(x, y, vertical): Edge| {
        let (ux, uy) = (x as usize, y as usize);
        let a = at(ux, uy);
        let b = if vertical {
            at(ux, uy + 1)
        } else {
            at(ux + 1, uy)
        };
        let t = f64::from(((level - a) / (b - a)).clamp(0.0, 1.0));
        let (dx, dy) = if vertical { (0.0, t) } else { (t, 0.0) };
        // Der Rand liegt genau auf der Bildkante.
        let cx = (f64::from(x) + dx - 0.5).clamp(0.0, f.gray.width as f64);
        let cy = (f64::from(y) + dy - 0.5).clamp(0.0, f.gray.height as f64);
        f.to_mm(cx, cy)
    };

    // Jede Strecke läuft so, dass Dunkles links liegt. Damit hat jede Kante genau einen Nachfolger.
    let mut next: HashMap<Edge, Edge> = HashMap::new();
    for y in 0..h - 1 {
        if y % 64 == 0 {
            ctl.check()?;
        }
        for x in 0..w - 1 {
            let c = [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)];
            let dark = c.map(|v| v < level);
            if dark == [dark[0]; 4] {
                continue;
            }
            let (x, y) = (x as u32, y as u32);
            // Kanten zwischen Ecke i und i+1: oben, rechts, unten, links
            let edges: [Edge; 4] = [
                (x, y, false),
                (x + 1, y, true),
                (x, y + 1, false),
                (x, y, true),
            ];
            let enter: Vec<usize> = (0..4).filter(|&i| dark[i] && !dark[(i + 1) % 4]).collect();
            let leave: Vec<usize> = (0..4).filter(|&i| !dark[i] && dark[(i + 1) % 4]).collect();
            let joined = enter.len() == 2 && c.iter().sum::<f32>() / 4.0 < level;
            for (k, &e) in enter.iter().enumerate() {
                let to = if enter.len() == 1 {
                    leave[0]
                } else {
                    // Sattel: Mittelwert entscheidet, ob die dunklen Ecken verbunden sind.
                    let after = (e + 1) % 4;
                    let before = (e + 3) % 4;
                    let want = if joined { after } else { before };
                    if leave.contains(&want) {
                        want
                    } else {
                        leave[k]
                    }
                };
                next.insert(edges[e], edges[to]);
            }
        }
    }

    // Feste Reihenfolge, damit dasselbe Bild immer dieselben Linien ergibt.
    let mut starts: Vec<Edge> = next.keys().copied().collect();
    starts.sort_unstable_by_key(|e| (e.1, e.0, e.2));
    let mut lines = Vec::new();
    for start in starts {
        let mut line: Vec<Point> = Vec::new();
        let mut edge = start;
        while let Some(to) = next.remove(&edge) {
            line.push(point(edge));
            edge = to;
        }
        if line.len() > 1 {
            line.push(point(edge));
            lines.push(line);
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{length, pt};
    use crate::raster::Gray;

    #[test]
    fn kreis_ergibt_einen_geschlossenen_kreis() {
        let gray = Gray::new(200, 200, |x, y| {
            let d = pt(x as f64 - 99.5, y as f64 - 99.5).len();
            ((d - 60.0) as f32 * 0.5 + 0.5).clamp(0.0, 1.0)
        });
        let f = Field {
            gray: &gray,
            mm_per_px: 0.5,
        };
        let p = Params {
            levels: 1,
            ..Params::default()
        };
        let lines = run(&p, &f, &Control::default()).unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].first(), lines[0].last());
        for q in &lines[0] {
            assert!((q.len() - 30.0).abs() < 0.1, "{q:?}");
        }
        assert!((length(&lines[0]) - 60.0 * std::f64::consts::PI).abs() < 1.0);
    }

    #[test]
    fn schachbrett_hat_nur_geschlossene_linien() {
        let gray = Gray::new(12, 12, |x, y| ((x + y) % 2) as f32);
        let f = Field {
            gray: &gray,
            mm_per_px: 1.0,
        };
        let lines = isolines(&f, 0.5, &Control::default()).unwrap();
        assert!(!lines.is_empty());
        for l in lines {
            assert_eq!(l.first(), l.last());
            assert!(l.iter().all(|p| p.x.abs() <= 6.0 && p.y.abs() <= 6.0));
        }
    }

    #[test]
    fn abbruch() {
        let gray = Gray::new(300, 300, |x, _| (x % 2) as f32);
        let ctl = Control::default();
        ctl.cancel();
        let f = Field {
            gray: &gray,
            mm_per_px: 1.0,
        };
        assert_eq!(run(&Params::default(), &f, &ctl), Err(Cancelled));
    }
}
