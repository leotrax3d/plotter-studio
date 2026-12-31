//! Schreibt G-Code aus Linien und Vorlagen.

use super::coords::pen_to_nozzle;
use super::stops::{TOUCH_COMMAND, TOUCH_RESET, height_point, stops, touch_setup};
use super::trace::PenZ;
use crate::doc::PenJob;
use crate::geom::{Point, Rect, pt};
use crate::profile::{HeightMode, Profile};
use std::fmt::Write;

/// Längster Farbname in Bedienhinweisen. Die Firmware nimmt höchstens 96 Zeichen je Befehl.
const MAX_COLOR_CHARS: usize = 20;

/// Macht Text für Anzeige und Kommentare tauglich: nur ASCII, keine Steuerzeichen.
pub fn ascii(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'Ä' => out.push_str("Ae"),
            'Ö' => out.push_str("Oe"),
            'Ü' => out.push_str("Ue"),
            'ß' => out.push_str("ss"),
            ';' | '*' | '{' | '}' => out.push(' '),
            c if c.is_ascii_graphic() || c == ' ' => out.push(c),
            c if c.is_whitespace() => out.push(' '),
            _ => out.push('_'),
        }
    }
    out.trim().to_string()
}

fn color_name(job: &PenJob) -> String {
    let name: String = ascii(&job.pen.name).chars().take(MAX_COLOR_CHARS).collect();
    if name.is_empty() { "?".into() } else { name }
}

/// Zahl mit höchstens drei Nachkommastellen, ohne überflüssige Nullen.
pub(super) fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn feed(mm_per_s: f64) -> String {
    num((mm_per_s * 60.0).round())
}

pub fn format_duration(seconds: f64) -> String {
    let min = (seconds / 60.0).ceil().max(0.0) as u64;
    if min >= 60 {
        format!("{} h {:02} min", min / 60, min % 60)
    } else {
        format!("{min} min")
    }
}

