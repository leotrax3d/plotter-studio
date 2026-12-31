//! Bedient die App ohne Fenster.

use eframe::egui::{self, Key, Modifiers, PointerButton, pos2};
use egui_kittest::{Harness, kittest::Queryable};
use plotter_core::geom::pt;
use plotter_studio::{app::Stage, app::Studio, text, theme};
use std::time::{Duration, Instant};

const LOGO: &str = include_str!("../../../examples/logo.svg");
const ROSETTE: &str = include_str!("../../../examples/rosette.svg");

fn app() -> Harness<'static, Studio> {
    let mut h = Harness::builder()
        .with_size([1360.0, 860.0])
        .with_context_setup(theme::apply)
        .build_ui_state(|ui, s: &mut Studio| s.show(ui), Studio::default());
    settle(&mut h);
    h
}

/// Wartet, bis die Hintergrundarbeit fertig und dargestellt ist.
fn settle(h: &mut Harness<'_, Studio>) {
    let start = Instant::now();
    h.run_steps(3);
    while h.state().busy() {
        assert!(start.elapsed() < Duration::from_secs(20), "hängt");
        std::thread::sleep(Duration::from_millis(5));
        h.step();
    }
    h.run_steps(3);
}

fn with_rosette() -> Harness<'static, Studio> {
    let mut h = app();
    h.event(egui::Event::Paste(ROSETTE.into()));
    settle(&mut h);
    h
}

#[test]
fn importieren_und_exportieren() {
    let h = with_rosette();
    let s = h.state();
    assert_eq!(s.project.layers.len(), 2);
    let e = s.current_export().expect("aktuell");
    assert!(!e.report.blocked(), "{:?}", e.report.issues);
    assert_eq!(e.before.unwrap().lifts, 9 + 12);
    assert!(e.trace.strokes.len() <= 9 + 12, "{}", e.trace.strokes.len());
}

