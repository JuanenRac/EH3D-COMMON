# The kits of the programs (`eh3d-i18n`, `eh3d-gui-kit`, `eh3d-cli-kit`)

Ten programs of the suite carried each their own copy of the same code: the list of the eight languages, the zoom and the list of files of a window, the command line of the picture mode, the reading of an input file and the way a command ends. The three crates below hold that code once. None of them has a window or a machine in it, so every part is tested on a computer without a screen. The words, the drawing and what a command does stay in each program.

Nothing that existed in this repository changes: the three crates are new, and a program moves to them one at a time, when its repository takes the version of this one that has them.

## `eh3d-i18n`: the eight languages

* `Lang` has the eight languages in the order every table of words of the programs has always followed: English, Spanish, German, French, Italian, Japanese, Chinese and Portuguese of Portugal. `lang.index()` is the place of the language in a list of eight texts, and `lang.pick(&words)` takes the text.
* `Lang::from_code("es_ES.UTF-8")` reads a code of the system or of the settings file (any case, only the first two letters count); `Lang::from_env()` takes `LC_ALL`, `LC_MESSAGES` or `LANG`, the first one that is set, and gives English when it is none of the eight.
* `fill("{1} and {0}", &["a", "b"])` puts the values in the places of a text.
* `check_table(&table)` is the test every table of words must pass, one line in the tests of the program: each text has its eight languages (none empty), a text has the same places `{0}`, `{1}`... in every language, and no text is listed twice. It says which text and which language when it fails.

The shared panels of `eh3d-view` have their own `Lang`, with another order (English, Spanish, Italian, German, French, Portuguese, Chinese, Japanese). A program that uses both converts through the code: `eh3d_i18n::Lang::from_code(view_lang.code())`.

## `eh3d-gui-kit`: the scaffold of a window

* `viewport`: the zoom and the pan of a drawing in plain numbers (the part of the board in the middle of the picture and how much it is magnified).
* `browse`: the list of files of the window that opens a file, with its folders first and the files of the kinds the program reads (`matches_extension`, `list`, `start_dir`, `size_text` and the `Browser` that holds the folder and the name being typed).
* `shot`: the command line of a window and of its picture mode: `--open FILE` and bare file names (at most as many as the program accepts), `--lang CODE`, and `--shot FILE.png` with `--size WxH`, `--theme`, `--wait N` and `--replace`, read and checked before a window opens (`parse_window_args`, `wants_picture`, `parse_size`).

The six programs that had these three files (AUTOLEVEL, CAM-DEBUGGER, GERBERVIEWER, ISOCAM, STENCILCAM and the laser one) differ from the copies only in the line that names the language: it is `eh3d_i18n::Lang` here.

## `eh3d-cli-kit`: the scaffold of a command

* `exit`: the exit codes of the convention of the suite (`OK` 0, `FAILED` 1 a check that did not pass, `USAGE` 2 a wrong use, `WARNINGS` 3, `TODO` 10) and `of_run(findings, warnings, strict)`, the code of a run that has an output.
* `text`: `read_text(path, limit)` reads an input file by the rule of `eh3d-safepath` (a regular file only, never more than the limit, UTF-8) and `one_line(text)` makes a text that came from a file fit to print on one line, so that a file cannot write lines of its own into the output.
* `args`: `take_flag`, `take_value` and `refuse_unknown` take the options out of the arguments; a wrong use is a `Usage` that says what is wrong in eight languages (`usage.message(lang)`) and ends with `exit::USAGE`.
* `out`: `CheckedOut` keeps the first error of a write and `run_checked` ends with the failure code when the result was cut short (a full disk, a closed pipe), whatever the command did with its own prints.
* `json`: `canonical_with_hash(&value)` gives the canonical JSON of a value (RFC 8785, the one of the containers) and the SHA-256 of that text, so two runs that say the same print the same bytes.

The satellites already end with this table (`1` a check that did not pass, `2` a wrong use or an input that cannot be used, `3` a result that was not judged); every other program moves to it when it takes this version, so that `1` is never a wrong use and `2` is never a failed check.

## What is not done yet

* The three programs that drew the ribbon button (PNP, CNC and LASER) still carry their own copy: the button is now in `eh3d-dock` (see [DOCKING.md](DOCKING.md)) and each program drops its copy when it takes this version. The five programs of the CAM chain take the zoom, the list of files, the picture mode and the languages from `eh3d-gui-kit` and `eh3d-i18n`, and the nine satellites take the checked writing and the one-line text from `eh3d-cli-kit`; the canonical hash of a JSON of the command kit is not taken yet, because taking it would change hashes that are already written.
* The drawing of the window (`top_bar`, `status_bar`, `dialog_window`, `install_fonts`, the help read from the README) is not in `eh3d-gui-kit`: it differs between programs and is moved only when the same code is found in more than one.
* The build text that 16 repositories embed (`build.rs`) is not in these crates.
