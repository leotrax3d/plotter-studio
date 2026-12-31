//! Sicherheitsprüfung des fertigen G-Codes.
//!
//! Geprüft wird nur der eingelesene Text. Damit gelten die Regeln auch für bearbeitete
//! Vorlagen. Befehle, die nicht ausdrücklich erlaubt sind, blockieren den Export.
//!
//! Belege: Prusa-Firmware-Buddy 9.2.0 (cf37f49), Verzeichnisse `lib/Marlin/Marlin/src/gcode`
//! und `src/marlin_stubs`.

use super::coords::nozzle_to_pen;
use super::parse::{Code, Command};
use super::stops::{Stop, TOUCH_COMMAND, TOUCH_RESET, height_point, stops, touch_setup};
use super::trace::{EPS, Move, PenZ, Stroke, Trace};
use crate::doc::PenJob;
use crate::geom::{Point, Rect, pt};
use crate::profile::{HeightMode, PRESS_WARN, Profile};

/// Längster Befehl, den die Firmware annimmt (`MAX_CMD_SIZE` 96 samt Nullbyte)
const MAX_COMMAND: usize = 95;
/// Größtes X/Y-Tempo der Firmware in mm/s (`DEFAULT_MAX_FEEDRATE`)
const MAX_FEED: f64 = 350.0;
/// Weniger Platz reicht nicht, um eine Kassette zu wechseln
const MIN_CHANGE_Z: f64 = 30.0;
/// Erlaubte Abweichung zwischen geplanten und eingelesenen Linien
const LINE_TOLERANCE: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IssueKind {
    // Befehle
    Malformed,
    NotAllowed,
    HomingAfterCassette,
    HomingTooEarly,
    Heating,
    Extrusion,
    RelativeMode,
    CommandTooLong,
    HintSwallowed,
    // Ablauf
    NothingToDraw,
    NoModelCheck,
    HeatersNotOff,
    NoAbsoluteMode,
    NoHoming,
    TimeoutNotDisabled,
    MotorsOff,
    PauseCount { expected: usize, found: usize },
    PauseTooLow { z: f64, min: f64 },
    PauseWrongPlace,
    MoveAfterEnd,
    // Bewegung
    NozzleOutside { x: f64, y: f64 },
    PenOutside { x: f64, y: f64 },
    ZRange { z: f64 },
    TooLow { z: f64 },
    TooMuchPress { press: f64, limit: f64 },
    HighPress { press: f64 },
    TravelPenDown,
    DiagonalZ,
    UnknownPosition,
    BadFeed,
    LinesDiffer,
    // Einstellungen
    LiftTooSmall,
    ChangeTooLow { min: f64 },
    SpringTooShort { need: f64 },
    BadSettings,
    OffPaper,
}

impl IssueKind {
    pub fn severity(&self) -> Severity {
        match self {
            Self::HighPress { .. } | Self::OffPaper => Severity::Warning,
            _ => Severity::Error,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub kind: IssueKind,
    pub line: Option<usize>,
    /// Stelle in Stiftkoordinaten
    pub at: Option<Point>,
    /// Wie oft dieselbe Art noch vorkam
    pub more: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub issues: Vec<Issue>,
    /// Alle beanstandeten Bewegungen für die Vorschau, in Stiftkoordinaten
    pub marks: Vec<(Point, Point)>,
}

impl Report {
    pub fn errors(&self) -> impl Iterator<Item = &Issue> {
        self.issues
            .iter()
            .filter(|i| i.kind.severity() == Severity::Error)
    }
    pub fn warnings(&self) -> impl Iterator<Item = &Issue> {
        self.issues
            .iter()
            .filter(|i| i.kind.severity() == Severity::Warning)
    }
    pub fn blocked(&self) -> bool {
        self.errors().next().is_some()
    }

    /// Höchstens ein Eintrag je Art, weitere werden gezählt.
    pub fn add(&mut self, kind: IssueKind, line: Option<usize>, at: Option<Point>) {
        let same = std::mem::discriminant(&kind);
        match self
            .issues
            .iter_mut()
            .find(|i| std::mem::discriminant(&i.kind) == same)
        {
            Some(i) => i.more += 1,
            None => self.issues.push(Issue {
                kind,
                line,
                at,
                more: 0,
            }),
        }
    }
}

pub struct CheckContext<'a> {
    pub profile: &'a Profile,
    /// Z-Höhen je Stift in Zeichenreihenfolge
    pub pen_z: Vec<PenZ>,
    /// Geplante Linien je Stift
    pub planned: Vec<&'a PenJob>,
    /// Blatt, um vor Strichen daneben zu warnen
    pub paper: Option<Rect>,
    /// Bedienhinweise in der erwarteten Reihenfolge
    pub stops: Vec<Stop>,
}

impl<'a> CheckContext<'a> {
    pub fn for_jobs(profile: &'a Profile, jobs: &'a [PenJob], paper: Option<Rect>) -> Self {
        let planned: Vec<&PenJob> = jobs.iter().collect();
        Self {
            profile,
            stops: stops(profile, &planned),
            pen_z: jobs.iter().map(|j| PenZ::new(profile, &j.pen)).collect(),
            planned,
            paper,
        }
    }

