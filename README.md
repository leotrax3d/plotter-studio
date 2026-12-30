# Plotter-Studio

Wandelt Bilder und Vektorgrafiken in G-Code für einen zum Stiftplotter umgebauten Prusa Core One.

> In Arbeit. Es fehlen noch fertige Builds für Windows und Linux.

- **Import:** SVG, PNG, JPEG, WebP, BMP
- **Bild zu Linien:** Zeichnung (Umrisse und Striche entlang der Form), Konturen,
  Mittellinie, Schraffur, Wellen, Punkte, Flowfield
- **Zeichnen:** Freihand, Linie, Rechteck, Ellipse, Text mit Einlinien-Schrift
- **Linienglättung** gegen Treppen aus groben Bildern, abschaltbar
- **Geteilte Ansicht** mit bis zu drei Schritten nebeneinander
- **Export** als `.gcode` oder `.bgcode`
- **Mehrere Stifte** mit Pause zum Kassettenwechsel, Farbauszug nach Stiften
- **Wegoptimierung, Simulation** aus dem fertigen G-Code, Prüfung vor jedem Export

```
cargo run --release -p plotter-studio
```

## Vor jedem Start am Drucker

1. Kassette abnehmen. Der Drucker tastet beim Homing mit der Düse an.
2. Düse abkühlen lassen. Die Kassette verdeckt den Kühllüfter.
3. Crash-Erkennung ausschalten. Sie würde mit eingesetztem Stift neu homen.
4. Filamentsensor ausschalten. Er kann einen Filamentwechsel auslösen, der heizt.
5. Nach Stromausfall nicht fortsetzen: Kassette abnehmen und neu starten.

Alle Höhen und der Stiftversatz stammen aus dem CAD und müssen vor dem ersten
Zeichnen nachgemessen werden.

## Verwendete G-Code-Befehle

Geprüft im Quellcode der Prusa-Firmware-Buddy 9.2.0 (`cf37f49`).

| Befehl | Wirkung in der Firmware |
| --- | --- |
| `M862.3 P "COREONE"` | Modellprüfung, wird vor dem Druck ausgewertet |
| `M104 S0`, `M140 S0` | Heizungen aus |
| `G90` | absolute Koordinaten |
| `M84 S0` | Motor-Timeout aus. Der Wert gilt über den Druck hinaus |
| `G28` | Homing, nur ohne Kassette |
| `G0`, `G1` | Fahrten, nur X, Y, Z und F |
| `M400` | wartet auf das Ende der Bewegungen |
| `M117` | Text in der Statuszeile |
| `M0 Text` | zeigt den Text und wartet. Parkt, heizt und extrudiert nicht |
| `M84 S120`, `M84` | Timeout wieder auf Standard, Motoren aus |

`M601` wird nicht verwendet, weil es selbst das Bett absenkt, parkt und zurückfährt.

## Bekannte Grenzen

- Ziehen und Ablegen funktioniert unter Windows und X11. Unter Wayland liefert die
  Fensterbibliothek (winit 0.30) keine Ereignisse dafür. Dort den Dateidialog nutzen
  oder die Datei im Dateimanager kopieren und einfügen.

Lizenz: MIT. Die Schriften in `crates/core/fonts` sind die Hershey-Schriften von
Dr. A. V. Hershey, ihre Bedingungen stehen in den Dateien.