#[test]
fn ziehen_verschiebt_und_ausserhalb_blockiert() {
    let mut h = with_rosette();
    let before = h.state().project.layers[1].placement.center;
    // Mitte des Objekts auf dem Bildschirm: mittig in der Zeichenfläche, etwas links
    let (from, to) = (pos2(640.0, 430.0), pos2(900.0, 430.0));
    h.hover_at(from);
    h.step();
    for (pos, pressed) in [(from, true), (to, false)] {
        if !pressed {
            h.hover_at(pos2(740.0, 430.0));
            h.step();
            h.hover_at(to);
            h.step();
        }
        h.event(egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    settle(&mut h);
    let after = h.state().project.layers[1].placement.center;
    assert!(after.x > before.x + 20.0, "{before:?} {after:?}");
    assert!((after.y - before.y).abs() < 0.5);
    assert!(h.state().current_export().unwrap().report.blocked());
    // Gesperrt: Speichern führt zum Prüfbericht statt zum Dateidialog
    h.key_press_modifiers(Modifiers::COMMAND, Key::E);
    settle(&mut h);
    assert_eq!(h.state().stage, Stage::Export);
    h.get_by_label(text::REPORT);
}

#[test]
fn loeschen_und_kaputte_datei() {
    let mut h = with_rosette();
    h.state_mut().selected = Some(h.state().project.layers[0].id);
    h.key_press(Key::Delete);
    settle(&mut h);
    assert_eq!(h.state().project.layers.len(), 1);
    h.event(egui::Event::Paste("<svg kaputt".into()));
    settle(&mut h);
    assert_eq!(h.state().project.layers.len(), 1);
    assert!(h.state().notice.as_ref().unwrap().error);
}

#[test]
fn einmessen_und_profil_merken() {
    let dir = std::env::temp_dir().join(format!("plotter-studio-ui-{}", std::process::id()));
    let start = || {
        Harness::builder()
            .with_size([1360.0, 860.0])
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, s: &mut Studio| s.show(ui),
                Studio::with_config(Some(dir.clone())),
            )
    };
    let mut h = start();
    settle(&mut h);
    h.get_by_label(text::CALIBRATE).click();
    settle(&mut h);
    assert_eq!(h.state().stage, Stage::Calibrate);
    for label in ["Touch", "Manual"] {
        h.get_by_label(label).click();
        settle(&mut h);
        let e = h.state().current_export().unwrap();
        assert!(!e.report.blocked(), "{:?}", e.report.issues);
        assert_eq!(e.trace.strokes.len(), 3);
        assert!(h.query_by_label(text::CAL_APPLY).is_none());
    }
    h.get_by_label("Fixed").click();
    settle(&mut h);
    let e = h.state().current_export().unwrap();
    assert!(!e.report.blocked(), "{:?}", e.report.issues);
    assert_eq!(e.trace.strokes.len(), 13);
    // 7 sichtbare Striche: der erste davon lag bei Z 4,5
    h.state_mut().calibration.visible = 7;
    h.run_steps(2);
    h.get_by_label(text::CAL_APPLY).click();
    settle(&mut h);
    assert_eq!(h.state().project.profile.contact_z, 4.5);
    for (_, label) in text::CAL_STEPS {
        h.get_by_label(label).click();
        settle(&mut h);
        assert!(!h.state().current_export().unwrap().report.blocked());
    }
    drop(h);
    assert_eq!(start().state().project.profile.contact_z, 4.5);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Kugel mit Verlauf auf weißem Grund
fn ball() -> egui::Event {
    let image = egui::ColorImage::from_gray_iter(
        [400, 300],
        (0..400 * 300).map(|i| {
            let (x, y) = (f64::from(i % 400) - 200.0, f64::from(i / 400) - 150.0);
            let light = 1.0 - ((x + 45.0).hypot(y + 45.0) / 190.0).min(1.0);
            if x.hypot(y) < 120.0 {
                (light * 255.0) as u8
            } else {
                255
            }
        }),
    );
    egui::Event::PasteImage(std::sync::Arc::new(image))
}

#[test]
fn bild_einfuegen_bearbeiten_skalieren() {
    use plotter_core::raster::Threshold;
    let mut h = app();
    h.event(ball());
    settle(&mut h);
    let count = |h: &Harness<'_, Studio>| h.state().project.layers[0].lines.len();
    let before = count(&h);
    assert!(before > 50);
    assert!(!h.state().current_export().unwrap().report.blocked());

    // Kleiner skaliert bleibt der Linienabstand gleich, also gibt es weniger Linien.
    h.state_mut().project.layers[0].placement.scale = pt(0.5, 0.5);
    h.state_mut().touch();
    settle(&mut h);
    let l = &h.state().project.layers[0];
    assert_eq!(l.placement.scale, pt(1.0, 1.0));
    assert!(count(&h) < before * 2 / 3, "{before} {}", count(&h));

    // Schnelle Änderungen hintereinander: Es zählt die letzte.
    for i in 0..10 {
        let image = h.state_mut().project.layers[0].image.as_mut().unwrap();
        image.adjust.threshold = Threshold::Fixed(0.1 * i as f32);
        h.state_mut().touch();
        h.step();
    }
    h.state_mut().project.layers[0]
        .image
        .as_mut()
        .unwrap()
        .adjust
        .threshold = Threshold::Fixed(0.0);
    h.state_mut().touch();
    settle(&mut h);
    assert_eq!(count(&h), 0);
}

#[test]
fn rueckgaengig_und_wiederholen() {
    let mut h = with_rosette();
    let start = h.state().project.layers[1].placement.center;
    h.state_mut().project.layers[1].placement.center = start + pt(5.0, 0.0);
    h.state_mut().touch();
    settle(&mut h);
    h.state_mut().selected = Some(h.state().project.layers[0].id);
    h.key_press(Key::Delete);
    settle(&mut h);
    assert_eq!(h.state().project.layers.len(), 1);
    let undo = |h: &mut Harness<'_, Studio>| {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        settle(h);
    };
    undo(&mut h);
    assert_eq!(
        h.state().project.layers[1].placement.center,
        start + pt(5.0, 0.0)
    );
    undo(&mut h);
    assert_eq!(h.state().project.layers[1].placement.center, start);
    undo(&mut h);
    assert!(h.state().project.layers.is_empty() && !h.state().dirty());
    for _ in 0..3 {
        h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
        settle(&mut h);
    }
    assert_eq!(h.state().project.layers.len(), 1);
}

#[test]
fn farbauszug_mit_stiftwechsel() {
    let mut h = app();
    let red = h.state_mut().project.add_pen("Rot".into(), [208, 40, 44]);
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [60, 30],
        &(0..60 * 30)
            .flat_map(|i| {
                if i % 60 < 30 {
                    [220, 50, 50, 255]
                } else {
                    [40, 40, 40, 255]
                }
            })
            .collect::<Vec<u8>>(),
    );
    h.event(egui::Event::PasteImage(std::sync::Arc::new(image)));
    settle(&mut h);
    let id = h.state().selected.unwrap();
    h.state_mut().project.split_by_pens(id).unwrap();
    h.state_mut().touch();
    settle(&mut h);
    let s = h.state();
    assert_eq!(s.project.layers.len(), 2);
    for l in &s.project.layers {
        let left = l.pen == red;
        assert!(!l.lines.is_empty());
        assert!(
            l.lines
                .iter()
                .flatten()
                .all(|p| (p.x < 2.0) == left || p.x.abs() < 8.0)
        );
    }
    let e = s.current_export().unwrap();
    assert!(!e.report.blocked(), "{:?}", e.report.issues);
    // Rot ist heller und kommt zuerst, dazwischen wird gewechselt. Ganz gehomt wird nur
    // einmal, danach tastet jeder Stift für sich an.
    let (a, b) = (
        e.gcode.find("insert the cassette with pen Rot"),
        e.gcode.find("Out: Rot. In: Black"),
    );
    assert!(a.is_some() && a < b, "{}", &e.gcode[..1500]);
    let lines = |s: &str| e.gcode.lines().filter(|l| *l == s).count();
    assert_eq!((lines("G28"), lines("G28 Z P")), (1, 2));
}

