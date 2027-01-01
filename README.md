<!-- =============================================================================
EH3D-COMMON
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_BANNER.svg" alt="EH3D-COMMON banner" width="100%">
</p>

# 🧱 EH3D-COMMON

<p align="center">🇺🇸 <b>English</b> | <a href="README_spa.md">🇪🇸 Español</a> | <a href="README_fra.md">🇫🇷 Français</a> | <a href="README_ita.md">🇮🇹 Italiano</a> | <a href="README_deu.md">🇩🇪 Deutsch</a> | <a href="README_zho.md">🇨🇳 中文</a> | <a href="README_jpn.md">🇯🇵 日本語</a> | <a href="README_por.md">🇵🇹 Português</a></p>

### The shared data model of the EH3D Fabrication Suite: project container, metadata, integrity checks and machine telemetry

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust-DEA584.svg" alt="Rust">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Version-0.5.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-functional-2EA043.svg" alt="Maturity">
</p>

---

**Honesty check - what actually runs today:** a Rust library with the project container (`.eh3dproj`), the metadata of a project, SHA-256 integrity checks, the machine telemetry types and the colours of the suite, plus the firmware base that every ESP32 node of the suite copies (95 files and the tool that keeps the copies identical). 1598 tests run on a computer. The drilling and routing programs and the modern interface read their files and draw their jobs with the shared crates; nothing here has run on a machine or on a board.

---

> **Safety and security status:** this library is not a safety system and no machine has been controlled with it. The container detects a package that was damaged or altered by accident, but the `.eh3dproj` package is not signed or encrypted: it does not prove who wrote a project (the `.eh3d` project of `eh3d-project` can be signed, and its branches encrypted). A package from another person is untrusted input, which is why the entry names, sizes and counts are limited.

## 📋 At a glance

| | |
|---|---|
| Version | `0.5.7` |
| Maturity | Functional |
| Tests | 1598 |
| Stack | Rust (library crate) and C++17 (firmware base) |
| On real hardware | Not applicable: a data library, nothing here talks to a machine; the firmware base has never run on a board |

