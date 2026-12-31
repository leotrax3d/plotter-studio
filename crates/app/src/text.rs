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
    (Stage::Image, "Image"),
    (Stage::Lines, "Lines"),
    (Stage::Pens, "Pens"),
    (Stage::Preview, "Preview"),
    (Stage::Export, "Export"),
];
pub const VIEW: &str = "View";
pub const VIEWS: [&str; 3] = ["One view", "Two views", "Three views"];
pub const LINK_VIEWS: &str = "Link views";
pub const CLOSE_VIEW: &str = "Close view";
pub const IMPORT: &str = "Import …";
pub const PROFILE: &str = "Printer …";
pub const CALIBRATE: &str = "Calibrate";
pub const DROP_HERE: &str = "Drop here";
pub const EMPTY: &str = "Drag an image or SVG here";
pub const CLIPBOARD: &str = "Clipboard";
pub const BUSY: &str = "Calculating";

pub const LAYERS: &str = "Layers";
pub const LOCK: &str = "Lock";
pub const DUPLICATE: &str = "Duplicate";
pub const MOVE_UP: &str = "Move up";
pub const MOVE_DOWN: &str = "Move down";
pub const RENAME: &str = "Rename";
pub const FILE: &str = "File";
pub const EDIT: &str = "Edit";
pub const NEW: &str = "New";
pub const OPEN: &str = "Open …";
pub const SAVE: &str = "Save";
pub const SAVE_AS: &str = "Save as …";
pub const QUIT: &str = "Quit";
pub const UNDO: &str = "Undo";
pub const REDO: &str = "Redo";
pub const UNTITLED: &str = "Untitled";
pub const UNSAVED_CHOICES: [&str; 3] = ["Save", "Discard", "Cancel"];
pub const RECOVERED: &str = "Unsaved project recovered";
pub const ALIGN: &str = "Align";
pub const ALIGNMENTS: [&str; 6] = [
    "Left edge",
    "Center horizontally",
    "Right edge",
    "Top edge",
    "Center vertically",
    "Bottom edge",
];
pub const SNAP_SECTION: &str = "Snapping";
pub const SNAP: &str = "Paper edges";
pub const GRID: &str = "Grid";
pub const PENS: &str = "Pens";
pub const ADD_PEN: &str = "Add pen";
pub const ADD_GRAYS: &str = "Add gray pens";
pub const GRAYS: [(&str, [u8; 3]); 3] = [
    ("Light gray", [200, 200, 202]),
    ("Medium gray", [148, 149, 152]),
    ("Dark gray", [99, 100, 104]),
];
pub const LIGHT_FIRST: &str = "Light before dark";
pub const DEPTH: &str = "Press depth";
pub const TRAVEL_HEIGHT: &str = "Travel";
pub const Z_CORRECTION: &str = "Z correction";
pub const SPLIT: &str = "Split by pens";
pub const FROM_PROJECT: &str = "From project file";
/// Vorschläge für neue Stifte
pub const PEN_COLORS: [(&str, [u8; 3]); 7] = [
    ("Red", [208, 40, 44]),
    ("Blue", [32, 82, 190]),
    ("Green", [34, 138, 70]),
    ("Yellow", [244, 200, 40]),
    ("Orange", [236, 124, 32]),
    ("Purple", [122, 60, 160]),
    ("Black", [25, 25, 28]),
];
pub const SHOW: &str = "Show or hide";
pub const DELETE: &str = "Delete";

pub const TRANSFORM: &str = "Transform";
pub const POSITION: &str = "Position";
pub const SIZE: &str = "Size";
pub const ROTATION: &str = "Rotation";
pub const FIT_PAPER: &str = "Fit to paper";