#[test]
fn absturz_und_wiederherstellung() {
    let dir = std::env::temp_dir().join(format!("plotter-studio-auto-{}", std::process::id()));
    let start = || {
        Harness::builder()
            .with_size([1360.0, 860.0])
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, s: &mut Studio| s.show(ui),
                Studio::with_config(Some(dir.clone())),
            )
    };
    let mut h = start();
    h.state_mut().set_autosave_delay(Duration::ZERO);
    h.event(ball());
    settle(&mut h);
    let lines = h.state().project.layers[0].lines.len();
    drop(h);
    let mut h = start();
    settle(&mut h);
    assert!(h.state().dirty());
    assert_eq!(h.state().project.layers[0].lines.len(), lines);
    // Verworfen ist verworfen
    h.key_press_modifiers(Modifiers::COMMAND, Key::N);
    h.run_steps(3);
    h.get_by_label(text::UNSAVED_CHOICES[1]).click();
    settle(&mut h);
    assert!(h.state().project.layers.is_empty() && !h.state().dirty());
    drop(h);
    assert!(start().state().project.layers.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn optimieren_und_abspielen() {
    let mut h = app();
    h.event(ball());
    settle(&mut h);
    h.state_mut().set_stage(Stage::Preview);
    settle(&mut h);
    let e = h.state().current_export().unwrap();
    let (before, after) = (e.before.unwrap(), e.trace.stats());
    assert!(after.travel < before.travel && after.time < before.time);
    h.get_by_label(text::PLAY).click();
    h.run_steps(5);
    h.get_by_label(text::PAUSE).click();
    h.run_steps(3);
    h.get_by_label(text::PLAY);
}

fn drag(h: &mut Harness<'_, Studio>, path: &[(f32, f32)]) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let at = |i: usize| pos2(path[i].0, path[i].1);
    h.hover_at(at(0));
    h.step();
    h.event(button(at(0), true));
    h.step();
    for i in 1..path.len() {
        h.hover_at(at(i));
        h.step();
    }
    h.event(button(at(path.len() - 1), false));
    h.step();
    settle(h);
}

fn draw_some(h: &mut Harness<'_, Studio>) {
    h.key_press(Key::R);
    h.step();
    drag(h, &[(420.0, 400.0), (500.0, 450.0), (560.0, 500.0)]);
    h.key_press(Key::E);
    h.step();
    drag(h, &[(600.0, 400.0), (650.0, 450.0), (700.0, 460.0)]);
    h.key_press(Key::B);
    h.step();
    drag(
        h,
        &[
            (420.0, 600.0),
            (460.0, 560.0),
            (500.0, 620.0),
            (560.0, 580.0),
        ],
    );
    drag(
        h,
        &[
            (420.0, 650.0),
            (460.0, 610.0),
            (500.0, 670.0),
            (560.0, 630.0),
        ],
    );
}

#[test]
fn zeichnen_und_text() {
    let mut h = app();
    draw_some(&mut h);
    let layers = &h.state().project.layers;
    // Beide Freihandstriche liegen auf einer Ebene.
    assert_eq!(
        layers.iter().map(|l| l.lines.len()).collect::<Vec<_>>(),
        [1, 1, 2]
    );
    h.get_by_label("Text").click();
    h.run_steps(2);
    drag(&mut h, &[(600.0, 600.0)]);
    h.event(egui::Event::Text(" für Ünal".into()));
    settle(&mut h);
    let l = h.state().project.layers.last().unwrap();
    let text = &l.text.as_ref().unwrap().text;
    assert!(text.contains("für Ünal"), "{text}");
    assert!(l.lines.len() > 10);
    assert!(!h.state().current_export().unwrap().report.blocked());
}

#[test]
fn alle_verfahren_sind_exportierbar() {
    use plotter_core::method::*;
    let mut h = app();
    h.event(ball());
    settle(&mut h);
    for m in [
        Method::Contour(contour::Params::default()),
        Method::Centerline(centerline::Params::default()),
        Method::Waves(waves::Params::default()),
        Method::Dots(dots::Params::default()),
        Method::Dots(dots::Params {
            connect: true,
            ..dots::Params::default()
        }),
        Method::Flow(flow::Params::default()),
        Method::Spiral(Default::default()),
        Method::Halftone(Default::default()),
        Method::Relief(Default::default()),
        Method::Loops(Default::default()),
        Method::Mesh(Default::default()),
        Method::Tiles(Default::default()),
        Method::Letters(Default::default()),
        Method::Curves(Default::default()),
        Method::Halftone(halftone::Params {
            free: true,
            ..Default::default()
        }),
    ] {
        h.state_mut().project.layers[0]
            .image
            .as_mut()
            .unwrap()
            .method = m;
        h.state_mut().touch();
        settle(&mut h);
        assert!(!h.state().project.layers[0].lines.is_empty(), "{m:?}");
        let e = h.state().current_export().unwrap();
        assert!(!e.report.blocked(), "{m:?} {:?}", e.report.issues);
    }
}

#[test]
fn verfahren_und_effekte_ueber_die_leiste() {
    use plotter_core::method::Method;
    let mut h = app();
    h.event(ball());
    settle(&mut h);
    h.state_mut().set_stage(Stage::Lines);
    settle(&mut h);
    for name in text::METHODS.iter().rev() {
        h.get_by_label(name).click();
        settle(&mut h);
        assert!(!h.state().project.layers[0].lines.is_empty(), "{name}");
    }
    let image = |h: &Harness<'_, Studio>| h.state().project.layers[0].image.clone().unwrap();
    assert!(matches!(image(&h).method, Method::Sketch(_)));
    let before = h.state().project.layers[0].lines.len();
    h.get_by_label(text::FRAME).scroll_to_me();
    h.run_steps(3);
    h.get_by_label(text::FRAME).click();
    settle(&mut h);
    assert!(image(&h).effects.frame);
    assert_eq!(h.state().project.layers[0].lines.len(), before + 1);
    assert!(!h.state().current_export().unwrap().report.blocked());
}

#[test]
fn geteilte_ansicht() {
    let mut h = with_rosette();
    h.get_by_label(text::VIEWS[2]).click();
    settle(&mut h);
    let shown = |h: &Harness<'_, Studio>| h.state().visible_stages();
    // Aktiv war „Linien“, dazu kommen Bild und Vorschau.
    assert_eq!(shown(&h), [Stage::Lines, Stage::Image, Stage::Preview]);
    h.get_by_label(text::TIMELINE);
    // Klick ins rechte Feld macht es aktiv, die Felder behalten ihren Platz.
    drag(&mut h, &[(1000.0, 200.0)]);
    assert_eq!(h.state().stage, Stage::Preview);
    assert_eq!(shown(&h), [Stage::Lines, Stage::Image, Stage::Preview]);
    // Verschieben im mittleren Feld wirkt auf dieselbe Zeichnung.
    let before = h.state().project.layers[1].placement.center;
    drag(&mut h, &[(660.0, 430.0), (670.0, 430.0), (690.0, 430.0)]);
    assert_eq!(h.state().stage, Stage::Image);
    assert!(h.state().project.layers[1].placement.center.x > before.x + 5.0);
    h.state_mut().set_pane_count(2);
    settle(&mut h);
    assert_eq!(shown(&h), [Stage::Lines, Stage::Image]);
    assert_eq!(h.state().stage, Stage::Image);
    h.get_by_label(text::VIEWS[0]).click();
    settle(&mut h);
    assert_eq!(shown(&h), [Stage::Image]);
}

#[test]
fn mehrere_ebenen() {
    let mut h = with_rosette();
    let centers = |h: &Harness<'_, Studio>| -> Vec<_> {
        let all = h.state().project.layers.iter();
        all.map(|l| l.placement.center).collect()
    };
    let ids: Vec<u32> = h.state().project.layers.iter().map(|l| l.id).collect();
    assert_eq!(h.state().selection(), ids);
    // Pfeiltaste verschiebt alles um 1 mm, mit Umschalt um 10 mm.
    let before = centers(&h);
    h.key_press(Key::ArrowRight);
    h.step();
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowUp);
    settle(&mut h);
    for (a, b) in before.iter().zip(centers(&h)) {
        assert!((*a + pt(1.0, 10.0)).dist(b) < 1e-9, "{a:?} {b:?}");
    }
    // Eine Gruppe ist auch über ein einzelnes Mitglied ganz gewählt.
    h.key_press_modifiers(Modifiers::COMMAND, Key::G);
    h.step();
    h.state_mut().selected = Some(ids[0]);
    assert_eq!(h.state().selection(), ids);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::G);
    h.step();
    h.state_mut().selected = Some(ids[0]);
    assert_eq!(h.state().selection(), [ids[0]]);
    // Klick ins Leere hebt die Auswahl auf, der Rahmen wählt alles darin.
    drag(&mut h, &[(330.0, 130.0)]);
    assert!(h.state().selection().is_empty());
    drag(&mut h, &[(330.0, 130.0), (600.0, 500.0), (1000.0, 740.0)]);
    assert_eq!(h.state().selection(), ids);
    h.key_press_modifiers(Modifiers::COMMAND, Key::D);
    settle(&mut h);
    assert_eq!(h.state().project.layers.len(), 4);
    assert_eq!(h.state().selection().len(), 2);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.step();
    h.key_press(Key::Delete);
    settle(&mut h);
    assert!(h.state().project.layers.is_empty());
}

