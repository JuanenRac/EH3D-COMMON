# The firmware base of the nodes

The EH3D nodes are ESP32-S3 devices (today EH3D-NODE-BUNGARD and EH3D-NODE-BUNGARD-AUX; later ones for other machines) and they all need the same things around what they control: a settings document in flash that a web panel edits, the network (Ethernet or Wi-Fi, a set-up access point), users and sessions, an update from the panel with rollback, a log, and protection against running out of memory. That part is the **firmware base**. It lives here once, in `firmware_base/`, and each node project keeps its own copy in its own tree, so each node builds on its own and nothing is shared at build time.

## What is shared

About a hundred and eighteen files, listed in `firmware_base/manifest.json`:

- **`core/`** (no hardware, tested on a computer): the settings every node has (`node_settings.hpp`, `config_common.hpp`), users, roles, sessions and the throttle on wrong passwords (`auth.hpp`), the network plan (`netplan.hpp`, `net_text.hpp`, `node_id.hpp`), the pins of the ESP32-S3 boards (`board_s3.hpp`), the JSON reader and writer (`json.hpp`), Improv Wi-Fi over serial (`improv.hpp`), the schedule of retries, the guard of tasks and memory, with the heartbeats of the tasks and the subsystems a new image must have started (`node_guard.hpp`, `task_health.hpp`, `memory_budget.hpp`), the board mark an image carries and the check of an image before it is installed: an image for the other board, or with no mark at all, is refused (`board_mark.hpp`; `node_guard.cpp` keeps the mark in the image), the panel's access policy (`web_policy.hpp`, `admin_sources.hpp`), the clock (`civil_time.hpp`), version numbers (`semver.hpp`) and the loading of what is stored (`stored_load.hpp`).
- **`main/`** (ESP-IDF): the Ethernet board (`board_ethernet.*`), the network (`network.*`), the settings store, users and the setup code in flash (`node_store.*`), the shared part of the panel's API (`api_shared.*`), the certificate of the HTTPS panel (`tls_cert.*`), the clock (`clock_sync.*`), entropy, the log buffer, the external-RAM allocator, the task report, Improv over USB and the guard that restarts a node in trouble.
- **`tools/`**: `pack_panel.py` (packs the web panel, in the eight languages of the project, into the firmware) and `check_sdkconfig.py` (lists every line of `sdkconfig.defaults` that the build did not take).
- **`tests/`**: the host tests of all of the above.

## What stays in the node

Everything that says what the node controls: the `machine` section of its settings, its link and hardware code, the routes of its panel that are about the machine, its panel pages, its `sdkconfig` profile, its docs. A file that says something else in one project than in the others is not shared.

## The tool

`tools/sync_firmware_base.py` keeps the copies identical. The name of the project appears in a shared file in up to four forms, each written in the base as a placeholder: `EH3D-NODE-BUNGARD` (`@PROJECT@`), `eh3d-node-bungard` (`@project-@`), `eh3d_node_bungard` (`@project_@`) and, only where a file says it by hand, `bungard` (`@kind@`).

```bash
python -I tools/sync_firmware_base.py check     # exit 1 when a copy differs from the base; CI runs it
python -I tools/sync_firmware_base.py sync      # write the base into every node that uses each file
python -I tools/sync_firmware_base.py import EH3D-NODE-BUNGARD   # (re)make the base from the files of a node
python -I tools/sync_firmware_base.py import EH3D-NODE-HMI-GUI --only core/session.hpp   # take only some files of the group of the project into the base
python -I tools/sync_firmware_base.py status    # which file goes where
```

`check` compares each copy with the base after putting the project's own names back; a copy that was edited in one node only is reported as a drift. A node whose folder is not next to this repository (as in CI, which has this repository alone) is skipped.

## The normal way to change the base

1. Fix or improve the file in the node where you found the need, and test it there.
2. `python tools/sync_firmware_base.py import <that node>` makes it the base. When only some files of a group are newer in that project, `--only FILE...` takes just those and leaves the rest of the base as it is; the projects of a group all receive what is imported from one of them.
3. `python tools/sync_firmware_base.py sync` writes it into every other node.
4. Build and run the host tests of each node.

## Adding a node

1. Create the node project with the same layout (`core/`, `main/`, `tools/`, `tests/`, `eh3d.project.json`).
2. Add its four names to `PROJECTS` in the tool.
3. Run `sync` to bring in the shared files, then write what is its own.
4. Add it to `nodos_eh3d.json` of the visual compiler, if you use it.

