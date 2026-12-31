// =============================================================================
// EH3D-COMMON - crates/formats/src/gerber.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The board outline of a Gerber file (RS-274X), turned into the routing paths of a plot: the lines (`G01`) and the arcs (`G02` and
//! `G03`, with the centre given as `I` and `J`) drawn with the pen down (`D01`) between the moves (`D02`). The apertures, the polarity
//! and the flashes (`D03`) mean nothing for a route and are skipped. One path is made of the strokes that follow each other.
//!
//! What changes where the strokes are is followed: the units (`MO`, `G70`, `G71`), incremental coordinates (`FS..I`, `G91`), the single
//! quadrant of `G74` and the step and repeat (`SR`). What is drawn inside a block aperture (`AB`) is its definition and not a stroke of
//! the board. A file that declares no unit (neither `MO` nor the old `G70` or `G71`) is refused (`EH3D-FORMATS-016`): inches and millimetres
//! are both plausible and nothing is supposed. A flash of a block and an image that is moved, scaled, mirrored, rotated or swapped (`OF`, `SF`, `MI`, `IR`, `AS`) are not
//! followed: the file is refused (`EH3D-FORMATS-015`), since the path would be somewhere else.

use crate::error::{Code, FormatError};
use crate::hpgl::{
    arc_points, too_many_points, Plot, Polyline, MAX_POINTS, SEGMENTS_PER_CIRCLE, UNIT_MM,
};
use crate::limits::ReaderLimits;

/// The file extensions a Gerber outline usually has (the profile or mechanical layer of the usual board programs).
pub const OUTLINE_EXTENSIONS: [&str; 6] = ["gbr", "gko", "gm1", "gml", "gm2", "gm3"];

/// Whether a file is the outline of a board and not a layer of copper or of silk: the extensions made for it always are, and the generic
/// `.gbr` is when its attributes or its comments call it the profile or the edge of the board.
pub fn looks_like_outline(name: &str, text: &str) -> bool {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "gbr" {
        return OUTLINE_EXTENSIONS.contains(&ext.as_str());
    }
    let head: String = text
        .chars()
        .take(4000)
        .collect::<String>()
        .to_ascii_lowercase();
    ["profile", "edge", "outline"]
        .iter()
        .any(|k| head.contains(k))
}

/// What the format statement says: the digits of the integer and the decimal part of a coordinate.
#[derive(Debug, Clone, Copy)]
struct Format {
    integer: usize,
    decimal: usize,
    /// The zeros that are left out: the leading ones (`L`, the usual) or the trailing ones (`T`).
    trailing_omitted: bool,
}

/// Reads a coordinate (`-1234`) as the number it stands for.
fn coordinate(digits: &str, f: Format) -> Option<f64> {
    let (neg, d) = match digits.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, digits.strip_prefix('+').unwrap_or(digits)),
    };
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let width = f.integer + f.decimal;
    // more digits than the format holds are no number of it
    let written = if f.trailing_omitted {
        d
    } else {
        d.trim_start_matches('0')
    };
    if written.len() > width {
        return None;
    }
    let padded;
    let d = if f.trailing_omitted && d.len() < width {
        padded = format!("{d:0<width$}");
        padded.as_str()
    } else {
        d
    };
    let v = d.parse::<f64>().ok()? / 10f64.powi(f.decimal as i32);
    Some(if neg { -v } else { v })
}