#[test]
fn pinsel_blendet_aus() {
    use plotter_core::raster::Brush;
    let mut h = app();
    h.event(ball());
    settle(&mut h);
    let ink = |h: &Harness<'_, Studio>| {
        let l = &h.state().project.layers[0];
        l.lines
            .iter()
            .map(|l| plotter_core::geom::length(l))
            .sum::<f64>()
    };
    let before = ink(&h);
    let center = h.state().project.layers[0].placement.center;
    h.key_press(Key::P);
    h.step();
    h.state_mut().brush_size = 40.0;
    drag(&mut h, &[(640.0, 430.0), (660.0, 440.0), (700.0, 440.0)]);
    let l = &h.state().project.layers[0];
    assert!(l.image.as_ref().unwrap().mask.is_some());
    assert_eq!(l.placement.center, center);
    let hidden = ink(&h);
    assert!(hidden < before * 0.95, "{before} {hidden}");
    // Verdichten zeichnet mehr als ohne Pinsel.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut h);
    assert!(
        h.state().project.layers[0]
            .image
            .as_ref()
            .unwrap()
            .mask
            .is_none()
    );
    h.state_mut().brush = Brush::Dense;
    drag(&mut h, &[(640.0, 430.0), (660.0, 440.0), (700.0, 440.0)]);
    assert!(ink(&h) > before, "{before} {}", ink(&h));
}

