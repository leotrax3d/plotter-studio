# Plotter-Studio

Wandelt Bilder und Vektorgrafiken in G-Code für einen zum Stiftplotter umgebauten Prusa Core One.

![Foto als Strichzeichnung](docs/linien.png)

- **Import:** SVG, PNG, JPEG, WebP, BMP über Dialog, Ablegen oder Zwischenablage
- **Bild zu Linien:** Zeichnung, Konturen, Mittellinie, Schraffur, Wellen, Punkte, Flowfield,
  Spirale, Raster, Relief, Schlaufen, Netz, Kacheln, Buchstaben, Skizze, mit Vorlagen und Linienglättung
- **Effekte:** Tonbereich, Konturen dazu, runder Zuschnitt, Rahmen, Zittern, gestrichelt
- **Porträt:** Hintergrund entfernen, Augen und Mund herausarbeiten, alles auf dem eigenen Rechner
- **Zwei Verfahren in einem Bild**, getrennt nach Motiv und Hintergrund oder mit dem Pinsel
- **Pinsel:** Bildteile ausblenden, dichter zeichnen oder einem Verfahren zuweisen
- **SVG-Flächen** schraffieren, verdeckte Flächen und Umrisse bleiben weg
- **Zeichnen:** Freihand, Linie, Rechteck, Ellipse, Text mit Einlinien-Schrift
- **Stiftbibliothek:** Breite, Tempo, Andruck und Versatz für alle Projekte
- **Mehrere Stifte:** Pause zum Kassettenwechsel, Farbauszug, Passermarken, Versatz je Stift
- **Vorschau** aus dem fertigen G-Code, Wegoptimierung, Prüfung vor jedem Export
- **Testlauf** mit angehobenem Stift, **Fortsetzen** ab einer beliebigen Stelle
- **Export** als `.gcode` oder `.bgcode` mit Vorschaubild

| Pinsel | Flächen | Vorschau |
| --- | --- | --- |
| ![](docs/pinsel.png) | ![](docs/flaechen.png) | ![](docs/vorschau.png) |

## Installieren

- **Windows:** `plotter-studio-windows-x86_64.exe` starten. Keine Installation, keine Adminrechte.
- **Linux:** Archiv entpacken und `plotter-studio` starten, oder mit `./install.sh` für den
  eigenen Benutzer einrichten.
- **Selbst bauen:** `cargo build --release -p plotter-studio`

Die Programme baut `.github/workflows/ci.yml` bei jedem Push. Ein Tag wie `v0.1.0` legt eine
Veröffentlichung an.

## Tasten

| Taste | Wirkung |
| --- | --- |
| Strg+1 bis Strg+5 | Bild, Linien, Stifte, Vorschau, Export |
| V B L R E T P | Auswählen, Freihand, Linie, Rechteck, Ellipse, Text, Pinsel |
| Leertaste + Ziehen | Ansicht verschieben |
| + − F | vergrößern, verkleinern, einpassen |
| Pfeile, mit Umschalt | Auswahl um 1 mm, 10 mm verschieben |
| Strg+Klick, Umschalt+Klick | Auswahl erweitern |
| Strg+A, Strg+D, Entf | alles auswählen, duplizieren, löschen |
| Strg+G, Strg+Umschalt+G | gruppieren, Gruppe lösen |
| Strg+Z, Strg+Umschalt+Z | rückgängig, wiederholen |
| K | Vorschau abspielen, anhalten |
| Strg+N O S I E | neu, öffnen, speichern, importieren, G-Code speichern |

## Vor jedem Start am Drucker

1. Kassette abnehmen. Der Drucker tastet beim Homing mit der Düse an.
2. Düse abkühlen lassen. Die Kassette verdeckt den Kühllüfter.
3. Crash-Erkennung ausschalten. Sie würde mit eingesetztem Stift neu homen.
4. Filamentsensor ausschalten. Er kann einen Filamentwechsel auslösen, der heizt.
5. Nach Stromausfall nicht fortsetzen: Kassette abnehmen und neu starten.

Alle Höhen und der Stiftversatz stammen aus dem CAD und müssen vor dem ersten
Zeichnen nachgemessen werden.

## Stifthöhe

Im Assistenten unter „Höhe“ oder im Druckerprofil:

- **Einstellen**: Nach jedem Einsetzen fährt der Drucker auf die Fahrhöhe und
  wartet. Den Stift im eingestellten Abstand über dem Papier festklemmen, dann weiter.
- **Antasten** (Standard, bei jeder Datei nach jedem Einsetzen): Der Stift tastet das Papier selbst an, gefahren wird im eingestellten Abstand
  darüber. Voraussetzungen: Die Kraft der Kassette läuft über
  die Loadcell, und die Feder ist vorgespannt (nach Simulation ab etwa 70 g). Löst der Stift
  nicht aus, fährt der Drucker weiter, bis die Düse aufsetzt. Beim ersten Mal
  mit altem Stift testen und die Hand am Netzschalter lassen. Nach einem Abbruch während des
  Antastens den Drucker aus- und einschalten, sonst bleibt der Tastpunkt verschoben.
- **Fest**: einmal mit dem Strichtest eingemessen, ohne zusätzlichen Halt.

Wie tief jeder Stift drückt, lässt sich unter „Stifte“ im Bild „Andrucktiefe“ ziehen.
Doppelklick setzt auf den Wert des Druckers zurück. Beim Antasten sind höchstens 2 mm möglich.

## Verwendete G-Code-Befehle

Geprüft im Quellcode der Prusa-Firmware-Buddy 9.2.0 (`cf37f49`).

| Befehl | Wirkung in der Firmware |
| --- | --- |
| `M862.3 P "COREONE"` | Modellprüfung, wird vor dem Druck ausgewertet |
| `M104 S0`, `M140 S0` | Heizungen aus |
| `G90` | absolute Koordinaten |
| `M84 S0` | Motor-Timeout aus. Der Wert gilt über den Druck hinaus |
| `G28` | Homing, nur ohne Kassette |
| `M851 X Y Z` | nur beim Antasten: verschiebt den Tastpunkt, danach sofort zurück auf 0 |
| `G28 Z P` | nur beim Antasten: tastet Z mit dem Stift an. `P` lässt die Suche nach dem Stahlblech aus |
| `G0`, `G1` | Fahrten, nur X, Y, Z und F |
| `M400` | wartet auf das Ende der Bewegungen |
| `M117` | Text in der Statuszeile |
| `M0 Text` | zeigt den Text und wartet. Parkt, heizt und extrudiert nicht |
| `M84 S120`, `M84` | Timeout wieder auf Standard, Motoren aus |

`M601` wird nicht verwendet, weil es selbst das Bett absenkt, parkt und zurückfährt.

## Fortsetzen nach einem Abbruch

In der Vorschau den letzten gezeichneten Strich anklicken und „Rest speichern …“ wählen. Die
neue Datei beginnt wieder mit dem Homing, also vorher die Kassette abnehmen. Das Blatt darf
sich nicht bewegt haben.

## Bekannte Grenzen

- Ziehen und Ablegen funktioniert unter Windows und X11. Unter Wayland liefert die
  Fensterbibliothek (winit 0.30) keine Ereignisse dafür. Dort den Dateidialog nutzen
  oder die Datei im Dateimanager kopieren und einfügen.

Lizenz: MIT. Die Schriften in `crates/core/fonts` sind die Hershey-Schriften von
Dr. A. V. Hershey, ihre Bedingungen stehen in den Dateien. Die Netze für die Porträt-Hilfe stehen unter MIT und
Apache 2.0, Quellen und Lizenzen liegen in `crates/core/models`.
