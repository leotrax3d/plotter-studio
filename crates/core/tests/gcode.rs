//! Sicherheitsregeln, geprüft am fertigen G-Code.

use plotter_core::doc::{Pen, PenJob, Plan, Project};
use plotter_core::gcode::check::{IssueKind, Report, Severity};
use plotter_core::gcode::trace::PenZ;
use plotter_core::gcode::{Export, export, export_rest, inspect, parse};
use plotter_core::geom::{Polyline, Rect, pt};
use plotter_core::profile::{HeightMode, Profile};

fn jobs() -> Vec<PenJob> {
    let wave: Polyline = (0..200)
        .map(|i| {
            let t = f64::from(i) * 0.1;
            pt(30.0 + t * 7.123_456, 90.0 + 40.0 * t.sin())
        })
        .collect();
    let pen = |id, name: &str| Pen {
        id,
        name: name.into(),
        ..Pen::default()
    };
    vec![
        PenJob {
            lines: vec![
                vec![pt(100.0, 100.0), pt(150.0, 100.0)],
                wave,
                vec![pt(60.0, 60.0)],
            ],
            ..PenJob::new(pen(1, "Grün"))
        },
        PenJob {
            lines: vec![vec![pt(12.0, 1.0), pt(250.0, 181.0)]],
            ..PenJob::new(Pen {
                z_offset: 0.4,
                ..pen(2, "Schwarz")
            })
        },
    ]
}

fn run(p: &Profile, j: &[PenJob]) -> Export {
    export(p, j, None, "2026-01-01")
}

fn recheck(gcode: &str) -> Report {
    inspect(&Profile::default(), &jobs(), None, gcode).0
}

fn has(r: &Report, f: impl Fn(&IssueKind) -> bool) -> bool {
    r.blocked()
        && r.issues
            .iter()
            .any(|i| f(&i.kind) && i.kind.severity() == Severity::Error)
}

#[test]
fn standard_ist_sauber() {
    let e = run(&Profile::default(), &jobs());
    assert_eq!(e.report.issues, vec![], "{}", e.gcode);
    assert!(e.trace.total_time() > 10.0);
}

#[test]
fn versatz_im_gcode() {
    let e = run(&Profile::default(), &jobs());
    assert!(e.gcode.contains("G0 X88 Y139 F"), "{}", e.gcode);
}

#[test]
fn kein_homing_nach_dem_ersten_hinweis() {
    // Ohne Antasten gar keins, mit Antasten nur die eine erlaubte Form
    let touch = run(&Profile::default(), &jobs());
    let rest = touch.gcode.split_once("Tape down").unwrap().1;
    let mut found = rest
        .lines()
        .filter(|l| l.contains("G28") || l.contains("G29"));
    assert!(found.all(|l| l == "G28 Z P"), "{rest}");
    let e = run(&with_height(HeightMode::Manual), &jobs());
    let cmds = parse::parse(&e.gcode);
    let prompt = |s: &str| cmds.iter().position(|c| c.is('M', 0) && c.raw.contains(s));
    let ready = prompt("must be cold").unwrap();
    let first = prompt("Tape down").unwrap();
    let insert = prompt("Gruen").unwrap();
    let homing = |c: &parse::Command| c.is('G', 28) || c.is('G', 29);
    assert!(ready < first && first < insert);
    assert!(!cmds[..ready].iter().any(homing));
    assert!(cmds[ready..first].iter().any(homing));
    assert!(!cmds[first..].iter().any(homing));
    // Vorbereiten, Blatt, je Stift einsetzen und einstellen, am Ende abnehmen
    assert_eq!(cmds.iter().filter(|c| c.is('M', 0)).count(), 7);
}

#[test]
fn nie_heizen_nie_extrudieren() {
    let e = run(&Profile::default(), &jobs());
    for c in parse::parse(&e.gcode) {
        assert_eq!(c.word('E'), None);
        if c.is('M', 104) || c.is('M', 140) {
            assert_eq!(c.word('S'), Some(0.0));
        }
        assert!(!c.is('M', 109) && !c.is('M', 190));
    }
}

