//! SVG-Import: löst Gruppen und Transformationen auf und macht Kurven zu Linienzügen.

use crate::fill::Area;
use crate::geom::{Point, Polyline, Rect, bounds, pt};
use std::sync::Arc;
use usvg::tiny_skia_path::PathSegment;

/// CSS-Pixel (96 dpi) in Millimeter
const MM_PER_PX: f64 = 25.4 / 96.0;

#[derive(Debug, Clone, PartialEq)]
pub enum SvgError {
    Invalid(String),
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SvgNote {
    ImagesSkipped,
    ClipIgnored,
    DashIgnored,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColorGroup {
    pub color: [u8; 3],
    pub lines: Vec<Polyline>,
    /// Gefüllte Flächen dieser Farbe und was sie verdeckt, in Malreihenfolge
    pub areas: Vec<Area>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SvgImport {
    /// Nach Farbe getrennt, in der Reihenfolge des ersten Auftretens. Y zeigt nach hinten.
    pub groups: Vec<ColorGroup>,
    pub width: f64,
    pub height: f64,
    pub notes: Vec<SvgNote>,
}

/// `tolerance` ist die größte erlaubte Abweichung der Linienzüge von der Kurve in mm.
pub fn import(data: &[u8], tolerance: f64) -> Result<SvgImport, SvgError> {
    // Systemschriften werden erst geladen, wenn das SVG Text enthält.
    let fonts = usvg::FontdbResolver::new(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        db
    });
    let mut resolvers = usvg::Resolvers {
        font: &fonts,
        ..usvg::Resolvers::default()
    };
    // Verweise auf Dateien außerhalb des SVG nie öffnen.
    resolvers.image_href.resolve_string = Box::new(|_, _, _| None);
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &resolvers)
        .map_err(|e| SvgError::Invalid(e.to_string()))?;
    let size = tree.size();
    let mut out = SvgImport {
        width: f64::from(size.width()) * MM_PER_PX,
        height: f64::from(size.height()) * MM_PER_PX,
        ..SvgImport::default()
    };
    let mut fills = Vec::new();
    walk(tree.root(), &mut out, &mut fills, tolerance.max(0.001));
    assign_fills(&mut out, &fills);
    // Weiß auf Papier sieht man nicht. Nur eine rein weiße Grafik behält ihre Linien.
    if out.groups.iter().any(|g| !is_white(g.color)) {
        out.groups.retain(|g| !is_white(g.color));
    }
    if out.groups.is_empty() {
        return Err(SvgError::Empty);
    }
    Ok(out)
}

/// Gefüllte Fläche beim Einlesen
struct Painted {
    color: [u8; 3],
    rings: Arc<Vec<Polyline>>,
    even_odd: bool,
    opaque: bool,
    bounds: Rect,
}

/// Fast Weißes gilt als Papier. Es verdeckt, wird aber nicht gezeichnet.
fn is_white(c: [u8; 3]) -> bool {
    c.iter().all(|&v| v > 242)
}

/// Verteilt die Flächen auf ihre Farben. Was später gemalt wird, verdeckt.
fn assign_fills(out: &mut SvgImport, fills: &[Painted]) {
    let white = is_white;
    for f in fills.iter().filter(|f| !white(f.color)) {
        if !out.groups.iter().any(|g| g.color == f.color) {
            out.groups.push(ColorGroup {
                color: f.color,
                lines: Vec::new(),
                areas: Vec::new(),
            });
        }
    }
    for g in out.groups.iter_mut().filter(|g| !white(g.color)) {
        let mut own: Vec<Rect> = Vec::new();
        for f in fills {
            let mine = f.color == g.color;
            let touches = |r: &Rect| {
                r.min.x < f.bounds.max.x
                    && r.max.x > f.bounds.min.x
                    && r.min.y < f.bounds.max.y
                    && r.max.y > f.bounds.min.y
            };
            if mine {
                own.push(f.bounds);
            } else if !(f.opaque && own.iter().any(touches)) {
                continue;
            }
            g.areas.push(Area {
                rings: f.rings.clone(),
                even_odd: f.even_odd,
                own: mine,
            });
        }
    }
}

fn note(out: &mut SvgImport, n: SvgNote) {
    if !out.notes.contains(&n) {
        out.notes.push(n);
    }
}

fn walk(group: &usvg::Group, out: &mut SvgImport, fills: &mut Vec<Painted>, tol: f64) {
    if group.clip_path().is_some() || group.mask().is_some() {
        note(out, SvgNote::ClipIgnored);
    }
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => walk(g, out, fills, tol),
            usvg::Node::Text(t) => walk(t.flattened(), out, fills, tol),
            usvg::Node::Image(_) => note(out, SvgNote::ImagesSkipped),
            usvg::Node::Path(p) if p.is_visible() => path(p, out, fills, tol),
            usvg::Node::Path(_) => {}
        }
    }
}