## State

EH3D-NODE-BUNGARD and EH3D-NODE-BUNGARD-AUX take most of the files of the ESP32 nodes, and the two also share the check of the update that EH3D-SERVER sends (`core/server_update.hpp`). What only the ESP32-P4 needs, and the parts that speak of the machine (`web_server.hpp`, `improv_serial.cpp`, `check_sdkconfig.py`), belong to EH3D-NODE-BUNGARD only. `status` lists which file goes where. EH3D-NODE-PNP-HEAD and EH3D-NODE-PNP-FEEDER take 33 of them (the settings, the network, the guard, the certificate, the log and the tool that packs the panel); their web server, their improv handler and their settings of their own are theirs. Nothing in the base has run on a board yet.

## The ESP32-P4 layer

The base also carries what a node needs to build for the ESP32-P4 besides the ESP32-S3 (`P4_CANDIDATES` in the tool): the network with a cable and no radio (`EH3D_NET_CABLE`, `EH3D_NET_WIFI`), the random numbers with no radio (`entropy.cpp`), the chip named by the board (`improv_serial.cpp`, `api_shared.cpp`), the board mark `p4-eth` (`board_mark.hpp`), the internal Ethernet MAC with the IP101GRI PHY (`board_ethernet_p4.cpp`, `board_p4_pins.hpp`), the chip files of the build (`check_sdkconfig.py`) and the rules of the erase button (`factory_button.hpp`, tested by `test_factory_button.cpp`). The bootloader of the P4 has about 3 % free: nothing is added to it.

These files are given only to the projects that have taken the layer (`P4_PROJECTS`, today EH3D-NODE-BUNGARD): a project takes it by having its own `core/board.hpp` (the pin table of its chip, `kChip`, `kHasWifi`, `pin_warning`, `kHasEthernet`), which the shared sources include in place of `core/board_s3.hpp`; then it is added to the list. Until then it keeps the copies it has and `check` does not ask it for the new ones. EH3D-NODE-BUNGARD-AUX, EH3D-NODE-PNP-HEAD and EH3D-NODE-PNP-FEEDER have their own `core/board.hpp` and take only the sources that include it (`BOARD_FILES` in the tool), none of the files that only a P4 board needs. The tests of the base build with a stand-in of that header (`firmware_base/tests/stub/board.hpp`).

The pin of the erase button (the BOOT button, GPIO 0, on the ESP32-S3 boards) is a setting of the build, `CONFIG_EH3D_FACTORY_RESET_GPIO`, and is none (-1) on the P4, whose BOOT button is a pin of the Ethernet bus. Which pin replaces it is the owner's decision; nothing here chooses one.

## The pick-and-place nodes

EH3D-NODE-PNP-FEEDER and EH3D-NODE-PNP-HEAD are registered in the same tool and take, for now, only the plain helpers that say nothing about what a node controls (`core/json.hpp`, `semver.hpp`, `backoff.hpp`, `task_health.hpp`, `stored_load.hpp`, `memory_budget.hpp`, `net_text.hpp`, `node_id.hpp`, `civil_time.hpp` and `auth.hpp`). The network, panel and update files of the base are not taken yet: they come in groups, with `--only`, when each node's firmware is written.

## The touch screens

The two touch-screen projects (EH3D-NODE-BUNGARD-HMI and EH3D-NODE-HMI-GUI) are registered in the same tool with their own list of files (`HMI_CANDIDATES`): the flow of a job (with the chaining of the tool changer), the bar of the tool changer, the stage notice, the link to the server and its sockets, the job memory, the tool reader, the files of the card, the notices and the sound files, the orientation, the quality reading, the voice, the board and the host tests that go with them. Their settings, gate, keyboard, texts (with `locales/names.tsv`, the names of the eight languages) and kind of machine are the same files too, in their union (the Bungard screen has the panel that moves the machine by hand and the other does not: the one that does not use a part leaves it alone), and so are the generated `locales_gen.hpp`, `font_ranges.hpp` and the two fonts, which are built in GitHub Actions from the literals of both screens (`EH3D_EXTRA_LITERALS` in `tools/make_locales.py`). Only the screens themselves (`app_main.cpp`, `ui.cpp`) stay in each project. Use `import EH3D-NODE-HMI-GUI` (or the other) after editing a shared file in one of them, then `sync`.
