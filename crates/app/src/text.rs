//! Alle Texte der Oberfläche an einer Stelle.

use plotter_core::calib::Step;
use plotter_core::gcode::check::IssueKind;
use plotter_core::store::LoadError;
use plotter_core::svg::{SvgError, SvgNote};

pub const APP: &str = "Plotter-Studio";

pub const STAGE_IMAGE: &str = "Bild";
pub const STAGE_PREVIEW: &str = "Vorschau";
pub const STAGE_EXPORT: &str = "Export";
pub const PROFILE: &str = "Drucker …";
pub const FIT: &str = "Alles zeigen";

pub const LAYERS: &str = "Ebenen";
pub const IMPORT: &str = "SVG importieren …";
pub const IMPORT_HINT: &str = "Datei öffnen (Strg+O), ins Fenster ziehen oder einfügen (Strg+V)";
pub const NO_LAYERS: &str = "Noch nichts da. Importiere ein SVG, um zu beginnen.";
pub const DROP_HERE: &str = "Hier ablegen";
pub const SHOW: &str = "Ein- oder ausblenden";
pub const DELETE: &str = "Löschen";

pub const SELECTION: &str = "Auswahl";
pub const NO_SELECTION: &str = "Klick auf ein Objekt, um es zu bearbeiten.";
pub const POSITION: &str = "Mitte";
pub const SIZE: &str = "Größe";
pub const ROTATION: &str = "Drehung";
pub const FIT_PAPER: &str = "In Blatt einpassen";
pub const PAPER: &str = "Papier";
pub const PAPER_ORIGIN: &str = "Ecke vorne links";
pub const PEN: &str = "Stift";
pub const NAME: &str = "Name";
pub const COLOR: &str = "Farbe";
pub const WIDTH: &str = "Strichbreite";
pub const SPEED: &str = "Tempo";
pub const TOLERANCE: &str = "Kurventoleranz";
pub const TOLERANCE_HINT: &str = "Größte Abweichung von der Kurve. Gilt für den nächsten Import.";

pub const PREVIEW_HINT: &str =
    "Die Vorschau zeigt den fertigen G-Code nach dem Einlesen, also das, was der Drucker ausführt.";
pub const SHOW_TRAVEL: &str = "Leerfahrten zeigen";
pub const STAT_DRAW: &str = "Zeichenweg";
pub const STAT_TRAVEL: &str = "Leerweg";
pub const STAT_LIFTS: &str = "Stifthübe";
pub const STAT_TIME: &str = "Dauer etwa";
pub const STALE: &str = "Berechne …";

pub const REPORT: &str = "Prüfbericht";
pub const ALL_GOOD: &str = "Alle Sicherheitsprüfungen bestanden";
pub const BLOCKED: &str = "Export blockiert";
pub const SAVE_GCODE: &str = "G-Code speichern …";
pub const BEFORE_START: &str = "Vor dem Start am Drucker";
/// Was der G-Code nicht verhindern kann.
pub const BEFORE_START_LIST: [&str; 5] = [
    "Kassette abnehmen. Der Drucker tastet beim Homing mit der Düse an.",
    "Düse abkühlen lassen. Die Kassette verdeckt den Kühllüfter.",
    "Crash-Erkennung ausschalten. Sie würde mit eingesetztem Stift neu homen.",
    "Filamentsensor ausschalten. Er kann einen Filamentwechsel auslösen, der heizt.",
    "Nach Stromausfall nicht fortsetzen: Kassette abnehmen und neu starten.",
];

pub const PROFILE_TITLE: &str = "Druckerprofil";
pub const CLOSE: &str = "Schließen";
pub const RESET: &str = "Standardwerte";
pub const TAB_MACHINE: &str = "Maße und Höhen";
pub const TAB_TEMPLATES: &str = "Vorlagen";
pub const BED: &str = "Bett";
pub const Z_MAX: &str = "Größtes Z";
pub const OFFSET: &str = "Stift relativ zur Düse";
pub const MIN_Y: &str = "Kleinstes Y der Düse";
pub const SPRING: &str = "Federweg";
pub const CONTACT: &str = "Kontakt bei Z";
pub const PRESS: &str = "Stift unten, tiefer als Kontakt";
pub const LIFT: &str = "Stift oben, höher als Kontakt";
pub const CHANGE_POS: &str = "Wechselposition der Düse";
pub const CHANGE_Z: &str = "Bett beim Wechsel auf Z";
pub const TRAVEL_SPEED: &str = "Tempo Leerfahrt";
pub const Z_SPEED: &str = "Tempo Z";
pub const ACCEL: &str = "Beschleunigung (Zeitschätzung)";
pub const START_CODE: &str = "Start, bis zur ersten Kassette";
pub const CHANGE_CODE: &str = "Kassettenwechsel";
pub const END_CODE: &str = "Ende";
pub const PLACEHOLDERS: &str = "Platzhalter: {farbe} {z_wechsel} {wechsel_x} {wechsel_y} {z_oben} {z_unten} {f_z} {f_leer}. Die Sicherheitsprüfung gilt auch für geänderte Vorlagen.";