#[test]
fn leerfahrten_nur_oben() {
    let p = Profile::default();
    let e = run(&p, &jobs());
    let mut seen = 0;
    for m in e.trace.moves.iter().filter(|m| m.rapid && m.moves_xy()) {
        assert!(m.from.z >= p.z_up() && !m.moves_z(), "{m:?}");
        seen += 1;
    }
    assert!(seen > 5);
}

#[test]
fn einlesen_ergibt_dieselben_linien() {
    let j = jobs();
    let e = run(&Profile::default(), &j);
    let planned: Vec<_> = j.iter().flat_map(|j| &j.lines).collect();
    assert_eq!(planned.len(), e.trace.strokes.len());
    for (a, b) in planned.iter().zip(&e.trace.strokes) {
        assert_eq!(a.len(), b.points.len());
        for (p, q) in a.iter().zip(&b.points) {
            assert!(p.dist(*q) <= 0.01);
        }
    }
    assert_eq!(e.trace.strokes[3].pen, 1);
}

#[test]
fn ausserhalb_blockiert() {
    for (p, nozzle) in [
        (pt(11.0, 50.0), true),
        (pt(251.0, 50.0), false),
        (pt(50.0, 0.5), true),
        (pt(50.0, 182.0), true),
    ] {
        let mut j = jobs();
        j[0].lines.push(vec![pt(100.0, 100.0), p]);
        let r = run(&Profile::default(), &j).report;
        assert!(
            has(&r, |k| matches!(k, IssueKind::PenOutside { .. })),
            "{p:?}"
        );
        assert_eq!(
            has(&r, |k| matches!(k, IssueKind::NozzleOutside { .. })),
            nozzle,
            "{p:?}"
        );
        assert!(r.marks.iter().any(|m| m.1.dist(p) < 0.01));
    }
    let mut j = jobs();
    j[0].lines.push(vec![pt(f64::NAN, 50.0), pt(60.0, 50.0)]);
    assert!(run(&Profile::default(), &j).report.blocked());
}

#[test]
fn manipulierte_vorlagen() {
    use IssueKind as K;
    type Expect = fn(&IssueKind) -> bool;
    let cases: &[(&str, Expect)] = &[
        ("G28", |k| *k == K::HomingAfterCassette),
        ("g28 x", |k| *k == K::HomingAfterCassette),
        ("N5 G028", |k| *k == K::HomingAfterCassette),
        ("G29 P1", |k| *k == K::HomingAfterCassette),
        ("M104 S200", |k| *k == K::Heating),
        ("M109 R200", |k| *k == K::Heating),
        ("M140 S60", |k| *k == K::Heating),
        ("M104 S0 T200", |k| *k == K::Heating),
        ("M191 S40", |k| *k == K::Heating),
        ("G1 E5 F300", |k| *k == K::Extrusion),
        ("G91", |k| *k == K::RelativeMode),
        ("G92 X0", |k| *k == K::NotAllowed),
        ("M600", |k| *k == K::NotAllowed),
        ("M601", |k| *k == K::NotAllowed),
        ("G27", |k| *k == K::NotAllowed),
        ("G2 X50 Y50 I5 J5", |k| *k == K::NotAllowed),
        ("T1", |k| *k == K::NotAllowed),
        ("G1 X{unbekannt}", |k| *k == K::Malformed),
        ("G1 Z0.5 F600", |k| matches!(k, K::TooLow { .. })),
        ("G1 Z300 F600", |k| matches!(k, K::ZRange { .. })),
        ("G0 X100 Y10 F600", |k| matches!(k, K::NozzleOutside { .. })),
        ("G1 X50 Y100 Z50 F600", |k| *k == K::DiagonalZ),
        ("G1 X50 F90000", |k| *k == K::BadFeed),
        ("G1 Z3 F600\nG1 X100 F600\nG1 Z60", |k| *k == K::LinesDiffer),
        ("G1 Z3 F600\nG0 X100 F600\nG1 Z60", |k| {
            *k == K::TravelPenDown
        }),
        ("G1 Z5 F600\nG1 X100 F600\nG1 Z60", |k| {
            *k == K::TravelPenDown
        }),
        ("M0 Hallo", |k| matches!(k, K::PauseCount { .. })),
    ];
    for (code, expect) in cases {
        for height in [HeightMode::Manual, HeightMode::Touch] {
            // Diese Höhen gelten nur, wenn Z ab der Düse zählt.
            let low = ["Z0.5", "Z3 ", "Z5 "].iter().any(|z| code.contains(z));
            if height == HeightMode::Touch && low {
                continue;
            }
            let end = Profile::default().end_code;
            let p = Profile {
                end_code: format!("G1 Z60 F600\n{code}\n{end}"),
                ..with_height(height)
            };
            let r = run(&p, &jobs()).report;
            assert!(has(&r, expect), "{height:?} {code}: {:?}", r.issues);
        }
    }
    let touch_low = Profile {
        end_code: format!("G1 Z-0.5 F600\nG1 Z60\n{}", Profile::default().end_code),
        ..Profile::default()
    };
    assert!(has(&run(&touch_low, &jobs()).report, |k| matches!(
        k,
        K::TooLow { .. }
    )));
    // Auch ganz am Ende, nach dem Abnehmen
    let p = Profile {
        end_code: format!("{}G28\n", Profile::default().end_code),
        ..Profile::default()
    };
    assert!(has(&run(&p, &jobs()).report, |k| *k == K::HomingAfterCassette));
}

