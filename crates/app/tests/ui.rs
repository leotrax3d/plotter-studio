//! Bedient die App ohne Fenster.

use eframe::egui::{self, Key, Modifiers, PointerButton, pos2};
use egui_kittest::{Harness, kittest::Queryable};
use plotter_core::geom::pt;
use plotter_studio::{app::Stage, app::Studio, text, theme};
use std::time::{Duration, Instant};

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
    assert_eq!(e.trace.strokes.len(), 9 + 12);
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
    h.get_by_label(text::BLOCKED);
}

#[test]
fn loeschen_und_kaputte_datei() {
    let mut h = with_rosette();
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
    h.state_mut().set_stage(Stage::Calibrate);
    shot(&mut h, "einmessen.png");
}
