//! Nachbearbeitung, die zu jedem Verfahren passt.

use super::{Cancelled, Control, Field, Random, clip, contour};
use crate::geom::{Point, Polyline, length, pt};
use crate::smooth::smooth;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Crop {
    #[default]
    None,
    Ellipse,
    Rounded,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    /// Nur Stellen zeichnen, deren Dunkelheit dazwischen liegt
    pub dark_from: f64,
    pub dark_to: f64,
    /// Zusätzliche Höhenlinien
    pub contours: bool,
    pub contour_levels: u32,
    pub crop: Crop,
    pub frame: bool,
    /// Abstand des Rahmens bei Text und Vektorgrafik, mm
    pub margin: f64,
    /// Zittern der Hand, mm
    pub wobble: f64,
    pub wobble_length: f64,
    /// Strichlänge, 0 zeichnet durch
    pub dash: f64,
    pub gap: f64,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            dark_from: 0.0,
            dark_to: 1.0,
            contours: false,
            contour_levels: 3,
            crop: Crop::None,
            frame: false,
            margin: 3.0,
            wobble: 0.0,
            wobble_length: 6.0,
            dash: 0.0,
            gap: 1.0,
        }
    }
}

impl Effects {
    /// `open` sagt, wo überhaupt gezeichnet wird. Die Linien halten sich schon daran.
    pub fn apply(
        &self,
        mut lines: Vec<Polyline>,
        f: &Field,
        open: impl Fn(Point) -> bool,
        ctl: &Control,
    ) -> Result<Vec<Polyline>, Cancelled> {
        ctl.check()?;
        let half = f.size() * 0.5;
        let step = (f.mm_per_px * 0.5).clamp(0.05, 0.5);
        if self.dark_from > 0.0 || self.dark_to < 1.0 {
            let range = self.dark_from..=self.dark_to;
            lines = clip(lines, step, |p| range.contains(&f.darkness(p)));
        }
        if self.contours {
            let p = contour::Params {
                levels: self.contour_levels,
                ..contour::Params::default()
            };
            let reach = 1.5 * f.mm_per_px.max(0.15);
            let extra = contour::run(&p, f, ctl)?;
            let inside = |p: Point| pt(p.x.clamp(-half.x, half.x), p.y.clamp(-half.y, half.y));
            let extra = extra
                .iter()
                .map(|l| smooth(l, reach).into_iter().map(inside));
            lines.extend(clip(extra.map(Iterator::collect).collect(), step, open));
        }
        ctl.check()?;
        Ok(self.shape(lines, half))
    }

    /// Ändert sich ohne Bild etwas?
    pub fn shapes(&self) -> bool {
        self.crop != Crop::None || self.frame || self.wobble > 0.0 || self.dash > 0.0
    }

    /// Alles, was kein Bild braucht. Die Linien liegen in mm um die Mitte.
    pub fn shape(&self, mut lines: Vec<Polyline>, half: Point) -> Vec<Polyline> {
        if half.x.min(half.y) <= 0.0 {
            return lines;
        }
        let edge = self.edge(half);
        if self.crop != Crop::None {
            lines = clip(lines, 0.2, |p| self.inside(p, half));
        }
        if self.frame {
            lines.push(edge);
        }
        if self.wobble > 0.0 {
            for (i, l) in lines.iter_mut().enumerate() {
                *l = self.shake(l, i as u32, half);
            }
        }
        if self.dash > 0.0 {
            lines = lines.iter().flat_map(|l| self.cut(l)).collect();
        }
        lines
    }

    fn corner(half: Point) -> f64 {
        half.x.min(half.y) * 0.25
    }

    fn inside(&self, p: Point, half: Point) -> bool {
        match self.crop {
            Crop::None => true,
            Crop::Ellipse => (p.x / half.x).hypot(p.y / half.y) <= 1.0,
            Crop::Rounded => {
                let r = Self::corner(half);
                let d = pt(p.x.abs() - half.x + r, p.y.abs() - half.y + r);
                pt(d.x.max(0.0), d.y.max(0.0)).len() <= r
            }
        }
    }

