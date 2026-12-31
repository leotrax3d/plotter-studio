//! Findet Gesichter und stellt das Motiv frei. Die Netze stecken im Programm, nichts geht ins Netz.

use crate::raster::{Face, Gray, Mask, Picture};
use image::imageops::{FilterType, resize};
use image::{Rgb, RgbImage};
use rten::Model;
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, NdTensorView};

static FACES: &[u8] = include_bytes!("../models/yunet.onnx");
static PEOPLE: &[u8] = include_bytes!("../models/pphumanseg.onnx");
static THINGS: &[u8] = include_bytes!("../models/u2netp.onnx");

/// Das Netz ließ sich nicht ausführen.
#[derive(Debug, Clone, PartialEq)]
pub struct NetError(pub String);

fn fail(e: impl std::fmt::Display) -> NetError {
    NetError(e.to_string())
}

fn scaled(p: &Picture, w: u32, h: u32) -> Result<RgbImage, NetError> {
    let raw = p.rgb.as_flattened().to_vec();
    let img = RgbImage::from_raw(p.width as u32, p.height as u32, raw);
    let img = img.ok_or_else(|| fail("image size"))?;
    Ok(resize(&img, w, h, FilterType::Triangle))
}

/// `tone` rechnet Kanal und Wert (0 bis 255) in das um, was das Netz erwartet.
fn run(
    net: &'static [u8],
    img: &RgbImage,
    outputs: usize,
    tone: impl Fn(usize, &Rgb<u8>) -> f32,
) -> Result<Vec<rten::Value>, NetError> {
    let model = Model::load_static_slice(net).map_err(fail)?;
    let shape = [1, 3, img.height() as usize, img.width() as usize];
    let input = NdTensor::<f32, 4>::from_fn(shape, |[_, c, y, x]| {
        tone(c, img.get_pixel(x as u32, y as u32))
    });
    let (Some(&id), Some(out)) = (model.input_ids().first(), model.output_ids().get(..outputs))
    else {
        return Err(fail("unerwarteter Aufbau"));
    };
    model
        .run(vec![(id, input.view().into())], out, None)
        .map_err(fail)
}