    /// Der Stift, der nach so vielen Hinweisen eingesetzt ist
    fn pen_after(&self, pauses: usize) -> usize {
        let changes = self.stops.iter().take(pauses);
        let n = changes.filter(|s| s.changes_pen()).count();
        n.saturating_sub(1).min(self.planned.len() - 1)
    }

    /// Ist `commands[i]` Teil des Antastens? Erlaubt ist nur die vollständige Folge, direkt
    /// nach dem Einsetzen und mit den Werten dieses Stifts.
    fn touching(&self, commands: &[Command], i: usize, pauses: usize) -> bool {
        let last = pauses.checked_sub(1).and_then(|n| self.stops.get(n));
        if self.profile.height != HeightMode::Touch || last != Some(&Stop::Change) {
            return false;
        }
        let pen = self.planned[self.pen_after(pauses)];
        let setup = touch_setup(height_point(self.profile, self.paper, pen));
        let whole = [setup.as_str(), TOUCH_COMMAND, TOUCH_RESET];
        (0..whole.len()).any(|at| {
            let part = i
                .checked_sub(at)
                .and_then(|s| commands.get(s..s + whole.len()));
            part.is_some_and(|p| p.iter().zip(whole).all(|(c, w)| c.raw == w))
        })
    }
}

pub fn check(ctx: &CheckContext, commands: &[Command], trace: &Trace) -> Report {
    let mut r = Report::default();
    if ctx.planned.is_empty() {
        r.add(IssueKind::NothingToDraw, None, None);
        return r;
    }
    check_settings(ctx, &mut r);
    check_commands(ctx, commands, trace, &mut r);
    for m in &trace.moves {
        check_move(ctx, m, &mut r);
    }
    check_lines(ctx, trace, &mut r);
    if let Some(paper) = ctx.paper {
        let off = |s: &&Stroke| s.points.iter().any(|&p| !paper.contains(p, EPS));
        if let Some(s) = trace.strokes.iter().find(off) {
            r.add(IssueKind::OffPaper, Some(s.line), s.points.first().copied());
        }
    }
    r
}

fn check_settings(ctx: &CheckContext, r: &mut Report) {
    let p = ctx.profile;
    let numbers = [
        p.bed_w,
        p.bed_h,
        p.z_max,
        p.offset.x,
        p.offset.y,
        p.min_nozzle_y,
        p.spring_travel,
        p.contact_z,
        p.press,
        p.lift(),
        p.gap,
        p.change_pos.x,
        p.change_pos.y,
        p.change_z,
    ];
    let area = p.drawing_area();
    let pens = ctx.pen_z.iter().map(|z| z.offset);
    if numbers.iter().any(|v| !v.is_finite())
        || pens.into_iter().any(|o| !o.is_finite())
        || p.press < 0.0
        || ctx
            .pen_z
            .iter()
            .any(|z| z.press().is_nan() || z.press() < -1e-9)
        || area.width() <= 0.0
        || area.height() <= 0.0
    {
        r.add(IssueKind::BadSettings, None, None);
    }
    // Zum Fahren muss die Spitze das Papier sicher verlassen.
    if p.lift() < 0.5 {
        r.add(IssueKind::LiftTooSmall, None, None);
    }
    // Löst der Stift nicht aus, setzt die Düse auf. Bis dahin muss die Feder nachgeben.
    if p.height == HeightMode::Touch && p.spring_travel < p.contact_z + 1.0 {
        let need = p.contact_z + 1.0;
        r.add(IssueKind::SpringTooShort { need }, None, None);
    }
    if p.change_z < MIN_CHANGE_Z {
        r.add(IssueKind::ChangeTooLow { min: MIN_CHANGE_Z }, None, None);
    }
}

fn check_commands(ctx: &CheckContext, commands: &[Command], trace: &Trace, r: &mut Report) {
    let expected_pauses = ctx.stops.len();
    let first_move = trace.moves.first().map_or(usize::MAX, |m| m.command);
    let (mut model, mut hotend_off, mut bed_off) = (false, false, false);
    let (mut absolute, mut homed, mut timeout_off) = (false, false, false);
    let mut motors_off = false;
    let mut pauses = 0;
    let mut next_move = 0;

    for (i, c) in commands.iter().enumerate() {
        let line = Some(c.line);
        let mut err = |k| r.add(k, line, None);
        if c.raw.len() > MAX_COMMAND {
            err(IssueKind::CommandTooLong);
        }
        let Code::Known {
            letter,
            num,
            sub,
            words,
            text,
        } = &c.code
        else {
            err(IssueKind::Malformed);
            continue;
        };
        let only = |allowed: &str| {
            words
                .iter()
                .all(|(w, v)| allowed.contains(*w) && v.is_some())
        };
        match (letter, num, sub) {
            ('G', 0 | 1, 0) => {
                if words.iter().any(|(w, _)| *w == 'E') {
                    err(IssueKind::Extrusion);
                } else if !only("XYZF") {
                    err(IssueKind::Malformed);
                }
                if motors_off {
                    err(IssueKind::MotorsOff);
                }
                if !homed {
                    err(IssueKind::NoHoming);
                }
                if pauses >= expected_pauses {
                    err(IssueKind::MoveAfterEnd);
                }
                while trace.moves.get(next_move).is_some_and(|m| m.command <= i) {
                    next_move += 1;
                }
            }
            ('G', 28 | 29, 0) => {
                if ctx.touching(commands, i, pauses) {
                    // Der Stift tastet selbst an, X und Y bleiben gültig.
                } else if pauses > 1 {
                    // Nur zwischen „Kassette heraus“ und „Blatt auflegen“
                    err(IssueKind::HomingAfterCassette);
                } else if pauses == 0 {
                    err(IssueKind::HomingTooEarly);
                } else if *num == 28 && words.is_empty() {
                    // Nur ein vollständiges G28 legt alle drei Achsen fest.
                    homed = true;
                }
                if !(hotend_off && bed_off) {
                    err(IssueKind::HeatersNotOff);
                }
            }
            ('M', 851, 0) if ctx.touching(commands, i, pauses) => {}
            ('G', 90, 0) => absolute = true,
            ('G', 91, 0) => err(IssueKind::RelativeMode),
            ('M', 104 | 140, 0) => {
                let zero = matches!(words.as_slice(), [('S', Some(v))] if *v == 0.0);
                match (zero, num) {
                    (false, _) => err(IssueKind::Heating),
                    (true, 104) => hotend_off = true,
                    (true, _) => bed_off = true,
                }
            }
            // Weitere Heizbefehle: warten, Kammer, PID-Abgleich, Vorheizen
            ('M', 109 | 190 | 141 | 191 | 303 | 1700, _) | ('M', 104 | 140, _) => {
                err(IssueKind::Heating);
            }
            ('M', 0, 0) => {
                pauses += 1;
                // Beginnt der Text mit Buchstabe und Ziffer, hält die Firmware das für einen
                // Parameter und zeigt den Anfang nicht an.
                let mut ch = text.chars();
                let first = ch.next().is_some_and(|c| c.is_ascii_uppercase());
                if first && ch.next().is_some_and(|c| c.is_ascii_digit()) {
                    err(IssueKind::HintSwallowed);
                }
                if motors_off {
                    err(IssueKind::MotorsOff);
                }
                if !timeout_off {
                    err(IssueKind::TimeoutNotDisabled);
                }
                let last = next_move.checked_sub(1).map(|n| &trace.moves[n]);
                check_pause(ctx, pauses, last, c, r);
            }
            ('M', 18 | 84, 0) => match words.as_slice() {
                [('S', Some(v))] if *v == 0.0 => timeout_off = true,
                // Ein Timeout darf erst nach dem Abnehmen wieder gelten.
                [('S', Some(v))] if *v > 0.0 => timeout_off = false,
                _ if words
                    .iter()
                    .all(|(w, v)| "XYZE".contains(*w) && v.is_none()) =>
                {
                    motors_off = true;
                }
                _ => err(IssueKind::Malformed),
            },
            ('M', 862, 3) => {
                let ok = text
                    .strip_prefix(['P', 'p'])
                    .is_some_and(|t| t.trim() == "\"COREONE\"");
                model |= ok;
                if !ok {
                    err(IssueKind::NoModelCheck);
                }
            }
            // Kurz warten, damit der nächste Hinweis als neuer Dialog erscheint: Einen offenen
            // Dialog aktualisiert die Firmware nicht (`IDialogMarlin::Change` ist leer).
            ('G', 4, 0) => {
                let short = |w: char, v: f64| match w {
                    'P' => (0.0..=10_000.0).contains(&v),
                    'S' => (0.0..=10.0).contains(&v),
                    _ => false,
                };
                if !matches!(words.as_slice(), [(w, Some(v))] if short(*w, *v)) {
                    err(IssueKind::Malformed);
                }
            }
            // Motoren an, Fortschritt, Lüfter aus, Anzeige, warten auf Bewegungsende
            ('M', 17 | 73 | 107 | 117 | 400, 0) => {}
            _ => err(IssueKind::NotAllowed),
        }
        if i == first_move && !absolute {
            r.add(IssueKind::NoAbsoluteMode, line, None);
        }
    }
    if !model && !r.issues.iter().any(|i| i.kind == IssueKind::NoModelCheck) {
        r.add(IssueKind::NoModelCheck, None, None);
    }
    if !(hotend_off && bed_off) {
        r.add(IssueKind::HeatersNotOff, None, None);
    }
    if !homed {
        r.add(IssueKind::NoHoming, None, None);
    }
    if pauses != expected_pauses {
        let kind = IssueKind::PauseCount {
            expected: expected_pauses,
            found: pauses,
        };
        r.add(kind, None, None);
    }
}

/// Bei jedem Hinweis muss das Bett unten sein und die Düse an der Wechselposition stehen.
/// Zum Einstellen der Höhe steht der Stift stattdessen genau auf „oben“ über dem Blatt.
fn check_pause(
    ctx: &CheckContext,
    pauses: usize,
    last: Option<&Move>,
    c: &Command,
    r: &mut Report,
) {
    let p = ctx.profile;
    if ctx.stops.get(pauses - 1) == Some(&Stop::Ready) {
        // Vor dem ersten Homing darf sich noch nichts bewegt haben.
        if last.is_some() {
            r.add(IssueKind::PauseWrongPlace, Some(c.line), None);
        }
        return;
    }
    let Some(m) = last else {
        r.add(IssueKind::PauseWrongPlace, Some(c.line), None);
        return;
    };
    let at = Some(nozzle_to_pen(pt(m.to.x, m.to.y), p.offset)).filter(|p| p.is_finite());
    if ctx.stops.get(pauses - 1) == Some(&Stop::Height) {
        let pen = ctx.pen_after(pauses);
        let n = height_point(p, ctx.paper, ctx.planned[pen]);
        let off = pt(m.to.x, m.to.y).dist(n);
        let dz = (m.to.z - ctx.pen_z[pen].up).abs();
        if off.is_nan() || off > EPS || dz.is_nan() || dz > EPS {
            r.add(IssueKind::PauseWrongPlace, Some(c.line), at);
        }
        return;
    }
    if m.to.z.is_nan() || m.to.z < p.change_z - EPS {
        let kind = IssueKind::PauseTooLow {
            z: m.to.z,
            min: p.change_z,
        };
        r.add(kind, Some(c.line), at);
    }
    let off = pt(m.to.x, m.to.y).dist(p.change_pos);
    if off.is_nan() || off > EPS {
        r.add(IssueKind::PauseWrongPlace, Some(c.line), at);
    }
}

fn check_move(ctx: &CheckContext, m: &Move, r: &mut Report) {
    let p = ctx.profile;
    let line = Some(m.line);
    let count = |r: &Report| r.errors().map(|i| i.more + 1).sum::<usize>();
    let before = count(r);
    // Vor dem ersten Hinweis steckt keine Kassette, der erste Stift gilt trotzdem als Maß.
    let index = m.pauses.saturating_sub(1).min(ctx.pen_z.len() - 1);
    let z = ctx.pen_z[index];
    let to = pt(m.to.x, m.to.y);
    let pen = nozzle_to_pen(to, z.offset);
    let at = Some(pen).filter(|p| p.is_finite());

    if !(m.feed > 0.0 && m.feed <= MAX_FEED + EPS) {
        r.add(IssueKind::BadFeed, line, at);
    }

    if m.moves_xy() {
        if !to.is_finite() || m.from.z.is_nan() {
            r.add(IssueKind::UnknownPosition, line, at);
        }
        // Beide Bereiche sind konvex: Liegen alle Endpunkte darin, liegt der Weg darin.
        if to.is_finite() && !p.nozzle_area().contains(to, EPS) {
            r.add(IssueKind::NozzleOutside { x: to.x, y: to.y }, line, at);
        }
        if to.is_finite() && !p.area_for(z.offset).contains(pen, EPS) {
            r.add(IssueKind::PenOutside { x: pen.x, y: pen.y }, line, at);
        }
        if m.moves_z() {
            r.add(IssueKind::DiagonalZ, line, at);
        }
    }

    let low = if m.from.z.is_nan() {
        m.to.z
    } else {
        m.from.z.min(m.to.z)
    };
    if m.moves_xy() && low < z.up - EPS {
        let drawing = !m.rapid && m.pauses > 0 && drawing_height(ctx, index, low);
        if !drawing {
            r.add(IssueKind::TravelPenDown, line, at);
        }
    }

    if m.to.z.is_finite() {
        if m.to.z < p.min_z() - EPS {
            r.add(IssueKind::TooLow { z: m.to.z }, line, at);
        }
        if m.to.z > p.z_max + EPS {
            r.add(IssueKind::ZRange { z: m.to.z }, line, at);
        }
        let press = z.contact - m.to.z;
        if press >= p.press_limit() - EPS {
            let limit = p.press_limit();
            r.add(IssueKind::TooMuchPress { press, limit }, line, at);
        } else if press > PRESS_WARN + EPS {
            r.add(IssueKind::HighPress { press }, line, at);
        }
    }

    if count(r) > before
        && let Some(pen) = at
    {
        let from = nozzle_to_pen(pt(m.from.x, m.from.y), z.offset);
        r.marks
            .push((if from.is_finite() { from } else { pen }, pen));
    }
}

/// Ist das eine Höhe, auf der dieser Stift zeichnen soll?
fn drawing_height(ctx: &CheckContext, pen: usize, z: f64) -> bool {
    let own = &ctx.planned[pen].z;
    if own.is_empty() {
        (z - ctx.pen_z[pen].down).abs() <= EPS
    } else {
        own.iter().any(|h| (z - h).abs() <= EPS)
    }
}

/// Der Drucker soll genau die geplanten Linien zeichnen, nicht mehr und nicht weniger.
fn check_lines(ctx: &CheckContext, trace: &Trace, r: &mut Report) {
    let planned = ctx.planned.iter().enumerate().flat_map(|(pen, job)| {
        let down = ctx.pen_z[pen].down;
        let line = move |(i, l)| (pen, l, job.z.get(i).copied().unwrap_or(down));
        job.lines.iter().enumerate().map(line)
    });
    let mut strokes = trace.strokes.iter();
    for (pen, line, z) in planned {
        match strokes.next() {
            Some(s) if s.pen == pen && (s.z - z).abs() <= EPS && same_line(line, &s.points) => {}
            s => {
                let at = line.first().copied().filter(|p| p.is_finite());
                r.add(IssueKind::LinesDiffer, s.map(|s| s.line), at);
                return;
            }
        }
    }
    if let Some(s) = strokes.next() {
        r.add(
            IssueKind::LinesDiffer,
            Some(s.line),
            s.points.first().copied(),
        );
    }
}

/// Vergleicht Punkt für Punkt. Zusammenfallende Punkte dürfen im G-Code fehlen.
pub fn same_line(planned: &[Point], parsed: &[Point]) -> bool {
    let near = |a: Point, b: Point| a.dist(b) <= LINE_TOLERANCE;
    let mut j = 0;
    for &p in planned {
        if parsed.get(j).is_some_and(|&q| near(p, q)) {
            j += 1;
        } else if j == 0 || !near(p, parsed[j - 1]) {
            return false;
        }
    }
    j == parsed.len()
}
