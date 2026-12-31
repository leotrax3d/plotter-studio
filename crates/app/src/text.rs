//! Alle Texte der Oberfläche an einer Stelle.

use crate::app::{Stage, Tool};
use eframe::egui::Key;
use plotter_core::calib::Step;
use plotter_core::font::Font;
use plotter_core::gcode::check::IssueKind;
use plotter_core::method::effects::Crop;
use plotter_core::method::halftone::Shape;
use plotter_core::method::{mesh, tiles};
use plotter_core::profile::HeightMode;
use plotter_core::raster::Brush;
use plotter_core::raster::ImageError;
use plotter_core::store::LoadError;
use plotter_core::svg::{SvgError, SvgNote};

pub const APP: &str = "Plotter-Studio";

pub const STAGES: [(Stage, &str); 5] = [
    (Stage::Image, "Bild"),
    (Stage::Lines, "Linien"),
    (Stage::Pens, "Stifte"),
    (Stage::Preview, "Vorschau"),
    (Stage::Export, "Export"),
];
pub const VIEW: &str = "Ansicht";
pub const VIEWS: [&str; 3] = ["Eine Ansicht", "Zwei Ansichten", "Drei Ansichten"];
pub const LINK_VIEWS: &str = "Ausschnitt koppeln";
pub const CLOSE_VIEW: &str = "Ansicht schließen";
pub const IMPORT: &str = "Importieren …";
pub const PROFILE: &str = "Drucker …";
pub const CALIBRATE: &str = "Einmessen";
pub const DROP_HERE: &str = "Hier ablegen";
pub const EMPTY: &str = "Bild oder SVG hierher ziehen";
pub const CLIPBOARD: &str = "Zwischenablage";
pub const BUSY: &str = "Berechnung";

pub const LAYERS: &str = "Ebenen";
pub const LOCK: &str = "Sperren";
pub const DUPLICATE: &str = "Duplizieren";
pub const MOVE_UP: &str = "Nach oben";
pub const MOVE_DOWN: &str = "Nach unten";
pub const RENAME: &str = "Umbenennen";
pub const FILE: &str = "Datei";
pub const EDIT: &str = "Bearbeiten";
pub const NEW: &str = "Neu";
pub const OPEN: &str = "Öffnen …";
pub const SAVE: &str = "Speichern";
pub const SAVE_AS: &str = "Speichern unter …";
pub const QUIT: &str = "Beenden";
pub const UNDO: &str = "Rückgängig";
pub const REDO: &str = "Wiederholen";
pub const UNTITLED: &str = "Unbenannt";
pub const UNSAVED_CHOICES: [&str; 3] = ["Speichern", "Verwerfen", "Abbrechen"];
pub const RECOVERED: &str = "Nicht gespeichertes Projekt wiederhergestellt";
pub const ALIGN: &str = "Ausrichten";
pub const ALIGNMENTS: [&str; 6] = [
    "Linke Blattkante",
    "Waagrecht mittig",
    "Rechte Blattkante",
    "Obere Blattkante",
    "Senkrecht mittig",
    "Untere Blattkante",
];
pub const SNAP_SECTION: &str = "Einrasten";
pub const SNAP: &str = "Blattkanten";
pub const GRID: &str = "Raster";
pub const PENS: &str = "Stifte";
pub const ADD_PEN: &str = "Stift hinzufügen";
pub const ADD_GRAYS: &str = "Graustifte hinzufügen";
pub const GRAYS: [(&str, [u8; 3]); 3] = [
    ("Hellgrau", [200, 200, 202]),
    ("Mittelgrau", [148, 149, 152]),
    ("Dunkelgrau", [99, 100, 104]),
];
pub const LIGHT_FIRST: &str = "Hell vor dunkel";
pub const DEPTH: &str = "Andrucktiefe";
pub const TRAVEL_HEIGHT: &str = "Fahrt";
pub const Z_CORRECTION: &str = "Z-Korrektur";
pub const SPLIT: &str = "Nach Stiften trennen";
pub const FROM_PROJECT: &str = "Aus Projektdatei";
/// Vorschläge für neue Stifte
pub const PEN_COLORS: [(&str, [u8; 3]); 7] = [
    ("Rot", [208, 40, 44]),
    ("Blau", [32, 82, 190]),
    ("Grün", [34, 138, 70]),
    ("Gelb", [244, 200, 40]),
    ("Orange", [236, 124, 32]),
    ("Violett", [122, 60, 160]),
    ("Schwarz", [25, 25, 28]),
];
pub const SHOW: &str = "Ein- oder ausblenden";
pub const DELETE: &str = "Löschen";