#[test]
fn rest_testlauf_und_springen() {
    let mut h = with_rosette();
    h.state_mut().project.probe = true;
    h.state_mut().touch();
    h.state_mut().set_stage(Stage::Preview);
    settle(&mut h);
    let e = h.state().current_export().unwrap();
    assert!(!e.report.blocked(), "{:?}", e.report.issues);
    assert!(e.gcode.contains("Did the pen stay above the paper"));
    let (total, strokes) = (e.trace.total_time(), e.trace.strokes.len());
    assert!(h.state().rest().is_none());
    h.state_mut().player.time = Some(total * 0.6);
    let rest = h.state().rest().unwrap();
    assert!(!rest.report.blocked(), "{:?}", rest.report.issues);
    assert!(rest.trace.strokes.len() < strokes && !rest.trace.strokes.is_empty());
    // Klick auf die Zeichnung springt zu dem Strich.
    h.state_mut().player.time = None;
    for x in (560..720).step_by(4) {
        drag(&mut h, &[(x as f32, 430.0)]);
        if h.state().player.time.is_some() {
            return;
        }
    }
    panic!("kein Strich getroffen");
}

#[test]
fn vorlagen_und_flaechen() {
    let mut h = app();
    h.event(ball());
    settle(&mut h);
    h.state_mut().set_stage(Stage::Lines);
    settle(&mut h);
    let before = h.state().project.layers[0].image.as_ref().unwrap().method;
    h.get_by_label(text::PRESET_ADD).click();
    h.run_steps(3);
    h.event(egui::Event::Text("Meine".into()));
    h.step();
    h.key_press(Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().presets.len(), 1);
    assert_eq!(h.state().presets[0].name, "Meine");
    assert_eq!(h.state().presets[0].method, before);

    let mut h = app();
    h.event(egui::Event::Paste(LOGO.into()));
    settle(&mut h);
    let s = h.state();
    let filled = s.project.layers.iter().filter(|l| l.fill.is_some());
    assert_eq!(filled.count(), 3);
    assert!(!s.current_export().unwrap().report.blocked());
}

#[test]
fn ansicht_ueber_tasten() {
    let mut h = with_rosette();
    let zoom = |h: &Harness<'_, Studio>| h.state().view.status().1;
    h.key_press(Key::F);
    h.run_steps(2);
    let before = zoom(&h);
    h.key_press(Key::Plus);
    h.run_steps(2);
    assert!((zoom(&h) / before - 1.25).abs() < 1e-6);
    h.key_press(Key::F);
    h.run_steps(2);
    assert!((zoom(&h) - before).abs() < 1e-6, "{before} {}", zoom(&h));
    h.key_press_modifiers(Modifiers::COMMAND, Key::Num4);
    settle(&mut h);
    assert_eq!(h.state().stage, Stage::Preview);
    h.key_press(Key::K);
    h.run_steps(2);
    assert!(h.state().player.playing);
}