#[test]
fn fehlende_schritte() {
    use IssueKind as K;
    let good = run(&Profile::default(), &jobs()).gcode;
    type Expect = fn(&IssueKind) -> bool;
    let cases: &[(&str, Expect)] = &[
        ("M862.3 P \"COREONE\"", |k| *k == K::NoModelCheck),
        ("M104 S0", |k| *k == K::HeatersNotOff),
        ("M140 S0", |k| *k == K::HeatersNotOff),
        ("G90", |k| *k == K::NoAbsoluteMode),
        ("M84 S0", |k| *k == K::TimeoutNotDisabled),
        ("G28", |k| *k == K::NoHoming),
        ("M0 Step 1/", |k| matches!(k, K::PauseCount { .. })),
    ];
    for (start, expect) in cases {
        let mut removed = false;
        let bad: String = good
            .lines()
            .filter(|l| {
                let hit = !removed && l.starts_with(start);
                removed |= hit;
                !hit
            })
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(removed);
        let r = recheck(&bad);
        assert!(has(&r, expect), "ohne {start}: {:?}", r.issues);
    }
    // Motoren vor dem letzten Hinweis aus
    let r = recheck(&good.replace("G0 X125 Y60 F7200\nM400", "G0 X125 Y60 F7200\nM84"));
    assert!(has(&r, |k| *k == K::MotorsOff));
    // Bett beim Wechsel zu hoch
    let r = recheck(&good.replace("G1 Z60", "G1 Z30"));
    assert!(has(&r, |k| matches!(k, K::PauseTooLow { .. })));
}

#[test]
fn andruck() {
    let press = |press| {
        let p = Profile {
            contact_z: 8.0,
            height: HeightMode::Manual,
            press,
            ..Profile::default()
        };
        run(&p, &jobs()).report
    };
    assert_eq!(press(3.0).issues, vec![]);
    let r = press(3.5);
    assert!(!r.blocked() && r.warnings().count() == 1);
    assert!(has(&press(5.0), |k| matches!(
        k,
        IssueKind::TooMuchPress { .. }
    )));
    // Z unter 1 mm
    let p = Profile {
        contact_z: 2.0,
        height: HeightMode::Manual,
        press: 1.5,
        ..Profile::default()
    };
    assert!(has(&run(&p, &jobs()).report, |k| matches!(
        k,
        IssueKind::TooLow { .. }
    )));
}

#[test]
fn farbname_kann_nichts_einschleusen() {
    let mut j = jobs();
    j[0].pen.name = "Rot\nG28\n; {pen}*".into();
    let e = run(&Profile::default(), &j);
    assert!(!e.report.blocked(), "{:?}", e.report.issues);
    j[0].pen.name = "ü".repeat(100);
    assert!(!run(&Profile::default(), &j).report.blocked());
}