/// The number that follows the letter `axis` in a block (`X1000Y-20D01`), if there is one.
fn word(block: &str, axis: char) -> Option<&str> {
    let i = block.find(axis)?;
    let rest = &block[i + 1..];
    let end = rest
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

/// The values of all the words that begin with `letter` in a block (`G01X0D02` gives 1 for `G`), so that `G1` and `G01` are the same code.
fn codes(block: &str, letter: char) -> Vec<u32> {
    let mut out = Vec::new();
    let mut rest = block;
    while let Some(i) = rest.find(letter) {
        let after = &rest[i + 1..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(v) = digits.parse() {
            out.push(v);
        }
        rest = after;
    }
    out
}

/// A statement of the file that is not followed and changes what the outline is.
fn not_followed(detail: &str) -> FormatError {
    FormatError {
        code: Code::GerberUnsupported,
        line: None,
        column: None,
        detail: detail.chars().take(40).collect(),
    }
}

/// Whether an extended statement of the image (`OF`, `SF`, `MI`, `IR`, `AS`) leaves the image where it is.
fn image_is_identity(stmt: &str) -> bool {
    let rest = stmt.get(2..).unwrap_or("");
    let all = |wanted: f64| {
        rest.split(['A', 'B'])
            .filter(|v| !v.is_empty())
            .all(|v| v.parse::<f64>().is_ok_and(|v| v == wanted))
    };
    match stmt.get(..2) {
        Some("OF" | "MI") => all(0.0),
        Some("SF") => all(1.0),
        Some("IR") => rest == "0",
        Some("AS") => rest == "AXBY",
        _ => true,
    }
}

/// An open step and repeat: the runs from `first` on are copied `x` by `y` times, `step` millimetres apart.
struct Repeat {
    first: usize,
    x: u32,
    y: u32,
    step: (f64, f64),
}

/// Reads `SRX3Y2I5.0J4.0`; `None` for the closing `SR`, which is one copy.
fn step_repeat(stmt: &str, mm_per_unit: f64, first: usize) -> Result<Option<Repeat>, FormatError> {
    let rest = &stmt[2..];
    if rest.is_empty() {
        return Ok(None);
    }
    let value = |letter: char| {
        word(rest, letter)
            .and_then(|w| w.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    let count = |letter: char| {
        value(letter)
            .filter(|v| *v >= 1.0 && v.fract() == 0.0 && *v <= MAX_POINTS as f64)
            .map(|v| v as u32)
    };
    match (count('X'), count('Y'), value('I'), value('J')) {
        (Some(x), Some(y), Some(i), Some(j)) => Ok(Some(Repeat {
            first,
            x,
            y,
            step: (i * mm_per_unit, j * mm_per_unit),
        })),
        _ => Err(not_followed(stmt)),
    }
}

/// Copies the runs of a step and repeat that ends.
fn repeat_runs(
    runs: &mut Vec<Vec<(f64, f64)>>,
    repeat: Option<Repeat>,
    total: &mut usize,
) -> Result<(), FormatError> {
    let Some(r) = repeat else { return Ok(()) };
    let block: Vec<Vec<(f64, f64)>> = runs[r.first.min(runs.len())..].to_vec();
    let points: usize = block.iter().map(Vec::len).sum();
    if points == 0 {
        return Ok(());
    }
    let copies = (r.x as usize).saturating_mul(r.y as usize);
    *total = total.saturating_add(points.saturating_mul(copies - 1));
    if *total > MAX_POINTS {
        return Err(too_many_points());
    }
    for i in 0..r.x {
        for j in 0..r.y {
            if (i, j) == (0, 0) {
                continue;
            }
            let (dx, dy) = (f64::from(i) * r.step.0, f64::from(j) * r.step.1);
            runs.extend(
                block
                    .iter()
                    .map(|run| run.iter().map(|(a, b)| (a + dx, b + dy)).collect()),
            );
        }
    }
    Ok(())
}

/// The centre and the sweep (radians, positive counterclockwise) of an arc. With several quadrants (`G75`) `I` and `J` are signed; with a
/// single one (`G74`) they are distances, and the centre is the one that gives an arc of a quarter turn at most.
fn arc(
    from: (f64, f64),
    to: (f64, f64),
    (i, j): (f64, f64),
    clockwise: bool,
    single: bool,
) -> Option<((f64, f64), f64)> {
    let tau = std::f64::consts::TAU;
    let sweep_round = |center: (f64, f64)| {
        let a0 = (from.1 - center.1).atan2(from.0 - center.0);
        let a1 = (to.1 - center.1).atan2(to.0 - center.0);
        let sweep = (a1 - a0).rem_euclid(tau);
        if clockwise && sweep != 0.0 {
            sweep - tau
        } else {
            sweep
        }
    };
    if !single {
        let center = (from.0 + i, from.1 + j);
        let mut sweep = sweep_round(center);
        if sweep == 0.0 {
            sweep = if clockwise { -tau } else { tau };
        }
        return Some((center, sweep));
    }
    let radius = |center: (f64, f64), p: (f64, f64)| (p.0 - center.0).hypot(p.1 - center.1);
    let error = |c: (f64, f64)| (radius(c, from) - radius(c, to)).abs();
    let (i, j) = (i.abs(), j.abs());
    [(i, j), (-i, j), (i, -j), (-i, -j)]
        .into_iter()
        .map(|(i, j)| (from.0 + i, from.1 + j))
        .map(|center| (center, sweep_round(center)))
        .filter(|(_, sweep)| sweep.abs() <= tau / 4.0 + 1e-3)
        .min_by(|a, b| error(a.0).total_cmp(&error(b.0)))
}

/// The outline of the board: every closed or open run of strokes as a path of the plot, in plotter units. `segments_per_circle` is how
/// many chords a whole circle is cut into. An error says what in the file cannot be read, with its code (see [`outline_checked`]).
pub fn outline(text: &str, segments_per_circle: u32) -> Result<Plot, String> {
    outline_checked(text, segments_per_circle).map_err(|e| e.to_string())
}

/// Like [`outline`], with the error as a [`FormatError`]: its stable code and, for a coordinate that cannot be read, the word it is about.
pub fn outline_checked(text: &str, segments_per_circle: u32) -> Result<Plot, FormatError> {
    ReaderLimits::default().guard(text)?;
    let chord = 360.0 / f64::from(segments_per_circle.clamp(4, 3600));
    let mut format = Format {
        integer: 2,
        decimal: 4,
        trailing_omitted: false,
    };
    let mut mm_per_unit = 25.4;
    let mut saw_format = false;
    let mut saw_units = false;
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let mut last_op = 0u32;
    let mut mode = 1u8; // 1 line, 2 clockwise arc, 3 counterclockwise arc
    let mut run: Vec<(f64, f64)> = Vec::new();
    let mut runs: Vec<Vec<(f64, f64)>> = Vec::new();

    // the statements end at `*`; the ones between two `%` are parameters. One at a time: a list of them all would be many times the size of the file
    let (mut chars, mut param, mut cur) = (text.chars(), false, String::new());
    let statements = std::iter::from_fn(move || {
        for c in chars.by_ref() {
            match c {
                '%' => {
                    let was = param;
                    param = !param;
                    if !cur.is_empty() {
                        return Some((was, std::mem::take(&mut cur)));
                    }
                }
                '*' => return Some((param, std::mem::take(&mut cur))),
                c if c.is_whitespace() => {}
                c => cur.push(c),
            }
        }
        None
    });
    let mut total = 0usize;
    let (mut incremental, mut single) = (false, false);
    // the block apertures: how many are open, the numbers defined and the aperture selected
    let (mut open_blocks, mut blocks, mut aperture) =
        (0usize, std::collections::BTreeSet::new(), 0u32);
    let mut repeat: Option<Repeat> = None;
    for (is_param, stmt) in statements {
        let stmt = stmt.as_str();
        if stmt.is_empty() {
            continue;
        }
        if is_param {
            if let Some(number) = stmt.strip_prefix("AB") {
                match codes(number, 'D').first() {
                    Some(&n) => {
                        blocks.insert(n);
                        open_blocks += 1;
                    }
                    None => open_blocks = open_blocks.saturating_sub(1),
                }
                continue;
            }
            if open_blocks > 0 {
                continue;
            }
            if !image_is_identity(stmt) {
                return Err(not_followed(stmt));
            }
            if stmt.starts_with("SR") {
                if run.len() > 1 {
                    runs.push(std::mem::take(&mut run));
                } else {
                    run.clear();
                }
                repeat_runs(&mut runs, repeat.take(), &mut total)?;
                repeat = step_repeat(stmt, mm_per_unit, runs.len())?;
                continue;
            }
            if stmt.starts_with("FS") {
                // FSLAX24Y24: the zeros that are left out, the absolute coordinates and the digits of X
                let t = stmt.trim_start_matches("FS");
                let trailing = t.starts_with('T');
                if t.split('X').next().is_some_and(|mode| mode.contains('I')) {
                    incremental = true;
                }
                let digits = t.split('X').nth(1).unwrap_or("");
                let mut d = digits.chars().filter(|c| c.is_ascii_digit());
                if let (Some(i), Some(f)) = (d.next(), d.next()) {
                    format = Format {
                        integer: i.to_digit(10).unwrap_or(2) as usize,
                        decimal: f.to_digit(10).unwrap_or(4) as usize,
                        trailing_omitted: trailing,
                    };
                    saw_format = true;
                }
            } else if stmt.starts_with("MOMM") {
                mm_per_unit = 1.0;
                saw_units = true;
            } else if stmt.starts_with("MOIN") {
                mm_per_unit = 25.4;
                saw_units = true;
            }
            continue;
        }

        let block = stmt.to_ascii_uppercase();
        // what is drawn inside a block aperture is its definition, not a stroke of the board
        if block.starts_with("G04") || block.starts_with("M02") || open_blocks > 0 {
            continue;
        }
        for g in codes(&block, 'G') {
            match g {
                1..=3 => mode = g as u8,
                70 | 71 => {
                    mm_per_unit = if g == 70 { 25.4 } else { 1.0 };
                    saw_units = true;
                }
                74 => single = true,
                75 => single = false,
                90 => incremental = false,
                91 => incremental = true,
                _ => {}
            }
        }
        if let Some(d) = codes(&block, 'D').into_iter().rfind(|d| *d >= 10) {
            aperture = d;
        }
        let has_move = ["X", "Y", "I", "J"].iter().any(|a| block.contains(a));
        // D01/D02/D03 draw, move and flash; a block with coordinates and no D keeps the last one (the old files do not repeat it)
        let drawn = codes(&block, 'D')
            .into_iter()
            .rfind(|d| (1..=3).contains(d));
        if let Some(d) = drawn {
            last_op = d;
        }
        let op = match (drawn, has_move) {
            (Some(1), _) => Some("1"),
            (Some(2), _) => Some("2"),
            (Some(_), _) => Some("3"),
            (None, true) => match last_op {
                1 => Some("1"),
                2 => Some("2"),
                3 => Some("3"),
                _ => None,
            },
            (None, false) => None,
        };
        if !has_move && op.is_none() {
            continue;
        }
        if op == Some("3") && blocks.contains(&aperture) {
            return Err(not_followed(&format!("D{aperture} AB")));
        }
        let read = |axis: char, now: f64| -> Result<f64, FormatError> {
            match word(&block, axis) {
                Some(w) => coordinate(w, format)
                    .map(|v| v * mm_per_unit)
                    .ok_or_else(|| FormatError {
                        code: Code::GerberBadCoordinate,
                        line: None,
                        column: None,
                        detail: format!("{axis}{w}"),
                    }),
                None => Ok(now),
            }
        };
        let end = |axis: char, now: f64| -> Result<f64, FormatError> {
            if incremental {
                Ok(now + read(axis, 0.0)?)
            } else {
                read(axis, now)
            }
        };
        let (nx, ny) = (end('X', x)?, end('Y', y)?);
        match op {
            // a flash (`D03`) ends the stroke as a move does: the next one starts where the flash is
            Some("2" | "3") => {
                if run.len() > 1 {
                    runs.push(std::mem::take(&mut run));
                } else {
                    run.clear();
                }
                run.push((nx, ny));
            }
            Some("1") => {
                if run.is_empty() {
                    run.push((x, y));
                    total += 1;
                }
                if mode == 1 {
                    run.push((nx, ny));
                    total += 1;
                } else {
                    let (i, j) = (read('I', 0.0)?, read('J', 0.0)?);
                    let found = ((i, j) != (0.0, 0.0))
                        .then(|| arc((x, y), (nx, ny), (i, j), mode == 2, single))
                        .flatten();
                    let Some((center, sweep)) = found else {
                        // an arc without a centre would be drawn as something else
                        return Err(not_followed(&format!("G0{mode} I J")));
                    };
                    let mut pts = arc_points((x, y), center, sweep.to_degrees(), chord);
                    if let Some(last) = pts.last_mut() {
                        *last = (nx, ny);
                    }
                    total += pts.len();
                    run.extend(pts);
                }
                if total > MAX_POINTS {
                    return Err(too_many_points());
                }
            }
            _ => {}
        }
        x = nx;
        y = ny;
    }
    if open_blocks > 0 {
        return Err(not_followed("AB"));
    }
    if run.len() > 1 {
        runs.push(run);
    }
    repeat_runs(&mut runs, repeat, &mut total)?;
    if !saw_format {
        return Err(FormatError {
            code: Code::GerberNoFormat,
            line: None,
            column: None,
            detail: String::new(),
        });
    }
    if !saw_units {
        return Err(FormatError {
            code: Code::GerberNoUnits,
            line: None,
            column: None,
            detail: String::new(),
        });
    }
    if runs.is_empty() {
        return Err(FormatError {
            code: Code::GerberNoOutline,
            line: None,
            column: None,
            detail: String::new(),
        });
    }
    let to_units = |v: f64| (v / UNIT_MM).round() as i32;
    Ok(Plot {
        paths: runs
            .into_iter()
            .map(|r| Polyline {
                pen: 1,
                points: r
                    .into_iter()
                    .map(|(a, b)| (to_units(a), to_units(b)))
                    .collect(),
            })
            .collect(),
        ignored: 0,
    })
}

/// [`outline`] with the usual number of chords of a circle.
pub fn outline_default(text: &str) -> Result<Plot, String> {
    outline(text, SEGMENTS_PER_CIRCLE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: &str = "%FSLAX24Y24*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nG01*\nX0Y0D02*\nX500000Y0D01*\nX500000Y300000D01*\nX0Y300000D01*\nX0Y0D01*\nM02*\n";

    #[test]
    fn a_flash_ends_the_stroke() {
        let plot = outline_default(
            "%FSLAX24Y24*%\n%MOMM*%\nX0Y0D02*\nX100000Y0D01*\nX500000Y500000D03*\nX600000Y500000D01*\nM02*\n",
        )
        .unwrap();
        assert_eq!(plot.paths.len(), 2, "{:?}", plot.paths);
        assert_eq!(plot.paths[1].points, vec![(2000, 2000), (2400, 2000)]);
    }

    #[test]
    fn the_errors_of_an_outline_have_their_codes() {
        let code = |t: &str| outline_checked(t, 72).unwrap_err().code;
        assert_eq!(code("M02*"), Code::GerberNoFormat);
        assert_eq!(
            code(
                "%FSLAX24Y24*%
%MOMM*%
M02*"
            ),
            Code::GerberNoOutline
        );
        assert_eq!(
            code(
                "%FSLAX24Y24*%
X1.5Y0D01*"
            ),
            Code::GerberBadCoordinate
        );
        assert!(outline("M02*", 72)
            .unwrap_err()
            .starts_with("EH3D-FORMATS-008"));
    }

    #[test]
    fn a_file_that_declares_no_unit_is_refused() {
        let drawn = "X0Y0D02*\nX10000D01*\nM02*";
        let bare = format!("%FSLAX24Y24*%\n{drawn}");
        let e = outline_checked(&bare, 72).unwrap_err();
        assert_eq!(e.code, Code::GerberNoUnits);
        assert!(e.to_string().starts_with("EH3D-FORMATS-016"), "{e}");
        // a comment that names a unit declares nothing
        let comment = format!("%FSLAX24Y24*%\nG04 MOMM G71*\n{drawn}");
        assert_eq!(
            outline_checked(&comment, 72).unwrap_err().code,
            Code::GerberNoUnits
        );
        // each of the four ways of declaring it is enough
        for unit in ["%MOMM*%", "%MOIN*%", "G70*", "G71*"] {
            let text = format!("%FSLAX24Y24*%\n{unit}\n{drawn}");
            assert!(outline_checked(&text, 72).is_ok(), "{unit}");
        }
    }

    #[test]
    fn arcs_written_with_short_codes_and_a_modal_d_are_followed() {
        // G3 (not G03) is a counterclockwise arc; a block with coordinates and no D keeps the last D01
        let arc = "%FSLAX24Y24*%
%MOMM*%
G01*
X100000Y0D02*
G3*
X0Y100000I-100000J0D01*
M02*
";
        let p = outline(arc, 72).unwrap();
        assert!(p.paths[0].points.len() > 10, "{}", p.paths[0].points.len());
        let modal = "%FSLAX24Y24*%
%MOMM*%
G1*
X0Y0D02*
X100000Y0D01*
X100000Y100000*
X0Y100000*
M02*
";
        let p = outline(modal, 72).unwrap();
        assert_eq!(p.paths[0].points.len(), 4, "{:?}", p.paths[0].points);
    }

    #[test]
    fn a_square_outline_is_one_closed_path_in_plotter_units() {
        let p = outline_default(SQUARE).unwrap();
        assert_eq!(p.paths.len(), 1);
        // 50 mm and 30 mm at 0.025 mm a unit
        assert_eq!(
            p.paths[0].points,
            vec![(0, 0), (2000, 0), (2000, 1200), (0, 1200), (0, 0)]
        );
        assert_eq!(p.bounds_mm(), Some((0.0, 0.0, 50.0, 30.0)));
    }

    /// A square from the origin of this side, to the thousandth of a millimetre.
    fn near(b: (f64, f64, f64, f64), side: f64) -> bool {
        b.0.abs() < 1e-9
            && b.1.abs() < 1e-9
            && (b.2 - side).abs() < 0.001
            && (b.3 - side).abs() < 0.001
    }

    #[test]
    fn inches_and_the_zeros_that_are_left_out_are_read() {
        // 1 inch square, 2.4 format with the leading zeros left out (`L`): 10000 is 1.0000
        let g =
            "%FSLAX24Y24*%\n%MOIN*%\nG01*\nX0Y0D02*\nX10000D01*\nY10000D01*\nX0D01*\nY0D01*\nM02*";
        let p = outline_default(g).unwrap();
        assert!(near(p.bounds_mm().unwrap(), 25.4));
        // the same with the trailing zeros left out (`T`): 01 is 1.0000
        let t = "%FSTAX24Y24*%\n%MOIN*%\nX0Y0D02*\nX01D01*\nY01D01*\nM02*";
        assert!(near(outline_default(t).unwrap().bounds_mm().unwrap(), 25.4));
    }

    #[test]
    fn an_arc_and_a_whole_circle_are_cut_into_chords() {
        // quarter turn counterclockwise from (10,0) to (0,10) round the origin, in mm with 3.3 digits
        let q = "%FSLAX33Y33*%\n%MOMM*%\nG01*\nX10000Y0D02*\nG03*\nX0Y10000I-10000J0D01*\nM02*";
        let p = outline(q, 72).unwrap();
        let pts = &p.paths[0].points;
        assert_eq!(pts.first(), Some(&(400, 0)));
        assert_eq!(pts.last(), Some(&(0, 400)));
        assert_eq!(pts.len(), 1 + 18);
        // clockwise to the other side
        let c = "%FSLAX33Y33*%\n%MOMM*%\nX10000Y0D02*\nG02*\nX0Y-10000I-10000J0D01*\nM02*";
        assert_eq!(
            outline(c, 72).unwrap().paths[0].points.last(),
            Some(&(0, -400))
        );
        // the same start and end is a whole circle
        let w = "%FSLAX33Y33*%\n%MOMM*%\nX10000Y0D02*\nG03*\nX10000Y0I-10000J0D01*\nM02*";
        let p = outline(w, 36).unwrap();
        assert_eq!(p.paths[0].points.len(), 37);
        assert_eq!(p.paths[0].points.first(), p.paths[0].points.last());
    }

    #[test]
    fn only_the_outline_of_a_board_is_taken_for_a_route() {
        assert!(looks_like_outline("board.GKO", SQUARE));
        assert!(looks_like_outline("board.gm1", ""));
        assert!(!looks_like_outline("board.gtl", SQUARE));
        assert!(!looks_like_outline("copper.gbr", SQUARE));
        assert!(looks_like_outline(
            "b.gbr",
            "%TF.FileFunction,Profile,NP*%
%FSLAX24Y24*%"
        ));
        assert!(looks_like_outline("b-Edge_Cuts.gbr", "G04 Edge.Cuts*"));
    }

    #[test]
    fn a_moved_pen_starts_another_path_and_a_file_without_outline_is_refused() {
        let g =
            "%FSLAX33Y33*%\n%MOMM*%\nX0Y0D02*\nX1000Y0D01*\nX5000Y5000D02*\nX6000Y5000D01*\nM02*";
        assert_eq!(outline_default(g).unwrap().paths.len(), 2);
        assert!(outline_default("M02*").is_err());
        assert!(outline_default("%FSLAX24Y24*%\n%MOMM*%\nM02*").is_err());
        // a bad coordinate is said, not skipped
        assert!(outline_default("%FSLAX24Y24*%\nX1.5Y0D01*").is_err());
    }
}