/// Bilder für README und Sichtprüfung: `SHOTS=ordner cargo test -p plotter-studio -- --ignored`
#[test]
#[ignore = "braucht eine GPU"]
fn bildschirmfotos() {
    let dir = std::path::PathBuf::from(std::env::var("SHOTS").expect("SHOTS=ordner"));
    let shot = |h: &mut Harness<'_, Studio>, name: &str| {
        settle(h);
        let img = h.render().expect("rendern");
        img.save(dir.join(name)).expect("speichern");
    };
    let mut h = app();
    shot(&mut h, "leer.png");
    let mut h = with_rosette();
    shot(&mut h, "bild.png");
    h.state_mut().stage = Stage::Preview;
    shot(&mut h, "vorschau.png");
    h.state_mut().stage = Stage::Export;
    shot(&mut h, "export.png");
    h.state_mut().project.layers[0].placement.center = pt(40.0, 60.0);
    h.state_mut().touch();
    shot(&mut h, "fehler.png");
    h.state_mut().profile_open = true;
    shot(&mut h, "profil.png");
    let mut h = app();
    if let Ok(path) = std::env::var("FOTO") {
        // Eigenes Bild zum Ansehen, sonst die Kugel
        h.event(egui::Event::Paste(path));
    } else {
        h.event(ball());
    }
    shot(&mut h, "foto.png");
    h.state_mut().set_stage(Stage::Lines);
    shot(&mut h, "linien.png");
    h.state_mut().set_pane_count(2);
    shot(&mut h, "geteilt2.png");
    h.state_mut().set_pane_count(3);
    shot(&mut h, "geteilt3.png");
    h.state_mut().set_pane_count(1);
    {
        use plotter_core::method::{Method, dots, flow, mesh, waves};
        for (m, name) in [
            (Method::Waves(waves::Params::default()), "wellen.png"),
            (Method::Dots(dots::Params::default()), "punkte.png"),
            (
                Method::Dots(dots::Params {
                    connect: true,
                    ..dots::Params::default()
                }),
                "verbunden.png",
            ),
            (Method::Flow(flow::Params::default()), "flow.png"),
            (Method::Spiral(Default::default()), "spirale.png"),
            (Method::Halftone(Default::default()), "raster.png"),
            (Method::Relief(Default::default()), "relief.png"),
            (Method::Loops(Default::default()), "schlaufen.png"),
            (Method::Mesh(Default::default()), "netz.png"),
            (
                Method::Mesh(mesh::Params {
                    style: mesh::Style::Cells,
                    ..Default::default()
                }),
                "zellen.png",
            ),
            (Method::Tiles(Default::default()), "kacheln.png"),
            (Method::Letters(Default::default()), "buchstaben.png"),
            (Method::Curves(Default::default()), "skizze.png"),
        ] {
            h.state_mut().project.layers[0]
                .image
                .as_mut()
                .unwrap()
                .method = m;
            h.state_mut().touch();
            shot(&mut h, name);
        }
        let mut h = app();
        draw_some(&mut h);
        h.key_press(Key::T);
        h.step();
        drag(&mut h, &[(600.0, 600.0)]);
        h.event(egui::Event::Text(" für Größe 7".into()));
        shot(&mut h, "zeichnen.png");
    }
    for (name, color) in &text::PEN_COLORS[..3] {
        h.state_mut().project.add_pen((*name).into(), *color);
    }
    for (pen, press) in h
        .state_mut()
        .project
        .pens
        .iter_mut()
        .zip([1.0, 0.3, 1.6, 0.8])
    {
        pen.press = Some(press);
    }
    h.state_mut().set_stage(Stage::Pens);
    shot(&mut h, "stifte.png");
    let mut h = app();
    for (name, color) in &text::PEN_COLORS[..2] {
        h.state_mut().project.add_pen((*name).into(), *color);
    }
    h.event(egui::Event::Paste(ROSETTE.into()));
    settle(&mut h);
    for (i, l) in h.state_mut().project.layers.iter_mut().enumerate() {
        l.pen = i as u32 + 2;
    }
    h.state_mut().touch();
    h.state_mut().set_stage(Stage::Preview);
    settle(&mut h);
    h.get_by_label(text::PLAY).click();
    h.run_steps(110);
    h.get_by_label(text::PAUSE).click();
    shot(&mut h, "simulation.png");
    let mut h = app();
    for (name, color) in &text::PEN_COLORS[..3] {
        h.state_mut().project.add_pen((*name).into(), *color);
    }
    h.event(egui::Event::Paste(LOGO.into()));
    settle(&mut h);
    shot(&mut h, "auswahl.png");
    h.state_mut().set_stage(Stage::Lines);
    h.state_mut().selected = Some(h.state().project.layers[0].id);
    shot(&mut h, "flaechen.png");
    h.state_mut().project.marks = true;
    h.state_mut().project.probe = true;
    h.state_mut().touch();
    h.state_mut().set_stage(Stage::Preview);
    settle(&mut h);
    let total = h.state().current_export().unwrap().trace.total_time();
    h.state_mut().player.time = Some(total * 0.5);
    shot(&mut h, "fortsetzen.png");
    h.state_mut().set_stage(Stage::Export);
    shot(&mut h, "export2.png");
    let mut h = app();
    h.event(ball());
    settle(&mut h);
    h.state_mut().set_stage(Stage::Lines);
    h.key_press(Key::P);
    h.step();
    h.state_mut().brush_size = 25.0;
    drag(&mut h, &[(600.0, 380.0), (640.0, 430.0), (700.0, 440.0)]);
    h.hover_at(pos2(740.0, 400.0));
    shot(&mut h, "pinsel.png");
    let mut h = app();
    h.state_mut().set_stage(Stage::Calibrate);
    shot(&mut h, "einmessen.png");
}