pub const GEOMETRY: &str = "Crop";
pub const CROP: [&str; 4] = ["Left", "Top", "Right", "Bottom"];
pub const TURN_LEFT: &str = "−90°";
pub const TURN_RIGHT: &str = "+90°";
pub const FLIP_H: &str = "Horiz.";
pub const FLIP_V: &str = "Vert.";
pub const TONES: &str = "Tones";
pub const BRIGHTNESS: &str = "Brightness";
pub const CONTRAST: &str = "Contrast";
pub const GAMMA: &str = "Gamma";
pub const BLACK: &str = "Black point";
pub const WHITE: &str = "White point";
pub const BACKGROUND: &str = "White from";
pub const INVERT: &str = "Invert";
pub const DETAIL: &str = "Sharpness";
pub const BLUR: &str = "Blur";
pub const SHARPEN: &str = "Sharpen";
pub const THRESHOLD: &str = "Threshold";
pub const THRESHOLD_MODES: [(i32, &str); 3] = [(0, "Off"), (1, "Automatic"), (2, "Manual")];
pub const THRESHOLD_VALUE: &str = "Level";
pub const RESET_IMAGE: &str = "Reset adjustments";

pub const PAPER: &str = "Paper";
pub const FORMATS: [(usize, &str); 4] = [(0, "A4"), (1, "A5"), (2, "A6"), (3, "Custom")];
pub const ORIENTATION: [(bool, &str); 2] = [(true, "Landscape"), (false, "Portrait")];

pub const METHOD: &str = "Method";
/// In der Reihenfolge von [`crate::gallery::KINDS`]
pub const METHODS: [&str; 15] = [
    "Drawing",
    "Contours",
    "Centerline",
    "Hatching",
    "Waves",
    "Dots",
    "Flow field",
    "Spiral",
    "Halftone",
    "Relief",
    "Loops",
    "Mesh",
    "Tiles",
    "Letters",
    "Sketch",
];
pub const SETTINGS: &str = "Settings";
pub const SPIRAL_KIND: [(bool, &str); 2] = [(false, "Spiral"), (true, "Rings")];
pub const CENTER: &str = "Center";
pub const SHAPES: [(Shape, &str); 4] = [
    (Shape::Circle, "Circle"),
    (Shape::Square, "Square"),
    (Shape::Triangle, "Triangle"),
    (Shape::Cross, "Cross"),
];
pub const SHAPE_SIZE: &str = "Size";
pub const SHAPE_FILL: &str = "Fill";
pub const RELIEF_HEIGHT: &str = "Height";
pub const RELIEF_SMOOTH: &str = "Rounding";
pub const RELIEF_INVERT: &str = "Raise light areas";
pub const PITCH: &str = "Loop spacing";
pub const MESH_STYLES: [(mesh::Style, &str); 3] = [
    (mesh::Style::Triangles, "Triangles"),
    (mesh::Style::Cells, "Cells"),
    (mesh::Style::Tree, "Tree"),
];
pub const TILE_STYLES: [(tiles::Style, &str); 2] = [
    (tiles::Style::Curve, "Endless line"),
    (tiles::Style::Squares, "Squares"),
];
pub const TILE_SIZE: &str = "Smallest";
pub const LAYOUT: [(bool, &str); 2] = [(false, "Grid"), (true, "Free")];
pub const WHITE_FILL: &str = "Fill white";
pub const REACH: &str = "Swing";
pub const CLARITY: &str = "Clarity";
pub const LAYERING: &str = "Layering";
pub const EFFECTS: &str = "Effects";
pub const DARK_FROM: &str = "Dark from";
pub const DARK_TO: &str = "Dark to";
pub const ADD_CONTOURS: &str = "Add contours";
pub const CROP_SHAPE: &str = "Crop";
pub const CROPS: [(Crop, &str); 3] = [
    (Crop::None, "Square"),
    (Crop::Rounded, "Round"),
    (Crop::Ellipse, "Ellipse"),
];
pub const FRAME: &str = "Frame";
pub const WOBBLE: &str = "Wobble";
pub const WOBBLE_LENGTH: &str = "Wobble length";
pub const DASH: &str = "Dash length";
pub const GAP_LENGTH: &str = "Gap";
pub const EFFECTS_RESET: &str = "Reset effects";
pub const SMOOTH: &str = "Smooth lines";
pub const STRENGTH: &str = "Strength";
pub const OUTLINE: &str = "Outlines";
pub const SENSITIVITY: &str = "Sensitivity";
pub const FINENESS: &str = "Smoothing";
pub const SHADING: &str = "Shading";
pub const LIGHT: &str = "Highlights from";
pub const ACROSS: &str = "Across the form";
pub const CROSS_SHADOW: &str = "Cross-hatch shadows";
pub const AUTO_TONES: &str = "Automatic";
pub const WAVELENGTH: &str = "Wavelength";
pub const AMPLITUDE: &str = "Amplitude";
pub const SKIP_WHITE: &str = "Lift over white";
pub const DOT_COUNT: &str = "Count";
pub const ROUNDS: &str = "Passes";
pub const DOT_SIZE: &str = "Diameter";
pub const CONNECT: &str = "Connect into one line";
pub const SEED: &str = "Seed";
pub const VORTEX: &str = "Vortex size";
pub const TWIST: &str = "Twist";
pub const MAX_LENGTH: &str = "Max. length";

