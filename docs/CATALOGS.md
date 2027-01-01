# The catalogs of the owner (`eh3d-tools`, `eh3d-packages`, `eh3d-profiles`)

Three kinds of data are used by several programs of the suite and had no shared place: the cutting tools, the packages (footprints) of the parts and the capabilities of a manufacturer. Each has now a crate. All three work the same way:

* **The catalog that comes with the crate is empty.** The tools, the sizes and the figures of a manufacturer are the owner's: none is written here from memory, none is invented, and a program that asks for a tool that is not in the catalog is told so.
* **Data comes in by an importer** of a format the programs already read, never by a table in the code. What an importer reads is marked as **not verified** and its source says the file it came from; only a person who compared the figures sets `verified` in the catalog.
* **A line that cannot be used does not stop the import:** it is listed with its line and its reason (`skipped`), and the rest goes in. A file that is not of the format, too large or of another schema version is refused as a whole.
* **The same checks everywhere:** a field the schema does not know is refused, a figure that is not given is absent (not zero), a number must be finite and inside its range, a text has no control character, identifiers are lower case and unique, and the files have a size limit and a limit of records.
* **Typed errors with stable codes and titles in the eight languages** (`EH3D-TOOLS-001` to `008`, `EH3D-PKGS-001` to `008`, `EH3D-MFR-001` to `008`). The codes mean the same in the three crates: 001 the file is not valid, 002 schema version, 003 duplicate, 004 out of range, 005 text, 006 too large, 007 a line of an import is refused, 008 the values contradict each other.
* **Merging is safe to repeat:** putting the same import in a catalog twice adds nothing the second time.

Nothing in these crates opens a window, a file or the network: they read and write text that the caller gives.

## `eh3d-tools`: the cutting tools

A tool has a kind (`drill`, `end-mill`, `v-bit`, `engraver`, `laser`, `nozzle`), a diameter and, when they are known, the flutes, the cutting length, the angle of the tip (a V-bit and an engraver need it), the shank and the material. The wear of a tool (hours, metres, holes and their limits) belongs to the shop that uses it and is not in the catalog.

Importers: `from_crib_json` (the JSON file of the tool crib, `schema_version` 1) and `from_csv` (the table of the tools with the columns `name`, `kind` and `diameter_mm`; the sheets of stencil material that share the table are left out). A text that starts like a formula is read back as the text it was.

## `eh3d-packages`: the packages and footprints

A package has a name as the owner writes it and the sizes it is given: the sides of the body, the height, the pitch and the span of the leads, the pins and the width of the tape. At least one size is needed. `ipc::parse` and `ipc::compose` read and write the names of the convention of IPC-7351B (`RESC1608X55N`, `SOIC127P600X175-8N`, `QFP50P1000X1000X160-48N`); they hold no table of land patterns and no size comes from memory.

Importers: `from_package_table` (the table of packages of the pick-and-place program; the columns of the machine are not taken) and `from_ipc_names` (a list of names, one on each line).

## `eh3d-profiles`: the manufacturer profiles

A profile describes a board house, an assembler, a machine or a supplier with limits whose name ends in their unit (`min_track_width_nm`, with its source and its remedy when the file has them), yes and no rules and, for a machine, its tool table. A minimum above its maximum is refused.

Importers: `from_profile_json` (the profile of the manufacturing-profile program) and `from_capability_cfg` (the `key = value` capability file of a board house).

## What is not done yet

* No program of the suite uses the manufacturer profiles (`eh3d-profiles`) yet, and the crate comes with an empty catalog: it is written and tested, but neither the PCB program nor the manufacturing-profile program reads it.
* EH3D-TOOL-MANAGER uses the catalog of tools (`eh3d-tools`); the other programs keep their own tables until each one moves to the crates in its own version.
* The importers of the formats of other makers (a tool library of a CAM program, a library of footprints of a design program) are not written: only what the programs of the suite already read.
