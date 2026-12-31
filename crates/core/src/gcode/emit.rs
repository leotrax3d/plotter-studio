//! Schreibt G-Code aus Linien und Vorlagen.

use super::coords::pen_to_nozzle;
use super::stops::{TOUCH_COMMAND, TOUCH_RESET, height_point, touch_setup};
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
fn fill(template: &str, profile: &Profile, color: &str) -> String {
    let mut out = template.to_string();
    for (key, value) in [
        ("{farbe}", color.to_string()),
        ("{z_wechsel}", num(profile.change_z)),
        ("{wechsel_x}", num(profile.change_pos.x)),
        ("{wechsel_y}", num(profile.change_pos.y)),
        ("{z_oben}", num(profile.z_up())),
        ("{z_unten}", num(profile.z_down())),
        ("{f_z}", feed(profile.z_speed)),
        ("{f_leer}", feed(profile.travel_speed)),
    ] {
        out = out.replace(key, &value);
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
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

    for (i, job) in jobs.iter().enumerate() {
        let template = if i == 0 {
            &profile.start_code
        } else {
            &profile.change_code
        };
        let _ = writeln!(g, "; --- Stift {}: {} ---", i + 1, colors[i]);
        g.push_str(&fill(template, profile, &colors[i]));
        set_height(&mut g, profile, job, paper);
        if let Some(r) = job.probe.filter(|_| i == 0) {
            probe(&mut g, profile, job, &r);
        }
        draw(&mut g, profile, job);
    }
    if !jobs.is_empty() {
        g.push_str("; --- Ende ---\n");
        g.push_str(&fill(&profile.end_code, profile, ""));
    }
    g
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
                "; --- Stifthoehe ---
G0 X{} Y{} F{ft}
G1 Z{up} F{fz}
M400
M117 Stift einstellen
M0 Stift {gap} mm ueber dem Papier festklemmen, dann weiter
",
                num(n.x),
                num(n.y)
            );
        }
        HeightMode::Touch => {
            let setup = touch_setup(n);
            let _ = write!(
                g,
                "; --- Stift tastet das Papier an ---
{setup}
{TOUCH_COMMAND}
{TOUCH_RESET}
G1 Z{up} F{fz}
M400
M117 Stifthoehe pruefen
M0 Schwebt der Stift {gap} mm ueber dem Papier? Sonst abbrechen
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
    g.push_str("; --- Testlauf ---\n");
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
    g.push_str(&fill(PROBE_END, p, ""));
}

const PROBE_END: &str = "G1 Z{z_wechsel} F{f_z}
G0 X{wechsel_x} Y{wechsel_y} F{f_leer}
M400
M117 Testlauf fertig
M0 Testlauf fertig. Liegt das Blatt richtig? Dann weiter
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
    let _ = writeln!(g, "; Datum: {}", ascii(date));
    let _ = writeln!(g, "; Profil: {}", ascii(&p.name));
    let _ = writeln!(
        g,
        "; Stiftversatz: X{} Y{}",
        num(p.offset.x),
        num(p.offset.y)
    );
    let _ = writeln!(
        g,
        "; Z: Kontakt {}, unten {}, oben {}, Wechsel {}",
        num(p.contact()),
        num(p.z_down()),
        num(p.z_up()),
        num(p.change_z)
    );
    for (job, name) in jobs.iter().zip(colors) {
        let [r, gr, b] = job.pen.color;
        let _ = writeln!(
            g,
            "; Farbe: {name} #{r:02x}{gr:02x}{b:02x}, Korrektur X{} Y{} Z{}, Andruck {}",
            num(job.pen.offset.x),
            num(job.pen.offset.y),
            num(job.pen.z_offset),
            num(PenZ::new(p, &job.pen).press())
        );
    }
    if let Some(s) = seconds {
        let _ = writeln!(g, "; Dauer (geschaetzt): {}", format_duration(s));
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