pub const TRANSFORM: &str = "Lage";
pub const POSITION: &str = "Position";
pub const SIZE: &str = "Größe";
pub const ROTATION: &str = "Drehung";
pub const FIT_PAPER: &str = "In Blatt einpassen";

pub const GEOMETRY: &str = "Zuschnitt";
pub const CROP: [&str; 4] = ["Links", "Oben", "Rechts", "Unten"];
pub const TURN_LEFT: &str = "−90°";
pub const TURN_RIGHT: &str = "+90°";
pub const FLIP_H: &str = "Horiz.";
pub const FLIP_V: &str = "Vert.";
pub const TONES: &str = "Tonwerte";
pub const BRIGHTNESS: &str = "Helligkeit";
pub const CONTRAST: &str = "Kontrast";
pub const GAMMA: &str = "Gamma";
pub const BLACK: &str = "Schwarzpunkt";
pub const WHITE: &str = "Weißpunkt";
pub const BACKGROUND: &str = "Hintergrund ab";
pub const INVERT: &str = "Invertieren";
pub const DETAIL: &str = "Schärfe";
pub const BLUR: &str = "Weichzeichnen";
pub const SHARPEN: &str = "Schärfen";
pub const THRESHOLD: &str = "Schwellwert";
pub const THRESHOLD_MODES: [(i32, &str); 3] = [(0, "Aus"), (1, "Automatisch"), (2, "Manuell")];
pub const THRESHOLD_VALUE: &str = "Schwelle";
pub const RESET_IMAGE: &str = "Bearbeitung zurücksetzen";

pub const PAPER: &str = "Blatt";
pub const FORMATS: [(usize, &str); 4] = [(0, "A4"), (1, "A5"), (2, "A6"), (3, "Eigenes")];
pub const ORIENTATION: [(bool, &str); 2] = [(true, "Quer"), (false, "Hoch")];

pub const METHOD: &str = "Verfahren";
/// In der Reihenfolge von [`crate::gallery::KINDS`]
pub const METHODS: [&str; 15] = [
    "Zeichnung",
    "Konturen",
    "Mittellinie",
    "Schraffur",
    "Wellen",
    "Punkte",
    "Flowfield",
    "Spirale",
    "Raster",
    "Relief",
    "Schlaufen",
    "Netz",
    "Kacheln",
    "Buchstaben",
    "Skizze",
];
pub const SETTINGS: &str = "Einstellungen";
pub const SPIRAL_KIND: [(bool, &str); 2] = [(false, "Spirale"), (true, "Ringe")];
pub const CENTER: &str = "Mittelpunkt";
pub const SHAPES: [(Shape, &str); 4] = [
    (Shape::Circle, "Kreis"),
    (Shape::Square, "Quadrat"),
    (Shape::Triangle, "Dreieck"),
    (Shape::Cross, "Kreuz"),
];
pub const SHAPE_SIZE: &str = "Größe";
pub const SHAPE_FILL: &str = "Füllen";
pub const RELIEF_HEIGHT: &str = "Höhe";
pub const RELIEF_SMOOTH: &str = "Abrunden";
pub const RELIEF_INVERT: &str = "Helles anheben";
pub const PITCH: &str = "Schlaufenabst.";
pub const MESH_STYLES: [(mesh::Style, &str); 3] = [
    (mesh::Style::Triangles, "Dreiecke"),
    (mesh::Style::Cells, "Zellen"),
    (mesh::Style::Tree, "Baum"),
];
pub const TILE_STYLES: [(tiles::Style, &str); 2] = [
    (tiles::Style::Curve, "Endloslinie"),
    (tiles::Style::Squares, "Quadrate"),
];
pub const TILE_SIZE: &str = "Kleinste";
pub const LAYOUT: [(bool, &str); 2] = [(false, "Gitter"), (true, "Frei")];
pub const WHITE_FILL: &str = "Weiß füllen";
pub const REACH: &str = "Schwung";
pub const CLARITY: &str = "Klarheit";
pub const LAYERING: &str = "Überlagerung";
pub const EFFECTS: &str = "Effekte";
pub const DARK_FROM: &str = "Dunkel ab";
pub const DARK_TO: &str = "Dunkel bis";
pub const ADD_CONTOURS: &str = "Konturen dazu";
pub const CROP_SHAPE: &str = "Zuschnitt";
pub const CROPS: [(Crop, &str); 3] = [
    (Crop::None, "Eckig"),
    (Crop::Rounded, "Rund"),
    (Crop::Ellipse, "Ellipse"),
];
pub const FRAME: &str = "Rahmen";
pub const WOBBLE: &str = "Zittern";
pub const WOBBLE_LENGTH: &str = "Zitterlänge";
pub const DASH: &str = "Strichlänge";
pub const GAP_LENGTH: &str = "Lücke";
pub const EFFECTS_RESET: &str = "Effekte zurücksetzen";
pub const SMOOTH: &str = "Linien glätten";
pub const STRENGTH: &str = "Stärke";
pub const OUTLINE: &str = "Umrisse";
pub const SENSITIVITY: &str = "Empfindlichkeit";
pub const FINENESS: &str = "Glättung";
pub const SHADING: &str = "Schattierung";
pub const LIGHT: &str = "Lichter ab";
pub const ACROSS: &str = "Quer zur Form";
pub const CROSS_SHADOW: &str = "Schatten über Kreuz";
pub const AUTO_TONES: &str = "Automatisch";
pub const WAVELENGTH: &str = "Wellenlänge";
pub const AMPLITUDE: &str = "Ausschlag";
pub const SKIP_WHITE: &str = "In Weiß absetzen";
pub const DOT_COUNT: &str = "Anzahl";
pub const ROUNDS: &str = "Durchläufe";
pub const DOT_SIZE: &str = "Durchmesser";
pub const CONNECT: &str = "Zu einer Linie verbinden";
pub const SEED: &str = "Startwert";
pub const VORTEX: &str = "Wirbelgröße";
pub const TWIST: &str = "Drall";
pub const MAX_LENGTH: &str = "Höchstlänge";

