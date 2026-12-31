# Plotter-Studio

Turns images and vector graphics into G-code for a Prusa Core One converted into a pen plotter.

![Photo as a line drawing](docs/linien.png)

- **Import:** SVG, PNG, JPEG, WebP, BMP by dialog, drag and drop or clipboard
- **Image to lines:** drawing, contours, centerline, hatching, waves, dots, flow field, spiral,
  halftone, relief, loops, mesh, tiles, letters, sketch, with presets and line smoothing
- **Effects:** tone range, added contours, rounded crop, frame, wobble, dashes
- **Portrait:** remove the background, bring out eyes and mouth, all on your own computer
- **Two methods in one image**, split by subject and background or with the brush
- **Brush:** hide parts of an image, draw them denser or assign them to a method
- **SVG fills** become hatching, covered fills and outlines are left out
- **Draw:** freehand, line, rectangle, ellipse, text with single-line fonts
- **Pen library:** width, speed, press and offset for every project
- **Several pens:** pause to change the cassette, color separation, registration marks, offset per pen
- **Guided plotting:** the printer shows every step on its display, numbered from start to finish
- **Preview** from the finished G-code, path optimization, safety check before every export
- **Test run** with the pen lifted, **resume** from any point
- **Export** as `.gcode` or `.bgcode` with a thumbnail

| Brush | Fills | Preview |
| --- | --- | --- |
| ![](docs/pinsel.png) | ![](docs/flaechen.png) | ![](docs/vorschau.png) |

## Install

- **Windows:** start `plotter-studio-windows-x86_64.exe`. No installation, no admin rights.
- **Linux:** make `plotter-studio-linux-x86_64.AppImage` executable and start it. Or unpack the
  archive and set it up for your own user with `./install.sh`.
- **Build it yourself:** `cargo build --release -p plotter-studio`

`.github/workflows/ci.yml` builds the programs on every push. A tag such as `v0.2.0` creates a
release with the notes from `packaging/release-notes.md`.

## Keys

| Key | Action |
| --- | --- |
| Ctrl+1 to Ctrl+5 | Image, Lines, Pens, Preview, Export |
| V B L R E T P | Select, Freehand, Line, Rectangle, Ellipse, Text, Brush |
| Space + drag | move the view |
| + − F | zoom in, zoom out, fit |
| Arrows, with Shift | move the selection by 1 mm, 10 mm |
| Ctrl+click, Shift+click | extend the selection |
| Ctrl+A, Ctrl+D, Del | select all, duplicate, delete |
| Ctrl+G, Ctrl+Shift+G | group, ungroup |
| Ctrl+Z, Ctrl+Shift+Z | undo, redo |
| K | play or pause the preview |
| Ctrl+N O S I E | new, open, save, import, save G-code |

## Before every start at the printer

1. Take out the cassette. The printer probes with the nozzle while homing.
2. Let the nozzle cool down. The cassette covers the cooling fan.
3. Turn crash detection off. It would home again with the pen inserted.
4. Turn the filament sensor off. It can trigger a filament change, which heats.
5. Do not resume after a power failure: take out the cassette and start again.

All heights and the pen offset come from CAD and must be measured before the first drawing.

## Steps on the printer display

Every step waits for **Resume**. A file with two pens in touch mode shows:

| Step | Text on the display |
| --- | --- |
| 1/7 | Take out the pen cassette. The nozzle must be cold! |
| | *The printer homes and lowers the bed.* |
| 2/7 | Tape down the paper, 210 x 148 mm. Front left corner at X20 Y16.5 |
| 3/7 | Remove the cap and insert the cassette with pen Red |
| | *The pen touches the paper. Keep your hands off.* |
| 4/7 | Is the pen tip 1 mm above the paper? If not, turn the printer off |
| | *The first pen draws.* |
| 5/7 | Swap the cassette. Out: Red. In: Black, cap off |
| 6/7 | Is the pen tip 1 mm above the paper? If not, turn the printer off |
| | *The second pen draws.* |
| 7/7 | Finished! Take out the pen cassette, then the paper |

A test run adds one step. Files made with “Save the rest …” ask you to leave the paper where it is.
The texts are in the printer profile under “Templates”. `{step}` inserts the number. The number and
order of the prompts must stay the same, otherwise the export is blocked.

## Pen height

In the assistant under “Height” or in the printer profile:

- **Manual**: after every insertion the printer moves to travel height and waits. Clamp the pen
  at the set distance above the paper, then resume.
- **Touch** (default, in every file after every insertion): the pen touches the paper itself, and
  travel moves run at the set distance above it. Requirements: the force of the cassette goes
  through the load cell, and the spring is preloaded (from about 70 g according to simulation). If
  the pen does not trigger, the printer keeps moving until the nozzle hits. Test with an old pen
  the first time and keep a hand on the power switch. After aborting during the touch, turn the
  printer off and on, otherwise the probing point stays shifted.
- **Fixed**: measured once with the stroke test, without an extra stop.

Drag the picture “Press depth” under “Pens” to set how deep each pen presses. A double click
returns to the printer's value. With touch, 2 mm is the maximum.

## G-code commands used

Checked in the source code of Prusa-Firmware-Buddy 9.2.0 (`cf37f49`).

| Command | Effect in the firmware |
| --- | --- |
| `M862.3 P "COREONE"` | model check, evaluated before the print |
| `M104 S0`, `M140 S0` | heaters off |
| `G90` | absolute coordinates |
| `M84 S0` | motor timeout off. The value stays in effect after the print |
| `G28` | homing, only without a cassette |
| `M851 X Y Z` | touch only: shifts the probing point, then immediately back to 0 |
| `G28 Z P` | touch only: probes Z with the pen. `P` skips the search for the steel sheet |
| `G0`, `G1` | moves, only X, Y, Z and F |
| `G4 P1000` | waits 1 s between two prompts, because an open dialog does not update its text |
| `M400` | waits for the moves to finish |
| `M117` | text in the status line |
| `M0 text` | shows the text and waits. Does not park, heat or extrude |
| `M84 S120`, `M84` | timeout back to default, motors off |

`M601` is not used because it lowers the bed, parks and returns by itself.

## Resuming after an abort

In the preview, click the last stroke that was drawn and choose “Save the rest …”. The new file
starts with homing again, so take out the cassette first. The paper must not have moved.

## Files from older versions

Projects and printer profiles made with the German version still open. Their default prompts are
replaced by the new ones, and your own lines in the templates are kept.

## Known limits

- Drag and drop works on Windows and X11. On Wayland the window library (winit 0.30) sends no
  events for it. Use the file dialog there, or copy the file in the file manager and paste it.

License: MIT. The fonts in `crates/core/fonts` are the Hershey fonts by Dr. A. V. Hershey; their
terms are in the files. The networks for the portrait tools are under MIT and Apache 2.0; sources
and licenses are in `crates/core/models`.