**Jump to:** [Overview](#-overview) · [Architecture](#-architecture) · [Quick start](#-quick-start) · [Testing](#-testing) · [Structure](#-repository-structure) · [Related](#-related-projects)

## 🚦 Project status

Each line is one part of this repository and the light says how far it is today. It is written from what the repository can show (tests, builds, runs), not from what is planned.

🟢 Done and verified · 🟡 Works, with known limits · 🟠 Partly done or not verified yet · 🔴 Not done or not working

| Area | State | What it means here |
|---|---|---|
| Container | 🟡 | `.eh3dproj` is a standard ZIP with a SHA-256 record of every entry; it reads, writes, and refuses damaged, altered, unlisted and unsafe entries. Only its own tests read and write it so far. |
| Metadata | 🟡 | The metadata of a project (units, zero, layers, tools, toolpaths, fiducials) is validated and carries a semantic format version; there is no migration yet because 1.0.0 is the first format. |
| Telemetry and theme | 🟡 | Axes, spindle, machine states, the GRBL alarm codes with their severity and the colours of the suite with a contrast check, all tested. |
| Tests | 🟡 | 1598 tests pass (`cargo test --workspace`): 26 in the modules and 35 on the container of the main crate, and 1537 in the thirty-two shared crates. |
| Security | 🟡 | Unsafe names, oversized or too many entries and any altered entry are refused; the package is not signed or encrypted and has had no independent review. |
| Firmware base | 🟠 | 95 files kept identical by `tools/sync_firmware_base.py`: 50 shared by the ESP32 nodes EH3D-NODE-BUNGARD and EH3D-NODE-BUNGARD-AUX (48 of them by both, and 33 of them also by EH3D-NODE-PNP-HEAD and EH3D-NODE-PNP-FEEDER; tested only on a computer, through the host tests of those two nodes) and 45 shared by the two touch screens EH3D-NODE-BUNGARD-HMI and EH3D-NODE-HMI-GUI; never run on a board. |
| Use by other programs | 🟡 | The crates of the workspace are used by programs of the suite (by path, so the repositories sit side by side); the table under the introduction says which. |
| Documentation | 🟡 | README in eight languages, the format description and the firmware-base guide; the CI compares them with the manifest and the changelog. |

## 🎯 Overview

* The **project container**: a `.eh3dproj` package is a standard ZIP archive with `project.json`, `integrity.json` and the folders `layers/`, `toolpaths/` and `vision/`. The writer is deterministic (the same content gives the same bytes) and writes through a temporary file.
* The **metadata** of a project: name, identity, units, zero of the workpiece, layers, tools, toolpaths and fiducials, with a semantic format version (today 1.0.0). A newer major version is refused instead of being half understood; an older one needs a registered migration, and none exists yet.
* The **integrity record**: the SHA-256 and the size of every entry. A package whose entry changed, is missing or is not listed does not open.
* The **limits**: entry names that could leave the package folder are refused, and so are oversized or too many entries.
* The **telemetry types**: axes, spindle, machine states read from status words, and the nine GRBL alarm codes with their severity (warning or critical; an unknown code counts as critical).
* The **build text**: which build of a program runs (repository, version, commit and kind) as a small JSON text that the binary carries, with a strict reader and the codes `EH3D-BUILD-001` to `EH3D-BUILD-008` ([docs/BUILD.md](docs/BUILD.md)).
* The **theme**: the colours of the suite, with a WCAG contrast check that the tests run on every text and state colour.
* The **firmware base of the nodes** (`firmware_base/`, with `tools/sync_firmware_base.py`): the part of the ESP32 node firmware that every EH3D node shares - the settings document, the network, the panel's server, users and sessions, the update with rollback, the log, the self-protection and the tests that go with them - written once with the name of the project as placeholders. Each node keeps its own copy and builds on its own; the tool writes the base into every node and says when a copy has drifted.
* The **shared crates** of the workspace: `eh3d-view` (the job on the table, eleven themes, the words of the interface in eight languages), `eh3d-archive` (jobs in ZIP archives), `eh3d-bungard-formats` (the Excellon, HP-GL, tool-table and configuration files, the Gerber and DXF outlines), `eh3d-controller` (the interface of the machine controllers, GRBL, Marlin and Klipper, whose longest travel can be read, and the simulated machines they are tried on, with a cable that spoils the messages by a seed), `eh3d-filedialog` (the Open and Save windows) and `eh3d-fleet` (the machines and stations of the server) and `eh3d-serverclient` (the one client of the server: login and renewal, the errors by code in eight languages, retries, the state of the link, a queue for the requests that wait while the server is away, the cache of the contract that notices withdrawn routes, the metrics of the link, header lines and bodies of bytes with the tag rule of the project store (`ETag`, `If-Match`, the 428 and 412 refusals) and an optional mDNS search that is off by default; the panel of its settings, the list of sessions and the link badge are in `eh3d-view`), and `eh3d-dock` (the frame of the professional windows: panels that dock, float, fold and lock, named workspaces, a menu bar declared as data and shortcuts, in eight languages; the drawing with egui is the feature `gui`; guide in [docs/DOCKING.md](docs/DOCKING.md)). The three kits (`eh3d-i18n`, `eh3d-gui-kit` and `eh3d-cli-kit`: the eight languages, the scaffold of a window and the scaffold of a command; guide in [docs/KITS.md](docs/KITS.md)) hold what several programs each copied. The three catalogs (`eh3d-tools`, `eh3d-packages` and `eh3d-profiles`: the cutting tools, the packages of the parts and the profiles of the manufacturers; empty until the owner imports a file; guide in [docs/CATALOGS.md](docs/CATALOGS.md)) hold what the programs each kept in a table of their own. With them a program of the PHOENIX family puts its colour on the accents of its window and keeps its recent projects in the folder of the user. `eh3d-gpucanvas` is a 2D canvas on the graphics card (wgpu; native, and WebGL2 or WebGPU in a browser) for the drawings of the programs, with rendering off screen and the measure of frame times; guide in [docs/GPUCANVAS.md](docs/GPUCANVAS.md). `eh3d-update-notice` tells a program that a new version is published: it is off until the person turns it on, checks the signed record of the release, downloads and installs nothing and sends nothing about the person; guide in [docs/UPDATE_NOTICE.md](docs/UPDATE_NOTICE.md).
* **The standard views of the machine:** `eh3d_view::views` draws the table and the machine volume from above (a true plan: X to the right, Y up, the height does not move a point), from the front (X to the right, Z up), from the side (Y to the right, Z up) and in the usual isometric view, all with the same scale on both screen axes, and fits any of them to a box of the machine in an area of pixels with a margin. The projection of `Iso` is unchanged.
* **The height of the table and the node of the drill head:** `eh3d-levelling` keeps the height map of a machine table (a grid of measured points, the surface between them by interpolation, the tilt and the spread, the correction of the Z of a job and a text form to keep the map), and `eh3d-aux` is the client of EH3D-NODE-BUNGARD-AUX (its status, its measure of the table, its camera as MJPEG, the requests with the token and a small HTTP client).

## 🧩 Role in EH3D

EH3D-COMMON is the base of the suite. The programs take the crates of its workspace that they need (table below). It has two project formats: the `.eh3dproj` package, and the `.eh3d` project with one branch for each program (`eh3d-project`). The firmware base of the nodes also lives here, and the EH3D nodes carry a copy of it.

| Crate (`eh3d-`) | Used by (`EH3D-`) |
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

## 🏛️ Architecture

<p align="center">
  <img src="images/architecture.svg" alt="EH3D-COMMON architecture: who uses it, what it holds and what it depends on" width="100%">
</p>

How the parts of this repository fit together: who uses it, what it holds and what it depends on. The picture is drawn from `docs/architecture.json` and checked against the code.

## ✨ Features

* **Deterministic, atomic writing:** the same project always gives the same bytes, and the file is written through a temporary file, so a failed write leaves no half package.
* **Everything checked on read:** names, count and sizes first, then the integrity record against every entry, then the metadata; the first problem stops the read with a typed error.
* **A format any tool can open:** plain ZIP (deflate only) and plain JSON, readable without this crate; `docs/FORMAT.md` is the written contract.
* **Readers stay compatible:** the same major version is read ignoring what it does not know; a newer major version is refused.
* **Alarm codes that never get lost:** a code this crate does not know is kept as `Unknown(n)` and treated as critical.
* **One firmware base for all nodes:** edit it where the need appeared, `import` it, `sync` it into the others, and `check` in the CI says when a copy drifted.
* **The quality analyser and the ring of LEDs of the head:** `eh3d-inspect` judges a picture of the camera of the drill head (holes that are there, round, the right size and in place; milled channels as wide as the tool, even and without pinches; a picture good enough to judge) with a profile of tolerances, and says ok, not ok or cannot judge. From the factory what could not be judged counts as not ok; `fail_on_unknown: false` in the profile says "cannot judge" instead. `eh3d-aux` also turns the ring of LEDs around the camera on and off, shows how a check went in colour, takes a picture and gives the profile to the server.
* **The diagnostic and the container of new formats:** `eh3d-diagnostic` is the common finding of every reader (a stable code, a severity, a message, where it happened, a JSON form and a redacted form). `eh3d-container` holds what every project container shares: the parameters of a format, the integrity record, canonical JSON, the strict name and ZIP policy with the codes `EH3D-PKG-001` to `EH3D-PKG-033`, a bounded streaming reader, a deterministic streaming writer and the atomic replacement of the target (retried for a moment where another program holds the file on Windows). The `.eh3dproj` 1.0.0 code of this crate is unchanged. The folder `crates/auxnode` is the package `eh3d-aux`.
* **The project container with branches (`eh3d-project`):** one file, `.eh3d`, with a branch for each program (`pcb/`, `cad/`, `3dp/`, `laser/`, `cnc/`, ...), `common/` with optional metadata, `docs/` for documentation in the eight languages and `manufacturing/`, which holds a `.eh3dproj` 1.0.0 package and gives it back byte for byte. Each program writes only its own branch and the bytes of the others never change; a branch that was derived from another is noticed when its source changed; an unknown branch is kept as it is. The codes `EH3D-PKG-015` to `EH3D-PKG-033` are its own. Branches and the whole project can be signed with Ed25519 (`ed25519-dalek`): the keys are files outside the project, never printed and never stored in it, and opening says for each signature whether it is signed and valid, unsigned or invalid. The seal has its records and checks; one branch can be encrypted with a password (Argon2id and XChaCha20-Poly1305, no new crate; the names and sizes of its files stay visible; see `docs/adr/0005-eh3d-branch-encryption.md`). What every program does with its branch (save, open, import with a report, take from another branch, out-of-date notices) is shared in the module `appbranch`. The format is in `docs/FORMAT_EH3D.md`, and the command `eh3d-project info|verify|extract-branch|keygen|protect-key|sign|sign-request|encrypt-branch|decrypt-branch` looks into a file. The programs that make something from the job (viewer, stencils, isolation, drilling, routing) read it and keep their result with the module `manufacturing`, and the windows share what they show before a write (`suiteview`, with its words in the eight languages in `suitetext`). A save does not compress again what did not change (attachments included), and checks every entry of the new file before it replaces the old one. A write over a project that another program saved since it was read is refused (`EH3D-PKG-025`), a signature is replaced only when a person agrees (`EH3D-PKG-026`), a secret key can be kept under a password (Argon2id and XChaCha20-Poly1305) and only the path of the key used is remembered (`docs/adr/0004-eh3d-safe-writes-and-keys.md`).
* **Attachments of a project:** any file (data sheets, manuals, office documents, projects and drawings, video, sound or anything else) can travel inside the `.eh3d`, stored once and linked to the parts of the design that use it (designator, value or part number), or only as a link with its address and hash. Programs, scripts, documents with macros, compressed archives and pages that can run code are marked dangerous and taken out only when a person agrees; nothing is run or downloaded. Up to 1 GB for each attachment (configurable), 4 GB for the project. Commands `eh3d-project attach`, `attachments`, `extract-attachment` and `detach`; the format is in `docs/FORMAT_EH3D.md` and `docs/adr/0003-eh3d-attachments.md`. A program shows them with the panel «Attachments» below, once it mounts it.
* **The picture reader:** `eh3d-image` reads PGM and PNG files into grey levels (grey, colour, palette or transparent, 8 or 16 bits, transparency counting as white) with limits on the size so that a hostile file cannot ask for gigabytes, scales a picture with a box filter and draws discs on it. The laser engraving and the fiducial finder use it instead of a copy each.
* **The check before a job starts:** `eh3d-summary` follows the exact steps of a plan on paper (the step bit and the direction bit of each axis, the switches that swallow what goes behind them) to know how far each axis goes and how long the job takes, finds the plan that leaves the course of the machine before a motor turns, runs the sanity checks of the work (a wrong unit, a work bigger than the table or far from its corner, a scale that is not 1) with thresholds that come from the tuning of the machine, and says all of it in the eight languages. The drilling program, the routing program, the modern interface and the server show the same summary.
* **The database of board materials:** `eh3d-materials` holds laminates, prepregs, flex, metal cores and PTFE boards with the values each maker publishes (every record names its datasheet, and a value the sheet does not give stays empty), checks them when it loads them (unique identifiers, believable Dk, Df, Tg and Td), answers by identifier, maker, kind and minimum Tg, Dk and Df, interpolates Dk and Df between the published frequencies without ever extrapolating, gives the small view that the machine program needs, and classifies the reference documents by what they serve (a CNC that drills and mills boards, or the design tool). A glass transition that a sheet gives only as a bound ("above 280 C") is kept apart from the measured ones. The same crate has a second family for the materials that a CNC router or a laser works (55 woods, plastics, metals, board stock, paper, leather, fabric, rubber, foam and glass, with their names in eight languages): it says what a laser may do with each one and why not (PVC, ABS, polycarbonate, vinyl, carbon fibre and the like are refused with the hazard behind it), and gives starting points for a router and a laser that are interpolated between known points, never extrapolated and never marked as verified; the guide is [docs/MACHINING.md](docs/MACHINING.md). Its errors have the codes `EH3D-MAT-001` to `EH3D-MAT-015`.
* **The database of 3D printing materials:** `eh3d-printmaterials` holds FDM filaments and photopolymer resins (SLA, DLP, LCD, MSLA) with the values each maker publishes (every record names its source, says it was not tried on a machine and carries no price), checks them when it loads them, answers by material, nozzle, bed, filler and printer, gives the weight of a metre, the drying and the hardened nozzle that a filament needs, and the exposure of a resin for a printer and a layer height, interpolated between known points and never extrapolated, with its warnings in eight languages. Its seed of about 475 filaments comes in part from an open database under the MIT licence (the notice is in the crate). Its errors have the codes `EH3D-PMAT-001` to `EH3D-PMAT-009`; the guide is [docs/FILAMENTS.md](docs/FILAMENTS.md).
* **The catalog of 3D printers:** `eh3d-printers` holds, for each model, the build volume, the nozzles, whether it is closed, the highest temperatures, the multicolour system, the family of the program that would talk to it and the files it takes, each claim with the public page of the maker that says it and none tried on a machine (so far the Bambu Lab A1, P1P and P1S, three Creality and two Artillery models; each page says which figures were read on it and which are still to be checked, and the highest speed, acceleration and flow where the maker states them). It gives starting filaments from the database of materials, with the reasons against the ones the machine cannot print, and processes computed from the nozzle, in eight languages; the guide is [docs/PRINTERS.md](docs/PRINTERS.md).
* **The viewer of attachments:** `eh3d-viewer` shows the datasheets, manuals and other files of a project inside a program: PDF pages with zoom and search (PDFium without a script engine, at a pinned version and SHA-256, loaded only from the folder of the program), pictures, text, Markdown and the text and tables of office documents. Programs, scripts, files with macros and archives show a warning and ask before anything leaves the program; a program or a script is never launched. The panel is the feature `gui`, the words are in eight languages and the programs show it through the panel of attachments below; the guide is [docs/VIEWER.md](docs/VIEWER.md).
* **One classification of files and the panel «Attachments»:** `eh3d-filekind` is the only place that says what an attached file is, whether it is dangerous and what name it may have on a disk; programs, scripts, files with macros, compressed archives, HTML, SVG **and kinds the suite does not know** ask for confirmation before they are extracted or opened. `eh3d-attachpanel` is the panel that a PHOENIX program mounts with a few lines: the list of the project, attach a file or a link, link to a component, extract and remove with a question first, and the viewer beside it, in eight languages; a settings file that holds the token of the server is not put into a project. The guide is [docs/ATTACHMENTS_PANEL.md](docs/ATTACHMENTS_PANEL.md). The panel takes its limits from the settings file of the program (`attachments.max_mb`, `viewer.max_*_mb`), takes files that are dropped on it and takes the SHA-256 of a large file without stopping the window.
* **Eight languages:** the words of the shared interface (`eh3d-view`) exist in English, Spanish, Italian, German, French, Portuguese (of Portugal), Chinese and Japanese. The code `pt-br` is read as Portuguese and `fr-ca` as French; the code of any other language is not known, and the program keeps the language it had.

## 🔒 Security & Safety

The container reads files that other people may send, so every check below is a defense against a hostile or damaged package, and each one has a test.

| Threat | Defense |
|---|---|
| A name that climbs out of the package folder (`../x`, `/etc/x`, `C:\x`) | `check_entry_name` refuses an empty, absolute or over-long name (more than 240 bytes), a backslash, a colon, a control character, and any empty, `.` or `..` part, when writing and again for every name found in a ZIP |
| A zip bomb or a package with a huge number of entries | at most 10,000 entries, 256 MiB per entry and 1 GiB in total; the read of an entry stops one byte over its limit |
| An entry changed on the way (by accident or on purpose) | the SHA-256 and the size of every entry are compared with `integrity.json`; a different, missing or unlisted entry refuses the whole package |
| Two entries with the same name | refused as a duplicate on reading, and a replaced entry on writing keeps one copy |
| A package from a newer program | a newer major format version is refused instead of being half understood |
| Inconsistent metadata (empty name, repeated tool id, NaN, negative diameter, a layer outside `layers/`) | `validate` runs before writing and after reading; an invalid project cannot be written |
| No unsafe code | the crate is `#![forbid(unsafe_code)]` |

**What is not defended:** the `.eh3dproj` package is not signed or encrypted. Whoever can rewrite the entries can also rewrite the integrity record, so it detects damage and accident, not an author. The library has had no independent review. Report a vulnerability privately (see [SECURITY.md](SECURITY.md)).

## 🔌 Interfaces

| Interface | What it is | Where |
|---|---|---|
| Rust API | `Package` (`new`, `add_entry`, `entry`, `entry_names`, `integrity`, `write`, `write_to_path`, `to_bytes`, `read`, `read_from_path`), `ProjectMetadata` (`new`, `validate`, `to_json`, `read_metadata`), the telemetry types and `theme`, `build` | `src/` |
| File format | `.eh3dproj`: a ZIP with `project.json`, `integrity.json` and the data folders `layers/`, `toolpaths/` and `vision/` | [docs/FORMAT.md](docs/FORMAT.md) |
| Errors | one `Error` enum: `Io`, `Json`, `Zip`, `UnsupportedFormat`, `MissingEntry`, `Integrity`, `UnsafePath`, `DuplicateEntry`, `TooLarge`, `InvalidMetadata` | `src/error.rs` |
| Firmware base tool | `python tools/sync_firmware_base.py check`, `sync`, `import <node>` and `status` | [docs/FIRMWARE_BASE.md](docs/FIRMWARE_BASE.md) |
| Command line | `eh3d-project`, run with `cargo run -p eh3d-project -- --help` | [docs/FORMAT_EH3D.md](docs/FORMAT_EH3D.md) |

This repository has no server; the client of one is `crates/serverclient`. Its command-line program, `eh3d-project`, opens no network connection. These are its commands for the branches of manufacture and the packages of a factory (none was tried with a real factory; `--help` prints all the commands):

| Command | What it does |
|---|---|
| `new FILE --name NAME [--units UNITS]` | Creates a `.eh3d` project. The units are `millimetres` unless another is given. |
| `fabrication create FILE BRANCH DIR [--replace]` | Creates a branch of manufacture from a folder laid out as the branch. `BRANCH` is one of `code`, `firmware`, `assembly`, `test`, `production`, `product`; `production` takes `lots/<lot>/...`. `--replace` is needed to write over a branch, or over a lot that has other content. Links, private keys, `.env` files and files that hold a password or a token are refused, with the name of the file and the reason; under `src/` of `code`, version control, build outputs and dependency folders are left out and listed. In a file with zero bytes (a firmware image) a PEM key counts only as a whole block (header, base64 body and `END` line), so the headers a TLS library carries as text are accepted. |
| `fabrication list FILE [--json]` | Lists the branches of manufacture that the project has: number of files, encrypted or not, inventory and lots. |
| `fabrication validate FILE` | Checks the project and those branches and ends with `VALIDATE=PASS` or `VALIDATE=FAIL` (exit code 2). An encrypted branch is not looked into. |
| `profiles [NAME]` | Prints the export profiles as JSON (`pcb-fab`, `assembly`, `ems`, `developer`, `return`), to edit and hand back with `--profile-file`. |
| `export FILE OUT (--profile NAME \| --profile-file FILE)` | Writes a new file for a factory, a supplier or a developer, signed with `--key KEYFILE`; the source is not changed and no file is replaced. Without `--yes` it only lists what would leave. `--include` and `--exclude` change the branches; `code`, `cad` and the `origin/` folders leave only with `--mark`, except in `developer`. `--revision` and `--created` are recorded in `common/release.json`, and `--sign-branches` signs again the branches that lost their signature on the way. It refuses a source that does not verify, private keys, `.env` files and files that hold a password or a token (naming the file and the reason), firmware images without their inventory and personal data in `production`, and it warns about copyleft and unknown licences. |
| `sign-request REQUEST --key KEYFILE [--source FILE] [--out FILE] [--password-stdin] [--yes]` | Signs, on the computer of the owner, the package that a server prepared (the answer of `export/prepare`): the secret key never leaves the computer. Only the record of a package is signed, and only with the key the request was made for. Without `--yes` it only shows what would be signed (code 3). The answer for `export/sign` goes to the standard output or to `--out`. See [docs/SIGN_REQUEST.md](docs/SIGN_REQUEST.md). |
| `import-results FILE RESULTS [--pubkey KEY.pub]... [--accept-unsigned] [--replace] [--yes]` | Brings the lots of a `return` package of the same project into `production`, byte for byte. Without `--yes` it only shows the signatures, the units and the notes. Results are refused unless the signature of the file, or that of every lot, verifies against a key of `--pubkey`; `--accept-unsigned` imports them anyway and says so. A lot held with other content needs `--replace`; names of persons, e-mail addresses and telephone numbers are refused. The signature of the project is removed, so sign it again. |

```text
eh3d-project new product.eh3d --name "My product"
eh3d-project fabrication create product.eh3d code code/
eh3d-project fabrication list product.eh3d
eh3d-project export product.eh3d factory.eh3d --profile ems
eh3d-project export product.eh3d factory.eh3d --profile ems --key owner.key --yes
eh3d-project import-results product.eh3d return.eh3d --pubkey factory.pub --yes
```

Exit codes: 0 done, 1 failure, 2 wrong use or verification not passed, 3 an agreement is missing (`--yes`, `--replace`). A signature that does not verify is refused, but a file without a signature, or signed with a key that was not given, is accepted: read the signature lines. A note is free text and no check can find every name in it, so read the notes.

## ⚙️ Configuration

The library has no configuration file: its limits are constants of the code, listed here so that a reader knows what a package may contain. The format version is part of the file, not a setting.

| Value | Limit | Where |
|---|---|---|
| Entries in a package | 1 to 10,000 | `MAX_ENTRIES` in `src/container.rs` |
| Size of one entry | up to 256 MiB (268,435,456 bytes) | `MAX_ENTRY_BYTES` |
| Size of all entries together | up to 1 GiB | `MAX_TOTAL_BYTES` |
| Length of an entry name | 1 to 240 bytes | `check_entry_name` |
| Data folders | `layers/`, `toolpaths/`, `vision/` only | `DATA_FOLDERS` in `src/project.rs` |
| Format version | 1.0.0 (same major is read, newer major refused) | `FORMAT_VERSION` |
| Tool diameter | finite and greater than 0 | `ProjectMetadata::validate` |

The firmware base has its own settings document (`node_settings.hpp`, `config_common.hpp`); its values belong to each node and are described in the README of EH3D-NODE-BUNGARD.

## 🚀 Quick start

You need a stable Rust toolchain (1.89 or newer).

```rust
use eh3d_common::{Package, ProjectMetadata};

fn main() -> eh3d_common::Result<()> {
    let mut package = Package::new(ProjectMetadata::new("Test board"));
    package.add_entry("layers/top.gbr", b"G04 test*".to_vec())?;
    package.write_to_path(std::path::Path::new("board.eh3dproj"))?;
    let again = Package::read_from_path(std::path::Path::new("board.eh3dproj"))?;   // checks every entry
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

## 🧪 Testing

The suite has 1598 tests (`cargo test --workspace`, run on Windows and Linux in the CI): 26 inside the modules (the metadata and its validation, the alarm codes and machine states, the colours and their WCAG contrast, the build text (the layout, the refusals and the codes)) and 35 on the container (14 of them record how the format behaves today: entry order, exact JSON, ZIP flags and the verdict on 19 damaged packages; the others cover round trips through memory and through a file, the same bytes for the same content, the integrity record, a changed entry, a changed size, an unlisted entry, a missing entry, edited metadata, a file that is not a package, unsafe and hostile entry names, a replaced entry and an invalid project, and a comparison of the description of the format with the code). The CI also runs `cargo fmt --check` and `cargo clippy` with warnings as errors, `python -I tools/ci_validate.py` (manifest, versions, changelog and the eight READMEs) and `tools/sync_firmware_base.py check` (the copies of the firmware base). The host tests of the firmware base (`firmware_base/tests/`) run inside EH3D-NODE-BUNGARD, not here. The thirty-two shared crates add 1537 more: the job archives (8), the files of the Bungard machines, with the HP-GL arcs, circles and scaling and the Gerber and DXF outlines, and the relative mode and the notices of a supposed or unfollowed command (99), the machine controllers on a scripted line (202) and the scene, the views, the themes and the words of the interface in eight languages (88), the Open and Save windows (7), the machines and stations of the server (8) and the height map of the table (17) the client of the node of the drill head, with the ring of LEDs and the picture (10), the reader of PGM and PNG pictures (7), the dry run and the summary before a job (23) and the quality analyser (43): the holes, the milled channels, the quality of the picture, the profile and the verdict, and the shared pieces of the container formats: the integrity record, the content hash, the name rule and canonical JSON, and the generic reader and writer with the strict policy, the `EH3D-PKG` codes and the atomic replacement (89), the `.eh3d` project container with branches: records, references, permissions, seal, signatures, damaged files, the attachments and the command line (160), and the client of the server: login and renewal, the refusals by code with their text in eight languages, retries with growing pauses, the state of the link and a token that is never printed (173), and the docking frame: the layout and its repairs, the geometry of dragging, the text form and the workspaces, the shortcuts and the menus, the proposals for each sector and the drawing with egui (136). The common diagnostic (6), the database of materials, board and machining (104) and the database of printing materials (38) are counted in the same total. The catalog of 3D printers has 26 more. The viewer of attachments has 64. The one classification of files has 18 and the panel of attachments 18. The safe reading of files has 49 and the helper of the private samples 14. The three kits (the languages, the window and the command line) have 50: 6, 25 and 19. The three catalogs have 61: 21, 19 and 21. The canvas of the graphics card has 6, drawn off screen and read back. The optional features add 65 more, each run in the CI: the mDNS resolver of the client (194 tests of the client in all), and the egui drawing of the docking frame (170 in all), of the viewer (66) and of the attachment panel (22) and of the server panel (92 tests of the views crate in all); 4 tests of the viewer use the real PDF library. The figures are those measured on Windows; 4 tests more are marked as ignored and Linux runs one test more in the modules.

## 🏗️ Build & Release

The version lives in `Cargo.toml` and in `eh3d.project.json`, and each version has its entry in [CHANGELOG.md](CHANGELOG.md). Releases are published on GitHub; the library is consumed as a Rust crate from this repository, and it is not on crates.io.

## 📂 Repository Structure

<p align="center">
  <img src="images/repository-structure.svg" alt="Repository structure of EH3D-COMMON" width="100%">
</p>

<details>
<summary>Text version of the tree</summary>

```text
EH3D-COMMON/
├── src/
│   ├── container.rs                             the package: reading, writing, integrity and limits
│   ├── project.rs                               the metadata and its validation
│   ├── telemetry.rs                             axes, spindle, states and alarm codes
│   ├── build.rs                                 which build runs: repository, version, commit and kind, as a small JSON text
│   └── theme.rs error.rs lib.rs                 the colours with contrast, the errors and the crate root
├── crates/                                      shared crates: view, ZIP, machine files, controllers, head, quality, images, summary
├── firmware_base/
│   ├── core/                                    no hardware: settings, auth, network plan
│   ├── main/                                    ESP-IDF code: network, store, panel API
│   ├── tests/                                   the host tests of all of the above
│   ├── tools/                                   pack the panel; list ignored sdkconfig lines
│   └── manifest.json                            which file goes to which node
├── tests/                                       the package: round trips, changed, missing and unlisted entries, unsafe names
├── examples/                                    how to use the shared build text
├── docs/                                        the format, the firmware base and the data of the two pictures
├── tools/                                       CI check, README check, firmware-base sync and the picture tools
├── images/                                      banner and the Architecture and Repository Structure pictures
├── .github/                                     CI and release workflows, issue and pull-request templates
├── eh3d.project.json                            manifest: version, role, maturity and build command
├── Cargo.toml Cargo.lock                        the Rust package and its locked dependencies
├── rust-toolchain.toml                          the pinned Rust toolchain
├── test.sh test.bat                             the checks of the Rust CI, run by hand
├── CHANGELOG.md                                 what changed in each version
├── SECURITY.md SUPPORT.md                       how to report a vulnerability and where to ask
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   how to contribute, the code of conduct and the licence
```

</details>

## 🗺️ Roadmap & Known limits

**Known limits today**

* The project formats have only been exercised on a computer, never with a real machine.
* The `.eh3dproj` package is not signed or encrypted, and the library has had no independent review.
* There is no migration, because 1.0.0 is the first format.
* The firmware base has never run on a board.
* The library is not published on crates.io.

**Next**

* Make the first program of the suite open and save a project with it (EH3D-CORE-LIBS first).
* Check that the copies of the firmware base in all the nodes stay identical.
* Decide whether packages need an optional signature.

## 🌍 Languages

README and texts exist in English, Spanish, French, Italian, German, Chinese, Japanese and European Portuguese.

## 🔗 Related Projects

* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS): the parsers (Excellon, Gerber, G-code), the raster, geometry and CAM libraries and the Gerber and Excellon writers
* [EH3D-NODE-BUNGARD](https://github.com/JuanenRac/EH3D-NODE-BUNGARD): the first node that keeps a copy of the firmware base
* [EH3D-SERVER](https://github.com/JuanenRac/EH3D-SERVER): the center of the family; it uses the summary, inspection and diagnostic crates of this repository, not the project container yet
* [EH3D-PHOENIX-PCB](https://github.com/JuanenRac/EH3D-PHOENIX-PCB): the design tool of the family, with its siblings [EH3D-VALIDATION-LAB](https://github.com/JuanenRac/EH3D-VALIDATION-LAB) and [EH3D-PHOENIX-CAD](https://github.com/JuanenRac/EH3D-PHOENIX-CAD); it builds its own project format on `eh3d-container` and reports every failure with `eh3d-diagnostic`
* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS): the documentation hub of the suite and its map of the projects
* [HYDRA-UMC](https://github.com/JuanenRac/HYDRA-UMC): the robotics platform whose machines the suite is meant to drive in the future

## 📚 Documentation

* [Project format](docs/FORMAT.md): the entries, the metadata, the integrity record and the rules for readers.
* [The firmware base](docs/FIRMWARE_BASE.md): what is shared, how it is kept identical and how to add a node.
* [Changelog](CHANGELOG.md)
* [Using the crates](docs/CONSUMING.md): the sibling folders, the path and version line, the features and the tags the CI builds against.
* [Errors of the file readers](docs/FORMAT_ERRORS.md): the stable codes, with the line and the column, of the drill file, the plot and the drawing readers.
* [The client of the server](docs/SERVER_CLIENT.md): login and renewal, the errors by code in eight languages, retries, the state of the link, the keys and how each program moves to it.
* [Signing a package of a server](docs/SIGN_REQUEST.md): `eh3d-project sign-request` signs on the computer of the owner what EH3D-SERVER asks to sign; the order of a program with a window.
* [The build text](docs/BUILD.md): the small JSON text a program carries to say which build it is, how to embed it and its codes.
* [The machine controllers](docs/CONTROLLERS.md): what is driven (GRBL, Marlin, Klipper over HTTP), the simulated machines and the cable with faults to try them with nothing connected, the numbers of the errors and how each one stops a machine that goes silent.

## 🤝 Contributing & Community

* Before a pull request run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `python -I tools/ci_validate.py` and `python -I tools/sync_firmware_base.py check`: all must pass. See [CONTRIBUTING.md](CONTRIBUTING.md) and the [code of conduct](CODE_OF_CONDUCT.md).
* The README exists in eight languages: a change to the text is made in all eight files, and the two pictures are drawn from `docs/architecture.json` and `docs/structure.json` by `tools/make_architecture.py` and `tools/make_structure.py`.
* A change to the firmware base is made in a node, imported with `tools/sync_firmware_base.py import`, and synced into the others; never edit one copy by hand.
* Report a vulnerability privately: [SECURITY.md](SECURITY.md). Questions, ideas and reports: electrohobby3d@gmail.com ([SUPPORT.md](SUPPORT.md)).

## 👤 AUTHOR

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 LICENSE

Software: GPL-3.0-or-later. See [LICENSE](LICENSE). Hardware designs of the suite use CERN OHL-S.