#[test]
fn ohne_linien_kein_export() {
    assert!(run(&Profile::default(), &[]).report.blocked());
}

#[test]
fn optimiert_und_zeitlich_abspielbar() {
    use plotter_core::gcode::export_optimized;
    use plotter_core::method::Control;
    let p = Profile::default();
    // Lange Striche, abwechselnd weit auseinander
    let lines: Vec<Polyline> = (0..40)
        .map(|i| {
            let y = 20.0 + f64::from((i * 17) % 40) * 3.0;
            vec![pt(40.0, y), pt(200.0, y)]
        })
        .collect();
    let job = PenJob {
        lines,
        ..PenJob::new(Pen::default())
    };
    let e = export_optimized(&p, vec![job], &Plan::default(), "", &Control::default()).unwrap();
    assert!(!e.report.blocked(), "{:?}", e.report.issues);
    let (before, after) = (e.before.unwrap(), e.trace.stats());
    assert!((before.draw - after.draw).abs() < 0.1);
    assert!(after.travel < before.travel * 0.2 && after.time < before.time);
    assert_eq!(after.lifts, 40);

    for s in &e.trace.strokes {
        assert_eq!(s.points.len(), s.times.len());
        assert!(s.times.is_sorted());
        let there = e.trace.position(s.times[1]).unwrap();
        let pen = pt(there.x, there.y) + p.offset;
        assert!(pen.dist(s.points[1]) < 0.01 && there.z <= p.z_up());
    }
    assert_eq!(e.trace.position(-1.0), None);
}

#[test]
fn andruck_je_stift() {
    for height in [HeightMode::Fixed, HeightMode::Manual, HeightMode::Touch] {
        let p = with_height(height);
        let mut j = jobs();
        j[1].pen.press = Some(0.4);
        let e = run(&p, &j);
        assert_eq!(e.report.issues, vec![], "{}", e.gcode);
        let shift = if height == HeightMode::Touch {
            0.0
        } else {
            0.4
        };
        let z: Vec<f64> = e.trace.strokes.iter().map(|s| s.z).collect();
        assert!((z[0] - (p.contact() - 1.0)).abs() < 1e-6);
        assert!((z[3] - (p.contact() + shift - 0.4)).abs() < 1e-6);
        // Bis zum angebotenen Höchstwert ist alles erlaubt, darüber nicht mehr.
        let max = PenZ::new(&p, &j[1].pen).max_press(&p);
        j[1].pen.press = Some(max);
        assert_eq!(run(&p, &j).report.issues, vec![]);
        for bad in [5.5, -0.5, f64::NAN] {
            j[1].pen.press = Some(bad);
            assert!(run(&p, &j).report.blocked(), "{height:?} {bad}");
        }
    }
}

#[test]
fn antasten_ist_standard_bei_jeder_datei() {
    let (p, j) = (Profile::default(), jobs());
    let e = run(&p, &j);
    // Einmal je eingesetzter Kassette, auch beim Fortsetzen
    assert_eq!(e.gcode.matches("G28 Z P").count(), 2);
    let rest = export_rest(&p, &e, 0.0, &Project::default().plan(), "").unwrap();
    assert_eq!(rest.gcode.matches("G28 Z P").count(), 2);
}

#[test]
fn testlauf_vor_dem_ersten_strich() {
    let mut j = jobs();
    j[0].probe = Some(Rect::new(30.0, 50.0, 180.0, 130.0));
    let p = Profile::default();
    let e = run(&p, &j);
    assert_eq!(e.report.issues, vec![], "{}", e.gcode);
    // Ein Hinweis mehr, die Stifte bleiben trotzdem richtig zugeordnet.
    let pauses = parse::parse(&e.gcode)
        .iter()
        .filter(|c| c.is('M', 0))
        .count();
    assert_eq!(pauses, 8);
    let pens: Vec<_> = e.trace.strokes.iter().map(|s| s.pen).collect();
    assert_eq!(pens, [0, 0, 0, 1]);
    // Bis zum zweiten Hinweis bleibt der Stift oben.
    let before = e.gcode.find("Test run finished").unwrap();
    assert!(!e.gcode[..before].contains(&format!("Z{} ", p.z_down())));
    // Fehlt der Hinweis oder ragt der Umriss hinaus, blockiert es.
    let bad = e.gcode.replace(
        "M0 Step 5/8: Did the pen stay above the paper? If not, move the paper. Then draw\n",
        "",
    );
    let r = inspect(&p, &j, None, &bad).0;
    assert!(has(&r, |i| matches!(i, IssueKind::PauseCount { .. })));
    j[0].probe = Some(Rect::new(5.0, 50.0, 180.0, 130.0));
    assert!(has(&run(&p, &j).report, |i| matches!(
        i,
        IssueKind::PenOutside { .. }
    )));
}