pub const TOOLS: [(Tool, &str, Key); 7] = [
    (Tool::Select, "Auswählen", Key::V),
    (Tool::Freehand, "Freihand", Key::B),
    (Tool::Line, "Linie", Key::L),
    (Tool::Rectangle, "Rechteck", Key::R),
    (Tool::Ellipse, "Ellipse", Key::E),
    (Tool::Text, "Text", Key::T),
    (Tool::Brush, "Pinsel", Key::P),
];
pub const BRUSH: &str = "Pinsel";
pub const BRUSHES: [(Brush, &str); 3] = [
    (Brush::Hide, "Ausblenden"),
    (Brush::Dense, "Dichter"),
    (Brush::Restore, "Radieren"),
];
pub const BRUSH_AREAS: [(Brush, &str); 2] =
    [(Brush::First, "Bereich 1"), (Brush::Second, "Bereich 2")];
pub const AREAS_SECTION: &str = "Bereiche";
pub const SECOND: &str = "Zweites Verfahren";
pub const AREAS: [(bool, &str); 2] = [(false, "Bereich 1"), (true, "Bereich 2")];
pub const AREA_FROM_BACKGROUND: &str = "Hintergrund als Bereich 2";
pub const PORTRAIT: &str = "Porträt";
pub const HIDE_BACKGROUND: &str = "Hintergrund entfernen";
pub const FOCUS: &str = "Gesicht";
pub const NO_SUBJECT: &str = "Kein Motiv erkannt. Der Pinsel blendet den Hintergrund von Hand aus.";
pub const NO_SUBJECT_AREA: &str = "Kein Motiv erkannt. Bereich 2 lässt sich mit dem Pinsel malen.";
pub const NO_FACE: &str = "Kein Gesicht erkannt.";
pub const LIBRARY: &str = "Bibliothek";
pub const LIBRARY_ADD: &str = "In die Bibliothek";
pub const LIBRARY_REMOVE: &str = "Aus der Bibliothek löschen";
pub const LIBRARY_FILE: &str = "Die Stiftbibliothek";
/// Allgemeine Sorten: Name, Strichbreite in mm, Tempo in mm/s
pub const PEN_KINDS: [(&str, f64, f64); 8] = [
    ("Fineliner 0,1", 0.1, 30.0),
    ("Fineliner 0,2", 0.2, 35.0),
    ("Fineliner 0,3", 0.3, 40.0),
    ("Fineliner 0,5", 0.5, 40.0),
    ("Gelstift 0,4", 0.4, 30.0),
    ("Kugelschreiber", 0.4, 40.0),
    ("Filzstift 1,0", 1.0, 40.0),
    ("Pinselstift", 1.5, 25.0),
];
pub const COVERED: &str = "Verdecktes ausblenden";
pub const FRAME_MARGIN: &str = "Rahmenabstand";
pub const MIXED: &str = "Verschieden";
pub const BRUSH_CLEAR: &str = "Alles zurücksetzen";
pub const FIT_PEN: &str = "An Stift anpassen";
pub const FILL: &str = "Flächen";
pub const FILL_ON: &str = "Schraffieren";
pub const DENSITY: &str = "Deckung";
pub const PRESET: &str = "Vorlage";
pub const PRESETS: &str = "Die Datei mit den Vorlagen";
pub const PRESET_OWN: &str = "Eigene Werte";
pub const PRESET_ADD: &str = "Als Vorlage speichern";
pub const PRESET_NAMES: [&str; 16] = [
    "Standard",
    "Porträt fein",
    "Skizze schnell",
    "Nur Umrisse",
    "Kupferstich",
    "Schallplatte",
    "Zeitungsdruck",
    "Bergkette",
    "Gekritzel",
    "Netzporträt",
    "Buntglas",
    "Hilbertkurve",
    "Schreibmaschine",
    "Eine Linie",
    "Tanzende Quadrate",
    "Geschwungen",
];
pub const ZOOM_IN: &str = "Vergrößern";
pub const ZOOM_OUT: &str = "Verkleinern";
pub const ZOOM_FIT: &str = "Einpassen";
pub const START_FAILED: &str = "Das Fenster ließ sich nicht öffnen. Plotter-Studio braucht eine Grafikkarte mit OpenGL 2.1 oder neuer. Aktualisiere den Grafiktreiber und starte neu.";
pub const SELECT_ALL: &str = "Alles auswählen";
pub const GROUP: &str = "Gruppieren";
pub const UNGROUP: &str = "Gruppe lösen";
pub const ALIGN_TO: [(bool, &str); 2] = [(false, "Blatt"), (true, "Auswahl")];
pub const ALIGN_AT: &str = "Bezug";
pub const XY_CORRECTION: &str = "Versatz";
pub const MARKS: &str = "Passermarken";
pub const DISPLAY_START: &str = "Ablauf";
pub const PROBE: &str = "Testlauf vor dem Start";
pub const RESUME: &str = "Fortsetzen";
pub const RESUME_FROM: &str = "Ab";
pub const SAVE_REST: &str = "Rest speichern …";
pub const REST: &str = "Rest";
pub const NOTHING_LEFT: &str = "Ab dieser Stelle ist nichts mehr zu zeichnen.";
pub const TEXT: &str = "Text";
pub const NEW_TEXT: &str = "Text";
pub const FONT: &str = "Schrift";
pub const FONTS: [(Font, &str); 3] = [
    (Font::Sans, "Serifenlos"),
    (Font::Serif, "Serifen"),
    (Font::Script, "Schreibschrift"),
];
pub const CAP_HEIGHT: &str = "Schrifthöhe";
pub const LINE_HEIGHT: &str = "Zeilenabstand";
pub const TEXT_ALIGN: [(u8, &str); 3] = [(0, "Links"), (1, "Mitte"), (2, "Rechts")];
pub const LEVELS: &str = "Stufen";
pub const SIMPLIFY: &str = "Vereinfachen";
pub const MIN_LENGTH: &str = "Mindestlänge";
pub const SPACING: &str = "Abstand";
pub const ANGLE: &str = "Winkel";
pub const LAYERS_TONE: &str = "Lagen";
pub const CROSS: &str = "Über Kreuz";
pub const SHOW_IMAGE: &str = "Bild unterlegen";
pub const RESULT: &str = "Ergebnis";
pub const LINES: &str = "Linien";