pub const TOOLS: [(Tool, &str, Key); 7] = [
    (Tool::Select, "Select", Key::V),
    (Tool::Freehand, "Freehand", Key::B),
    (Tool::Line, "Line", Key::L),
    (Tool::Rectangle, "Rectangle", Key::R),
    (Tool::Ellipse, "Ellipse", Key::E),
    (Tool::Text, "Text", Key::T),
    (Tool::Brush, "Brush", Key::P),
];
pub const BRUSH: &str = "Brush";
pub const BRUSHES: [(Brush, &str); 3] = [
    (Brush::Hide, "Hide"),
    (Brush::Dense, "Denser"),
    (Brush::Restore, "Erase"),
];
pub const BRUSH_AREAS: [(Brush, &str); 2] = [(Brush::First, "Area 1"), (Brush::Second, "Area 2")];
pub const AREAS_SECTION: &str = "Areas";
pub const SECOND: &str = "Second method";
pub const AREAS: [(bool, &str); 2] = [(false, "Area 1"), (true, "Area 2")];
pub const AREA_FROM_BACKGROUND: &str = "Background as area 2";
pub const PORTRAIT: &str = "Portrait";
pub const HIDE_BACKGROUND: &str = "Remove background";
pub const FOCUS: &str = "Face";
pub const NO_SUBJECT: &str = "No subject found. Use the brush to hide the background by hand.";
pub const NO_SUBJECT_AREA: &str = "No subject found. Use the brush to paint area 2.";
pub const NO_FACE: &str = "No face found.";
pub const LIBRARY: &str = "Library";
pub const LIBRARY_ADD: &str = "Add to library";
pub const LIBRARY_REMOVE: &str = "Remove from library";
pub const LIBRARY_FILE: &str = "The pen library";
/// Allgemeine Sorten: Name, Strichbreite in mm, Tempo in mm/s
pub const PEN_KINDS: [(&str, f64, f64); 8] = [
    ("Fineliner 0.1", 0.1, 30.0),
    ("Fineliner 0.2", 0.2, 35.0),
    ("Fineliner 0.3", 0.3, 40.0),
    ("Fineliner 0.5", 0.5, 40.0),
    ("Gel pen 0.4", 0.4, 30.0),
    ("Ballpoint pen", 0.4, 40.0),
    ("Felt-tip pen 1.0", 1.0, 40.0),
    ("Brush pen", 1.5, 25.0),
];
pub const COVERED: &str = "Hide covered lines";
pub const FRAME_MARGIN: &str = "Frame margin";
pub const MIXED: &str = "Mixed";
pub const BRUSH_CLEAR: &str = "Reset all";
pub const FIT_PEN: &str = "Fit to pen";
pub const FILL: &str = "Fills";
pub const FILL_ON: &str = "Hatch";
pub const DENSITY: &str = "Coverage";
pub const PRESET: &str = "Preset";
pub const PRESETS: &str = "The preset file";
pub const PRESET_OWN: &str = "Custom values";
pub const PRESET_ADD: &str = "Save as preset";
pub const PRESET_NAMES: [&str; 16] = [
    "Standard",
    "Fine portrait",
    "Quick sketch",
    "Outlines only",
    "Copperplate",
    "Vinyl record",
    "Newsprint",
    "Mountain range",
    "Scribble",
    "Mesh portrait",
    "Stained glass",
    "Hilbert curve",
    "Typewriter",
    "One line",
    "Dancing squares",
    "Sweeping",
];
pub const ZOOM_IN: &str = "Zoom in";
pub const ZOOM_OUT: &str = "Zoom out";
pub const ZOOM_FIT: &str = "Fit";
pub const START_FAILED: &str = "The window could not be opened. Plotter-Studio needs a graphics card with OpenGL 2.1 or newer. Update the graphics driver and restart.";
pub const SELECT_ALL: &str = "Select all";
pub const GROUP: &str = "Group";
pub const UNGROUP: &str = "Ungroup";
pub const ALIGN_TO: [(bool, &str); 2] = [(false, "Paper"), (true, "Selection")];
pub const ALIGN_AT: &str = "Relative to";
pub const XY_CORRECTION: &str = "Offset";
pub const MARKS: &str = "Registration marks";
pub const DISPLAY_START: &str = "Sequence";
pub const PROBE: &str = "Test run before drawing";
pub const RESUME: &str = "Resume";
pub const RESUME_FROM: &str = "From";
pub const SAVE_REST: &str = "Save the rest …";
pub const REST: &str = "Rest";
pub const NOTHING_LEFT: &str = "Nothing is left to draw from this point.";
pub const TEXT: &str = "Text";
pub const NEW_TEXT: &str = "Text";
pub const FONT: &str = "Font";
pub const FONTS: [(Font, &str); 3] = [
    (Font::Sans, "Sans serif"),
    (Font::Serif, "Serif"),
    (Font::Script, "Script"),
];
pub const CAP_HEIGHT: &str = "Text height";
pub const LINE_HEIGHT: &str = "Line spacing";
pub const TEXT_ALIGN: [(u8, &str); 3] = [(0, "Left"), (1, "Center"), (2, "Right")];
pub const LEVELS: &str = "Levels";
pub const SIMPLIFY: &str = "Simplify";
pub const MIN_LENGTH: &str = "Min. length";
pub const SPACING: &str = "Spacing";
pub const ANGLE: &str = "Angle";
pub const LAYERS_TONE: &str = "Passes";
pub const CROSS: &str = "Cross-hatch";
pub const SHOW_IMAGE: &str = "Show image below";
pub const RESULT: &str = "Result";
pub const LINES: &str = "Lines";