    fn edge(&self, half: Point) -> Polyline {
        const N: usize = 180;
        let r = match self.crop {
            Crop::None => 0.0,
            Crop::Rounded => Self::corner(half),
            Crop::Ellipse => {
                let at = |k: usize| {
                    let a = TAU * (k % N) as f64 / N as f64;
                    pt(half.x * a.cos(), half.y * a.sin())
                };
                return (0..=N).map(at).collect();
            }
        };
        let mut out = Vec::new();
        for (q, (x, y)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
            .into_iter()
            .enumerate()
        {
            let c = pt(x * (half.x - r), y * (half.y - r));
            let n = if r > 0.0 { 16 } else { 0 };
            out.extend((0..=n).map(|k| {
                let a = TAU / 4.0 * (q as f64 + f64::from(k) / f64::from(n.max(1)));
                c + pt(a.cos(), a.sin()) * r
            }));
        }
        out.push(out[0]);
        out
    }

    fn shake(&self, line: &[Point], number: u32, half: Point) -> Polyline {
        let total = length(line);
        if total <= 0.0 {
            return line.to_vec();
        }
        let wave = self.wobble_length.max(0.5);
        let mut random = Random::new(number.wrapping_mul(7919).wrapping_add(1));
        let knots: Vec<Point> = (0..(total / wave).ceil() as usize + 2)
            .map(|_| pt(random.next() * 2.0 - 1.0, random.next() * 2.0 - 1.0) * self.wobble)
            .collect();
        let noise = |s: f64| {
            let k = (s / wave).max(0.0);
            let i = (k as usize).min(knots.len() - 2);
            let t = (k - i as f64).clamp(0.0, 1.0);
            let t = t * t * (3.0 - 2.0 * t);
            knots[i] + (knots[i + 1] - knots[i]) * t
        };
        // Geschlossene Linien bleiben geschlossen.
        let closed = line.first() == line.last();
        let slip = if closed {
            noise(total) - noise(0.0)
        } else {
            pt(0.0, 0.0)
        };
        let step = (wave / 6.0).min(1.0);
        let mut out = Vec::new();
        let mut s = 0.0;
        let mut put = |p: Point, s: f64| {
            let q = p + noise(s) - slip * (s / total);
            out.push(pt(q.x.clamp(-half.x, half.x), q.y.clamp(-half.y, half.y)));
        };
        put(line[0], 0.0);
        for w in line.windows(2) {
            let d = w[0].dist(w[1]);
            let n = (d / step).ceil().max(1.0);
            for k in 1..=n as usize {
                let t = k as f64 / n;
                put(w[0] + (w[1] - w[0]) * t, s + d * t);
            }
            s += d;
        }
        out
    }

    fn cut(&self, line: &[Point]) -> Vec<Polyline> {
        let (dash, gap) = (self.dash.max(0.2), self.gap.max(0.2));
        if length(line) <= dash {
            return vec![line.to_vec()];
        }
        let mut out = Vec::new();
        let mut part = vec![line[0]];
        let (mut draw, mut left) = (true, dash);
        for w in line.windows(2) {
            let (d, mut s) = (w[0].dist(w[1]), 0.0);
            while d - s > left {
                s += left;
                let q = w[0] + (w[1] - w[0]) * (s / d);
                if draw {
                    part.push(q);
                    out.push(std::mem::take(&mut part));
                } else {
                    part.push(q);
                }
                draw = !draw;
                left = if draw { dash } else { gap };
            }
            left -= d - s;
            if draw {
                part.push(w[1]);
            }
        }
        if part.len() > 1 {
            out.push(part);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::bounds;
    use crate::raster::Gray;

    fn apply(e: Effects, lines: Vec<Polyline>) -> Vec<Polyline> {
        // Links schwarz, rechts hell
        let gray = Gray::new(100, 60, |x, _| if x < 50 { 0.0 } else { 0.8 });
        let f = Field {
            gray: &gray,
            mm_per_px: 1.0,
        };
        e.apply(lines, &f, |_| true, &Control::default()).unwrap()
    }
    fn wide() -> Vec<Polyline> {
        vec![vec![pt(-50.0, 0.0), pt(50.0, 0.0)]]
    }

    #[test]
    fn ohne_effekt_bleibt_alles_gleich() {
        assert_eq!(apply(Effects::default(), wide()), wide());
    }

    #[test]
    fn effekte_wirken_und_bleiben_im_bild() {
        let d = Effects::default();
        let dark = apply(
            Effects {
                dark_from: 0.5,
                ..d
            },
            wide(),
        );
        assert!((bounds(&dark).unwrap().max.x).abs() < 1.0);
        let dashes = apply(
            Effects {
                dash: 4.0,
                gap: 1.0,
                ..d
            },
            wide(),
        );
        assert_eq!(dashes.len(), 20);
        assert!(dashes.iter().all(|l| (length(l) - 4.0).abs() < 1e-6));
        for crop in [Crop::None, Crop::Ellipse, Crop::Rounded] {
            let e = Effects {
                crop,
                frame: true,
                wobble: 1.0,
                contours: true,
                ..d
            };
            let lines = apply(e, wide());
            assert!(lines.len() >= 3);
            let b = bounds(&lines).unwrap();
            assert!(b.min.x >= -50.0 && b.max.x <= 50.0 && b.min.y >= -30.0 && b.max.y <= 30.0);
            let frame = lines.last().unwrap();
            assert!(frame[0].dist(frame[frame.len() - 1]) < 1e-9, "{crop:?}");
        }
    }
}