pub const PEN: &str = "Stift";
pub const NAME: &str = "Name";
pub const COLOR: &str = "Farbe";
pub const WIDTH: &str = "Strichbreite";
pub const SPEED: &str = "Tempo";

pub const DISPLAY: &str = "Anzeige";
pub const SHOW_TRAVEL: &str = "Leerfahrten";
pub const PLAY: &str = "Abspielen";
pub const PAUSE: &str = "Pause";
pub const TIMELINE: &str = "Zeitleiste";
pub const TEMPOS: [(u32, &str); 4] = [(1, "1×"), (5, "5×"), (20, "20×"), (100, "100×")];
pub const SEQUENCE: &str = "Ablauf";
pub const OPTIMIZE: &str = "Wegoptimierung";
pub const ORDER: &str = "Reihenfolge optimieren";
pub const DEDUP: &str = "Doppelte Linien entfernen";
pub const JOIN: &str = "Verbinden bis";
pub const BEFORE_AFTER: [&str; 2] = ["Vorher", "Nachher"];
pub const STATS: &str = "Statistik";
pub const STAT_DRAW: &str = "Zeichenweg";
pub const STAT_TRAVEL: &str = "Leerweg";
pub const STAT_LIFTS: &str = "Stifthübe";
pub const STAT_TIME: &str = "Dauer";