pub const PEN: &str = "Pen";
pub const NAME: &str = "Name";
pub const COLOR: &str = "Color";
pub const WIDTH: &str = "Line width";
pub const SPEED: &str = "Speed";

pub const DISPLAY: &str = "Display";
pub const SHOW_TRAVEL: &str = "Travel moves";
pub const PLAY: &str = "Play";
pub const PAUSE: &str = "Pause";
pub const TIMELINE: &str = "Timeline";
pub const TEMPOS: [(u32, &str); 4] = [(1, "1×"), (5, "5×"), (20, "20×"), (100, "100×")];
pub const SEQUENCE: &str = "Sequence";
pub const OPTIMIZE: &str = "Path optimization";
pub const ORDER: &str = "Optimize order";
pub const DEDUP: &str = "Remove duplicate lines";
pub const JOIN: &str = "Join up to";
pub const BEFORE_AFTER: [&str; 2] = ["Before", "After"];
pub const STATS: &str = "Statistics";
pub const STAT_DRAW: &str = "Drawing";
pub const STAT_TRAVEL: &str = "Travel";
pub const STAT_LIFTS: &str = "Pen lifts";
pub const STAT_TIME: &str = "Duration";

pub const REPORT: &str = "Check";
pub const ALL_GOOD: &str = "No errors";
pub const FORMAT: &str = "Format";
pub const FILE_FORMATS: [(bool, &str); 2] = [(false, ".gcode"), (true, ".bgcode")];
pub const PACK_FAILED: &str =
    "The .bgcode file was faulty and has not been saved. Save as .gcode instead.";
pub const SAVE_GCODE: &str = "Save G-code …";

