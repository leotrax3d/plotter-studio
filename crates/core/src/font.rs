//! Einlinien-Schriften (Hershey). Herkunft und Lizenz stehen in den Schriftdateien.

use crate::geom::{Polyline, length, pt};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Höhe der Großbuchstaben in den Schriftdaten
const CAP: f64 = 662.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Font {
    #[default]
    Sans,
    Serif,
    Script,
}

struct Glyph {
    advance: f64,
    lines: Vec<Polyline>,
}

fn parse(data: &str) -> HashMap<char, Glyph> {
    let glyph = |line: &str| {
        let mut parts = line.split('\t');
        let c = parts.next()?.chars().next()?;
        let advance = parts.next()?.parse().ok()?;
        let point = |s: &str| {
            let (x, y) = s.split_once(',')?;
            Some(pt(x.parse().ok()?, y.parse().ok()?))
        };
        let lines = parts.next().unwrap_or("").split(';');
        let lines = lines.map(|l| l.split_whitespace().filter_map(point).collect());
        let lines = lines.filter(|l: &Polyline| !l.is_empty()).collect();
        Some((c, Glyph { advance, lines }))
    };
    data.lines()
        .filter(|l| !l.starts_with("//"))
        .filter_map(glyph)
        .collect()
}

impl Font {
    fn glyphs(self) -> &'static HashMap<char, Glyph> {
        static FONTS: [OnceLock<HashMap<char, Glyph>>; 3] = [const { OnceLock::new() }; 3];
        let data = match self {
            Self::Sans => include_str!("../fonts/sans.txt"),
            Self::Serif => include_str!("../fonts/serif.txt"),
            Self::Script => include_str!("../fonts/script.txt"),
        };
        FONTS[self as usize].get_or_init(|| parse(data))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Text {
    pub text: String,
    pub font: Font,
    /// Höhe der Großbuchstaben, mm
    pub size: f64,
    /// Zeilenabstand als Vielfaches der Höhe
    pub line_height: f64,
    /// 0 links, 1 mittig, 2 rechts
    pub align: u8,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            text: String::new(),
            font: Font::default(),
            size: 10.0,
            line_height: 1.8,
            align: 0,
        }
    }
}

impl Text {
    /// Linien ab der Grundlinie der ersten Zeile, dazu Zeichen, die der Schrift fehlen.
    pub fn lines(&self) -> (Vec<Polyline>, Vec<char>) {
        let glyphs = self.font.glyphs();
        let k = self.size / CAP;
        let mut out = Vec::new();
        let mut missing = Vec::new();
        for (n, line) in self.text.lines().enumerate() {
            let y = -(n as f64) * self.size * self.line_height;
            let known: Vec<&Glyph> = line
                .chars()
                .map(|c| if c == '\t' { ' ' } else { c })
                .filter_map(|c| {
                    let g = glyphs.get(&c);
                    if g.is_none() && !missing.contains(&c) {
                        missing.push(c);
                    }
                    g
                })
                .collect();
            let width: f64 = known.iter().map(|g| g.advance * k).sum();
            let mut x = -width * f64::from(self.align.min(2)) / 2.0;
            for g in known {
                for l in &g.lines {
                    out.push(l.iter().map(|p| *p * k + pt(x, y)).collect());
                }
                x += g.advance * k;
            }
        }
        out.retain(|l: &Polyline| l.len() == 1 || length(l) > 0.0);
        (out, missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::bounds;

    #[test]
    fn deutsch_und_masse() {
        for font in [Font::Sans, Font::Serif, Font::Script] {
            let mut t = Text {
                text: "Größe: ÄÖÜ äöüß „Zitat“ – 12,5 €".into(),
                font,
                ..Text::default()
            };
            assert_eq!(t.lines().1, Vec::<char>::new());
            t.text = "H".into();
            let h = bounds(&t.lines().0).unwrap().height();
            assert!((h - 10.0).abs() < 1.5, "{font:?} {h}");
            t.text = "H\nH☃".into();
            let (lines, missing) = t.lines();
            assert!((bounds(&lines).unwrap().height() - h - 18.0).abs() < 1e-6);
            assert_eq!(missing, ['☃']);
        }
    }
}