/// Gesichter, das deutlichste zuerst. Zu kleine zählen nicht.
pub fn faces(p: &Picture) -> Result<Vec<Face>, NetError> {
    const SIDE: u32 = 640;
    const STRIDES: [usize; 3] = [8, 16, 32];
    let k = f64::from(SIDE) / p.width.max(p.height) as f64;
    let side = |n: usize| ((n as f64 * k).round() as u32).clamp(1, SIDE);
    let small = scaled(p, side(p.width), side(p.height))?;
    let mut img = RgbImage::new(SIDE, SIDE);
    image::imageops::replace(&mut img, &small, 0, 0);
    // Das Netz erwartet Blau, Grün, Rot.
    let out = run(FACES, &img, 12, |c, p| f32::from(p.0[2 - c]))?;
    let out: Vec<NdTensorView<f32, 3>> = out
        .iter()
        .map(|o| o.try_into().map_err(|_| fail("unerwartete Ausgabe")))
        .collect::<Result<_, _>>()?;
    let mut found: Vec<(f32, Face)> = Vec::new();
    for (i, stride) in STRIDES.into_iter().enumerate() {
        let (class, object, marks) = (&out[i], &out[i + 3], &out[i + 9]);
        let columns = SIDE as usize / stride;
        for n in 0..columns * columns {
            let score = (class[[0, n, 0]] * object[[0, n, 0]]).max(0.0).sqrt();
            if score < 0.7 {
                continue;
            }
            let cell = [(n % columns) as f64, (n / columns) as f64];
            let mark = |j: usize| {
                [0, 1].map(|a| {
                    let v = f64::from(marks[[0, n, 2 * j + a]]);
                    (v + cell[a]) * stride as f64 / k
                })
            };
            let face = Face {
                eyes: [mark(0), mark(1)],
                nose: mark(2),
                mouth: [mark(3), mark(4)],
            };
            if face.size() * k > 6.0 {
                found.push((score, face));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    // Dasselbe Gesicht meldet sich an mehreren Stellen.
    let mut faces: Vec<Face> = Vec::new();
    for (_, f) in found {
        let near = |o: &Face| {
            let d = [0, 1].map(|a| o.nose[a] - f.nose[a]);
            d[0].hypot(d[1]) < o.size().max(f.size())
        };
        if !faces.iter().any(near) {
            faces.push(f);
        }
    }
    Ok(faces)
}

/// Maske mit 255 auf dem Motiv und 0 im Hintergrund. `None`, wenn sich nichts abhebt.
pub fn subject(p: &Picture) -> Result<Option<Mask>, NetError> {
    let rough = if faces(p)?.is_empty() {
        things(p)?
    } else {
        people(p)?
    };
    let mut mask = Mask::new(p);
    let (w, h) = (mask.width, mask.height);
    let luma = scaled(p, w as u32, h as u32)?;
    let luma = Gray::new(w, h, |x, y| {
        let [r, g, b] = luma.get_pixel(x as u32, y as u32).0.map(f32::from);
        (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
    });
    let wide = Gray::new(w, h, |x, y| {
        rough.sample(
            (x as f64 + 0.5) * rough.width as f64 / w as f64,
            (y as f64 + 0.5) * rough.height as f64 / h as f64,
        )
    });
    let mut sharp = follow_edges(&luma, &wide);
    // Einzelne Haare kann ein Stift ohnehin nicht freistellen, Zacken sieht man.
    sharp.blur(w.max(h) as f32 / 130.0);
    let mut on: Vec<bool> = sharp.data.iter().map(|&v| v > 0.5).collect();
    drop_specks(&mut on, w);
    let share = on.iter().filter(|v| **v).count() as f64 / on.len() as f64;
    if !(0.01..0.99).contains(&share) {
        return Ok(None);
    }
    for (m, on) in mask.data.iter_mut().zip(on) {
        *m = if on { 255 } else { 0 };
    }
    Ok(Some(mask))
}

fn view(out: &[rten::Value]) -> Result<NdTensorView<'_, f32, 4>, NetError> {
    let first = out.first().ok_or_else(|| fail("keine Ausgabe"))?;
    first.try_into().map_err(|_| fail("unerwartete Ausgabe"))
}

fn people(p: &Picture) -> Result<Gray, NetError> {
    let img = scaled(p, 192, 192)?;
    let out = run(PEOPLE, &img, 1, |c, p| f32::from(p.0[c]) / 127.5 - 1.0)?;
    let v = view(&out)?;
    let [_, channels, height, width] = v.shape();
    if channels != 2 {
        return Err(fail("unerwartete Ausgabe"));
    }
    Ok(Gray::new(width, height, |x, y| {
        let (back, front) = (v[[0, 0, y, x]], v[[0, 1, y, x]]);
        front / (front + back).max(1e-6)
    }))
}

fn things(p: &Picture) -> Result<Gray, NetError> {
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];
    let img = scaled(p, 320, 320)?;
    let out = run(THINGS, &img, 1, |c, p| {
        (f32::from(p.0[c]) / 255.0 - MEAN[c]) / SPREAD[c]
    })?;
    let v = view(&out)?;
    let [.., height, width] = v.shape();
    Ok(Gray::new(width, height, |x, y| v[[0, 0, y, x]]))
}

/// Schiebt den groben Rand des Netzes auf die nächste Kante im Bild (Guided Filter).
fn follow_edges(image: &Gray, rough: &Gray) -> Gray {
    const FLAT: f32 = 0.0015;
    let (w, h) = (image.width, image.height);
    let radius = w.max(h) as f32 / 60.0;
    let mean = |f: &dyn Fn(usize) -> f32| {
        let mut g = Gray::new(w, h, |x, y| f(y * w + x));
        g.blur(radius);
        g.data
    };
    let (i, p) = (&image.data, &rough.data);
    let (mi, mp) = (mean(&|k| i[k]), mean(&|k| p[k]));
    let (mii, mip) = (mean(&|k| i[k] * i[k]), mean(&|k| i[k] * p[k]));
    let a: Vec<f32> = (0..w * h)
        .map(|k| (mip[k] - mi[k] * mp[k]) / (mii[k] - mi[k] * mi[k] + FLAT))
        .collect();
    let b: Vec<f32> = (0..w * h).map(|k| mp[k] - a[k] * mi[k]).collect();
    let (ma, mb) = (mean(&|k| a[k]), mean(&|k| b[k]));
    Gray::new(w, h, |x, y| {
        let k = y * w + x;
        // Wo das Netz sicher ist, zählt das Bild nicht.
        match p[k] {
            v if v > 0.97 => 1.0,
            v if v < 0.03 => 0.0,
            _ => ma[k] * i[k] + mb[k],
        }
    })
}

/// Kehrt Inseln und Löcher um, die kleiner als ein halbes Prozent der Fläche sind.
fn drop_specks(on: &mut [bool], width: usize) {
    let least = on.len() / 200;
    let mut seen = vec![false; on.len()];
    for start in 0..on.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut part = vec![start];
        let mut next = 0;
        while let Some(&i) = part.get(next) {
            next += 1;
            let x = i % width;
            let around = [
                (x > 0).then(|| i - 1),
                (x + 1 < width).then_some(i + 1),
                i.checked_sub(width),
                Some(i + width).filter(|&j| j < on.len()),
            ];
            for j in around.into_iter().flatten() {
                if !seen[j] && on[j] == on[start] {
                    seen[j] = true;
                    part.push(j);
                }
            }
        }
        if part.len() < least {
            let flipped = !on[start];
            part.into_iter().for_each(|i| on[i] = flipped);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mona() -> Picture {
        Picture::decode(include_bytes!("../tests/mona.jpg")).unwrap()
    }

    #[test]
    fn gesicht_gefunden() {
        let p = mona();
        let all = faces(&p).unwrap();
        assert_eq!(all.len(), 1);
        // Von Hand abgelesen, als Anteil an Breite und Höhe
        let expect = [(0.404, 0.237), (0.501, 0.231), (0.443, 0.273)];
        let f = all[0];
        for ([x, y], (u, v)) in [f.eyes[0], f.eyes[1], f.nose].into_iter().zip(expect) {
            let d = (x / p.width as f64 - u).hypot(y / p.height as f64 - v);
            assert!(d < 0.02, "{x} {y}");
        }
    }

    #[test]
    fn motiv_freigestellt() {
        let m = subject(&mona()).unwrap().unwrap();
        let at = |u: f64, v: f64| {
            m.data[(v * m.height as f64) as usize * m.width + (u * m.width as f64) as usize]
        };
        // Gesicht, dunkles Haar, dunkles Kleid und Hände
        for (u, v) in [(0.45, 0.25), (0.63, 0.3), (0.5, 0.65), (0.42, 0.83)] {
            assert_eq!(at(u, v), 255, "{u} {v}");
        }
        for (u, v) in [(0.05, 0.05), (0.9, 0.1), (0.1, 0.4), (0.95, 0.3)] {
            assert_eq!(at(u, v), 0, "{u} {v}");
        }
    }

    #[test]
    fn leeres_bild_ohne_motiv() {
        let p = Picture {
            width: 60,
            height: 40,
            rgb: vec![[200; 3]; 2400],
        };
        assert!(faces(&p).unwrap().is_empty());
        assert!(subject(&p).unwrap().is_none());
    }
}