pub const REPORT: &str = "Prüfung";
pub const ALL_GOOD: &str = "Keine Fehler";
pub const FORMAT: &str = "Format";
pub const FILE_FORMATS: [(bool, &str); 2] = [(false, ".gcode"), (true, ".bgcode")];
pub const PACK_FAILED: &str =
    "Die .bgcode-Datei war fehlerhaft und wurde nicht gespeichert. Bitte als .gcode speichern.";
pub const SAVE_GCODE: &str = "G-Code speichern …";

pub const PROFILE_TABS: [(usize, &str); 3] = [(0, "Drucker"), (1, "Vorlagen"), (2, "Profile")];
pub const CLOSE: &str = "Schließen";
pub const RESET: &str = "Standardwerte";
pub const MACHINE: &str = "Maße";
pub const BED: &str = "Bett";
pub const Z_MAX: &str = "Z maximal";
pub const OFFSET: &str = "Stiftversatz";
pub const MIN_Y: &str = "Düse Y min.";
pub const AREA: &str = "Zeichenfläche";
pub const HEIGHTS: &str = "Stifthöhen";
pub const CONTACT: &str = "Kontakt Z";
pub const PRESS: &str = "Andruck";
pub const LIFT: &str = "Abheben";
pub const GAP: &str = "Abstand";
pub const HEIGHT_MODES: [(HeightMode, &str); 3] = [
    (HeightMode::Fixed, "Fest"),
    (HeightMode::Manual, "Einstellen"),
    (HeightMode::Touch, "Antasten"),
];
pub const SPRING: &str = "Federweg";
pub const CHANGE: &str = "Kassettenwechsel";
pub const NOZZLE: &str = "Düse";
pub const BED_Z: &str = "Bett Z";
pub const SPEEDS: &str = "Bewegung";
pub const TRAVEL_SPEED: &str = "Leerfahrt";
pub const Z_SPEED: &str = "Z-Achse";
pub const ACCEL: &str = "Beschleunig.";
pub const START_CODE: &str = "Start";
pub const CHANGE_CODE: &str = "Kassettenwechsel";
pub const END_CODE: &str = "Ende";
pub const PLACEHOLDERS: &str =
    "{farbe} {z_wechsel} {wechsel_x} {wechsel_y} {z_oben} {z_unten} {f_z} {f_leer}";
pub const PROFILE_CURRENT: &str = "Aktuell";
pub const PROFILE_STORE: &str = "Speichern";
pub const PROFILE_IMPORT: &str = "Importieren …";
pub const PROFILE_EXPORT: &str = "Exportieren …";
pub const PROFILE_SAVED: &str = "Gespeichert";
pub const PROFILE_LOAD: &str = "Laden";
pub const LAST_PROFILE: &str = "Das zuletzt benutzte Profil";

pub const CAL_STEPS: [(Step, &str); 4] = [
    (Step::Height, "Höhe"),
    (Step::Offset, "Versatz"),
    (Step::Border, "Rand"),
    (Step::Scale, "Maßstab"),
];
pub const CAL_TEST: &str = "Test";
pub const CAL_EVALUATE: &str = "Auswertung";
pub const CAL_APPLY: &str = "Übernehmen";
pub const CAL_FROM: &str = "Über Kontakt";
pub const CAL_TO: &str = "Unter Kontakt";
pub const CAL_STEP: &str = "Stufe";
pub const CAL_VISIBLE: &str = "Striche";
pub const CAL_CONTACT: &str = "Kontakt Z";
pub const CAL_TARGET: &str = "Soll";
pub const CAL_MEASURED: &str = "Gemessen";
pub const CAL_OFFSET: &str = "Versatz neu";
pub const CAL_DEVIATION: &str = "Abweichung";
pub const CAL_ALL_VISIBLE: &str =
    "Kontakt liegt höher als getestet. Kontakt Z um 1 mm erhöhen und wiederholen.";

/// Die eine Handlung, die dieser Schritt vom Nutzer braucht.
pub fn cal_task(s: Step) -> &'static str {
    match s {
        Step::Height => "Sichtbare Striche von rechts zählen",
        Step::Offset => "Kreuzmitte ab linker und vorderer Bettkante messen",
        Step::Border => "Tür, Kassette und Rahmen beobachten",
        Step::Scale => "Breite und Tiefe des Quadrats messen",
    }
}