pub const PROFILE_TABS: [(usize, &str); 3] = [(0, "Printer"), (1, "Templates"), (2, "Profiles")];
pub const CLOSE: &str = "Close";
pub const RESET: &str = "Defaults";
pub const MACHINE: &str = "Dimensions";
pub const BED: &str = "Bed";
pub const Z_MAX: &str = "Z maximum";
pub const OFFSET: &str = "Pen offset";
pub const MIN_Y: &str = "Nozzle Y min.";
pub const AREA: &str = "Drawing area";
pub const HEIGHTS: &str = "Pen heights";
pub const CONTACT: &str = "Contact Z";
pub const PRESS: &str = "Press";
pub const LIFT: &str = "Lift";
pub const GAP: &str = "Clearance";
pub const HEIGHT_MODES: [(HeightMode, &str); 3] = [
    (HeightMode::Fixed, "Fixed"),
    (HeightMode::Manual, "Manual"),
    (HeightMode::Touch, "Touch"),
];
pub const SPRING: &str = "Spring travel";
pub const CHANGE: &str = "Cassette change";
pub const NOZZLE: &str = "Nozzle";
pub const BED_Z: &str = "Bed Z";
pub const SPEEDS: &str = "Motion";
pub const TRAVEL_SPEED: &str = "Travel";
pub const Z_SPEED: &str = "Z axis";
pub const ACCEL: &str = "Acceleration";
pub const START_CODE: &str = "Start";
pub const CHANGE_CODE: &str = "Cassette change";
pub const END_CODE: &str = "End";
pub const PLACEHOLDERS: &str = "{step} {paper} {pen} {old_pen} {z_change} {change_x} {change_y} {z_up} {z_down} {f_z} {f_travel}";
pub const PROFILE_CURRENT: &str = "Current";
pub const PROFILE_STORE: &str = "Save";
pub const PROFILE_IMPORT: &str = "Import …";
pub const PROFILE_EXPORT: &str = "Export …";
pub const PROFILE_SAVED: &str = "Saved";
pub const PROFILE_LOAD: &str = "Load";
pub const LAST_PROFILE: &str = "The last used profile";

pub const CAL_STEPS: [(Step, &str); 4] = [
    (Step::Height, "Height"),
    (Step::Offset, "Offset"),
    (Step::Border, "Border"),
    (Step::Scale, "Scale"),
];
pub const CAL_TEST: &str = "Test";
pub const CAL_EVALUATE: &str = "Evaluation";
pub const CAL_APPLY: &str = "Apply";
pub const CAL_FROM: &str = "Above contact";
pub const CAL_TO: &str = "Below contact";
pub const CAL_STEP: &str = "Step";
pub const CAL_VISIBLE: &str = "Strokes";
pub const CAL_CONTACT: &str = "Contact Z";
pub const CAL_TARGET: &str = "Target";
pub const CAL_MEASURED: &str = "Measured";
pub const CAL_OFFSET: &str = "New offset";
pub const CAL_DEVIATION: &str = "Deviation";
pub const CAL_ALL_VISIBLE: &str =
    "Contact is higher than tested. Raise contact Z by 1 mm and repeat.";

/// Die eine Handlung, die dieser Schritt vom Nutzer braucht.
pub fn cal_task(s: Step) -> &'static str {
    match s {
        Step::Height => "Count the visible strokes from the right",
        Step::Offset => "Measure the cross center from the left and front bed edges",
        Step::Border => "Watch the door, cassette and frame",
        Step::Scale => "Measure the width and depth of the square",
    }
}

pub fn calibration_file(s: Step) -> &'static str {
    match s {
        Step::Height => "Test-1-Height",
        Step::Offset => "Test-2-Offset",
        Step::Border => "Test-3-Border",
        Step::Scale => "Test-4-Scale",
    }
}

/// Zahl mit fester Stellenzahl, ohne „-0“
pub fn number(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    let zero = !s.contains(|c: char| ('1'..='9').contains(&c));
    let s = if zero { s.trim_start_matches('-') } else { &s };
    s.into()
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
    format!("{n} strokes, Z {} to {}", number(first, 2), number(last, 2))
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
    format!("Profile “{name}” loaded")
}

pub fn load_error(name: &str, e: &LoadError) -> String {
    match e {
        LoadError::Io(e) => read_failed(name, &e.to_string()),
        LoadError::Format(e) => {
            format!("{name} is not a printer profile or is damaged ({e}). Nothing was changed.")
        }
        LoadError::TooNew => {
            format!("{name} was made with a newer version of Plotter-Studio. Update the app.")
        }
    }
}

pub fn project_error(path: &std::path::Path, e: &LoadError) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match e {
        LoadError::Format(e) => {
            format!("{name} is not a plotter project or is damaged ({e}). Nothing was changed.")
        }
        _ => load_error(&name, e),
    }
}