pub const TAB_FILES: &str = "Speichern und Teilen";
pub const PROFILE_HINT: &str = "Das aktuelle Profil wird automatisch gemerkt. Hier kannst du mehrere unter ihrem Namen ablegen oder weitergeben.";
pub const PROFILE_STORE: &str = "Unter diesem Namen ablegen";
pub const PROFILE_IMPORT: &str = "Aus Datei …";
pub const PROFILE_EXPORT: &str = "In Datei …";
pub const PROFILE_SAVED: &str = "Abgelegte Profile";
pub const PROFILE_NONE: &str = "Noch keine.";
pub const PROFILE_LOAD: &str = "Laden";
pub const LAST_PROFILE: &str = "Das zuletzt benutzte Profil";

pub const CALIBRATE: &str = "Einmessen";
pub const CAL_STEPS: [(Step, &str); 4] = [
    (Step::Height, "1 Höhe"),
    (Step::Offset, "2 Versatz"),
    (Step::Border, "3 Rand"),
    (Step::Scale, "4 Maßstab"),
];
pub const CAL_EVALUATE: &str = "Auswertung";
pub const CAL_APPLY: &str = "Übernehmen";
pub const CAL_FROM: &str = "Beginn über Kontakt";
pub const CAL_TO: &str = "Ende unter Kontakt";
pub const CAL_STEP: &str = "Stufe";
pub const CAL_VISIBLE: &str = "Sichtbare Striche";
pub const CAL_MEASURED: &str = "Gemessene Mitte";
pub const CAL_SIDES: &str = "Gemessene Kanten";
pub const CAL_BORDER_DONE: &str = "Blieb alles frei? Dann ist die Zeichenfläche richtig eingestellt. Wenn nicht, passe unter „Drucker …“ das kleinste Y der Düse oder den Versatz an und fahre den Rand noch einmal ab.";
pub const CAL_SCALE_OK: &str = "Der Maßstab stimmt.";
pub const CAL_NONE_VISIBLE: &str = "Kein Strich zu sehen: Der Kontaktpunkt liegt tiefer als getestet. Senke „Kontakt bei Z“ im Druckerprofil um 1 mm und teste noch einmal.";
pub const CAL_ALL_VISIBLE: &str = "Alle Striche zu sehen: Der Kontaktpunkt liegt höher als getestet. Erhöhe „Kontakt bei Z“ im Druckerprofil um 1 mm und teste noch einmal.";