pub fn calibration_file(s: Step) -> &'static str {
    match s {
        Step::Height => "Test-1-Hoehe",
        Step::Offset => "Test-2-Versatz",
        Step::Border => "Test-3-Rand",
        Step::Scale => "Test-4-Massstab",
    }
}

/// Zahl mit Dezimalkomma, ohne „-0“
pub fn number(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let zero = !s.contains(|c: char| ('1'..='9').contains(&c));
    let s = if zero { s.trim_start_matches('-') } else { &s };
    s.replace('.', ",")
}

fn signed(v: f64, decimals: usize) -> String {
    let s = number(v, decimals);
    let plus = v > 0.0 && s.contains(|c: char| ('1'..='9').contains(&c));
    if plus { format!("+{s}") } else { s }
}

/// Eingabe mit Komma oder Punkt
pub fn parse_number(s: &str) -> Option<f64> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    s.replace(',', ".").replace('−', "-").parse().ok()
}

pub fn cal_heights(n: usize, first: f64, last: f64) -> String {
    format!(
        "{n} Striche, Z {} bis {}",
        number(first, 2),
        number(last, 2)
    )
}

/// Kurz unter einem Stift, die Einheit steht an der Skala
pub fn depth(v: f64) -> String {
    number(v, 2)
}

pub fn z(z: f64) -> String {
    format!("{} mm", number(z, 2))
}

pub fn xy(x: f64, y: f64) -> String {
    format!("X {}   Y {}", number(x, 2), number(y, 2))
}

pub fn percent(x: f64, y: f64) -> String {
    format!("X {} %   Y {} %", signed(x, 2), signed(y, 2))
}

pub fn profile_loaded(name: &str) -> String {
    format!("Profil „{name}“ geladen")
}

pub fn load_error(name: &str, e: &LoadError) -> String {
    match e {
        LoadError::Io(e) => read_failed(name, &e.to_string()),
        LoadError::Format(e) => {
            format!(
                "{name} ist kein Druckerprofil oder beschädigt ({e}). Es wurde nichts geändert."
            )
        }
        LoadError::TooNew => {
            format!(
                "{name} stammt aus einer neueren Version von Plotter-Studio. Aktualisiere die App."
            )
        }
    }
}

pub fn project_error(path: &std::path::Path, e: &LoadError) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match e {
        LoadError::Format(e) => {
            format!(
                "{name} ist kein Plotter-Projekt oder beschädigt ({e}). Es wurde nichts geändert."
            )
        }
        _ => load_error(&name, e),
    }
}

pub fn recovery_failed(e: &LoadError, kept: Option<&std::path::Path>) -> String {
    let kept = kept.map_or_else(String::new, |p| {
        format!(" Sie liegt unter {}.", p.display())
    });
    format!("Die Sicherung nach dem Absturz ist nicht lesbar ({e:?}).{kept}")
}

pub fn autosave_failed(e: &str) -> String {
    format!("Automatische Sicherung nicht möglich ({e}). Speichere das Projekt von Hand.")
}

pub fn opened(name: &str) -> String {
    format!("{name} geöffnet")
}

pub fn other_profile(name: &str, profile: &str) -> String {
    format!(
        "{name} geöffnet. Deine Druckerwerte gelten weiter, die der Datei („{profile}“) weichen ab."
    )
}

pub fn unsaved(name: &str) -> String {
    format!("Änderungen an „{name}“ speichern?")
}

pub fn title(name: &str, dirty: bool) -> String {
    format!("{}{name} – {APP}", if dirty { "• " } else { "" })
}

pub fn missing_glyphs(chars: &[char]) -> String {
    let list: Vec<String> = chars.iter().map(char::to_string).collect();
    format!("Fehlt in dieser Schrift: {}", list.join(" "))
}

pub fn dimensions(w: f64, h: f64) -> String {
    format!("{w:.0} × {h:.0} mm")
}

pub fn cursor(x: f64, y: f64) -> String {
    format!("X {}   Y {} mm", number(x, 1), number(y, 1))
}

/// 100 % entsprechen 96 Bildpunkten je Zoll.
pub fn zoom(px_per_mm: f64) -> String {
    format!("{:.0} %", px_per_mm * 25.4 / 96.0 * 100.0)
}