pub fn recovery_failed(e: &LoadError, kept: Option<&std::path::Path>) -> String {
    let kept = kept.map_or_else(String::new, |p| format!(" It is kept at {}.", p.display()));
    format!("The backup from the crash cannot be read ({e:?}).{kept}")
}

pub fn autosave_failed(e: &str) -> String {
    format!("Automatic backup failed ({e}). Save the project by hand.")
}

pub fn opened(name: &str) -> String {
    format!("{name} opened")
}

pub fn other_profile(name: &str, profile: &str) -> String {
    format!(
        "{name} opened. Your printer settings stay in use; those in the file (“{profile}”) differ."
    )
}

pub fn unsaved(name: &str) -> String {
    format!("Save changes to “{name}”?")
}

pub fn title(name: &str, dirty: bool) -> String {
    format!("{}{name} – {APP}", if dirty { "• " } else { "" })
}

pub fn missing_glyphs(chars: &[char]) -> String {
    let list: Vec<String> = chars.iter().map(char::to_string).collect();
    format!("Missing in this font: {}", list.join(" "))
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
    format!("Larger than the bed ({bw:.0} × {bh:.0} mm). The drawing area is {w:.0} × {h:.0} mm.")
}

pub fn bigger_than_area(w: f64, h: f64) -> String {
    format!("Extends beyond the drawing area ({w:.0} × {h:.0} mm).")
}

pub fn heights(down: f64, up: f64) -> String {
    format!("down {}   up {}", number(down, 2), number(up, 2))
}

pub fn image_error(name: &str, e: &ImageError) -> String {
    match e {
        ImageError::Decode(e) => {
            format!(
                "{name} is not a readable image ({e}). Supported: PNG, JPEG, WebP, BMP and SVG."
            )
        }
        ImageError::Empty => format!("{name} contains no pixels."),
    }
}

pub fn image_imported(name: &str, w: usize, h: usize) -> String {
    format!("{name} imported: {w} × {h} pixels")
}

pub fn imported(name: &str, lines: usize) -> String {
    format!("{name} imported: {lines} lines")
}

pub fn scaled(percent: f64) -> String {
    format!("scaled to {percent:.0} % to fit the paper")
}

pub fn saved(path: &std::path::Path) -> String {
    format!("Saved: {}", path.display())
}

pub fn save_failed(e: &str) -> String {
    format!("Saving failed: {e}. Check disk space and write permissions.")
}

pub fn read_failed(name: &str, e: &str) -> String {
    format!("{name} cannot be read: {e}")
}

pub fn svg_error(name: &str, e: &SvgError) -> String {
    match e {
        SvgError::Invalid(e) => {
            format!(
                "{name} is not a readable SVG ({e}). Save it again as plain SVG in your drawing program."
            )
        }
        SvgError::Empty => {
            format!(
                "{name} contains no drawable paths. Convert objects to paths in your drawing program."
            )
        }
    }
}

pub fn portrait_failed(e: &str) -> String {
    format!("Image recognition failed ({e}).")
}

pub fn svg_note(n: SvgNote) -> &'static str {
    match n {
        SvgNote::ImagesSkipped => "embedded images skipped",
        SvgNote::ClipIgnored => "masks and clipping ignored",
        SvgNote::DashIgnored => "dashed lines are drawn solid",
    }
}

pub fn blocked(n: usize) -> String {
    if n == 1 {
        "Export blocked: 1 error".into()
    } else {
        format!("Export blocked: {n} errors")
    }
}

pub fn line(n: usize) -> String {
    format!("Line {n}")
}

pub fn more(n: usize) -> String {
    format!("and {n} more")
}