#[test]
fn andruck_mit_der_maus_ziehen() {
    let mut h = app();
    for (name, color) in &text::PEN_COLORS[..2] {
        h.state_mut().project.add_pen((*name).into(), *color);
    }
    h.state_mut().set_stage(Stage::Pens);
    settle(&mut h);
    let id = h.state().project.pens[1].id;
    let label = format!("{} {}", text::DEPTH, h.state().project.pens[1].name);
    let c = h.get_by_label(&label).rect().center();
    drag(&mut h, &[(c.x, c.y), (c.x, c.y + 10.0), (c.x, c.y + 300.0)]);
    settle(&mut h);
    // Beim Antasten sind höchstens 2 mm erlaubt. Die anderen Stifte bleiben, wie sie sind.
    let press: Vec<_> = h.state().project.pens.iter().map(|p| p.press).collect();
    assert_eq!(press, [None, Some(2.0), None]);
    assert_eq!(h.state().selected_pen, Some(id));
    drag(&mut h, &[(c.x, c.y), (c.x, c.y - 10.0), (c.x, c.y - 300.0)]);
    settle(&mut h);
    assert_eq!(h.state().project.pens[1].press, Some(0.0));
}

const MONA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/mona.jpg");

fn with_mona() -> Harness<'static, Studio> {
    let mut h = app();
    h.event(egui::Event::Paste(MONA.into()));
    settle(&mut h);
    assert_eq!(h.state().project.layers.len(), 1);
    h
}

#[test]
fn portraet_freistellen_und_betonen() {
    let mut h = with_mona();
    h.get_by_label(text::HIDE_BACKGROUND).click();
    settle(&mut h);
    let image = |h: &Harness<'_, Studio>| h.state().project.layers[0].image.clone().unwrap();
    assert!(image(&h).mask.is_some_and(|m| m.hides()));
    let plain = h.state().project.layers[0].lines.clone();
    h.state_mut().project.layers[0]
        .image
        .as_mut()
        .unwrap()
        .focus = 0.8;
    h.state_mut().touch();
    settle(&mut h);
    assert_eq!(image(&h).faces.unwrap().len(), 1);
    assert_ne!(h.state().project.layers[0].lines, plain);
    // Die Gesichtssuche ist kein eigener Schritt im Verlauf.
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut h);
    assert_eq!(image(&h).focus, 0.0);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut h);
    assert!(image(&h).mask.is_none());

    // Ohne Motiv gibt es eine Meldung und keine Änderung.
    let mut h = app();
    let blank = egui::ColorImage::filled([80, 60], egui::Color32::from_gray(200));
    h.event(egui::Event::PasteImage(blank.into()));
    settle(&mut h);
    h.get_by_label(text::HIDE_BACKGROUND).click();
    settle(&mut h);
    assert_eq!(h.state().notice.as_ref().unwrap().text, text::NO_SUBJECT);
    assert!(
        h.state().project.layers[0]
            .image
            .as_ref()
            .unwrap()
            .mask
            .is_none()
    );
}

#[test]
fn zweites_verfahren_im_hintergrund() {
    use plotter_core::method::Method;
    let mut h = with_mona();
    h.state_mut().set_stage(Stage::Lines);
    settle(&mut h);
    h.get_by_label(text::SECOND).click();
    settle(&mut h);
    let image = |h: &Harness<'_, Studio>| h.state().project.layers[0].image.clone().unwrap();
    // Der Hintergrund ist gleich als zweiter Bereich gesetzt und wird bearbeitet.
    let share = image(&h).second.unwrap().mask;
    let on = share.data.iter().filter(|v| **v > 127).count() as f64 / share.data.len() as f64;
    assert!((0.2..0.8).contains(&on), "{on}");
    let first = image(&h).method;
    h.get_by_label("Spiral").click();
    settle(&mut h);
    assert!(matches!(
        image(&h).second.unwrap().method,
        Method::Spiral(_)
    ));
    assert_eq!(image(&h).method, first);
    h.get_by_label("Area 1").click();
    settle(&mut h);
    h.get_by_label("Mesh").click();
    settle(&mut h);
    assert!(matches!(image(&h).method, Method::Mesh(_)));
    assert!(matches!(
        image(&h).second.unwrap().method,
        Method::Spiral(_)
    ));
    assert!(!h.state().current_export().unwrap().report.blocked());
    // Der Pinsel verschiebt die Grenze.
    h.key_press(Key::P);
    h.step();
    h.state_mut().brush = plotter_core::raster::Brush::Second;
    h.state_mut().brush_size = 30.0;
    drag(&mut h, &[(640.0, 430.0), (660.0, 440.0)]);
    assert_ne!(image(&h).second.unwrap().mask, share);
    h.get_by_label(text::SECOND).click();
    settle(&mut h);
    assert!(image(&h).second.is_none());
}

