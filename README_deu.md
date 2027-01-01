<!-- =============================================================================
EH3D-COMMON
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_BANNER.svg" alt="EH3D-COMMON banner" width="100%">
</p>

# 🧱 EH3D-COMMON

<p align="center"><a href="README.md">🇺🇸 English</a> | <a href="README_spa.md">🇪🇸 Español</a> | <a href="README_fra.md">🇫🇷 Français</a> | <a href="README_ita.md">🇮🇹 Italiano</a> | 🇩🇪 <b>Deutsch</b> | <a href="README_zho.md">🇨🇳 中文</a> | <a href="README_jpn.md">🇯🇵 日本語</a> | <a href="README_por.md">🇵🇹 Português</a></p>

### Das gemeinsame Datenmodell der EH3D Fabrication Suite: Projektcontainer, Metadaten, Integritätsprüfungen und Maschinentelemetrie

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust-DEA584.svg" alt="Rust">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Version-0.5.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-functional-2EA043.svg" alt="Maturity">
</p>

---

**Ehrlichkeitscheck - was heute tatsächlich läuft:** eine Rust-Bibliothek mit dem Projektcontainer (`.eh3dproj`), den Metadaten eines Projekts, SHA-256-Integritätsprüfungen, den Typen der Maschinentelemetrie und den Farben der Suite, dazu die Firmware-Basis, die jeder ESP32-Knoten der Suite kopiert (95 Dateien und das Werkzeug, das die Kopien identisch hält). 1606 Tests laufen auf einem Computer. Die Bohr- und Fräsprogramme und die moderne Oberfläche lesen ihre Dateien und zeichnen ihre Aufträge mit den gemeinsamen Crates; nichts davon lief auf einer Maschine oder einer Platine.

---

> **Stand von Sicherheit und IT-Sicherheit:** Diese Bibliothek ist kein Sicherheitssystem (Safety), und mit ihr wurde keine Maschine gesteuert. Der Container erkennt ein versehentlich beschädigtes oder verändertes Paket, doch das Paket `.eh3dproj` ist weder signiert noch verschlüsselt: Es beweist nicht, wer ein Projekt geschrieben hat (das Projekt `.eh3d` von `eh3d-project` lässt sich signieren, seine Zweige lassen sich verschlüsseln). Ein Paket von einer anderen Person ist nicht vertrauenswürdige Eingabe, darum sind Eintragsnamen, Größen und Anzahlen begrenzt.

## 📋 Auf einen Blick

| | |
|---|---|
| Version | `0.5.7` |
| Reifegrad | Funktionsfähig |
| Tests | 1606 |
| Technologie-Stack | Rust (Bibliotheks-Crate) und C++17 (Firmware-Basis) |
| Auf echter Hardware | Nicht zutreffend: eine Datenbibliothek, nichts hier spricht mit einer Maschine; die Firmware-Basis lief noch nie auf einer Platine |

