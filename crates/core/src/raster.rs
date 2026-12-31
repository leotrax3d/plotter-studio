//! Rasterbilder laden und bearbeiten. Das Original bleibt immer unverändert.

use crate::doc::Split;
use base64::Engine;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::io::Cursor;

/// Mehr Bildpunkte je Seite bringen bei Stiftbreiten um 0,5 mm nichts.
const MAX_SIDE: u32 = 2000;

#[derive(Debug, Clone, PartialEq)]
pub enum ImageError {
    /// Format unbekannt oder Datei beschädigt
    Decode(String),
    Empty,
}

/// Bild in Farbe, Durchsichtiges auf Weiß.
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[u8; 3]>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}

impl Picture {
    pub fn decode(data: &[u8]) -> Result<Self, ImageError> {
        let err = |e: image::ImageError| ImageError::Decode(e.to_string());
        let reader = ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .map_err(|e| ImageError::Decode(e.to_string()))?;
        let mut decoder = reader.into_decoder().map_err(err)?;
        // Handyfotos sind oft nur per EXIF gedreht.
        let orientation = decoder.orientation().map_err(err)?;
        let mut img = DynamicImage::from_decoder(decoder).map_err(err)?;
        img.apply_orientation(orientation);
        Self::from_dynamic(img)
    }

    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, ImageError> {
        let img = RgbaImage::from_raw(width, height, rgba).ok_or(ImageError::Empty)?;
        Self::from_dynamic(img.into())
    }

    fn from_dynamic(mut img: DynamicImage) -> Result<Self, ImageError> {
        if img.width() == 0 || img.height() == 0 {
            return Err(ImageError::Empty);
        }
        if img.width().max(img.height()) > MAX_SIDE {
            img = img.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Triangle);
        }
        let img = img.into_rgba8();
        let rgb = img
            .pixels()
            .map(|p| {
                let a = u32::from(p.0[3]);
                [0, 1, 2].map(|i| ((u32::from(p.0[i]) * a + 255 * (255 - a) + 127) / 255) as u8)
            })
            .collect();
        Ok(Self {
            width: img.width() as usize,
            height: img.height() as usize,
            rgb,
        })
    }
}

// In der Projektdatei steht das Bild als PNG in Base64.
impl Serialize for Picture {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut png = Vec::new();
        image::write_buffer_with_format(
            &mut Cursor::new(&mut png),
            self.rgb.as_flattened(),
            self.width as u32,
            self.height as u32,
            image::ColorType::Rgb8,
            image::ImageFormat::Png,
        )
        .map_err(serde::ser::Error::custom)?;
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(png))
    }
}

impl<'de> Deserialize<'de> for Picture {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let text = String::deserialize(d)?;
        let png = base64::engine::general_purpose::STANDARD
            .decode(text)
            .map_err(D::Error::custom)?;
        Picture::decode(&png).map_err(|e| D::Error::custom(format!("{e:?}")))
    }
}

/// Mit dem Pinsel bemalte Stellen, deckungsgleich mit dem unbearbeiteten Bild.
#[derive(Debug, Clone, PartialEq)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    /// 0 blendet aus, 128 lässt alles, 255 zeichnet dichter.
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Brush {
    #[default]
    Hide,
    Dense,
    Restore,
    /// Gibt eine Stelle dem ersten oder zweiten Verfahren
    First,
    Second,
}

/// Lage eines Gesichts in Bildpunkten des unbearbeiteten Bilds
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Face {
    pub eyes: [[f64; 2]; 2],
    pub nose: [f64; 2],
    pub mouth: [[f64; 2]; 2],
}

impl Face {
    /// Größe als Abstand von Auge zu Auge, im Profil von Auge zu Mund
    pub fn size(&self) -> f64 {
        let d = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let middle = |p: [[f64; 2]; 2]| [0, 1].map(|i| (p[0][i] + p[1][i]) / 2.0);
        let down = d(middle(self.eyes), middle(self.mouth));
        d(self.eyes[0], self.eyes[1]).max(down * 0.8)
    }

