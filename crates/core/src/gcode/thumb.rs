//! Vorschaubilder für die Anzeige des Druckers.

use super::trace::Stroke;
use crate::doc::Pen;
use crate::geom::{Point, Rect};
use image::{ExtendedColorType, ImageEncoder, codecs::qoi::QoiEncoder};

/// Größen, die die Firmware bei großer Anzeige sucht (`thumbnail_sizes.hpp`)
pub const SIZES: [(u16, u16); 2] = [(313, 173), (480, 240)];

#[derive(Debug, Clone, PartialEq)]
pub struct Thumb {
    pub width: u16,
    pub height: u16,
    pub qoi: Vec<u8>,
}

/// Zeichnet die Striche auf ihr Blatt. Außerhalb bleibt das Bild durchsichtig.
pub fn render(strokes: &[Stroke], pens: &[Pen], sheet: Rect) -> Vec<Thumb> {
    let all = SIZES.iter();
    all.filter_map(|&(w, h)| {
        let data = pixels(strokes, pens, sheet, usize::from(w), usize::from(h));
        let mut qoi = Vec::new();
        QoiEncoder::new(&mut qoi)
            .write_image(&data, w.into(), h.into(), ExtendedColorType::Rgba8)
            .ok()?;
        Some(Thumb {
            width: w,
            height: h,
            qoi,
        })
    })
    .collect()
}

/// So viel feiner wird gerechnet, damit Linien weich aussehen.
const FINE: usize = 3;

fn pixels(strokes: &[Stroke], pens: &[Pen], sheet: Rect, w: usize, h: usize) -> Vec<u8> {
    const CLEAR: [u8; 4] = [0; 4];
    const PAPER: [u8; 4] = [252, 252, 252, 255];
    let (fw, fh) = (w * FINE, h * FINE);
    let scale = ((fw as f64 - 6.0) / sheet.width().max(1.0))
        .min((fh as f64 - 6.0) / sheet.height().max(1.0));
    let mid = sheet.center();
    let map = |p: Point| {
        (
            fw as f64 / 2.0 + (p.x - mid.x) * scale,
            fh as f64 / 2.0 - (p.y - mid.y) * scale,
        )
    };
    let mut fine = vec![CLEAR; fw * fh];
    let mut fill = |x0: f64, y0: f64, x1: f64, y1: f64, c: [u8; 4], round: bool| {
        let clip = |v: f64, n: usize| v.clamp(0.0, n as f64) as usize;
        let (cx, cy, r) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0);
        for y in clip(y0.floor(), fh)..clip(y1.ceil(), fh) {
            for x in clip(x0.floor(), fw)..clip(x1.ceil(), fw) {
                let d = (x as f64 + 0.5 - cx).hypot(y as f64 + 0.5 - cy);
                if !round || d <= r {
                    fine[y * fw + x] = c;
                }
            }
        }
    };
    let ((x0, y1), (x1, y0)) = (map(sheet.min), map(sheet.max));
    fill(x0, y0, x1, y1, PAPER, false);
    for s in strokes {
        let ([r, g, b], width) = pens
            .get(s.pen)
            .map_or(([0; 3], 0.5), |p| (p.color, p.width));
        // Dünner als ein Bildpunkt wäre auf der Anzeige nichts zu sehen.
        let radius = (width * scale / 2.0).max(FINE as f64 * 0.45);
        let mut dot = |p: Point| {
            let (x, y) = map(p);
            let color = [r, g, b, 255];
            fill(x - radius, y - radius, x + radius, y + radius, color, true);
        };
        s.points.first().copied().into_iter().for_each(&mut dot);
        for l in s.points.windows(2) {
            let n = (l[0].dist(l[1]) * scale / radius).ceil().clamp(1.0, 1e4) as usize;
            (1..=n).for_each(|i| dot(l[0] + (l[1] - l[0]) * (i as f64 / n as f64)));
        }
    }
    let mut out = Vec::with_capacity(w * h * 4);
    for i in 0..w * h {
        let (x, y) = (i % w * FINE, i / w * FINE);
        let mut sum = [0u32; 4];
        for k in 0..FINE * FINE {
            let p = fine[(y + k / FINE) * fw + x + k % FINE];
            // Farbe zählt nur, wo auch etwas ist.
            for c in 0..3 {
                sum[c] += u32::from(p[c]) * u32::from(p[3]);
            }
            sum[3] += u32::from(p[3]);
        }
        out.extend([0, 1, 2].map(|c| (sum[c] / sum[3].max(1)) as u8));
        out.push((sum[3] / (FINE * FINE) as u32) as u8);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::pt;

    #[test]
    fn strich_auf_blatt() {
        let s = Stroke {
            pen: 0,
            points: vec![pt(20.0, 50.0), pt(180.0, 50.0)],
            times: vec![0.0, 1.0],
            z: 3.0,
            line: 1,
        };
        let pen = Pen {
            color: [200, 0, 0],
            width: 2.0,
            ..Pen::default()
        };
        let sheet = Rect::new(0.0, 0.0, 200.0, 100.0);
        let p = pixels(
            std::slice::from_ref(&s),
            std::slice::from_ref(&pen),
            sheet,
            313,
            173,
        );
        let at = |x: usize, y: usize| &p[(y * 313 + x) * 4..][..4];
        assert_eq!(at(156, 86), [200, 0, 0, 255]);
        assert_eq!(at(156, 60), [252, 252, 252, 255]);
        assert_eq!(at(156, 2)[3], 0);
        let t = render(&[s], &[pen], sheet);
        assert_eq!(t.len(), 2);
        assert!(t.iter().all(|t| t.qoi.starts_with(b"qoif")));
    }
}