pub fn time(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

pub fn clock(t: f64, total: f64) -> String {
    format!("{} / {}", time(t), time(total))
}

pub fn metres(mm: f64) -> String {
    format!("{} m", number(mm / 1000.0, 2))
}

pub fn bigger_than_bed(bw: f64, bh: f64, w: f64, h: f64) -> String {
    format!("Größer als das Bett ({bw:.0} × {bh:.0} mm). Zeichenbar sind {w:.0} × {h:.0} mm.")
}

pub fn bigger_than_area(w: f64, h: f64) -> String {
    format!("Ragt über die Zeichenfläche ({w:.0} × {h:.0} mm) hinaus.")
}

pub fn heights(down: f64, up: f64) -> String {
    format!("unten {}   oben {}", number(down, 2), number(up, 2))
}

pub fn image_error(name: &str, e: &ImageError) -> String {
    match e {
        ImageError::Decode(e) => {
            format!(
                "{name} ist kein lesbares Bild ({e}). Möglich sind PNG, JPEG, WebP, BMP und SVG."
            )
        }
        ImageError::Empty => format!("{name} enthält keine Bildpunkte."),
    }
}

pub fn image_imported(name: &str, w: usize, h: usize) -> String {
    format!("{name} importiert: {w} × {h} Bildpunkte")
}

pub fn imported(name: &str, lines: usize) -> String {
    format!("{name} importiert: {lines} Linien")
}

pub fn scaled(percent: f64) -> String {
    format!("auf {percent:.0} % verkleinert, damit es aufs Blatt passt")
}

pub fn saved(path: &std::path::Path) -> String {
    format!("Gespeichert: {}", path.display())
}

pub fn save_failed(e: &str) -> String {
    format!("Speichern fehlgeschlagen: {e}. Prüfe Speicherplatz und Schreibrechte.")
}

pub fn read_failed(name: &str, e: &str) -> String {
    format!("{name} lässt sich nicht lesen: {e}")
}

pub fn svg_error(name: &str, e: &SvgError) -> String {
    match e {
        SvgError::Invalid(e) => {
            format!(
                "{name} ist kein lesbares SVG ({e}). Speichere es im Zeichenprogramm neu als einfaches SVG."
            )
        }
        SvgError::Empty => {
            format!(
                "{name} enthält keine zeichenbaren Pfade. Wandle Objekte im Zeichenprogramm in Pfade um."
            )
        }
    }
}

pub fn portrait_failed(e: &str) -> String {
    format!("Die Bilderkennung ist fehlgeschlagen ({e}).")
}

pub fn svg_note(n: SvgNote) -> &'static str {
    match n {
        SvgNote::ImagesSkipped => "eingebettete Bilder übersprungen",
        SvgNote::ClipIgnored => "Masken und Beschnitt nicht berücksichtigt",
        SvgNote::DashIgnored => "gestrichelte Linien werden durchgezogen",
    }
}

pub fn blocked(n: usize) -> String {
    if n == 1 {
        "Export blockiert: 1 Fehler".into()
    } else {
        format!("Export blockiert: {n} Fehler")
    }
}

pub fn line(n: usize) -> String {
    format!("Zeile {n}")
}

pub fn more(n: usize) -> String {
    format!("und {n} weitere")
}