    /// 1 auf Augen und Mund, etwas weniger an der Nase, weich auslaufend auf 0
    fn weight(&self, p: [f64; 2]) -> f64 {
        let s = self.size();
        // Quer zum Gesicht, von Auge zu Auge
        let (dx, dy) = (
            self.eyes[1][0] - self.eyes[0][0],
            self.eyes[1][1] - self.eyes[0][1],
        );
        let n = dx.hypot(dy).max(1e-9);
        let (c, w) = (dx / n, dy / n);
        let spot = |at: [f64; 2], rx: f64, ry: f64| {
            let (x, y) = (p[0] - at[0], p[1] - at[1]);
            let r = ((x * c + y * w) / rx).hypot((y * c - x * w) / ry);
            let t = ((1.5 - r) / 0.8).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let [a, b] = self.mouth;
        let lips = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let wide = (a[0] - b[0]).hypot(a[1] - b[1]).max(0.4 * s);
        let eyes = self.eyes.map(|e| spot(e, 0.4 * s, 0.26 * s));
        let mouth = spot(lips, 0.65 * wide, 0.24 * s);
        eyes[0]
            .max(eyes[1])
            .max(mouth)
            .max(0.5 * spot(self.nose, 0.28 * s, 0.2 * s))
    }
}

impl Mask {
    const NEUTRAL: u8 = 128;
    /// Feiner lohnt nicht, und jeder Pinselstrich liegt im Verlauf.
    const MAX_SIDE: f64 = 700.0;

    pub fn new(p: &Picture) -> Self {
        let k = (Self::MAX_SIDE / p.width.max(p.height) as f64).min(1.0);
        let side = |n: usize| ((n as f64 * k).round() as usize).max(1);
        let (width, height) = (side(p.width), side(p.height));
        Self {
            width,
            height,
            data: vec![Self::NEUTRAL; width * height],
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.data.iter().all(|&v| v == Self::NEUTRAL)
    }

    pub fn hides(&self) -> bool {
        self.data.contains(&0)
    }

    /// Malt entlang eines Wegs. Punkte liegen zwischen 0 und 1, `radius` gilt in Maskenpunkten.
    pub fn paint(&mut self, path: &[(f64, f64)], radius: f64, brush: Brush) {
        let value = match brush {
            Brush::Hide | Brush::First => 0,
            Brush::Dense | Brush::Second => 255,
            Brush::Restore => Self::NEUTRAL,
        };
        let (w, h) = (self.width as f64, self.height as f64);
        let at = |i: usize| (path[i].0 * w, path[i].1 * h);
        let r = radius.max(0.5);
        for i in 0..path.len() {
            let (a, b) = (at(i.saturating_sub(1)), at(i));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let clip = |v: f64, n: f64| v.clamp(0.0, n) as usize;
            for y in clip((a.1.min(b.1) - r).floor(), h)..clip((a.1.max(b.1) + r).ceil(), h) {
                for x in clip((a.0.min(b.0) - r).floor(), w)..clip((a.0.max(b.0) + r).ceil(), w) {
                    let (px, py) = (x as f64 + 0.5 - a.0, y as f64 + 0.5 - a.1);
                    let t = (px * dx + py * dy) / (dx * dx + dy * dy).max(1e-12);
                    let t = t.clamp(0.0, 1.0);
                    if (px - dx * t).hypot(py - dy * t) <= r {
                        self.data[y * self.width + x] = value;
                    }
                }
            }
        }
    }

    /// Dieselbe Maske mit einem Wert überall
    pub fn filled(p: &Picture, value: u8) -> Self {
        let mut m = Self::new(p);
        m.data.fill(value);
        m
    }

    /// Blendet alles aus, was in `subject` 0 ist.
    pub fn hide_outside(&mut self, subject: &Mask) {
        let (w, h) = (self.width, self.height);
        for (i, v) in self.data.iter_mut().enumerate() {
            let (x, y) = ((i % w) as f64 + 0.5, (i / w) as f64 + 0.5);
            if subject.at(x / w as f64, y / h as f64) == 0 {
                *v = 0;
            }
        }
    }

    pub fn inverted(mut self) -> Self {
        self.data.iter_mut().for_each(|v| *v = 255 - *v);
        self
    }

    /// Die Werte über dem bearbeiteten Bild
    pub fn project(&self, p: &Picture, a: &Adjust) -> Gray {
        let (w, h) = output_size(p, a);
        Gray::new(w, h, |x, y| {
            let (u, v) = to_source(p, a, x as f64 + 0.5, y as f64 + 0.5);
            f32::from(self.at(u, v))
        })
    }

    /// Wert an einer Stelle zwischen 0 und 1
    fn at(&self, u: f64, v: f64) -> u8 {
        let i = |t: f64, n: usize| ((t * n as f64) as usize).min(n - 1);
        self.data[i(v, self.height) * self.width + i(u, self.width)]
    }
}

impl Serialize for Mask {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut png = Vec::new();
        let (w, h) = (self.width as u32, self.height as u32);
        let (color, format) = (image::ColorType::L8, image::ImageFormat::Png);
        image::write_buffer_with_format(
            &mut Cursor::new(&mut png),
            &self.data,
            w,
            h,
            color,
            format,
        )
        .map_err(serde::ser::Error::custom)?;
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(png))
    }
}