#[test]
fn versatz_je_stift() {
    let mut j = jobs();
    j[0].pen.offset = pt(0.5, -0.25);
    let e = run(&Profile::default(), &j);
    assert_eq!(e.report.issues, vec![]);
    // Spitze sitzt weiter rechts und vorn, also fährt die Düse weiter links und hinten.
    assert!(e.gcode.contains("G0 X87.5 Y139.25 F"), "{}", e.gcode);
    assert!(e.trace.strokes[0].points[0].dist(pt(100.0, 100.0)) < 1e-6);
    // Der zweite Stift ist unberührt, am Rand reicht der Platz aber nicht mehr.
    j[1].pen.offset = pt(0.5, 0.0);
    let r = run(&Profile::default(), &j).report;
    assert!(has(&r, |i| matches!(i, IssueKind::NozzleOutside { .. })));
}

#[test]
fn passermarken_nur_bei_mehreren_stiften() {
    use plotter_core::gcode::export_optimized;
    use plotter_core::method::Control;
    let project = Project {
        marks: true,
        probe: true,
        ..Project::default()
    };
    let plan = project.plan();
    assert_eq!(plan.marks.len(), 8);
    let mut j = jobs();
    j[1].lines = vec![vec![pt(50.0, 50.0), pt(90.0, 50.0)]];
    let go = |j: Vec<PenJob>| {
        let e = export_optimized(&project.profile, j, &plan, "", &Control::default()).unwrap();
        assert_eq!(e.report.issues, vec![]);
        e
    };
    assert_eq!(go(j[..1].to_vec()).trace.strokes.len(), 3);
    let e = go(j);
    let of = |pen| {
        let s = e.trace.strokes.iter().filter(move |s| s.pen == pen);
        s.take(8).map(|s| s.points.clone()).collect::<Vec<_>>()
    };
    assert_eq!(of(0), of(1));
}

#[test]
fn rest_ab_einer_stelle() {
    use plotter_core::gcode::export_rest;
    use plotter_core::geom::length;
    let p = Profile::default();
    let e = run(&p, &jobs());
    let plan = Plan {
        probe: true,
        ..Plan::default()
    };
    let drawn = |s: &[plotter_core::gcode::trace::Stroke]| -> f64 {
        s.iter().map(|s| length(&s.points)).sum()
    };
    // Mitten im zweiten Strich
    let w = &e.trace.strokes[1];
    let t = (w.times[50] + w.times[51]) / 2.0;
    let r = export_rest(&p, &e, t, &plan, "").unwrap();
    assert_eq!(r.report.issues, vec![], "{}", r.gcode);
    assert_eq!(r.trace.strokes.len(), 3);
    let done = length(&w.points[..51]) + w.points[50].dist(w.points[51]) / 2.0;
    let left = drawn(&e.trace.strokes[1..]) - done;
    assert!((drawn(&r.trace.strokes) - left).abs() < 0.05);
    // Nur noch der zweite Stift, dann gar nichts mehr
    let t = e.trace.strokes[2].times.last().unwrap() + 0.01;
    assert_eq!(export_rest(&p, &e, t, &plan, "").unwrap().pens.len(), 1);
    let end = e.trace.total_time();
    assert!(export_rest(&p, &e, end, &plan, "").is_none());
    // Eine Stelle auf der Linie führt zum passenden Zeitpunkt.
    let at = e.trace.time_at(w.points[80], 1.0).unwrap();
    assert!((at - w.times[80]).abs() < 0.05);
    assert!(e.trace.time_at(pt(240.0, 5.0), 1.0).is_none());
}