/// Platzhalter in Vorlagen. Unbekannte bleiben stehen und fallen in der Prüfung auf.
fn fill(template: &str, profile: &Profile, pen: &str, old_pen: &str, paper: &str) -> String {
    let mut out = template.to_string();
    for (key, value) in [
        ("{paper}", paper.to_string()),
        ("{old_pen}", old_pen.to_string()),
        ("{pen}", pen.to_string()),
        ("{z_change}", num(profile.change_z)),
        ("{change_x}", num(profile.change_pos.x)),
        ("{change_y}", num(profile.change_pos.y)),
        ("{z_up}", num(profile.z_up())),
        ("{z_down}", num(profile.z_down())),
        ("{f_z}", feed(profile.z_speed)),
        ("{f_travel}", feed(profile.travel_speed)),
    ] {
        out = out.replace(key, &value);
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Nummeriert die Bedienhinweise durch, damit am Drucker zu sehen ist, wie viele noch kommen.
fn number_steps(gcode: &str, total: usize) -> String {
    let mut out = String::with_capacity(gcode.len() + 64);
    let mut step = 0;
    for line in gcode.lines() {
        if line.starts_with("M0 ") {
            step += 1;
            out.push_str(&line.replace("{step}", &format!("{step}/{total}")));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// Was mit dem Blatt zu tun ist. Maße auf 0,5 mm, genauer legt es niemand von Hand hin.
fn paper_hint(paper: Option<Rect>, resume: bool) -> String {
    let half = |v: f64| num((v * 2.0).round() / 2.0);
    match paper {
        _ if resume => "Leave the paper exactly where it is".into(),
        Some(r) => format!(
            "Tape down the paper, {} x {} mm. Front left corner at X{} Y{}",
            half(r.width()),
            half(r.height()),
            half(r.min.x),
            half(r.min.y)
        ),
        None => "Tape down a sheet of paper in the middle of the bed".into(),
    }
}

pub fn generate(
    profile: &Profile,
    jobs: &[PenJob],
    paper: Option<Rect>,
    date: &str,
    seconds: Option<f64>,
) -> String {
    let mut g = String::new();
    let colors: Vec<String> = jobs.iter().map(color_name).collect();
    header(&mut g, profile, jobs, &colors, date, seconds);
    let sheet = paper_hint(paper, jobs.first().is_some_and(|j| j.resume));

    for (i, job) in jobs.iter().enumerate() {
        let template = if i == 0 {
            &profile.start_code
        } else {
            &profile.change_code
        };
        let old = i.checked_sub(1).map_or("", |n| &colors[n]);
        let _ = writeln!(g, "; --- Pen {}: {} ---", i + 1, colors[i]);
        g.push_str(&fill(template, profile, &colors[i], old, &sheet));
        set_height(&mut g, profile, job, paper);
        if let Some(r) = job.probe.filter(|_| i == 0) {
            probe(&mut g, profile, job, &r);
        }
        let _ = writeln!(g, "M117 Drawing {}/{}: {}", i + 1, jobs.len(), colors[i]);
        draw(&mut g, profile, job);
    }
    if !jobs.is_empty() {
        let last = colors.last().map_or("", String::as_str);
        g.push_str("; --- End ---\n");
        g.push_str(&fill(&profile.end_code, profile, last, last, &sheet));
    }
    let planned: Vec<&PenJob> = jobs.iter().collect();
    number_steps(&g, stops(profile, &planned).len())
}

/// Stellt die Höhe eines frisch eingesetzten Stifts ein. Das Bett ist dabei noch unten.
fn set_height(g: &mut String, p: &Profile, job: &PenJob, paper: Option<Rect>) {
    let n = height_point(p, paper, job);
    let up = num(PenZ::new(p, &job.pen).up);
    let (fz, ft) = (feed(p.z_speed), feed(p.travel_speed));
    let gap = num(p.gap);
    match p.height {
        HeightMode::Fixed => {}
        HeightMode::Manual => {
            let _ = write!(
                g,
                "; --- Pen height ---
G0 X{} Y{} F{ft}
G1 Z{up} F{fz}
M400
M117 Set the pen height
M0 Step {{step}}: Slide the pen until its tip is {gap} mm above the paper, then clamp it
",
                num(n.x),
                num(n.y)
            );
        }
        HeightMode::Touch => {
            let setup = touch_setup(n);
            let _ = write!(
                g,
                "; --- Pen touches the paper ---
M117 Pen touches the paper, hands off
{setup}
{TOUCH_COMMAND}
{TOUCH_RESET}
G1 Z{up} F{fz}
M400
M117 Check the pen height
M0 Step {{step}}: Is the pen tip {gap} mm above the paper? If not, turn the printer off
"
            );
        }
    }
}

/// Fährt angehoben einmal außen herum und wartet dann an der Wechselposition.
fn probe(g: &mut String, p: &Profile, job: &PenJob, r: &Rect) {
    let up = num(PenZ::new(p, &job.pen).up);
    let (fz, ft) = (feed(p.z_speed), feed(p.travel_speed));
    let slow = feed(p.travel_speed.min(60.0));
    let (a, b) = (r.min, r.max);
    g.push_str("; --- Test run ---\nM117 Test run, watch the pen\n");
    for (i, q) in [a, pt(b.x, a.y), b, pt(a.x, b.y), a]
        .into_iter()
        .enumerate()
    {
        let n = pen_to_nozzle(q, p.offset + job.pen.offset);
        let f = if i == 0 { &ft } else { &slow };
        let _ = writeln!(g, "G0 X{} Y{} F{f}", num(n.x), num(n.y));
        if i == 0 {
            let _ = writeln!(g, "G1 Z{up} F{fz}");
        }
    }
    g.push_str(&fill(PROBE_END, p, "", "", ""));
}

const PROBE_END: &str = "G1 Z{z_change} F{f_z}
G0 X{change_x} Y{change_y} F{f_travel}
M400
M117 Test run finished
M0 Step {step}: Did the pen stay above the paper? If not, move the paper. Then draw
";

fn header(
    g: &mut String,
    p: &Profile,
    jobs: &[PenJob],
    colors: &[String],
    date: &str,
    seconds: Option<f64>,
) {
    let _ = writeln!(g, "; Plotter-Studio {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(g, "; Date: {}", ascii(date));
    let _ = writeln!(g, "; Profile: {}", ascii(&p.name));
    let _ = writeln!(g, "; Pen offset: X{} Y{}", num(p.offset.x), num(p.offset.y));
    let _ = writeln!(
        g,
        "; Z: contact {}, down {}, up {}, change {}",
        num(p.contact()),
        num(p.z_down()),
        num(p.z_up()),
        num(p.change_z)
    );
    for (job, name) in jobs.iter().zip(colors) {
        let [r, gr, b] = job.pen.color;
        let _ = writeln!(
            g,
            "; Pen: {name} #{r:02x}{gr:02x}{b:02x}, correction X{} Y{} Z{}, press {}",
            num(job.pen.offset.x),
            num(job.pen.offset.y),
            num(job.pen.z_offset),
            num(PenZ::new(p, &job.pen).press())
        );
    }
    if let Some(s) = seconds {
        let _ = writeln!(g, "; Estimated time: {}", format_duration(s));
    }
}

fn draw(g: &mut String, profile: &Profile, job: &PenJob) {
    let z = PenZ::new(profile, &job.pen);
    let (up, down) = (num(z.up), num(z.down));
    let (fz, ft, fd) = (
        feed(profile.z_speed),
        feed(profile.travel_speed),
        feed(job.pen.speed),
    );
    let xy = |p: Point| {
        let n = pen_to_nozzle(p, profile.offset + job.pen.offset);
        (num(n.x), num(n.y))
    };
    for (i, line) in job.lines.iter().enumerate() {
        let down = job.z.get(i).map_or_else(|| down.clone(), |&z| num(z));
        let Some((&first, rest)) = line.split_first() else {
            continue;
        };
        let mut last = xy(first);
        // Hier ist der Stift immer oben: nach dem Wechsel auf Wechselhöhe, sonst auf z_up.
        let _ = writeln!(g, "G0 X{} Y{} F{ft}", last.0, last.1);
        let _ = writeln!(g, "G1 Z{down} F{fz}");
        let mut f = format!(" F{fd}");
        for &p in rest {
            let next = xy(p);
            // Punkte, die gerundet zusammenfallen, ergeben keine Bewegung.
            if next != last {
                let _ = writeln!(g, "G1 X{} Y{}{f}", next.0, next.1);
                f.clear();
                last = next;
            }
        }
        let _ = writeln!(g, "G1 Z{up} F{fz}");
    }
    for line in &job.hover {
        for (i, &p) in line.iter().enumerate() {
            let (x, y) = xy(p);
            if i == 0 {
                let _ = writeln!(g, "G0 X{x} Y{y} F{ft}");
                let _ = writeln!(g, "G1 Z{up} F{fz}");
            } else {
                let _ = writeln!(g, "G0 X{x} Y{y} F{fd}");
            }
        }
    }
}