**Springe zu:** [Überblick](#-überblick) · [Architektur](#-architektur) · [Schnellstart](#-schnellstart) · [Tests](#-tests) · [Struktur](#-struktur-des-repositorys) · [Verwandte](#-verwandte-projekte)

## 🚦 Projektstatus

Jede Zeile ist ein Teil dieses Repositorys, und die Ampel sagt, wie weit er heute ist. Sie beruht auf dem, was das Repository zeigen kann (Tests, Builds, Läufe), nicht auf dem, was geplant ist.

🟢 Fertig und überprüft · 🟡 Funktioniert, mit bekannten Grenzen · 🟠 Teilweise fertig oder noch nicht überprüft · 🔴 Nicht gemacht oder funktioniert nicht

| Bereich | Stand | Was das hier bedeutet |
|---|---|---|
| Container | 🟡 | `.eh3dproj` ist ein Standard-ZIP mit einem SHA-256-Eintrag je Eintrag; es liest, schreibt und weist beschädigte, veränderte, nicht gelistete und unsichere Einträge ab. Bisher lesen und schreiben es nur die eigenen Tests. |
| Metadaten | 🟡 | Die Metadaten eines Projekts (Einheiten, Nullpunkt, Ebenen, Werkzeuge, Werkzeugwege, Passmarken) werden geprüft und tragen eine semantische Formatversion; eine Migration gibt es noch nicht, da 1.0.0 das erste Format ist. |
| Telemetrie und Theme | 🟡 | Achsen, Spindel, Maschinenzustände, die GRBL-Alarmcodes mit ihrer Schwere und die Farben der Suite mit Kontrastprüfung, alles getestet. |
| Tests | 🟡 | 1606 Tests bestehen (`cargo test --workspace`): 26 in den Modulen und 35 am Container des Hauptcrates sowie 1545 in den zweiunddreißig gemeinsamen Crates. |
| Sicherheit | 🟡 | Unsichere Namen, zu große oder zu viele Einträge und jeder veränderte Eintrag werden abgewiesen; das Paket ist weder signiert noch verschlüsselt und wurde nicht unabhängig geprüft. |
| Firmware-Basis | 🟠 | 95 Dateien, die `tools/sync_firmware_base.py` identisch hält: 50 von den ESP32-Knoten EH3D-NODE-BUNGARD und EH3D-NODE-BUNGARD-AUX geteilt (48 davon von beiden und 33 davon auch von EH3D-NODE-PNP-HEAD und EH3D-NODE-PNP-FEEDER; nur auf einem Rechner über die Host-Tests dieser beiden Knoten getestet) und 45 von den beiden Touch-Bildschirmen EH3D-NODE-BUNGARD-HMI und EH3D-NODE-HMI-GUI geteilt; nie auf einer Platine gelaufen. |
| Nutzung durch andere Programme | 🟡 | Die Crates des Workspace werden von Programmen der Suite benutzt (per Pfad, die Repositories liegen nebeneinander); die Tabelle unter der Einleitung sagt, von welchen. |
| Dokumentation | 🟡 | README in acht Sprachen, die Formatbeschreibung und der Leitfaden zur Firmware-Basis; die CI vergleicht sie mit Manifest und Änderungsprotokoll. |

## 🎯 Überblick

* Der **Projektcontainer**: Ein `.eh3dproj`-Paket ist ein Standard-ZIP-Archiv mit `project.json`, `integrity.json` und den Ordnern `layers/`, `toolpaths/` und `vision/`. Der Schreiber ist deterministisch (gleicher Inhalt ergibt gleiche Bytes) und schreibt über eine temporäre Datei.
* Die **Metadaten** eines Projekts: Name, Identität, Einheiten, Werkstücknullpunkt, Ebenen, Werkzeuge, Werkzeugwege und Passmarken, mit einer semantischen Formatversion (heute 1.0.0). Eine neuere Hauptversion wird abgewiesen, statt halb verstanden zu werden; eine ältere braucht eine registrierte Migration, und es gibt noch keine.
* Der **Integritätseintrag**: SHA-256 und Größe jedes Eintrags. Ein Paket, in dem ein Eintrag verändert wurde, fehlt oder nicht gelistet ist, öffnet sich nicht.
* Die **Grenzen**: Eintragsnamen, die den Paketordner verlassen könnten, werden abgewiesen, ebenso zu große oder zu viele Einträge.
* Die **Telemetrietypen**: Achsen, Spindel, aus Statuswörtern gelesene Maschinenzustände und die neun GRBL-Alarmcodes mit ihrer Schwere (Warnung oder kritisch; ein unbekannter Code gilt als kritisch).
* Der **Build-Text**: welcher Build eines Programms läuft (Repository, Version, Commit und Art) als kleiner JSON-Text im Binärprogramm, mit einem strengen Leser und den Codes `EH3D-BUILD-001` bis `EH3D-BUILD-008` ([docs/BUILD.md](docs/BUILD.md)).
* Das **Theme**: die Farben der Suite, mit einer WCAG-Kontrastprüfung, die die Tests für jede Text- und Zustandsfarbe ausführen.
* Die **Firmware-Basis der Knoten** (`firmware_base/`, mit `tools/sync_firmware_base.py`): der Teil der ESP32-Knoten-Firmware, den jeder EH3D-Knoten teilt - das Einstellungsdokument, das Netzwerk, der Server des Panels, Benutzer und Sitzungen, das Update mit Rückfall, das Protokoll, der Selbstschutz und die zugehörigen Tests - einmal geschrieben, mit dem Projektnamen als Platzhalter. Jeder Knoten behält seine eigene Kopie und baut für sich; das Werkzeug schreibt die Basis in jeden Knoten und meldet, wenn eine Kopie abgewichen ist.
* Die **gemeinsamen Crates** des Workspace: `eh3d-view` (der Auftrag auf dem Tisch, elf Themen, die Wörter der Oberfläche in acht Sprachen), `eh3d-archive` (Aufträge in ZIP-Archiven), `eh3d-bungard-formats` (die Dateien Excellon, HP-GL, Werkzeugtabellen und Konfiguration, die Gerber- und DXF-Umrisse), `eh3d-controller` (die Schnittstelle der Maschinensteuerungen, GRBL, Marlin und Klipper, deren größter Verfahrweg gelesen werden kann, und die simulierten Maschinen, an denen sie erprobt werden, mit einer Leitung, die die Nachrichten nach einem Startwert verfälscht), `eh3d-filedialog` (die Fenster Öffnen und Speichern) und `eh3d-fleet` (die Maschinen und Stationen des Servers) und `eh3d-serverclient` (der eine Client des Servers: Anmeldung und Erneuerung, die Fehler nach Code in acht Sprachen, Wiederholungen, der Zustand der Verbindung, eine Warteschlange für Anfragen, die warten, solange der Server fehlt, der Vertragsspeicher, der zurückgezogene Routen bemerkt, die Messwerte der Verbindung, Kopfzeilen und Byte-Bodys mit der Tag-Regel des Projektspeichers (`ETag`, `If-Match`, die Ablehnungen 428 und 412) und eine optionale mDNS-Suche, die standardmäßig aus ist; das Panel seiner Einstellungen, die Liste der Sitzungen und die Verbindungsanzeige liegen in `eh3d-view`), und `eh3d-dock` (der Rahmen der professionellen Fenster: Bereiche, die andocken, schweben, einklappen und sich sperren lassen, benannte Arbeitsbereiche, eine als Daten deklarierte Menüleiste und Tastenkürzel, in acht Sprachen; die Darstellung mit egui ist das Feature `gui`; Anleitung in [docs/DOCKING.md](docs/DOCKING.md)). Die drei Kits (`eh3d-i18n`, `eh3d-gui-kit` und `eh3d-cli-kit`: die acht Sprachen, das Gerüst eines Fensters und das Gerüst eines Befehls; Anleitung in [docs/KITS.md](docs/KITS.md)) enthalten, was mehrere Programme je für sich kopiert hatten. Die drei Kataloge (`eh3d-tools`, `eh3d-packages` und `eh3d-profiles`: die Schneidwerkzeuge, die Bauformen der Bauteile und die Profile der Hersteller; leer, bis der Besitzer eine Datei importiert; Anleitung in [docs/CATALOGS.md](docs/CATALOGS.md)) enthalten, was die Programme je in einer eigenen Tabelle führten. Damit legt ein Programm der PHOENIX-Familie seine Farbe auf die Akzente seines Fensters und speichert seine zuletzt benutzten Projekte im Benutzerordner. `eh3d-gpucanvas` ist eine 2D-Zeichenfläche auf der Grafikkarte (wgpu; nativ sowie WebGL2 oder WebGPU im Browser) für die Zeichnungen der Programme, mit Zeichnen ohne Fenster und Messung der Bildzeiten; Anleitung in [docs/GPUCANVAS.md](docs/GPUCANVAS.md). `eh3d-update-notice` meldet einem Programm, dass eine neue Version veröffentlicht ist: Es ist aus, bis die Person es einschaltet, prüft den signierten Datensatz der Veröffentlichung, lädt und installiert nichts und sendet nichts über die Person; Anleitung in [docs/UPDATE_NOTICE.md](docs/UPDATE_NOTICE.md).
* **Die Standardansichten der Maschine:** `eh3d_view::views` zeichnet den Tisch und das Maschinenvolumen von oben (ein echter Grundriss: X nach rechts, Y nach oben, die Höhe verschiebt keinen Punkt), von vorn (X nach rechts, Z nach oben), von der Seite (Y nach rechts, Z nach oben) und in der üblichen isometrischen Ansicht, alle mit demselben Maßstab auf beiden Bildschirmachsen, und passt jede davon mit einem Rand an eine Box der Maschine in einem Pixelbereich an. Die Projektion von `Iso` bleibt unverändert.
* **Die Höhe des Tisches und der Knoten am Bohrkopf:** `eh3d-levelling` hält die Höhenkarte des Maschinentisches (ein Raster gemessener Punkte, die Fläche dazwischen durch Interpolation, Neigung und Spanne, die Korrektur des Z eines Auftrags und eine Textform zum Aufbewahren der Karte), und `eh3d-aux` ist der Client von EH3D-NODE-BUNGARD-AUX (sein Status, seine Messung des Tisches, seine Kamera als MJPEG, die Anfragen mit dem Token und ein kleiner HTTP-Client).

## 🧩 Rolle in EH3D

EH3D-COMMON ist die Basis der Suite. Jedes Programm nimmt die Crates seines Workspace, die es braucht (Tabelle unten). Es gibt zwei Projektformate: das Paket `.eh3dproj` und das Projekt `.eh3d` mit einem Zweig je Programm (`eh3d-project`). Auch die Firmware-Basis der Knoten liegt hier, und die EH3D-Knoten tragen eine Kopie davon.

| Crate (`eh3d-`) | Benutzt von (`EH3D-`) |
|---|---|
| archive | BUNGARD-GUI, DRILLPRO |
| attachpanel | PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP |
| auxnode | BUNGARD-GUI |
| cli-kit | COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, LAB-BRIDGE, MANUFACTURING-PROFILE, PROJECT-PASSPORT, THERMAL-LAB, VALIDATION-LAB |
| container | DESIGN-HISTORY, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, SERVER, SUITE-LAUNCHER |
| controller | AUTOLEVEL, PHOENIX-CNC, SERVER |
| corpus | AUTOLEVEL, CORE-LIBS, GERBERVIEWER, ISOCAM, STENCILCAM |
| diagnostic | PHOENIX-PCB, SERVER |
| dock | PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP |
| filedialog | PHOENIX-CNC, PHOENIX-PCB |
| fleet | BUNGARD-GUI, DRILLPRO, SERVER |
| formats | BUNGARD-GUI, CORE-LIBS, DRILLPRO, ISOCAM, ROUTEPRO |
| gpucanvas | PHOENIX-PCB |
| gui-kit | AUTOLEVEL, CAM-DEBUGGER, GERBERVIEWER, ISOCAM, STENCILCAM |
| i18n | AUTOLEVEL, BUNGARD-GUI, CAM-DEBUGGER, COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, GERBERVIEWER, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PNP, PROJECT-PASSPORT, STENCILCAM, THERMAL-LAB, TOOL-MANAGER, VALIDATION-LAB |
| image | PHOENIX-LASER, VISION-STUDIO |
| inspect | BUNGARD-GUI, SERVER |
| levelling | AUTOLEVEL, BUNGARD-GUI, DRILLPRO, PHOENIX-CNC, ROUTEPRO |
| materials | BUNGARD-GUI, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, SERVER, THERMAL-LAB, TOOL-MANAGER |
| printers, printmaterials | PHOENIX-3DP |
| project | AUTOLEVEL, CAM-DEBUGGER, DESIGN-HISTORY, DRILLPRO, GERBERVIEWER, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, PROJECT-PASSPORT, ROUTEPRO, SERVER, STENCILCAM, SUITE-LAUNCHER |
| safepath | COMPONENT-INTELLIGENCE, DESIGN-EXPLORER, DESIGN-HISTORY, DESIGN-VERIFIER, MANUFACTURING-PROFILE, PROJECT-PASSPORT, THERMAL-LAB, VALIDATION-LAB |
| serverclient | AUTOLEVEL, BUNGARD-GUI, CAM-DEBUGGER, DRILLPRO, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, STENCILCAM, TOOL-MANAGER, VISION-STUDIO, WATCH |
| summary | DRILLPRO, PHOENIX-CNC, ROUTEPRO, SERVER |
| tools | TOOL-MANAGER |
| updatenotice | BUNGARD-GUI, ISOCAM, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PNP, STENCILCAM |
| view | BUNGARD-GUI, DRILLPRO, PHOENIX-3DP, PHOENIX-CAD, PHOENIX-CNC, PHOENIX-LASER, PHOENIX-PCB, PHOENIX-PNP, VISION-STUDIO |

## 🏛️ Architektur

<p align="center">
  <img src="images/architecture.svg" alt="Architektur von EH3D-COMMON: wer es nutzt, was es enthält und wovon es abhängt" width="100%">
</p>

Wie die Teile dieses Repositorys zusammenpassen: wer es nutzt, was es enthält und wovon es abhängt. Das Bild wird aus `docs/architecture.json` gezeichnet und gegen den Code geprüft.

## ✨ Funktionen

* **Deterministisches, atomares Schreiben:** Dasselbe Projekt ergibt immer dieselben Bytes, und die Datei wird über eine temporäre Datei geschrieben, sodass ein fehlgeschlagener Schreibvorgang kein halbes Paket hinterlässt.
* **Alles wird beim Lesen geprüft:** zuerst Namen, Anzahl und Größen, dann der Integritätseintrag gegen jeden Eintrag, dann die Metadaten; das erste Problem beendet das Lesen mit einem typisierten Fehler.
* **Ein Format, das jedes Werkzeug öffnet:** einfaches ZIP (nur Deflate) und einfaches JSON, ohne dieses Crate lesbar; `docs/FORMAT.md` ist der geschriebene Vertrag.
* **Leser bleiben kompatibel:** Dieselbe Hauptversion wird gelesen, wobei Unbekanntes ignoriert wird; eine neuere Hauptversion wird abgewiesen.
* **Alarmcodes gehen nicht verloren:** Ein Code, den dieses Crate nicht kennt, bleibt als `Unknown(n)` erhalten und gilt als kritisch.
* **Eine Firmware-Basis für alle Knoten:** dort ändern, wo der Bedarf entstand, `import`, per `sync` in die anderen schreiben, und das `check` der CI meldet, wenn eine Kopie abweicht.
* **Der Qualitätsanalysator und der LED-Ring des Kopfes:** `eh3d-inspect` beurteilt ein Bild der Kamera des Bohrkopfes (Bohrungen vorhanden, rund, in der richtigen Größe und an ihrem Platz; gefräste Kanäle so breit wie das Werkzeug, gleichmäßig und ohne Engstellen; ein Bild, das gut genug zum Beurteilen ist) mit einem Toleranzprofil und sagt in Ordnung, nicht in Ordnung oder nicht beurteilbar. Ab Werk gilt, was nicht beurteilt werden konnte, als nicht in Ordnung; `fail_on_unknown: false` im Profil meldet stattdessen „nicht beurteilbar“. `eh3d-aux` schaltet außerdem den LED-Ring um die Kamera ein und aus, zeigt in Farbe, wie eine Prüfung ausging, macht ein Bild und gibt das Profil an den Server.
* **Die Diagnose und der Container der neuen Formate:** `eh3d-diagnostic` ist der gemeinsame Befund jedes Lesers (ein stabiler Code, eine Schwere, eine Meldung, wo es geschah, eine JSON-Form und eine geschwärzte Form). `eh3d-container` enthält, was alle Projektcontainer teilen: die Parameter eines Formats, den Integritätsnachweis, kanonisches JSON, die strenge Namens- und ZIP-Richtlinie mit den Codes `EH3D-PKG-001` bis `EH3D-PKG-033`, einen begrenzten Streaming-Leser, einen deterministischen Streaming-Schreiber und das atomare Ersetzen des Ziels (unter Windows kurz wiederholt, wenn ein anderes Programm die Datei hält). Der `.eh3dproj`-1.0.0-Code dieses Crates bleibt unverändert. Der Ordner `crates/auxnode` ist das Paket `eh3d-aux`.
* **Der Projektcontainer mit Zweigen (`eh3d-project`):** eine Datei `.eh3d` mit einem Zweig je Programm (`pcb/`, `cad/`, `3dp/`, `laser/`, `cnc/`, ...), `common/` mit optionalen Metadaten, `docs/` für die Dokumentation in den acht Sprachen und `manufacturing/`, das ein `.eh3dproj`-1.0.0-Paket enthält und es Byte für Byte zurückgibt. Jedes Programm schreibt nur seinen eigenen Zweig, die Bytes der anderen ändern sich nie; ein Zweig, der aus einem anderen abgeleitet wurde, wird erkannt, wenn sich seine Quelle geändert hat; ein unbekannter Zweig bleibt unverändert. Die Codes `EH3D-PKG-015` bis `EH3D-PKG-033` gehören dazu. Zweige und das ganze Projekt lassen sich mit Ed25519 (`ed25519-dalek`) signieren: Die Schlüssel sind Dateien außerhalb des Projekts, sie werden weder ausgegeben noch darin gespeichert, und beim Öffnen wird für jede Signatur gemeldet, ob sie vorhanden und gültig, nicht vorhanden oder ungültig ist. Das Siegel hat seine Datensätze und Prüfungen; ein Zweig kann mit einem Passwort verschlüsselt werden (Argon2id und XChaCha20-Poly1305, keine neue Crate; Namen und Größen seiner Dateien bleiben sichtbar; siehe `docs/adr/0005-eh3d-branch-encryption.md`). Was jedes Programm mit seinem Zweig tut (speichern, öffnen, mit Bericht importieren, aus einem anderen Zweig übernehmen, Hinweise auf veraltete Daten), liegt gemeinsam im Modul `appbranch`. Das Format steht in `docs/FORMAT_EH3D.md`, und der Befehl `eh3d-project info|verify|extract-branch|keygen|protect-key|sign|sign-request|encrypt-branch|decrypt-branch` schaut in eine Datei. Die Programme, die etwas aus dem Auftrag machen (Betrachter, Schablonen, Isolationsfräsen, Bohren, Fräsen), lesen ihn und legen ihr Ergebnis mit dem Modul `manufacturing` ab, und die Fenster teilen sich, was sie vor dem Schreiben zeigen (`suiteview`, mit den Texten in den acht Sprachen in `suitetext`). Beim Speichern wird Unverändertes (Anhänge eingeschlossen) nicht erneut komprimiert, und jeder Eintrag der neuen Datei wird geprüft, bevor sie die alte ersetzt. Das Schreiben über ein Projekt, das ein anderes Programm seit dem Lesen gespeichert hat, wird abgelehnt (`EH3D-PKG-025`), eine Signatur wird nur mit Zustimmung ersetzt (`EH3D-PKG-026`), ein geheimer Schlüssel kann mit einem Passwort geschützt werden (Argon2id und XChaCha20-Poly1305), und gemerkt wird nur der Pfad des benutzten Schlüssels (`docs/adr/0004-eh3d-safe-writes-and-keys.md`).
* **Anhänge eines Projekts:** Jede Datei (Datenblätter, Handbücher, Office-Dokumente, Projekte und Zeichnungen, Video, Ton oder anderes) kann im `.eh3d` mitreisen, einmal gespeichert und mit den Bauteilen des Entwurfs verknüpft, die sie verwenden (Referenz, Wert oder Teilenummer), oder nur als Link mit Adresse und Hash. Programme, Skripte, Dokumente mit Makros, komprimierte Archive und Seiten, die Code ausführen können, werden als gefährlich markiert und nur entnommen, wenn ein Mensch zustimmt; nichts wird ausgeführt oder heruntergeladen. Bis 1 GB je Anhang (einstellbar), 4 GB für das Projekt. Befehle `eh3d-project attach`, `attachments`, `extract-attachment` und `detach`; das Format steht in `docs/FORMAT_EH3D.md` und `docs/adr/0003-eh3d-attachments.md`. Ein Programm zeigt sie mit dem Panel «Anhänge» weiter unten, sobald es dieses einbindet.
* **Der Bildleser:** `eh3d-image` liest PGM- und PNG-Dateien als Graustufen (Grau, Farbe, Palette oder transparent, 8 oder 16 Bit, Transparenz zählt als Weiß) mit Größengrenzen, damit eine feindliche Datei keine Gigabytes verlangen kann, skaliert ein Bild mit einem Kastenfilter und zeichnet Scheiben darauf. Die Lasergravur und die Passmarkensuche nutzen ihn statt je einer eigenen Kopie.
* **Die Prüfung vor dem Start eines Auftrags:** `eh3d-summary` verfolgt die genauen Schritte eines Plans auf dem Papier (das Schritt- und das Richtungsbit jeder Achse, die Endschalter, die verschlucken, was dahinter liegt), um zu wissen, wie weit jede Achse fährt und wie lange der Auftrag dauert, findet den Plan, der den Verfahrweg der Maschine verlässt, bevor sich ein Motor dreht, führt die Plausibilitätsprüfungen der Arbeit aus (eine falsche Einheit, eine Arbeit, die größer als der Tisch oder weit von ihrer Ecke entfernt ist, ein Maßstab ungleich 1) mit Schwellen aus der Abstimmung der Maschine und sagt das alles in den acht Sprachen. Das Bohrprogramm, das Fräsprogramm, die moderne Oberfläche und der Server zeigen dieselbe Zusammenfassung.
* **Die Datenbank der Leiterplattenmaterialien:** `eh3d-materials` enthält Laminate, Prepregs, Flex, Metallkerne und PTFE-Platten mit den Werten, die jeder Hersteller veröffentlicht (jeder Eintrag nennt sein Datenblatt, und ein Wert, den das Blatt nicht angibt, bleibt leer), prüft sie beim Laden (eindeutige Kennungen, glaubwürdige Dk, Df, Tg und Td), antwortet nach Kennung, Hersteller, Art und Mindest-Tg, -Dk und -Df, interpoliert Dk und Df zwischen den veröffentlichten Frequenzen und extrapoliert nie, liefert die kleine Sicht, die das Maschinenprogramm braucht, und ordnet die Referenzdokumente danach ein, wem sie dienen (einer CNC, die Platinen bohrt und fräst, oder dem Entwurfswerkzeug). Eine Glasübergangstemperatur, die ein Datenblatt nur als Schranke angibt („über 280 C“), wird getrennt von den gemessenen geführt. Dieselbe Crate hat eine zweite Familie für die Materialien, die eine CNC-Fräse oder ein Laser bearbeitet (55 Hölzer, Kunststoffe, Metalle, Platinenmaterial, Papier, Leder, Stoff, Gummi, Schaumstoff und Glas, mit ihren Namen in acht Sprachen): Sie sagt, was ein Laser mit jedem tun darf und warum nicht (PVC, ABS, Polycarbonat, Vinyl, Kohlefaser und Ähnliches werden mit der dahinterstehenden Gefahr abgelehnt), und liefert Startwerte für Fräse und Laser, die zwischen bekannten Punkten interpoliert, nie extrapoliert und nie als geprüft gekennzeichnet werden; die Anleitung ist [docs/MACHINING.md](docs/MACHINING.md). Seine Fehler haben die Codes `EH3D-MAT-001` bis `EH3D-MAT-015`.
* **Die Datenbank der 3D-Druckmaterialien:** `eh3d-printmaterials` enthält FDM-Filamente und Photopolymerharze (SLA, DLP, LCD, MSLA) mit den Werten, die jeder Hersteller veröffentlicht (jeder Eintrag nennt seine Quelle, sagt, dass er nicht an einer Maschine erprobt wurde, und enthält keinen Preis), prüft sie beim Laden, antwortet nach Material, Düse, Druckbett, Füllstoff und Drucker, gibt das Gewicht eines Meters, die Trocknung und die gehärtete Düse an, die ein Filament braucht, sowie die Belichtung eines Harzes für einen Drucker und eine Schichthöhe, zwischen bekannten Punkten interpoliert und nie extrapoliert, mit Warnungen in acht Sprachen. Die Startdaten von etwa 475 Filamenten stammen zum Teil aus einer offenen Datenbank unter der MIT-Lizenz (der Hinweis liegt im Crate). Die Fehler tragen die Codes `EH3D-PMAT-001` bis `EH3D-PMAT-009`; die Anleitung ist [docs/FILAMENTS.md](docs/FILAMENTS.md).
* **Der Katalog der 3D-Drucker:** `eh3d-printers` enthält für jedes Modell den Bauraum, die Düsen, ob es geschlossen ist, die höchsten Temperaturen, das Mehrfarbsystem, die Familie des Programms, das mit ihm sprechen würde, und die Dateien, die es annimmt, jede Angabe mit der öffentlichen Seite des Herstellers und keine an einer Maschine geprüft (bisher Bambu Lab A1, P1P und P1S, drei Modelle von Creality und zwei von Artillery; jede Seite nennt, welche Angaben auf ihr gelesen wurden und welche noch zu prüfen sind, dazu Höchstgeschwindigkeit, Höchstbeschleunigung und maximaler Durchfluss, wo der Hersteller sie angibt). Er nennt Filamente für den Anfang aus der Materialdatenbank, mit den Gründen gegen die, die die Maschine nicht drucken kann, und aus der Düse berechnete Prozesse, in acht Sprachen; die Anleitung ist [docs/PRINTERS.md](docs/PRINTERS.md).
* **Der Betrachter für Anhänge:** `eh3d-viewer` zeigt Datenblätter, Handbücher und andere Dateien eines Projekts innerhalb eines Programms: PDF-Seiten mit Zoom und Suche (PDFium ohne Skript-Engine, in festgelegter Version und mit festgelegtem SHA-256, nur aus dem Ordner des Programms geladen), Bilder, Text, Markdown sowie Text und Tabellen von Office-Dokumenten. Programme, Skripte, Dateien mit Makros und Archive zeigen eine Warnung und fragen nach, bevor etwas das Programm verlässt; ein Programm oder Skript wird nie gestartet. Die Oberfläche ist das Feature `gui`, die Texte liegen in acht Sprachen vor und die Programme zeigen ihn über das unten beschriebene Anhang-Panel; die Anleitung ist [docs/VIEWER.md](docs/VIEWER.md).
* **Eine einzige Dateiklassifizierung und das Panel «Anhänge»:** `eh3d-filekind` ist die einzige Stelle, die sagt, was eine angehängte Datei ist, ob sie gefährlich ist und welchen Namen sie auf einem Datenträger tragen darf; Programme, Skripte, Dateien mit Makros, komprimierte Archive, HTML, SVG **und der Suite unbekannte Typen** verlangen eine Bestätigung, bevor sie extrahiert oder geöffnet werden. `eh3d-attachpanel` ist das Panel, das ein PHOENIX-Programm mit wenigen Zeilen einbindet: die Liste des Projekts, eine Datei oder einen Link anhängen, mit einem Bauteil verknüpfen, extrahieren und entfernen mit vorheriger Nachfrage, daneben der Betrachter, in acht Sprachen; eine Einstellungsdatei mit dem Token des Servers kommt nicht in ein Projekt. Die Anleitung ist [docs/ATTACHMENTS_PANEL.md](docs/ATTACHMENTS_PANEL.md). Das Panel nimmt seine Grenzen aus der Einstellungsdatei des Programms (`attachments.max_mb`, `viewer.max_*_mb`), übernimmt darauf abgelegte Dateien und berechnet den SHA-256 einer großen Datei, ohne das Fenster anzuhalten.
* **Acht Sprachen:** die Wörter der gemeinsamen Oberfläche (`eh3d-view`) gibt es auf Englisch, Spanisch, Italienisch, Deutsch, Französisch, Portugiesisch (Portugal), Chinesisch und Japanisch. Der Code `pt-br` wird als Portugiesisch und `fr-ca` als Französisch gelesen; der Code jeder anderen Sprache ist unbekannt, und das Programm behält die Sprache, die es hatte.

## 🔒 Sicherheit und Schutz

Der Container liest Dateien, die andere Personen schicken können; jede Prüfung unten ist daher eine Abwehr gegen ein feindliches oder beschädigtes Paket, und jede hat einen Test.

| Bedrohung | Abwehr |
|---|---|
| Ein Name, der aus dem Paketordner herausklettert (`../x`, `/etc/x`, `C:\x`) | `check_entry_name` weist einen leeren, absoluten oder zu langen Namen (über 240 Bytes), einen Backslash, einen Doppelpunkt, ein Steuerzeichen und jeden leeren, `.`- oder `..`-Teil ab, beim Schreiben und erneut für jeden in einem ZIP gefundenen Namen |
| Eine Zip-Bombe oder ein Paket mit riesiger Eintragszahl | höchstens 10.000 Einträge, 256 MiB je Eintrag und 1 GiB insgesamt; das Lesen eines Eintrags stoppt ein Byte über seiner Grenze |
| Ein unterwegs veränderter Eintrag (aus Versehen oder absichtlich) | SHA-256 und Größe jedes Eintrags werden mit `integrity.json` verglichen; ein abweichender, fehlender oder nicht gelisteter Eintrag lehnt das ganze Paket ab |
| Zwei Einträge mit demselben Namen | beim Lesen als Duplikat abgewiesen, und ein beim Schreiben ersetzter Eintrag behält nur eine Kopie |
| Ein Paket eines neueren Programms | eine neuere Hauptversion des Formats wird abgewiesen, statt halb verstanden zu werden |
| Inkonsistente Metadaten (leerer Name, doppelte Werkzeug-ID, NaN, negativer Durchmesser, eine Ebene außerhalb von `layers/`) | `validate` läuft vor dem Schreiben und nach dem Lesen; ein ungültiges Projekt lässt sich nicht schreiben |
| Kein unsicherer Code | das Crate ist `#![forbid(unsafe_code)]` |

**Was nicht abgewehrt wird:** Das Paket `.eh3dproj` ist weder signiert noch verschlüsselt. Wer die Einträge neu schreiben kann, kann auch den Integritätseintrag neu schreiben; er erkennt also Schäden und Versehen, keinen Urheber. Die Bibliothek wurde nicht unabhängig geprüft. Melde eine Schwachstelle privat (siehe [SECURITY.md](SECURITY.md)).

## 🔌 Schnittstellen

| Schnittstelle | Was es ist | Wo |
|---|---|---|
| Rust-API | `Package` (`new`, `add_entry`, `entry`, `entry_names`, `integrity`, `write`, `write_to_path`, `to_bytes`, `read`, `read_from_path`), `ProjectMetadata` (`new`, `validate`, `to_json`, `read_metadata`), die Telemetrietypen und `theme`, `build` | `src/` |
| Dateiformat | `.eh3dproj`: ein ZIP mit `project.json`, `integrity.json` und den Datenordnern `layers/`, `toolpaths/` und `vision/` | [docs/FORMAT.md](docs/FORMAT.md) |
| Fehler | ein `Error`-Enum: `Io`, `Json`, `Zip`, `UnsupportedFormat`, `MissingEntry`, `Integrity`, `UnsafePath`, `DuplicateEntry`, `TooLarge`, `InvalidMetadata` | `src/error.rs` |
| Werkzeug der Firmware-Basis | `python tools/sync_firmware_base.py check`, `sync`, `import <Knoten>` und `status` | [docs/FIRMWARE_BASE.md](docs/FIRMWARE_BASE.md) |
| Kommandozeile | `eh3d-project`, Aufruf mit `cargo run -p eh3d-project -- --help` | [docs/FORMAT_EH3D.md](docs/FORMAT_EH3D.md) |

Dieses Repository enthält keinen Server; der Client für einen Server ist `crates/serverclient`. Sein Kommandozeilenprogramm `eh3d-project` öffnet keine Netzwerkverbindung. Dies sind seine Befehle für die Fertigungszweige und die Pakete für eine Fabrik (keiner wurde mit einer echten Fabrik erprobt; `--help` zeigt alle Befehle):

| Befehl | Was er tut |
|---|---|
| `new FILE --name NAME [--units UNITS]` | Legt ein `.eh3d`-Projekt an. Die Einheiten sind `millimetres`, wenn keine anderen angegeben werden. |
| `fabrication create FILE BRANCH DIR [--replace]` | Legt einen Fertigungszweig aus einem Ordner an, der wie der Zweig aufgebaut ist. `BRANCH` ist einer von `code`, `firmware`, `assembly`, `test`, `production`, `product`; `production` nimmt `lots/<lot>/...`. `--replace` ist nötig, um einen Zweig oder ein Los mit anderem Inhalt zu überschreiben. Verknüpfungen, private Schlüssel, `.env`-Dateien und Dateien mit einem Kennwort oder Token werden mit Dateiname und Grund abgelehnt; unter `src/` von `code` bleiben Versionsverwaltung, Build-Ausgaben und Abhängigkeitsordner weg und werden aufgeführt. In einer Datei mit Null-Bytes (einem Firmware-Abbild) zählt ein PEM-Schlüssel nur als vollständiger Block (Kopfzeile, Base64-Inhalt und `END`-Zeile); die Kopfzeilen, die eine TLS-Bibliothek als Text enthält, werden angenommen. |
| `fabrication list FILE [--json]` | Listet die Fertigungszweige des Projekts auf: Anzahl der Dateien, verschlüsselt oder nicht, Inventar und Lose. |
| `fabrication validate FILE` | Prüft das Projekt und diese Zweige und endet mit `VALIDATE=PASS` oder `VALIDATE=FAIL` (Exit-Code 2). In einen verschlüsselten Zweig wird nicht hineingesehen. |
| `profiles [NAME]` | Gibt die Exportprofile als JSON aus (`pcb-fab`, `assembly`, `ems`, `developer`, `return`), zum Bearbeiten und Zurückgeben mit `--profile-file`. |
| `export FILE OUT (--profile NAME \| --profile-file FILE)` | Schreibt eine neue Datei für eine Fabrik, einen Lieferanten oder einen Entwickler, signiert mit `--key KEYFILE`; die Quelle bleibt unverändert und keine Datei wird ersetzt. Ohne `--yes` wird nur aufgelistet, was hinausginge. `--include` und `--exclude` ändern die Zweige; `code`, `cad` und die `origin/`-Ordner gehen nur mit `--mark` hinaus, außer bei `developer`. `--revision` und `--created` werden in `common/release.json` vermerkt, und `--sign-branches` signiert die Zweige neu, die unterwegs ihre Signatur verloren haben. Abgelehnt werden eine Quelle, die die Prüfung nicht besteht, private Schlüssel, `.env`-Dateien und Dateien mit einem Kennwort oder Token (mit Dateiname und Grund), Firmware-Images ohne Inventar und personenbezogene Daten in `production`; vor Copyleft- und unbekannten Lizenzen wird gewarnt. |
| `sign-request REQUEST --key KEYFILE [--source FILE] [--out FILE] [--password-stdin] [--yes]` | Signiert auf dem Rechner des Eigentümers das Paket, das ein Server vorbereitet hat (die Antwort von `export/prepare`): Der geheime Schlüssel verlässt den Rechner nie. Signiert wird nur der Datensatz eines Pakets und nur mit dem Schlüssel, für den die Anfrage erstellt wurde. Ohne `--yes` wird nur gezeigt, was signiert würde (Code 3). Die Antwort für `export/sign` geht auf die Standardausgabe oder nach `--out`. Siehe [docs/SIGN_REQUEST.md](docs/SIGN_REQUEST.md). |
| `import-results FILE RESULTS [--pubkey KEY.pub]... [--accept-unsigned] [--replace] [--yes]` | Übernimmt die Lose eines `return`-Pakets desselben Projekts Byte für Byte in `production`. Ohne `--yes` werden nur Signaturen, Einheiten und Notizen gezeigt. Ergebnisse werden abgelehnt, wenn weder die Signatur der Datei noch die jedes Loses mit einem Schlüssel aus `--pubkey` gültig ist; `--accept-unsigned` übernimmt sie trotzdem und sagt das. Ein vorhandenes Los mit anderem Inhalt braucht `--replace`; Personennamen, E-Mail-Adressen und Telefonnummern werden abgelehnt. Die Signatur des Projekts wird entfernt, es ist also neu zu signieren. |

```text
eh3d-project new product.eh3d --name "My product"
eh3d-project fabrication create product.eh3d code code/
eh3d-project fabrication list product.eh3d
eh3d-project export product.eh3d factory.eh3d --profile ems
eh3d-project export product.eh3d factory.eh3d --profile ems --key owner.key --yes
eh3d-project import-results product.eh3d return.eh3d --pubkey factory.pub --yes
```

Exit-Codes: 0 erledigt, 1 Fehlschlag, 2 falscher Aufruf oder Prüfung nicht bestanden, 3 eine Zustimmung fehlt (`--yes`, `--replace`). Eine Signatur, die nicht stimmt, wird abgelehnt, eine Datei ohne Signatur oder mit einem nicht angegebenen Schlüssel aber angenommen: Die Signaturzeilen lesen. Eine Notiz ist Freitext, und keine Prüfung findet jeden Namen darin, also die Notizen lesen.

## ⚙️ Konfiguration

Die Bibliothek hat keine Konfigurationsdatei: Ihre Grenzen sind Konstanten im Code, hier aufgelistet, damit man weiß, was ein Paket enthalten darf. Die Formatversion ist Teil der Datei, keine Einstellung.

| Wert | Grenze | Wo |
|---|---|---|
| Einträge in einem Paket | 1 bis 10.000 | `MAX_ENTRIES` in `src/container.rs` |
| Größe eines Eintrags | bis 256 MiB (268.435.456 Bytes) | `MAX_ENTRY_BYTES` |
| Größe aller Einträge zusammen | bis 1 GiB | `MAX_TOTAL_BYTES` |
| Länge eines Eintragsnamens | 1 bis 240 Bytes | `check_entry_name` |
| Datenordner | nur `layers/`, `toolpaths/`, `vision/` | `DATA_FOLDERS` in `src/project.rs` |
| Formatversion | 1.0.0 (dieselbe Hauptversion wird gelesen, eine neuere abgewiesen) | `FORMAT_VERSION` |
| Werkzeugdurchmesser | endlich und größer als 0 | `ProjectMetadata::validate` |

Die Firmware-Basis hat ein eigenes Einstellungsdokument (`node_settings.hpp`, `config_common.hpp`); seine Werte gehören zum jeweiligen Knoten und stehen im README von EH3D-NODE-BUNGARD.

## 🚀 Schnellstart

Du brauchst eine stabile Rust-Toolchain (1.89 oder neuer).

```rust
use eh3d_common::{Package, ProjectMetadata};

fn main() -> eh3d_common::Result<()> {
    let mut package = Package::new(ProjectMetadata::new("Test board"));
    package.add_entry("layers/top.gbr", b"G04 test*".to_vec())?;
    package.write_to_path(std::path::Path::new("board.eh3dproj"))?;
    let again = Package::read_from_path(std::path::Path::new("board.eh3dproj"))?;   // prüft jeden Eintrag
    println!("{} data entries", again.entry_names().count());
    Ok(())
}
```

```bash
cargo build --release
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
python -I tools/ci_validate.py
python -I tools/sync_firmware_base.py check
```

## 🧪 Tests

Die Suite hat 1606 Tests (`cargo test --workspace`, in der CI unter Windows und Linux ausgeführt): 26 in den Modulen (die Metadaten und ihre Prüfung, die Alarmcodes und Maschinenzustände, die Farben und ihr WCAG-Kontrast, den Build-Text (das Layout, die Ablehnungen und die Codes)) und 35 am Container (14 davon halten das heutige Verhalten des Formats fest: Reihenfolge der Einträge, exaktes JSON, ZIP-Flags und das Urteil über 19 beschädigte Pakete; die übrigen decken Hin- und Rückweg über Speicher und Datei, gleiche Bytes bei gleichem Inhalt, der Integritätseintrag, ein geänderter Eintrag, eine geänderte Größe, ein nicht gelisteter Eintrag, ein fehlender Eintrag, bearbeitete Metadaten, eine Datei, die kein Paket ist, unsichere und feindliche Eintragsnamen, ein ersetzter Eintrag und ein ungültiges Projekt und ein Vergleich der Formatbeschreibung mit dem Code). Die CI führt außerdem `cargo fmt --check` und `cargo clippy` mit Warnungen als Fehlern, `python -I tools/ci_validate.py` (Manifest, Versionen, Änderungsprotokoll und die acht READMEs) und `tools/sync_firmware_base.py check` (die Kopien der Firmware-Basis) aus. Die Host-Tests der Firmware-Basis (`firmware_base/tests/`) laufen in EH3D-NODE-BUNGARD, nicht hier. Die einundzweiunddreißig gemeinsamen Crates fügen 1545 weitere hinzu: die Auftragsarchive (8), die Dateien der Bungard-Maschinen mit den HP-GL-Bögen, -Kreisen und der Skalierung und den Gerber- und DXF-Umrissen sowie der relative Modus und die Meldungen zu einem angenommenen Format oder einem nicht befolgten Befehl (99), die Maschinensteuerungen auf einer geskripteten Leitung (210) sowie die Szene, die Ansichten, die Themen und die Wörter der Oberfläche in acht Sprachen (88), die Fenster Öffnen und Speichern (7), die Maschinen und Stationen des Servers (8) und die Höhenkarte des Tisches (17) der Client des Knotens am Bohrkopf mit LED-Ring und Bild (10), der Leser für PGM- und PNG-Bilder (7), die Trockenfahrt und die Zusammenfassung vor einem Auftrag (23) und der Qualitätsanalysator (43): die Bohrungen, die gefrästen Kanäle, die Bildqualität, das Profil und das Urteil, sowie die gemeinsamen Bausteine der Containerformate: der Integritätsnachweis, der Inhalts-Hash, die Namensregel und das kanonische JSON, sowie den generischen Leser und Schreiber mit der strengen Richtlinie, die `EH3D-PKG`-Codes und das atomare Ersetzen (89), den `.eh3d`-Projektcontainer mit Zweigen: Datensätze, Verweise, Berechtigungen, Siegel, Signaturen, beschädigte Dateien, die Anhänge und die Befehlszeile (160), sowie der Client des Servers: Anmeldung und Erneuerung, die Ablehnungen nach Code mit ihrem Text in acht Sprachen, Wiederholungen mit wachsenden Pausen, der Zustand der Verbindung und ein Token, das nie ausgegeben wird (173) und der Docking-Rahmen: die Anordnung und ihre Reparaturen, die Geometrie des Ziehens, die Textform und die Arbeitsbereiche, die Tastenkürzel und die Menüs, die Vorschläge je Branche und das Zeichnen mit egui (136). Die gemeinsame Diagnose (6), die Datenbank der Materialien, für Platinen und Bearbeitung (104) und die der 3D-Druckmaterialien (38) sind in derselben Summe enthalten. Der Katalog der 3D-Drucker hat 26 weitere. Der Betrachter für Anhänge hat 64. Die einheitliche Dateiklassifizierung hat 18 und das Anhang-Panel 18. Das sichere Lesen von Dateien hat 49 und die Hilfe für die privaten Beispiele 14. Die drei Kits (die Sprachen, das Fenster und die Befehlszeile) haben 50: 6, 25 und 19. Die drei Kataloge haben 61: 21, 19 und 21. Die Zeichenfläche der Grafikkarte hat 6, ohne Fenster gezeichnet und zurückgelesen. Die optionalen Features fügen 65 weitere hinzu, die alle in der CI laufen: der mDNS-Auflöser des Clients (insgesamt 194 Tests des Clients) und das Zeichnen mit egui des Docking-Rahmens (insgesamt 170), des Betrachters (66) und der Anhangsleiste (22) sowie des Server-Panels (insgesamt 92 Tests des Ansichten-Crates); 4 Tests des Betrachters nutzen die echte PDF-Bibliothek. Die Zahlen wurden unter Windows gemessen; 4 weitere Tests sind als ignoriert markiert, und unter Linux läuft in den Modulen ein Test mehr.

## 🏗️ Build und Veröffentlichung

Die Version steht in `Cargo.toml` und in `eh3d.project.json`, und jede Version hat ihren Eintrag in [CHANGELOG.md](CHANGELOG.md). Releases werden auf GitHub veröffentlicht; die Bibliothek wird als Rust-Crate aus diesem Repository genutzt und liegt nicht auf crates.io.

## 📂 Struktur des Repositorys

<p align="center">
  <img src="images/repository-structure.svg" alt="Struktur des Repositorys EH3D-COMMON" width="100%">
</p>

<details>
<summary>Textversion des Baums</summary>

```text
EH3D-COMMON/
├── src/
│   ├── container.rs                             das Paket: Lesen, Schreiben, Integrität und Grenzen
│   ├── project.rs                               die Metadaten und ihre Prüfung
│   ├── telemetry.rs                             Achsen, Spindel, Zustände und Alarmcodes
│   ├── build.rs                                 welcher Build läuft: Repository, Version, Commit und Art als kleiner JSON-Text
│   └── theme.rs error.rs lib.rs                 die Farben mit Kontrast, die Fehler und die Crate-Wurzel
├── crates/                                      gemeinsame Crates: Ansicht, ZIP, Maschinendateien, Steuerungen, Kopf, Qualität, Bilder, Prüfung
├── firmware_base/
│   ├── core/                                    ohne Hardware: Einstellungen, Auth, Netzplan
│   ├── main/                                    ESP-IDF-Code: Netzwerk, Speicher, Panel-API
│   ├── tests/                                   die Host-Tests von allem oben
│   ├── tools/                                   packt das Panel; listet ignorierte sdkconfig-Zeilen
│   └── manifest.json                            welche Datei in welchen Knoten geht
├── tests/                                       das Paket: Hin- und Rückweg, geänderte, fehlende und nicht gelistete Einträge, unsichere Namen
├── examples/                                    so benutzt man den gemeinsamen Build-Text
├── docs/                                        das Format, die Firmware-Basis und die Daten der beiden Bilder
├── tools/                                       CI-Prüfung, README-Prüfung, Firmware-Basis-Sync und die Bildwerkzeuge
├── images/                                      Banner und die Bilder von Architektur und Repository-Struktur
├── .github/                                     CI- und Release-Workflows, Vorlagen für Issues und Pull Requests
├── eh3d.project.json                            Manifest: Version, Rolle, Reifegrad und Build-Befehl
├── Cargo.toml Cargo.lock                        das Rust-Paket und seine festgelegten Abhängigkeiten
├── rust-toolchain.toml                          die festgelegte Rust-Toolchain
├── test.sh test.bat                             die Prüfungen der Rust-CI, von Hand
├── CHANGELOG.md                                 was sich in jeder Version geändert hat
├── SECURITY.md SUPPORT.md                       Schwachstellen melden und Fragen stellen
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   Mitwirken, Verhaltenskodex und Lizenz
```

</details>

## 🗺️ Roadmap und bekannte Grenzen

**Bekannte Grenzen heute**

* Die Projektformate wurden nur auf einem Rechner erprobt, nie mit einer echten Maschine.
* Das Paket `.eh3dproj` ist weder signiert noch verschlüsselt, und die Bibliothek wurde nicht unabhängig geprüft.
* Es gibt keine Migration, weil 1.0.0 das erste Format ist.
* Die Firmware-Basis lief nie auf einer Platine.
* Die Bibliothek ist nicht auf crates.io veröffentlicht.

**Als Nächstes**

* Das erste Programm der Suite damit ein Projekt öffnen und speichern lassen (zuerst EH3D-CORE-LIBS).
* Prüfen, dass die Kopien der Firmware-Basis in allen Knoten identisch bleiben.
* Entscheiden, ob Pakete eine optionale Signatur brauchen.

## 🌍 Sprachen

README und Texte gibt es auf Englisch, Spanisch, Französisch, Italienisch, Deutsch, Chinesisch, Japanisch und europäischem Portugiesisch.

## 🔗 Verwandte Projekte

* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS): die Parser (Excellon, Gerber, G-Code), die Raster-, Geometrie- und CAM-Bibliotheken und die Gerber- und Excellon-Schreiber
* [EH3D-NODE-BUNGARD](https://github.com/JuanenRac/EH3D-NODE-BUNGARD): der erste Knoten, der eine Kopie der Firmware-Basis hält
* [EH3D-SERVER](https://github.com/JuanenRac/EH3D-SERVER): das Zentrum der Familie; es nutzt die Crates für Zusammenfassung, Inspektion und Diagnose dieses Repositorys, den Projektcontainer noch nicht
* [EH3D-PHOENIX-PCB](https://github.com/JuanenRac/EH3D-PHOENIX-PCB): das Entwurfswerkzeug der Familie, mit seinen Geschwistern [EH3D-VALIDATION-LAB](https://github.com/JuanenRac/EH3D-VALIDATION-LAB) und [EH3D-PHOENIX-CAD](https://github.com/JuanenRac/EH3D-PHOENIX-CAD); es baut sein eigenes Projektformat auf `eh3d-container` auf und meldet jeden Fehler mit `eh3d-diagnostic`
* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS): das Dokumentationszentrum der Suite und ihre Karte der Projekte
* [HYDRA-UMC](https://github.com/JuanenRac/HYDRA-UMC): die Robotik-Plattform, deren Maschinen die Suite künftig ansteuern soll

## 📚 Dokumentation

* [Projektformat](docs/FORMAT.md): die Einträge, die Metadaten, der Integritätseintrag und die Regeln für Leser.
* [Die Firmware-Basis](docs/FIRMWARE_BASE.md): was geteilt wird, wie es identisch gehalten wird und wie man einen Knoten hinzufügt.
* [Änderungsprotokoll](CHANGELOG.md)
* [Die Crates verwenden](docs/CONSUMING.md): die Nachbarordner, die Zeile mit Pfad und Version, die Features und die Tags, gegen die die CI baut.
* [Fehler der Dateileser](docs/FORMAT_ERRORS.md): die stabilen Codes mit Zeile und Spalte der Leser für Bohrdatei, Plot und Zeichnung.
* [Der Client des Servers](docs/SERVER_CLIENT.md): Anmeldung und Erneuerung, die Fehler nach Code in acht Sprachen, Wiederholungen, der Zustand der Verbindung, die Schlüssel und wie jedes Programm umsteigt.
* [Das Paket eines Servers signieren](docs/SIGN_REQUEST.md): `eh3d-project sign-request` signiert auf dem Rechner des Eigentümers, was EH3D-SERVER signiert haben will; die Schritte für ein Programm mit Fenster.
* [Der Build-Text](docs/BUILD.md): der kleine JSON-Text, den ein Programm trägt, um zu sagen, welcher Build es ist, wie man ihn einbettet und seine Codes.
* [Die Maschinensteuerungen](docs/CONTROLLERS.md): was angesteuert wird (GRBL, Marlin, Klipper über HTTP), die simulierten Maschinen und die Leitung mit Fehlern, um sie ohne angeschlossene Hardware zu erproben, die Nummern der Fehler und wie jede eine Maschine anhält, die verstummt.

## 🤝 Mitwirken und Community

* Führe vor einem Pull Request `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `python -I tools/ci_validate.py` und `python -I tools/sync_firmware_base.py check` aus: alles muss bestehen. Siehe [CONTRIBUTING.md](CONTRIBUTING.md) und den [Verhaltenskodex](CODE_OF_CONDUCT.md).
* Das README gibt es in acht Sprachen: Eine Textänderung wird in allen acht Dateien gemacht, und die beiden Bilder werden aus `docs/architecture.json` und `docs/structure.json` mit `tools/make_architecture.py` und `tools/make_structure.py` gezeichnet.
* Eine Änderung an der Firmware-Basis wird in einem Knoten gemacht, mit `tools/sync_firmware_base.py import` übernommen und in die anderen synchronisiert; bearbeite nie eine Kopie von Hand.
* Melde eine Schwachstelle privat: [SECURITY.md](SECURITY.md). Fragen, Ideen und Meldungen: electrohobby3d@gmail.com ([SUPPORT.md](SUPPORT.md)).

## 👤 AUTOR

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 LIZENZ

Software: GPL-3.0-or-later. Siehe [LICENSE](LICENSE). Die Hardware-Entwürfe der Suite verwenden die CERN OHL-S.