fn with_height(height: HeightMode) -> Profile {
    Profile {
        height,
        ..Profile::default()
    }
}

#[test]
fn stift_wird_auf_fahrhoehe_eingestellt() {
    let p = with_height(HeightMode::Manual);
    let e = run(&p, &jobs());
    assert_eq!(e.report.issues, vec![], "{}", e.gcode);
    // Kontakt Z 4, Abstand 1: Der Drucker wartet auf Z 5, gezeichnet wird auf Z 3.
    assert_eq!((p.z_up(), p.z_down()), (5.0, 3.0));
    assert_eq!(e.gcode.matches("then clamp it").count(), 2);
    let pens: Vec<_> = e.trace.strokes.iter().map(|s| s.pen).collect();
    assert_eq!(pens, [0, 0, 0, 1]);
    // Auf falscher Höhe oder ohne den Hinweis ist die Datei gesperrt.
    let bad = e.gcode.replacen("G1 Z5 ", "G1 Z6 ", 1);
    assert_ne!(bad, e.gcode);
    let r = inspect(&p, &jobs(), None, &bad).0;
    assert!(has(&r, |i| matches!(i, IssueKind::PauseWrongPlace)));
    let fixed = run(&with_height(HeightMode::Fixed), &jobs());
    assert_eq!(fixed.report.issues, vec![]);
    let r = inspect(&p, &jobs(), None, &fixed.gcode).0;
    assert!(has(&r, |i| matches!(i, IssueKind::PauseCount { .. })));
}

#[test]
fn stift_tastet_das_papier_an() {
    let p = with_height(HeightMode::Touch);
    let paper = Some(Rect::new(20.0, 10.0, 230.0, 158.0));
    let e = export(&p, &jobs()[..1], paper, "2026-01-01");
    assert_eq!(e.report.issues, vec![], "{}", e.gcode);
    // Stift vorne rechts auf dem Blatt (226, 14), Düse also bei (214, 53)
    let touch = "M851 X26 Y-43 Z-2\nG28 Z P\nM851 X0 Y0 Z0\nG1 Z3 ";
    assert!(e.gcode.contains(touch), "{}", e.gcode);

    let e = run(&p, &jobs());
    assert_eq!(e.report.issues, vec![], "{}", e.gcode);
    assert_eq!(e.gcode.matches("G28 Z P").count(), 2);
    assert_eq!(e.trace.strokes.len(), 4);

    let homing = |p: &Profile, gcode: &str| {
        let r = inspect(p, &jobs(), None, gcode).0;
        has(&r, |i| matches!(i, IssueKind::HomingAfterCassette))
    };
    let setup = e.gcode.lines().find(|l| l.starts_with("M851")).unwrap();
    let block = format!("{setup}\nG28 Z P\nM851 X0 Y0 Z0\n");
    for bad in [
        // Ohne P tastet die Düse nach dem Stahlblech.
        e.gcode.replacen("G28 Z P", "G28 Z", 1),
        e.gcode.replacen("G28 Z P", "G28", 1),
        // Tastpunkt verschoben, nicht zurückgesetzt oder gar nicht gesetzt
        e.gcode.replacen(setup, "M851 X12 Y-39 Z-2", 1),
        e.gcode.replacen("M851 X0 Y0 Z0\n", "", 1),
        e.gcode.replacen(&format!("{setup}\n"), "", 1),
        // Zur falschen Zeit
        e.gcode
            .replacen("; --- End", &format!("{block}; --- End"), 1),
        format!("{}{block}", e.gcode),
        format!("{}G28 Z P\n", e.gcode),
    ] {
        assert!(bad != e.gcode && homing(&p, &bad), "{bad}");
    }
    // Wer nicht antasten lässt, bekommt auch die vollständige Folge nicht durch.
    assert!(homing(&with_height(HeightMode::Manual), &e.gcode));
    assert!(homing(&with_height(HeightMode::Fixed), &e.gcode));
    // Löst der Stift nicht aus, setzt die Düse auf. Bis dahin muss die Feder reichen.
    let short = Profile {
        spring_travel: 4.5,
        ..p
    };
    assert!(has(&run(&short, &jobs()).report, |i| matches!(
        i,
        IssueKind::SpringTooShort { .. }
    )));
}