fn paint_color(paint: &usvg::Paint) -> [u8; 3] {
    let stop = |stops: &[usvg::Stop]| stops.first().map(|s| s.color());
    let c = match paint {
        usvg::Paint::Color(c) => Some(*c),
        usvg::Paint::LinearGradient(g) => stop(g.stops()),
        usvg::Paint::RadialGradient(g) => stop(g.stops()),
        usvg::Paint::Pattern(_) => None,
    };
    c.map_or([0, 0, 0], |c| [c.red, c.green, c.blue])
}

fn path(p: &usvg::Path, out: &mut SvgImport, fills: &mut Vec<Painted>, tol: f64) {
    // Flächen ohne Strich werden als Umriss gezeichnet.
    let Some(paint) = p
        .stroke()
        .map(|s| s.paint())
        .or(p.fill().map(|f| f.paint()))
    else {
        return;
    };
    if p.stroke().is_some_and(|s| s.dasharray().is_some()) {
        note(out, SvgNote::DashIgnored);
    }
    let color = paint_color(paint);
    let t = p.abs_transform();
    let height = out.height;
    let map = |q: usvg::tiny_skia_path::Point| {
        let (x, y) = (f64::from(q.x), f64::from(q.y));
        let (sx, kx, tx) = (f64::from(t.sx), f64::from(t.kx), f64::from(t.tx));
        let (ky, sy, ty) = (f64::from(t.ky), f64::from(t.sy), f64::from(t.ty));
        pt(
            (sx * x + kx * y + tx) * MM_PER_PX,
            height - (ky * x + sy * y + ty) * MM_PER_PX,
        )
    };

    let mut lines: Vec<Polyline> = Vec::new();
    let mut cur: Polyline = Vec::new();
    for seg in p.data().segments() {
        match seg {
            PathSegment::MoveTo(a) => {
                lines.push(std::mem::take(&mut cur));
                cur.push(map(a));
            }
            PathSegment::LineTo(a) => cur.push(map(a)),
            PathSegment::QuadTo(a, b) => {
                if let Some(&start) = cur.last() {
                    // Quadratische Kurve als kubische schreiben
                    let (a, b) = (map(a), map(b));
                    let c1 = start + (a - start) * (2.0 / 3.0);
                    let c2 = b + (a - b) * (2.0 / 3.0);
                    flatten_cubic(&mut cur, [start, c1, c2, b], tol);
                }
            }
            PathSegment::CubicTo(a, b, c) => {
                if let Some(&start) = cur.last() {
                    flatten_cubic(&mut cur, [start, map(a), map(b), map(c)], tol);
                }
            }
            PathSegment::Close => {
                if let Some(&first) = cur.first() {
                    if cur.last() != Some(&first) {
                        cur.push(first);
                    }
                    lines.push(std::mem::replace(&mut cur, vec![first]));
                }
            }
        }
    }
    lines.push(cur);
    lines.retain(|l| l.len() > 1 && l.iter().all(|p| p.is_finite()));
    if lines.is_empty() {
        return;
    }
    if let (Some(f), Some(b)) = (p.fill(), bounds(&lines)) {
        fills.push(Painted {
            color: paint_color(f.paint()),
            rings: Arc::new(lines.clone()),
            even_odd: f.rule() == usvg::FillRule::EvenOdd,
            opaque: f.opacity().get() > 0.5,
            bounds: b,
        });
    }
    match out.groups.iter_mut().find(|g| g.color == color) {
        Some(g) => g.lines.append(&mut lines),
        None => out.groups.push(ColorGroup {
            color,
            lines,
            areas: Vec::new(),
        }),
    }
}

/// Zerlegt eine kubische Bézierkurve so fein, dass die Sehnen höchstens `tol` abweichen.
fn flatten_cubic(out: &mut Polyline, [p0, p1, p2, p3]: [Point; 4], tol: f64) {
    // Schranke über die zweite Ableitung: Fehler <= 6*d / (8 n²)
    let d = (p0 - p1 * 2.0 + p2).len().max((p1 - p2 * 2.0 + p3).len());
    let n = ((0.75 * d / tol).sqrt().ceil()).clamp(1.0, 5000.0) as usize;
    for i in 1..=n {
        let t = i as f64 / n as f64;
        let u = 1.0 - t;
        out.push(if i == n {
            p3
        } else {
            p0 * (u * u * u) + p1 * (3.0 * u * u * t) + p2 * (3.0 * u * t * t) + p3 * (t * t * t)
        });
    }
}
