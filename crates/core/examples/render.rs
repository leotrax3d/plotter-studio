//! Zeigt, was ein Verfahren mit den Standardwerten aus einem Bild macht:
//! `cargo run --example render -- bild.jpg ausgabe.svg zeichnung 0.5`

use plotter_core::doc::{Layer, Pen, PenJob, Project};
use plotter_core::gcode::{emit::format_duration, export_optimized};
use plotter_core::geom::{Rect, length};
use plotter_core::method::*;
use plotter_core::portrait;
use plotter_core::profile::Profile;
use plotter_core::raster::Picture;
use std::fmt::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output, kind, width, rest @ ..] = args.as_slice() else {
        return Err(
            "Aufruf: render BILD AUSGABE.svg VERFAHREN STRICHBREITE [roh] [frei] [gesicht]".into(),
        );
    };
    let picture = Picture::decode(&std::fs::read(input)?).map_err(|e| format!("{e:?}"))?;
    let sheet = Rect::new(0.0, 0.0, 210.0, 148.0);
    let mut layer = Layer::from_image(1, String::new(), 1, picture, sheet);
    let source = layer.image.as_mut().ok_or("kein Bild")?;
    source.method = match kind.as_str() {
        "konturen" => Method::Contour(contour::Params::default()),
        "schraffur" => Method::Hatch(hatch::Params::default()),
        "mittellinie" => Method::Centerline(centerline::Params::default()),
        "wellen" => Method::Waves(waves::Params::default()),
        "punkte" => Method::Dots(dots::Params::default()),
        "flow" => Method::Flow(flow::Params::default()),
        "netz" => Method::Mesh(mesh::Params {
            light: 0.08,
            ..Default::default()
        }),
        "linie" => Method::Dots(dots::Params {
            connect: true,
            light: 0.08,
            ..Default::default()
        }),
        "quadrate" => Method::Halftone(halftone::Params {
            shape: halftone::Shape::Square,
            free: true,
            light: 0.1,
            size: 1.1,
            ..Default::default()
        }),
        "kurven" => Method::Curves(curves::Params::default()),
        _ => Method::Sketch(sketch::Params::default()),
    };
    source.smooth.on = !rest.contains(&"roh".to_string());
    let width: f64 = width.parse()?;
    if rest.contains(&"frei".to_string())
        && let Some(m) = portrait::subject(&source.picture).map_err(|e| e.0)?
    {
        source.hide_background(&m);
    }
    if rest.contains(&"gesicht".to_string()) {
        let found = portrait::faces(&source.picture).map_err(|e| e.0)?;
        (source.focus, source.faces) = (1.0, Some(found.into()));
    }
    source.method.fit_pen(width);
    let start = std::time::Instant::now();
    let done = source
        .generate(&Control::default())
        .map_err(|_| "abgebrochen")?;
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="210mm" height="148mm" viewBox="-105 -74 210 148"><rect x="-105" y="-74" width="210" height="148" fill="white"/><g fill="none" stroke="black" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round">"#,
    );
    for l in &done.lines {
        svg.push_str("<polyline points=\"");
        for p in l.iter().chain(l.last().filter(|_| l.len() == 1)) {
            write!(svg, "{:.2},{:.2} ", p.x, -p.y)?;
        }
        svg.push_str("\"/>");
    }
    svg.push_str("</g></svg>\n");
    std::fs::write(output, svg)?;
    let metres = done.lines.iter().map(|l| length(l)).sum::<f64>() / 1000.0;
    println!(
        "{} Linien, {metres:.1} m, {:?}",
        done.lines.len(),
        start.elapsed()
    );
    let profile = Profile::default();
    let mut job = PenJob::new(Pen::default());
    let c = profile.drawing_area().center();
    job.lines = done
        .lines
        .iter()
        .map(|l| l.iter().map(|&p| p + c).collect())
        .collect();
    let start = std::time::Instant::now();
    let e = export_optimized(
        &profile,
        vec![job],
        &Project::default().plan(),
        "",
        &Control::default(),
    )
    .map_err(|_| "abgebrochen")?;
    println!(
        "Druckzeit {}, {:.1} MB, {} Hübe, Leerfahrt {:.1} m, gesperrt: {}, berechnet in {:?}",
        format_duration(e.trace.total_time()),
        e.gcode.len() as f64 / 1e6,
        e.trace.stats().lifts,
        e.trace.stats().travel / 1000.0,
        e.report.blocked(),
        start.elapsed()
    );
    Ok(())
}