pub fn issue(k: &IssueKind) -> String {
    use IssueKind as K;
    match k {
        K::Malformed => "A command cannot be read. Check the templates for typos and unknown placeholders.".into(),
        K::NotAllowed => "This command is not allowed because its effect with a pen inserted has not been verified. Remove it from the template.".into(),
        K::HomingAfterCassette => "Homing (G28/G29) after the paper or cassette prompt. The pen would press into the bed. Remove the command.".into(),
        K::HomingTooEarly => "Homing (G28/G29) before the first prompt. A cassette could still be inserted. Ask to take it out first (M0).".into(),
        K::Heating => "Heating command found. Only M104 S0 and M140 S0 are allowed.".into(),
        K::Extrusion => "Move with the E axis found. Extruding is not allowed.".into(),
        K::RelativeMode => "G91 (relative moves) is not allowed because the position could not be checked.".into(),
        K::CommandTooLong => "The command is longer than 95 characters and the firmware would cut it off. Shorten the prompt.".into(),
        K::HintSwallowed => "The prompt starts with a letter and a digit. The firmware reads that as a parameter. Put a word in front.".into(),
        K::NothingToDraw => "There is nothing to draw. Import an image or show a layer.".into(),
        K::NoModelCheck => "The model check M862.3 P \"COREONE\" is missing or was changed.".into(),
        K::HeatersNotOff => "Nozzle and bed must be set to 0 before homing (M104 S0 and M140 S0).".into(),
        K::NoAbsoluteMode => "G90 is missing before the first move.".into(),
        K::NoHoming => "A full G28 is missing before the first move.".into(),
        K::TimeoutNotDisabled => "M84 S0 is missing before waiting. The motors could switch off and the zero point would be lost.".into(),
        K::MotorsOff => "The motors are switched off too early. M84 may only follow after the cassette has been removed.".into(),
        K::PauseCount { expected, found } => format!("There are {found} prompts (M0) instead of {expected}. None may be missing or added. The default templates are complete."),
        K::PauseTooLow { z, min } => format!("During the cassette change the bed is at Z {} instead of at least Z {}.", number(*z, 1), number(*min, 1)),
        K::PauseWrongPlace => "A prompt does not come at the intended position.".into(),
        K::MoveAfterEnd => "No move may follow after the cassette has been removed.".into(),
        K::NozzleOutside { x, y } => format!("The nozzle would leave its area (X {}, Y {}). Move or shrink the object.", number(*x, 1), number(*y, 1)),
        K::PenOutside { x, y } => format!("The pen would leave the drawing area (X {}, Y {}). Move or shrink the object.", number(*x, 1), number(*y, 1)),
        K::ZRange { z } => format!("Z {} is above the printer's maximum Z.", number(*z, 1)),
        K::TooLow { z } => format!("Z {} is too low, the nozzle would come too close to the bed. Reduce the press or check contact Z and Z correction.", number(*z, 2)),
        K::TooMuchPress { press, limit } => format!("The pen would be pressed {} mm below the contact point. The limit is {} mm.", number(*press, 1), number(*limit, 1)),
        K::HighPress { press } => format!("The pen is pressed {} mm below the contact point. More than 3 mm strains the spring and paper.", number(*press, 1)),
        K::TravelPenDown => "Travel move with the pen down. Raise Z first, then move X/Y.".into(),
        K::DiagonalZ => "X/Y and Z move at the same time. Split this into two commands.".into(),
        K::UnknownPosition => "Move from an unknown position. After G28, set Z first, then X and Y together.".into(),
        K::BadFeed => "The speed is missing, 0 or above 350 mm/s.".into(),
        K::LinesDiffer => "The G-code does not draw exactly the planned lines. Check the templates for extra moves.".into(),
        K::LiftTooSmall => "The pen is lifted less than 0.5 mm and would drag. Increase the lift or clearance.".into(),
        K::ChangeTooLow { min } => format!("The bed must be lowered to at least Z {min:.0} for the change."),
        K::SpringTooShort { need } => format!("Touching needs at least {} mm of spring travel. Otherwise the pen presses into the bed if it does not trigger.", number(*need, 1)),
        K::BadSettings => "The dimensions in the printer profile give no valid drawing area.".into(),
        K::OffPaper => "Some strokes are off the paper.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zahlen() {
        assert_eq!(number(1234.5, 2), "1234.50");
        assert_eq!(number(-0.001, 2), "0.00");
        assert_eq!(number(-0.5, 1), "-0.5");
        assert_eq!(percent(0.0, 1.234), "X 0.00 %   Y +1.23 %");
        assert_eq!(parse_number(" 3,5 "), Some(3.5));
        assert_eq!(parse_number("-0.25"), Some(-0.25));
        assert_eq!(parse_number("abc"), None);
    }
}