pub fn issue(k: &IssueKind) -> String {
    use IssueKind as K;
    match k {
        K::Malformed => "Ein Befehl ist nicht lesbar. Prüfe die Vorlagen auf Tippfehler und unbekannte Platzhalter.".into(),
        K::NotAllowed => "Dieser Befehl ist nicht freigegeben, weil seine Wirkung mit eingesetztem Stift nicht geprüft ist. Entferne ihn aus der Vorlage.".into(),
        K::HomingAfterCassette => "Homing (G28/G29) nach dem ersten Kassettenhinweis. Der Stift würde ins Bett drücken. Entferne den Befehl.".into(),
        K::Heating => "Heizbefehl gefunden. Erlaubt sind nur M104 S0 und M140 S0.".into(),
        K::Extrusion => "Bewegung mit E-Achse gefunden. Extrudieren ist nicht erlaubt.".into(),
        K::RelativeMode => "G91 (relative Fahrt) ist nicht erlaubt, weil sich die Position dann nicht prüfen lässt.".into(),
        K::CommandTooLong => "Der Befehl ist länger als 95 Zeichen, die Firmware würde ihn abschneiden. Kürze den Hinweistext.".into(),
        K::HintSwallowed => "Der Hinweis beginnt mit Buchstabe und Ziffer. Die Firmware hält das für einen Parameter. Stelle ein Wort davor.".into(),
        K::NothingToDraw => "Es gibt nichts zu zeichnen. Importiere ein Bild oder blende eine Ebene ein.".into(),
        K::NoModelCheck => "Die Modellprüfung M862.3 P \"COREONE\" fehlt oder ist verändert.".into(),
        K::HeatersNotOff => "Düse und Bett müssen vor dem Homing auf 0 gesetzt werden (M104 S0 und M140 S0).".into(),
        K::NoAbsoluteMode => "G90 fehlt vor der ersten Fahrt.".into(),
        K::NoHoming => "Vor der ersten Fahrt fehlt ein vollständiges G28.".into(),
        K::TimeoutNotDisabled => "Vor dem Warten fehlt M84 S0. Sonst könnten die Motoren abschalten und der Nullpunkt ginge verloren.".into(),
        K::MotorsOff => "Die Motoren werden abgeschaltet, bevor alles fertig ist. M84 darf erst nach dem Abnehmen der Kassette kommen.".into(),
        K::PauseCount { expected, found } => format!("Es sind {found} Bedienhinweise (M0) statt {expected}. Es darf keiner fehlen und keiner dazukommen."),
        K::PauseTooLow { z, min } => format!("Beim Kassettenwechsel steht das Bett bei Z {} statt mindestens Z {}.", number(*z, 1), number(*min, 1)),
        K::PauseWrongPlace => "Ein Bedienhinweis kommt nicht an der vorgesehenen Position.".into(),
        K::MoveAfterEnd => "Nach dem Abnehmen der Kassette darf keine Fahrt mehr kommen.".into(),
        K::NozzleOutside { x, y } => format!("Die Düse würde ihren Bereich verlassen (X {}, Y {}). Verschiebe oder verkleinere das Objekt.", number(*x, 1), number(*y, 1)),
        K::PenOutside { x, y } => format!("Der Stift würde die Zeichenfläche verlassen (X {}, Y {}). Verschiebe oder verkleinere das Objekt.", number(*x, 1), number(*y, 1)),
        K::ZRange { z } => format!("Z {} liegt über dem größten Z des Druckers.", number(*z, 1)),
        K::TooLow { z } => format!("Z {} ist zu tief, die Düse käme dem Bett zu nahe. Verringere den Andruck oder prüfe Kontakthöhe und Z-Korrektur.", number(*z, 2)),
        K::TooMuchPress { press, limit } => format!("Der Stift würde {} mm unter den Kontaktpunkt gedrückt. Ab {} mm ist Schluss.", number(*press, 1), number(*limit, 1)),
        K::HighPress { press } => format!("Der Stift wird {} mm unter den Kontaktpunkt gedrückt. Mehr als 3 mm belasten Feder und Papier.", number(*press, 1)),
        K::TravelPenDown => "Leerfahrt mit abgesenktem Stift. Erst muss Z hoch, dann X/Y.".into(),
        K::DiagonalZ => "X/Y und Z bewegen sich gleichzeitig. Trenne das in zwei Befehle.".into(),
        K::UnknownPosition => "Fahrt ohne bekannte Ausgangsposition. Nach G28 zuerst Z, dann X und Y zusammen angeben.".into(),
        K::BadFeed => "Das Tempo fehlt, ist 0 oder höher als 350 mm/s.".into(),
        K::LinesDiffer => "Der G-Code zeichnet nicht genau die geplanten Linien. Prüfe, ob eine Vorlage zusätzliche Fahrten enthält.".into(),
        K::LiftTooSmall => "Der Stift wird weniger als 0,5 mm angehoben und würde schleifen. Erhöhe „Stift oben“.".into(),
        K::ChangeTooLow { min } => format!("Zum Wechseln muss das Bett mindestens auf Z {min:.0} abgesenkt werden."),
        K::SpringTooShort { need } => format!("Zum Antasten braucht die Feder mindestens {} mm Weg. Sonst drückt der Stift ins Bett, wenn er nicht auslöst.", number(*need, 1)),
        K::BadSettings => "Die Maße im Druckerprofil ergeben keine gültige Zeichenfläche.".into(),
        K::OffPaper => "Einige Striche liegen neben dem Blatt.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zahlen_mit_komma() {
        assert_eq!(number(1234.5, 2), "1234,50");
        assert_eq!(number(-0.001, 2), "0,00");
        assert_eq!(number(-0.5, 1), "-0,5");
        assert_eq!(percent(0.0, 1.234), "X 0,00 %   Y +1,23 %");
        assert_eq!(parse_number(" 3,5 "), Some(3.5));
        assert_eq!(parse_number("-0.25"), Some(-0.25));
        assert_eq!(parse_number("abc"), None);
    }
}