#[test]
fn einstellungen_fuer_die_ganze_auswahl() {
    let mut h = app();
    h.event(egui::Event::Paste(LOGO.into()));
    settle(&mut h);
    let count = h.state().selection().len();
    assert!(count > 1);
    let layers = &mut h.state_mut().project.layers;
    layers[0].fill.as_mut().unwrap().density = 0.4;
    h.state_mut().touch();
    settle(&mut h);
    h.get_by_label(text::CROSS).click();
    h.step();
    h.get_by_label(text::FRAME).click();
    settle(&mut h);
    let s = h.state();
    let density: Vec<f64> = s
        .project
        .layers
        .iter()
        .filter_map(|l| l.fill.as_ref())
        .inspect(|f| assert!(f.cross))
        .map(|f| f.density)
        .collect();
    // Nur das Geänderte wandert mit, die Deckung je Farbe bleibt.
    assert!(density.windows(2).any(|w| w[0] != w[1]), "{density:?}");
    // Alle Farben zusammen bekommen einen gemeinsamen Rahmen.
    let framed = |h: &Harness<'_, Studio>| {
        let all = h.state().project.layers.iter();
        all.filter(|l| l.effects.frame).count()
    };
    assert_eq!(framed(&h), 1);
    let all = s.project.layers.iter().filter_map(|l| l.placed_bounds());
    let all = all.reduce(|a, b| a.union(&b)).unwrap();
    let one = s.project.layers.iter().find(|l| l.effects.frame).unwrap();
    assert!(one.placed_bounds().unwrap().contains_rect(&all, 1e-6));
    assert!(!s.current_export().unwrap().report.blocked());
    h.get_by_label(text::FRAME).click();
    settle(&mut h);
    assert_eq!(framed(&h), 0);
    // Eine einzelne Ebene ändert nur sich.
    let id = h.state().project.layers[0].id;
    h.state_mut().selected = Some(id);
    settle(&mut h);
    h.get_by_label(text::CROSS).click();
    settle(&mut h);
    let on = h
        .state()
        .project
        .layers
        .iter()
        .filter_map(|l| l.fill.as_ref());
    assert_eq!(on.filter(|f| f.cross).count(), count - 1);
}

#[test]
fn stiftbibliothek_ueberlebt_den_neustart() {
    let dir = std::env::temp_dir().join(format!("plotter-stifte-{}", std::process::id()));
    let start = || {
        let mut h = Harness::builder()
            .with_size([1360.0, 860.0])
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, s: &mut Studio| s.show(ui),
                Studio::with_config(Some(dir.clone())),
            );
        settle(&mut h);
        h.state_mut().set_stage(Stage::Pens);
        h.run_steps(3);
        h
    };
    let mut h = start();
    let pen = &mut h.state_mut().project.pens[0];
    (pen.name, pen.width, pen.press) = ("Feder".into(), 0.15, Some(0.35));
    h.run_steps(2);
    h.get_by_label(text::LIBRARY_ADD).click();
    h.run_steps(3);
    drop(h);
    let mut h = start();
    assert_eq!(h.state().library.len(), 1);
    assert_eq!(h.state().project.pens[0].width, 0.5);
    let kind = h.state().library[0].clone();
    let pen = h.state().project.pens[0].with(&kind);
    assert_eq!((pen.name.as_str(), pen.press), ("Feder", Some(0.35)));
    h.state_mut().project.pens[0] = pen;
    h.run_steps(3);
    h.get_by_label(text::LIBRARY_REMOVE).click();
    h.run_steps(3);
    assert!(h.state().library.is_empty());
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "braucht eine GPU"]
fn bildschirmfotos_neues() {
    let dir = std::path::PathBuf::from(std::env::var("SHOTS").expect("SHOTS=ordner"));
    let shot = |h: &mut Harness<'_, Studio>, name: &str| {
        settle(h);
        h.render()
            .expect("rendern")
            .save(dir.join(name))
            .expect("speichern");
    };
    let mut h = with_mona();
    h.get_by_label(text::HIDE_BACKGROUND).click();
    shot(&mut h, "portraet.png");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    settle(&mut h);
    h.state_mut().set_stage(Stage::Lines);
    settle(&mut h);
    h.get_by_label(text::SECOND).click();
    settle(&mut h);
    h.get_by_label("Spiral").click();
    h.key_press(Key::P);
    shot(&mut h, "zwei.png");
    let mut h = app();
    h.event(egui::Event::Paste(LOGO.into()));
    settle(&mut h);
    h.get_by_label(text::FRAME).click();
    shot(&mut h, "vektor.png");
    h.state_mut().set_stage(Stage::Pens);
    shot(&mut h, "bibliothek.png");
}
