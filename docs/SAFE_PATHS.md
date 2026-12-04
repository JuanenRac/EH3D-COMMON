# Safe paths and text files (`eh3d-safepath`)

One rule, in one place, for two jobs that every program of the suite that reads a manifest, a project or a settings file has to do: say whether a **path** can be trusted on every system, and **read a text file** with a limit. The crate has no dependency and only reads a file; it never writes, creates, opens a program or follows a path outside the one it is given.

## A path that is safe on every system

A safe path is **relative** and its parts are told apart by `/` only. A project written on Linux has to open on Windows, so the rule is the strictest of the systems and the answer is the same wherever the program runs: `check_path`, `check_file_name` and `is_safe_path` do not look at the operating system.

A path is **not safe** when it:

* is empty, or longer than the limit (1024 bytes for the path and 255 for each part by default; `PathLimits` and `check_path_with` change them, and a limit of zero is refused);
* has a control character (the NUL byte, line breaks, tabs, `DEL` and the C1 controls);
* has a backslash, a colon (a drive such as `C:` or an alternate data stream such as `file.txt:stream`) or one of `< > " | ? *`;
* starts with `/`, has an empty part (`a//b`, `a/`) or a part that is `.` or `..`;
* has a part that ends in a dot or a space (Windows takes them away, so two names become one);
* has a part that is the name of a device of Windows: `NUL`, `CON`, `PRN`, `AUX`, `CONIN$`, `CONOUT$`, `COM1` to `COM9` and `LPT1` to `LPT9` (the digits `¹ ² ³` too), in any case, with or without an extension (`nul.txt`, `Com1.tar.gz`) and with spaces before the dot (`NUL .txt`). `NULL`, `COM`, `COM0` and `COM10` are ordinary names.

`check_file_name` is the same rule for one name: a `/` in it is `EH3D-SAFE-017`. The rule says nothing about a file that exists, a link or the folder a path is joined to: a program that joins a safe path to a folder still has to check that no folder on the way is a link.

## Reading a text file

`read_text_file(path, max_bytes)` gives the text of a file when:

* it is a **regular file**. A folder, a device (`/dev/zero`, a serial port) and a pipe are refused with `EH3D-SAFE-013` **before** anything is opened, so a pipe nobody writes into cannot make the program wait for ever, and what was opened is looked at again. A link that leads to a regular file is followed. On Windows a last part that is the name of a device is refused without asking the system;
* it is **not larger than the limit**: the size is checked first and the reading is cut one byte after the limit, so a file that grows while it is read (or a source with no end) cannot fill the memory (`EH3D-SAFE-014`). The limit counts the bytes of the file as they are, the byte order mark included; a limit of zero is refused (`EH3D-SAFE-012`);
* it is **UTF-8**. One byte order mark (`EF BB BF`) at the very start is taken away; a second one is part of the text. Any other byte that is not UTF-8 refuses the whole file (`EH3D-SAFE-015`), UTF-16 files too, and the detail says at which byte, never what it holds.

`read_text_from(reader, max_bytes)` does the reading and the limit for any source and `decode_text(bytes)` does the byte order mark and the UTF-8 check for bytes already in memory.

## Codes

A code never changes its meaning and is never reused; a new refusal takes the next number. `SafeCode::message(lang)` gives the words in `en`, `es`, `de`, `fr`, `it`, `ja`, `zh` and `pt` (European Portuguese); a region (`pt-PT`) is ignored and any other language gives English. `SafeError::localized(lang)` writes the code and the words; the detail (a byte, a size, a character) stays in English and is for the log.

| Code | Name | What it is |
|---|---|---|
| `EH3D-SAFE-001` | `EmptyPath` | The path is empty. |
| `EH3D-SAFE-002` | `PathTooLong` | The path, or one of its parts, is longer than its limit. |
| `EH3D-SAFE-003` | `ControlCharacter` | The path has a control character. |
| `EH3D-SAFE-004` | `Backslash` | The path has a backslash. |
| `EH3D-SAFE-005` | `Colon` | The path has a colon. |
| `EH3D-SAFE-006` | `AbsolutePath` | The path starts with `/`. |
| `EH3D-SAFE-007` | `EmptyPart` | A part of the path is empty. |
| `EH3D-SAFE-008` | `DotPart` | A part of the path is `.` or `..`. |
| `EH3D-SAFE-009` | `IllegalCharacter` | A part has one of `< > " \| ? *`. |
| `EH3D-SAFE-010` | `TrailingDotOrSpace` | A part ends in a dot or a space. |
| `EH3D-SAFE-011` | `ReservedName` | A part is the name of a Windows device. |
| `EH3D-SAFE-012` | `InvalidLimit` | A limit given by the caller is zero. |
| `EH3D-SAFE-013` | `NotRegularFile` | What was asked to read is a folder, a device or a pipe. |
| `EH3D-SAFE-014` | `TooLarge` | The file is larger than the limit. |
| `EH3D-SAFE-015` | `NotUtf8` | The bytes of the file are not UTF-8. |
| `EH3D-SAFE-016` | `Unreadable` | The file could not be opened or read. |
| `EH3D-SAFE-017` | `SeparatorInName` | A file name has a `/`. |

When a path has several faults the first one found is the one given, in this order: a limit of zero, empty, too long, control character, backslash, colon, leading `/`, and then each part from the left (empty, `.` or `..`, too long, one of `< > " | ? *`, ends in a dot or a space, device name).

## Use

```rust
use eh3d_safepath::{check_path, read_text_file, SafeCode};
use std::path::Path;

assert!(check_path("jobs/board.nc").is_ok());
assert_eq!(check_path("jobs/NUL.txt").unwrap_err().code, SafeCode::ReservedName);

let text = read_text_file(Path::new("settings.json"), 1_000_000);
if let Err(error) = &text {
    println!("{}", error.localized("es"));
}
```

## Who uses the rule inside COMMON

The name of a device of Windows is decided in one place, `is_reserved_name`, and two crates of COMMON take it from there instead of keeping their own copy. Each keeps its own behaviour around it, and each has a test that holds the rule it had before inside the test and compares it with the crate over a list of odd names (every device name, with and without digits, `¹ ² ³`, extensions, spaces, tabs, no-break and wide spaces, other letter cases):

* `eh3d-container` (`is_windows_reserved`, used by the strict name policy to refuse a name). White space that ends the text before the first dot is cut as before, not only spaces. Every name the old rule refused is still refused; the strict policy now also refuses `COM¹`, `LPT²` and `COM³` (with or without extension), which Windows takes for devices and the old rule let through.
* `eh3d-filekind` (`sanitize_file_name`, which **rewrites** a name and never refuses it). The rewriting is unchanged: a device name gets a `_` in front, and `COM0` and `LPT0`, which the suite rule counts as ordinary names, are still rewritten there, so no name that was rewritten before is left as it was.

`eh3d-attachpanel` (`PanelLimits`) holds no path rule (it reads the numbers of a settings file), so it has nothing to take from this crate. Both crates depend on `eh3d-safepath`, which has no dependency, so no cycle is possible.

## Tests

46 tests: the paths (every device name with every spelling, every control character, every limit and the order of the reasons), the codes and their words (eight languages, the formal register of German and French, European Portuguese), the reading (limits, the mark, bytes that are not UTF-8, a source with no end, a source that fails or is interrupted, a file that grows, devices and pipes, links) and eight fuzz tests with a fixed seed that compare the crate with the same rule written again apart, for 20000 random paths, 10000 random limits and 20000 random texts, cut in pieces of any size.