pub fn cal_intro(s: Step) -> &'static str {
    match s {
        Step::Height => {
            "Der Stift zeichnet kurze Striche von links nach rechts, jeder etwas tiefer als der vorige. Zähle danach, wie viele sauber auf dem Papier zu sehen sind."
        }
        Step::Offset => {
            "Der Stift zeichnet ein Kreuz. Miss seine Mitte von der linken und der vorderen Bettkante aus."
        }
        Step::Border => {
            "Der Stift fährt den Rand der Zeichenfläche langsam ab, ohne das Papier zu berühren. Halte die Hand am Drehknopf und beobachte Tür, Kassette und Rahmen."
        }
        Step::Scale => {
            "Der Stift zeichnet ein Quadrat mit 100 mm Kantenlänge. Miss Breite und Tiefe."
        }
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

pub fn cal_heights(n: usize, first: f64, last: f64) -> String {
    format!("{n} Striche von Z {first:.2} bis Z {last:.2}")
}

pub fn cal_contact(z: f64) -> String {
    format!("Kontakt bei Z {z:.2}")
}

pub fn cal_target(x: f64, y: f64) -> String {
    format!("Soll: X {x:.0} mm, Y {y:.0} mm")
}

pub fn cal_offset(x: f64, y: f64) -> String {
    format!("Neuer Versatz: X {x:.2} mm, Y {y:.2} mm")
}

pub fn cal_scale_off(x: f64, y: f64) -> String {
    format!(
        "Abweichung: X {x:+.2} %, Y {y:+.2} %. Prüfe zuerst, ob der Stift in der Kassette wackelt und das Blatt fest liegt. Die App gleicht den Maßstab nicht aus."
    )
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

pub const LANDSCAPE: &str = "Quer";

pub fn drawing_area(w: f64, h: f64) -> String {
    format!("Zeichenfläche {w:.0} × {h:.0} mm")
}

pub fn paper_too_big(w: f64, h: f64) -> String {
    format!(
        "Das Blatt ragt über die Zeichenfläche ({w:.0} × {h:.0} mm) hinaus. Nur der Teil darin ist erreichbar."
    )
}

pub fn paper_bigger_than_bed(w: f64, h: f64) -> String {
    format!("Das Blatt ist größer als das Bett ({w:.0} × {h:.0} mm) und liegt nicht ganz auf.")
}

pub fn heights(down: f64, up: f64) -> String {
    format!("Stift unten Z {down:.2}, Stift oben Z {up:.2}")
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
        K::NothingToDraw => "Es gibt nichts zu zeichnen. Importiere ein SVG oder blende eine Ebene ein.".into(),
        K::NoModelCheck => "Die Modellprüfung M862.3 P \"COREONE\" fehlt oder ist verändert.".into(),
        K::HeatersNotOff => "Düse und Bett müssen vor dem Homing auf 0 gesetzt werden (M104 S0 und M140 S0).".into(),
        K::NoAbsoluteMode => "G90 fehlt vor der ersten Fahrt.".into(),
        K::NoHoming => "Vor der ersten Fahrt fehlt ein vollständiges G28.".into(),
        K::TimeoutNotDisabled => "Vor dem Warten fehlt M84 S0. Sonst könnten die Motoren abschalten und der Nullpunkt ginge verloren.".into(),
        K::MotorsOff => "Die Motoren werden abgeschaltet, bevor alles fertig ist. M84 darf erst nach dem Abnehmen der Kassette kommen.".into(),
        K::PauseCount { expected, found } => format!("Es sind {found} Bedienhinweise (M0) statt {expected}. Nötig ist einer pro Stift und einer zum Abnehmen."),
        K::PauseTooLow { z, min } => format!("Beim Kassettenwechsel steht das Bett bei Z {z:.1} statt mindestens Z {min:.1}."),
        K::PauseWrongPlace => "Der Kassettenwechsel findet nicht an der eingestellten Wechselposition statt.".into(),
        K::MoveAfterEnd => "Nach dem Abnehmen der Kassette darf keine Fahrt mehr kommen.".into(),
        K::NozzleOutside { x, y } => format!("Die Düse würde ihren Bereich verlassen (X {x:.1}, Y {y:.1}). Verschiebe oder verkleinere das Objekt."),
        K::PenOutside { x, y } => format!("Der Stift würde die Zeichenfläche verlassen (X {x:.1}, Y {y:.1}). Verschiebe oder verkleinere das Objekt."),
        K::ZRange { z } => format!("Z {z:.1} liegt über dem größten Z des Druckers."),
        K::TooLow { z } => format!("Z {z:.2} liegt unter 1 mm. Die Düse käme dem Bett zu nahe. Prüfe Kontakthöhe und Z-Korrektur."),
        K::TooMuchPress { press, limit } => format!("Der Stift würde {press:.1} mm unter den Kontaktpunkt gedrückt. Ab {limit:.1} mm ist Schluss."),
        K::HighPress { press } => format!("Der Stift wird {press:.1} mm unter den Kontaktpunkt gedrückt. Mehr als 3 mm belasten Feder und Papier."),
        K::TravelPenDown => "Leerfahrt mit abgesenktem Stift. Erst muss Z hoch, dann X/Y.".into(),
        K::DiagonalZ => "X/Y und Z bewegen sich gleichzeitig. Trenne das in zwei Befehle.".into(),
        K::UnknownPosition => "Fahrt ohne bekannte Ausgangsposition. Nach G28 zuerst Z, dann X und Y zusammen angeben.".into(),
        K::BadFeed => "Das Tempo fehlt, ist 0 oder höher als 350 mm/s.".into(),
        K::LinesDiffer => "Der G-Code zeichnet nicht genau die geplanten Linien. Prüfe, ob eine Vorlage zusätzliche Fahrten enthält.".into(),
        K::LiftTooSmall => "Der Stift wird weniger als 0,5 mm angehoben und würde schleifen. Erhöhe „Stift oben“.".into(),
        K::ChangeTooLow { min } => format!("Zum Wechseln muss das Bett mindestens auf Z {min:.0} abgesenkt werden."),
        K::BadSettings => "Die Maße im Druckerprofil ergeben keine gültige Zeichenfläche.".into(),
        K::OffPaper => "Einige Striche liegen neben dem Blatt.".into(),
    }
}