#[test]
fn bedienhinweise_fuehren_schritt_fuer_schritt() {
    let paper = Some(Rect::new(20.0, 10.0, 230.0, 158.5));
    let prompts = |e: &Export| -> Vec<String> {
        let cmds = parse::parse(&e.gcode);
        let m0 = cmds.iter().filter(|c| c.is('M', 0));
        m0.map(|c| c.raw.to_string()).collect()
    };
    let mut j = jobs();
    j[0].probe = Some(Rect::new(30.0, 50.0, 180.0, 130.0));
    let e = export(&Profile::default(), &j, paper, "");
    assert!(!e.report.blocked(), "{:?}", e.report.issues);
    assert_eq!(
        prompts(&e),
        [
            "M0 Step 1/8: Take out the pen cassette. The nozzle must be cold!",
            "M0 Step 2/8: Tape down the paper, 210 x 148.5 mm. Front left corner at X20 Y10",
            "M0 Step 3/8: Remove the cap and insert the cassette with pen Gruen",
            "M0 Step 4/8: Is the pen tip 1 mm above the paper? If not, turn the printer off",
            "M0 Step 5/8: Did the pen stay above the paper? If not, move the paper. Then draw",
            "M0 Step 6/8: Swap the cassette. Out: Gruen. In: Schwarz, cap off",
            "M0 Step 7/8: Is the pen tip 1 mm above the paper? If not, turn the printer off",
            "M0 Step 8/8: Finished! Take out the pen cassette, then the paper",
        ]
    );
    // Zwei Hinweise direkt nacheinander brauchen eine Pause, sonst bleibt der alte Text stehen.
    let cmds = parse::parse(&e.gcode);
    for w in cmds
        .iter()
        .filter(|c| !c.is('M', 117))
        .collect::<Vec<_>>()
        .windows(2)
    {
        assert!(!(w[0].is('M', 0) && w[1].is('M', 0)), "{}", w[1].raw);
    }
    // Beim Fortsetzen liegt das Blatt schon.
    let rest = export_rest(&Profile::default(), &e, 0.0, &Project::default().plan(), "").unwrap();
    assert!(!rest.report.blocked(), "{:?}", rest.report.issues);
    assert!(prompts(&rest)[1].ends_with("Leave the paper exactly where it is"));
    assert!(!rest.gcode.contains("Tape down"));
    // Auch die längsten Namen und Maße passen in einen Befehl.
    for x in &mut j {
        x.pen.name = "W".repeat(60);
    }
    for height in [HeightMode::Fixed, HeightMode::Manual, HeightMode::Touch] {
        let p = Profile {
            gap: 1.25,
            ..with_height(height)
        };
        let odd = Some(Rect::new(10.55, 0.55, 249.05, 180.05));
        let r = export(&p, &j, odd, "").report;
        assert!(!r.blocked(), "{height:?} {:?}", r.issues);
    }
}

#[test]
fn homing_nur_zwischen_den_ersten_beiden_hinweisen() {
    let good = run(&Profile::default(), &jobs()).gcode;
    let ready = good.lines().find(|l| l.starts_with("M0 Step 1/")).unwrap();
    let paper = good.lines().find(|l| l.starts_with("M0 Step 2/")).unwrap();
    let early = good.replacen(ready, &format!("G28\n{ready}"), 1);
    assert!(has(&recheck(&early), |k| *k == IssueKind::HomingTooEarly));
    let late = good.replacen(paper, &format!("{paper}\nG28"), 1);
    assert!(has(&recheck(&late), |k| *k == IssueKind::HomingAfterCassette));
    for dwell in ["G4", "G4 S600", "G4 P1000 S1", "G4 X1"] {
        let bad = good.replacen("G4 P1000", dwell, 1);
        assert!(
            has(&recheck(&bad), |k| *k == IssueKind::Malformed),
            "{dwell}"
        );
    }
}