impl<'de> Deserialize<'de> for Mask {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let text = String::deserialize(d)?;
        let png = base64::engine::general_purpose::STANDARD.decode(text);
        let png = png.map_err(D::Error::custom)?;
        let img = image::load_from_memory(&png).map_err(D::Error::custom)?;
        let img = img.into_luma8();
        if img.width() == 0 || img.height() == 0 {
            return Err(D::Error::custom("leere Maske"));
        }
        Ok(Self {
            width: img.width() as usize,
            height: img.height() as usize,
            data: img.into_raw(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub enum Threshold {
    #[default]
    Off,
    Otsu,
    Fixed(f32),
}

/// Alle Bearbeitungen in der Reihenfolge, in der sie wirken. Helligkeit 0 = schwarz, 1 = weiß.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Adjust {
    /// Abgeschnittener Anteil links, oben, rechts, unten
    pub crop: [f32; 4],
    /// Vierteldrehungen im Uhrzeigersinn
    pub turns: u8,
    pub flip_h: bool,
    pub flip_v: bool,
    /// Weichzeichnen, Radius in Bildpunkten
    pub blur: f32,
    pub sharpen: f32,
    /// Tonwerte: wird zu Schwarz und zu Weiß
    pub black: f32,
    pub white: f32,
    pub gamma: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub invert: bool,
    /// Helleres als das wird reines Weiß. 1 schaltet es aus.
    pub background: f32,
    pub threshold: Threshold,
}

impl Default for Adjust {
    fn default() -> Self {
        Self {
            crop: [0.0; 4],
            turns: 0,
            flip_h: false,
            flip_v: false,
            blur: 0.0,
            sharpen: 0.0,
            black: 0.0,
            white: 1.0,
            gamma: 1.0,
            brightness: 0.0,
            contrast: 0.0,
            invert: false,
            background: 0.95,
            threshold: Threshold::Off,
        }
    }
}

impl Adjust {
    /// Passt die Tonwerte so an, dass der Hintergrund frei bleibt und das Motiv, ob dunkel
    /// oder hell, seine Form zeigt. Zuschnitt und Drehung bleiben.
    pub fn auto_tones(&mut self, p: &Picture, mask: Option<&Mask>) {
        *self = Self {
            crop: self.crop,
            turns: self.turns,
            flip_h: self.flip_h,
            flip_v: self.flip_v,
            ..Self::default()
        };
        let neutral = Self {
            background: 1.0,
            ..*self
        };
        let done = process(p, &neutral, None, mask, None);
        let (g, keep) = (done.full.unwrap_or(done.gray), done.keep);
        let visible = |i: &usize| keep.as_ref().is_none_or(|k| k.data[*i] > 0.5);
        let part = |v: &[f32], share: f32| v[((v.len() - 1) as f32 * share) as usize];
        let sorted = |mut v: Vec<f32>| {
            v.sort_by(f32::total_cmp);
            v
        };
        let margin = (g.width.min(g.height) / 40).max(1);
        let border = (0..g.data.len()).filter(visible).filter(|i| {
            let (x, y) = (i % g.width, i / g.width);
            x.min(y).min(g.width - 1 - x).min(g.height - 1 - y) < margin
        });
        let border = sorted(border.map(|i| g.data[i]).collect());
        let all = (0..g.data.len()).filter(visible);
        let all = sorted(all.map(|i| g.data[i]).collect());
        if all.is_empty() {
            return;
        }
        // Ein heller, gleichmäßiger Rand ist Papier oder Studiohintergrund.
        let plain = !border.is_empty()
            && part(&border, 0.5) > 0.6
            && part(&border, 0.9) - part(&border, 0.1) < 0.25;
        self.white = if plain {
            part(&border, 0.03) - 0.04
        } else {
            part(&all, 0.99)
        }
        .clamp(0.05, 1.0);
        let subject: Vec<f32> = all.into_iter().filter(|&v| v < self.white).collect();
        if subject.is_empty() {
            return;
        }
        self.black = part(&subject, 0.01).min(self.white - 0.05).max(0.0);
        let range = self.white - self.black;
        let middle = ((part(&subject, 0.5) - self.black) / range).clamp(0.01, 0.99);
        // Das halbe Motiv soll heller als dieser Wert werden.
        self.gamma = (middle.ln() / 0.36f32.ln()).clamp(0.4, 4.0);
    }
}

/// Bearbeitetes Graustufenbild. 0 = schwarz, 1 = weiß.
#[derive(Debug, Clone, PartialEq)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

impl Gray {
    pub fn new(width: usize, height: usize, f: impl Fn(usize, usize) -> f32) -> Self {
        let data = (0..width * height)
            .map(|i| f(i % width, i / width))
            .collect();
        Self {
            width,
            height,
            data,
        }
    }

    pub fn at(&self, x: usize, y: usize) -> f32 {
        self.data[y * self.width + x]
    }

    /// Bilinear, Koordinaten in Bildpunkten, Mitte des ersten Punkts bei 0,5. Außerhalb weiß.
    pub fn sample(&self, x: f64, y: f64) -> f32 {
        if !(x >= 0.0 && y >= 0.0 && x <= self.width as f64 && y <= self.height as f64) {
            return 1.0;
        }
        let split = |v: f64, n: usize| {
            let v = (v - 0.5).clamp(0.0, (n - 1) as f64);
            let i = v.floor() as usize;
            (i, (i + 1).min(n - 1), (v - i as f64) as f32)
        };
        let (x0, x1, fx) = split(x, self.width);
        let (y0, y1, fy) = split(y, self.height);
        let top = self.at(x0, y0) * (1.0 - fx) + self.at(x1, y0) * fx;
        let bottom = self.at(x0, y1) * (1.0 - fx) + self.at(x1, y1) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    /// Drei Durchläufe eines Kastenfilters, fast eine Glockenkurve.
    /// Liefert die Streuung (Sigma) in Bildpunkten.
    pub(crate) fn blur(&mut self, radius: f32) -> f32 {
        let r = (radius * 0.6).round().max(0.0) as usize;
        if r == 0 {
            return 0.0;
        }
        for _ in 0..3 {
            let (w, h) = (self.width, self.height);
            for row in self.data.chunks_mut(w) {
                box_blur(row, r);
            }
            let mut col = vec![0.0; h];
            for x in 0..w {
                for y in 0..h {
                    col[y] = self.data[y * w + x];
                }
                box_blur(&mut col, r);
                for y in 0..h {
                    self.data[y * w + x] = col[y];
                }
            }
        }
        let side = (2 * r + 1) as f32;
        ((side * side - 1.0) / 4.0).sqrt()
    }

    /// Schwelle, die dunkle und helle Punkte am besten trennt.
    pub fn otsu(&self) -> f32 {
        let mut hist = [0f64; 256];
        for v in &self.data {
            hist[(v * 255.0).round().clamp(0.0, 255.0) as usize] += 1.0;
        }
        let total = self.data.len() as f64;
        let sum: f64 = hist.iter().enumerate().map(|(i, n)| i as f64 * n).sum();
        let (mut n0, mut s0) = (0.0, 0.0);
        // Zwischen zwei Häufungen sind viele Schwellen gleich gut, dann gilt die Mitte.
        let (mut best, mut first, mut last) = (-1.0, 0, 0);
        for (i, n) in hist.iter().enumerate() {
            n0 += n;
            s0 += i as f64 * n;
            let n1 = total - n0;
            if n0 == 0.0 || n1 == 0.0 {
                continue;
            }
            let d = s0 / n0 - (sum - s0) / n1;
            let var = n0 * n1 * d * d;
            if var > best * (1.0 + 1e-9) {
                (best, first, last) = (var, i, i);
            } else if var >= best * (1.0 - 1e-9) {
                last = i;
            }
        }
        if best < 0.0 {
            return 0.5;
        }
        ((first + last) as f32 / 2.0 + 0.5) / 255.0
    }
}

fn box_blur(line: &mut [f32], r: usize) {
    let src = line.to_vec();
    let last = src.len() - 1;
    let get = |i: isize| src[i.clamp(0, last as isize) as usize];
    let r = r as isize;
    let mut sum: f32 = (-r..=r).map(get).sum();
    for (i, out) in line.iter_mut().enumerate() {
        *out = sum / (2 * r + 1) as f32;
        let i = i as isize;
        sum += get(i + r + 1) - get(i - r);
    }
}

/// Verstärkt den Kontrast zur Umgebung, wo das Gesicht am meisten erzählt.
fn bring_out(g: &mut Gray, face: &Face, amount: f32, source: impl Fn(f64, f64) -> [f64; 2]) {
    let size = face.size() as f32;
    let (mut fine, mut wide) = (g.clone(), g.clone());
    fine.blur((size * 0.07).max(1.0));
    wide.blur((size * 0.45).max(2.0));
    for (i, v) in g.data.iter_mut().enumerate() {
        let (x, y) = ((i % fine.width) as f64 + 0.5, (i / fine.width) as f64 + 0.5);
        let w = face.weight(source(x, y)) as f32 * amount;
        if w > 0.0 {
            let (detail, shape) = (*v - fine.data[i], fine.data[i] - wide.data[i]);
            // Etwas dunkler heißt dichtere Linien, und nur die können Feines zeigen.
            *v = (*v * (1.0 - 0.3 * w) + w * (1.5 * detail + 1.6 * shape)).clamp(0.0, 1.0);
        }
    }
}

pub struct Processed {
    /// Ausgeblendetes ist weiß.
    pub gray: Gray,
    /// Dasselbe ohne Ausblenden, nur wenn etwas ausgeblendet ist. Aus `gray` entstünden
    /// Kanten am Rand der Maske.
    pub full: Option<Gray>,
    /// 0 an ausgeblendeten Stellen, sonst 1
    pub keep: Option<Gray>,
    /// Benutzte Schwelle, falls eine aktiv ist
    pub threshold: Option<f32>,
}

/// Größe nach Zuschneiden und Drehen.
pub fn output_size(p: &Picture, a: &Adjust) -> (usize, usize) {
    let (_, _, w, h) = crop_rect(p, a);
    if a.turns % 2 == 1 { (h, w) } else { (w, h) }
}

fn crop_rect(p: &Picture, a: &Adjust) -> (usize, usize, usize, usize) {
    let part = |lo: f32, hi: f32, n: usize| {
        let lo = lo.clamp(0.0, 0.95);
        let hi = hi.clamp(0.0, 0.98 - lo);
        let start = ((lo * n as f32) as usize).min(n - 1);
        let len = (((1.0 - lo - hi) * n as f32).round() as usize).clamp(1, n - start);
        (start, len)
    };
    let (x, w) = part(a.crop[0], a.crop[2], p.width);
    let (y, h) = part(a.crop[1], a.crop[3], p.height);
    (x, y, w, h)
}

/// Rechnet eine Stelle im bearbeiteten Bild ins Original zurück. Eingabe in Bildpunkten,
/// Ausgabe zwischen 0 und 1.
pub fn to_source(p: &Picture, a: &Adjust, x: f64, y: f64) -> (f64, f64) {
    let (x0, y0, w, h) = crop_rect(p, a);
    let (ow, oh) = output_size(p, a);
    let x = if a.flip_h { ow as f64 - x } else { x };
    let y = if a.flip_v { oh as f64 - y } else { y };
    let (w, h) = (w as f64, h as f64);
    let (sx, sy) = match a.turns % 4 {
        0 => (x, y),
        1 => (y, h - x),
        2 => (w - x, h - y),
        _ => (w - y, x),
    };
    (
        (x0 as f64 + sx) / p.width as f64,
        (y0 as f64 + sy) / p.height as f64,
    )
}

/// `focus` arbeitet Augen, Nase und Mund heraus, 0 lässt alles, 1 ist kräftig.
pub fn process(
    p: &Picture,
    a: &Adjust,
    split: Option<&Split>,
    mask: Option<&Mask>,
    focus: Option<(&[Face], f32)>,
) -> Processed {
    let (x0, y0, w, h) = crop_rect(p, a);
    let (ow, oh) = output_size(p, a);
    let mut g = Gray::new(ow, oh, |x, y| {
        let x = if a.flip_h { ow - 1 - x } else { x };
        let y = if a.flip_v { oh - 1 - y } else { y };
        let (sx, sy) = match a.turns % 4 {
            0 => (x, y),
            1 => (y, h - 1 - x),
            2 => (w - 1 - x, h - 1 - y),
            _ => (w - 1 - y, x),
        };
        let rgb = p.rgb[(y0 + sy) * p.width + x0 + sx];
        if let Some(s) = split {
            return s.tone(rgb);
        }
        let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0);
        0.299 * r + 0.587 * g + 0.114 * b
    });
    g.blur(a.blur);
    if a.sharpen > 0.0 {
        let mut soft = g.clone();
        soft.blur(2.0);
        for (v, s) in g.data.iter_mut().zip(&soft.data) {
            *v = (*v + (*v - s) * a.sharpen).clamp(0.0, 1.0);
        }
    }
    let range = (a.white - a.black).max(0.004);
    let gamma = 1.0 / a.gamma.max(0.05);
    // Kontrast -1 macht einheitlich grau, 0 lässt alles, 1 vervierfacht
    let slope = 4f32.powf(a.contrast.clamp(-1.0, 1.0)) * if a.contrast <= -1.0 { 0.0 } else { 1.0 };
    for v in &mut g.data {
        *v = ((*v - a.black) / range).clamp(0.0, 1.0).powf(gamma);
        *v = ((*v + a.brightness - 0.5) * slope + 0.5).clamp(0.0, 1.0);
        if a.invert {
            *v = 1.0 - *v;
        }
        if *v >= a.background && a.background < 1.0 {
            *v = 1.0;
        }
    }
    for (face, amount) in focus
        .into_iter()
        .flat_map(|(f, k)| f.iter().map(move |f| (f, k)))
    {
        bring_out(&mut g, face, amount, |x, y| {
            let (u, v) = to_source(p, a, x, y);
            [u * p.width as f64, v * p.height as f64]
        });
    }
    let painted = mask.map(|m| m.project(p, a));
    if let Some(m) = &painted {
        for (v, &m) in g.data.iter_mut().zip(&m.data) {
            *v *= 1.0 - 0.65 * ((m - 128.0) / 127.0).max(0.0);
        }
    }
    let threshold = match a.threshold {
        Threshold::Off => None,
        Threshold::Otsu => Some(g.otsu()),
        Threshold::Fixed(t) => Some(t),
    };
    if let Some(t) = threshold {
        for v in &mut g.data {
            *v = if *v < t { 0.0 } else { 1.0 };
        }
    }
    let hides = mask.is_some_and(Mask::hides);
    let keep = painted.filter(|_| hides).map(|mut m| {
        for v in &mut m.data {
            *v = if *v < 64.0 { 0.0 } else { 1.0 };
        }
        m
    });
    let full = keep.as_ref().map(|_| g.clone());
    if let Some(k) = &keep {
        for (v, k) in g.data.iter_mut().zip(&k.data) {
            *v = if *k > 0.5 { *v } else { 1.0 };
        }
    }
    Processed {
        gray: g,
        full,
        keep,
        threshold,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Picture {
        // 3x2 mit eindeutigen Grauwerten 0, 40, 80 / 120, 160, 200
        Picture {
            width: 3,
            height: 2,
            rgb: (0..6).map(|i| [i * 40; 3]).collect(),
        }
    }

    fn values(a: Adjust) -> (usize, Vec<u8>) {
        let g = process(&picture(), &a, None, None, None).gray;
        let v = g.data.iter().map(|v| (v * 255.0).round() as u8).collect();
        (g.width, v)
    }

    #[test]
    fn drehen_spiegeln_zuschneiden() {
        let a = Adjust::default();
        assert_eq!(values(a), (3, vec![0, 40, 80, 120, 160, 200]));
        assert_eq!(
            values(Adjust { turns: 1, ..a }),
            (2, vec![120, 0, 160, 40, 200, 80])
        );
        assert_eq!(
            values(Adjust { turns: 3, ..a }),
            (2, vec![80, 200, 40, 160, 0, 120])
        );
        assert_eq!(
            values(Adjust { flip_h: true, ..a }),
            (3, vec![80, 40, 0, 200, 160, 120])
        );
        let crop = [0.34, 0.0, 0.0, 0.5];
        assert_eq!(values(Adjust { crop, ..a }), (2, vec![40, 80]));
        // Unsinnige Werte lassen immer etwas übrig
        let crop = [0.9, 0.9, 0.9, 0.9];
        assert_eq!(values(Adjust { crop, ..a }).1.len(), 1);
    }

    #[test]
    fn tonwerte() {
        let a = Adjust::default();
        assert_eq!(values(Adjust { invert: true, ..a }).1[5], 55);
        assert_eq!(
            values(Adjust {
                background: 0.6,
                ..a
            })
            .1,
            [0, 40, 80, 120, 255, 255]
        );
        assert_eq!(values(Adjust { black: 0.5, ..a }).1[..3], [0, 0, 0]);
        assert_eq!(
            values(Adjust {
                contrast: -1.0,
                ..a
            })
            .1,
            [128; 6]
        );
        let v = values(Adjust { gamma: 2.0, ..a }).1;
        assert!(v[2] > 80 && v[0] == 0);
    }

    #[test]
    fn dunkles_motiv_vor_hellgrau() {
        // Hintergrund 230 bis 238, Motiv 5 bis 60
        let p = Picture {
            width: 100,
            height: 100,
            rgb: (0..10_000)
                .map(|i| {
                    let (x, y) = (i % 100, i / 100);
                    let inside = (30..70).contains(&x) && (30..70).contains(&y);
                    [if inside {
                        5 + (x - 30) * 55 / 40
                    } else {
                        230 + x / 12
                    } as u8; 3]
                })
                .collect(),
        };
        let mut a = Adjust {
            flip_v: true,
            ..Adjust::default()
        };
        a.auto_tones(&p, None);
        assert!(a.flip_v);
        let g = process(&p, &a, None, None, None).gray;
        assert!(g.at(5, 5) == 1.0 && g.at(95, 50) == 1.0);
        assert!(g.at(32, 50) < 0.25 && g.at(68, 50) > 0.5, "{a:?}");
    }

    #[test]
    fn otsu_trennt_zwei_haufen() {
        let g = Gray::new(100, 10, |x, _| if x < 30 { 0.2 } else { 0.8 });
        let t = g.otsu();
        assert!((0.45..0.55).contains(&t), "{t}");
        let flat = Gray::new(4, 4, |_, _| 0.7);
        assert!(flat.otsu().is_finite());
    }

    #[test]
    fn weichzeichnen_erhaelt_die_helligkeit() {
        let mut g = Gray::new(41, 41, |x, y| if (x, y) == (20, 20) { 1.0 } else { 0.0 });
        g.blur(4.0);
        assert!((g.data.iter().sum::<f32>() - 1.0).abs() < 1e-3);
        assert!(g.at(20, 20) < 0.1 && (g.at(17, 20) - g.at(23, 20)).abs() < 1e-5);
    }

    #[test]
    fn durchsichtig_wird_weiss_und_muell_ein_fehler() {
        let p = Picture::from_rgba(1, 1, vec![0, 0, 0, 0]).unwrap();
        assert_eq!(p.rgb, [[255; 3]]);
        assert!(matches!(
            Picture::decode(b"kein bild"),
            Err(ImageError::Decode(_))
        ));
        assert_eq!(Picture::from_rgba(2, 2, vec![0]), Err(ImageError::Empty));
    }

    #[test]
    fn projektdatei_behaelt_das_bild() {
        let p = picture();
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Picture>(&json).unwrap(), p);
    }
}
