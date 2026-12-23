// =============================================================================
// EH3D-COMMON - crates/formats/src/hpgl.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! HP-GL subset used by the plotter files of the CCD software: `IN`, `DF`, `SP`, `PU`, `PD`, `PA`, `PR`, the arcs and circles (`AA`, `AR`,
//! `CI`, cut into chords) and the scaling (`SC` with `IP`). `PR` and `PA` set the mode in which the coordinates of the following `PU` and `PD`
//! are read, until the other one, `IN` or `DF`.
//! One plotter unit is 0.025 mm and the origin is the lower left corner (HP 7475A convention).

use crate::error::{Code, FormatError};

pub const UNIT_MM: f64 = 0.025;

/// The default number of chords of a whole circle (one every 5 degrees).
pub const SEGMENTS_PER_CIRCLE: u32 = 72;

/// The most points the outline or the plot of one file may have (the readers of the plot, the drawing and the Gerber outline). An arc of a few bytes
/// asks for hundreds of points, so the limits on the size of a file do not bound them.
pub const MAX_POINTS: usize = 10_000_000;

/// The most problems [`diagnose`] tells about one plot.
pub const MAX_FINDINGS: usize = 10_000;

/// The refusal of a file whose drawing has more than [`MAX_POINTS`] points.
pub(crate) fn too_many_points() -> FormatError {
    FormatError {
        code: Code::FileTooLarge,
        line: None,
        column: None,
        detail: format!("more than {MAX_POINTS} points"),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Polyline {
    /// Pen number, which selects the routing tool.
    pub pen: u8,
    /// Points in plotter units.
    pub points: Vec<(i32, i32)>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Plot {
    pub paths: Vec<Polyline>,
    /// Number of commands that were ignored because they are outside the supported subset.
    pub ignored: usize,
}

impl Plot {
    /// Bounding box in mm: (min_x, min_y, max_x, max_y).
    pub fn bounds_mm(&self) -> Option<(f64, f64, f64, f64)> {
        let mut it = self.paths.iter().flat_map(|p| p.points.iter());
        let first = it.next()?;
        let mut b = (first.0, first.1, first.0, first.1);
        for &(x, y) in it {
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
        Some((
            b.0 as f64 * UNIT_MM,
            b.1 as f64 * UNIT_MM,
            b.2 as f64 * UNIT_MM,
            b.3 as f64 * UNIT_MM,
        ))
    }

    /// Total pen-down length in mm.
    pub fn cut_length_mm(&self) -> f64 {
        self.paths
            .iter()
            .map(|p| p.points.windows(2).map(|w| dist(w[0], w[1])).sum::<f64>())
            .sum::<f64>()
            * UNIT_MM
    }

    /// The plot as the text of a plotter file: every path with its pen, the pen lifted to the first point and put down along the rest.
    pub fn to_hpgl(&self) -> String {
        let mut out = String::from("IN;\n");
        for p in &self.paths {
            let Some(first) = p.points.first() else {
                continue;
            };
            out.push_str(&format!("SP{};PU{},{};PD", p.pen, first.0, first.1));
            let rest: Vec<String> = p.points[1..]
                .iter()
                .map(|(x, y)| format!("{x},{y}"))
                .collect();
            out.push_str(&rest.join(","));
            out.push_str(";\n");
        }
        out.push_str("PU;SP0;\n");
        out
    }

    pub fn pens(&self) -> Vec<u8> {
        let mut v: Vec<u8> = Vec::new();
        for p in &self.paths {
            if !v.contains(&p.pen) {
                v.push(p.pen);
            }
        }
        v
    }
}

fn dist(a: (i32, i32), b: (i32, i32)) -> f64 {
    // in `f64`: the difference of two `i32` does not always fit in an `i32`
    (f64::from(a.0) - f64::from(b.0)).hypot(f64::from(a.1) - f64::from(b.1))
}

fn floats(args: &str) -> Vec<f64> {
    args.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f64>().ok())
        .collect()
}

fn round(p: (f64, f64)) -> (i32, i32) {
    (p.0.round() as i32, p.1.round() as i32)
}

/// The points of an arc round `center` from the point `from`, `sweep` degrees counterclockwise, in chords of at most `chord` degrees
/// (the first point, `from`, is not in the list).
pub(crate) fn arc_points(
    from: (f64, f64),
    center: (f64, f64),
    sweep: f64,
    chord: f64,
) -> Vec<(f64, f64)> {
    let (dx, dy) = (from.0 - center.0, from.1 - center.1);
    let r = dx.hypot(dy);
    if r == 0.0 || sweep == 0.0 || !sweep.is_finite() || !r.is_finite() {
        return Vec::new();
    }
    // a whole turn at most: a damaged file must not ask for millions of points
    let sweep = sweep.clamp(-360.0, 360.0);
    let a0 = dy.atan2(dx);
    let chord = chord.abs().clamp(0.5, 90.0);
    let n = (sweep.abs() / chord).ceil().max(1.0) as usize;
    (1..=n)
        .map(|k| {
            let a = a0 + sweep.to_radians() * k as f64 / n as f64;
            (center.0 + r * a.cos(), center.1 + r * a.sin())
        })
        .collect()
}

/// The chords of a whole circle that a chord angle (in degrees, the line of the routing configuration; a minus sign only says which way the
/// circle is cut, as in the original program) asks for. A zero gives the usual number.
pub fn segments_for_chord(angle_deg: i32) -> u32 {
    if angle_deg == 0 {
        return SEGMENTS_PER_CIRCLE;
    }
    (360.0 / f64::from(angle_deg.abs()))
        .round()
        .clamp(6.0, 720.0) as u32
}

/// Reads a plotter file; the arcs and the circles are cut into `SEGMENTS_PER_CIRCLE` chords to a whole circle.
pub fn parse(text: &str) -> Plot {
    parse_with(text, SEGMENTS_PER_CIRCLE)
}

/// Like [`parse`], with the number of chords of a whole circle that the configuration of the machine asks for.
///
/// A file that asks for more than [`MAX_POINTS`] points gives no path at all (half a cut is worse than none) and counts as one ignored command;
/// [`parse_strict`] and [`parse_limited`] refuse it with `EH3D-FORMATS-011`.
pub fn parse_with(text: &str, segments_per_circle: u32) -> Plot {
    read_plot(text, segments_per_circle).unwrap_or_else(|| Plot {
        paths: Vec::new(),
        ignored: 1,
    })
}

/// The reading behind [`parse_with`]; `None` when the file asks for more than [`MAX_POINTS`] points.
fn read_plot(text: &str, segments_per_circle: u32) -> Option<Plot> {
    let mut total = 0usize;
    let default_chord = 360.0 / segments_per_circle.clamp(4, 3600) as f64;
    // the window of the user units (`SC`) and the two plotter points it is laid on (`IP`)
    let (mut sc, mut ip): (Option<[f64; 4]>, Option<[f64; 4]>) = (None, None);
    let mut plot = Plot::default();
    let (mut pen, mut down, mut pos) = (1u8, false, (0i32, 0i32));
    let mut cur: Option<Polyline> = None;
    // `PR` and `PA` set it for every pen command that follows
    let mut relative = false;

    let finish = |cur: &mut Option<Polyline>, plot: &mut Plot| {
        if let Some(p) = cur.take() {
            if p.points.len() > 1 {
                plot.paths.push(p);
            }
        }
    };

    for cmd in text.split([';', '\n', '\r']) {
        let cmd = cmd.trim();
        if cmd.len() < 2 || !cmd.is_char_boundary(2) {
            continue;
        }
        let (op, args) = cmd.split_at(2);
        let op = op.to_ascii_uppercase();
        let f = floats(args);
        // what brings the user units to plotter units: factor x, factor y, offset x, offset y (none while there is no scaling)
        let map = match (sc, ip) {
            (Some(s), Some(i)) if s[1] != s[0] && s[3] != s[2] => {
                let (kx, ky) = ((i[2] - i[0]) / (s[1] - s[0]), (i[3] - i[1]) / (s[3] - s[2]));
                Some((kx, ky, i[0] - s[0] * kx, i[1] - s[2] * ky))
            }
            _ => None,
        };
        match op.as_str() {
            "IN" => {
                finish(&mut cur, &mut plot);
                down = false;
                sc = None;
                ip = None;
                relative = false;
            }
            // the default values: absolute coordinates and no scaling (the two plotter points stay)
            "DF" => {
                finish(&mut cur, &mut plot);
                sc = None;
                relative = false;
            }
            "SP" => {
                finish(&mut cur, &mut plot);
                pen = f.first().copied().unwrap_or(0.0).round().clamp(0.0, 255.0) as u8;
            }
            "SC" => sc = (f.len() >= 4).then(|| [f[0], f[1], f[2], f[3]]),
            "IP" => ip = (f.len() >= 4).then(|| [f[0], f[1], f[2], f[3]]),
            "CI" => {
                // a circle round the pen, whatever the pen does: its own path, and the pen stays where it was
                finish(&mut cur, &mut plot);
                let r = f.first().copied().unwrap_or(0.0) * map.map_or(1.0, |m| m.0.abs());
                let chord = f.get(1).copied().unwrap_or(default_chord);
                if r > 0.0 {
                    let c = (pos.0 as f64, pos.1 as f64);
                    let start = (c.0 + r, c.1);
                    let mut points = vec![round(start)];
                    points.extend(arc_points(start, c, 360.0, chord).into_iter().map(round));
                    total += points.len();
                    if total > MAX_POINTS {
                        return None;
                    }
                    plot.paths.push(Polyline { pen, points });
                }
            }
            "AA" | "AR" => {
                let (cx, cy) = (
                    f.first().copied().unwrap_or(0.0),
                    f.get(1).copied().unwrap_or(0.0),
                );
                let sweep = f.get(2).copied().unwrap_or(0.0);
                let chord = f.get(3).copied().unwrap_or(default_chord);
                let from = (pos.0 as f64, pos.1 as f64);
                let center = if op == "AR" {
                    let (kx, ky) = map.map_or((1.0, 1.0), |m| (m.0, m.1));
                    (from.0 + cx * kx, from.1 + cy * ky)
                } else {
                    map.map_or((cx, cy), |m| (cx * m.0 + m.2, cy * m.1 + m.3))
                };
                let arc = arc_points(from, center, sweep, chord);
                // counted with the pen up too: they are worked out all the same
                total += arc.len();
                if total > MAX_POINTS {
                    return None;
                }
                for p in arc {
                    let to = round(p);
                    if down {
                        cur.get_or_insert_with(|| Polyline {
                            pen,
                            points: vec![pos],
                        })
                        .points
                        .push(to);
                    }
                    pos = to;
                }
                if !down {
                    finish(&mut cur, &mut plot);
                }
            }
            "PU" | "PD" | "PA" | "PR" => {
                let new_down = match op.as_str() {
                    "PU" => false,
                    "PD" => true,
                    _ => down,
                };
                if new_down != down {
                    finish(&mut cur, &mut plot);
                }
                down = new_down;
                match op.as_str() {
                    "PA" => relative = false,
                    "PR" => relative = true,
                    _ => {}
                }
                for pair in f.as_chunks::<2>().0 {
                    let to = match (relative, map) {
                        (true, Some(m)) => {
                            round((pos.0 as f64 + pair[0] * m.0, pos.1 as f64 + pair[1] * m.1))
                        }
                        (true, None) => round((pos.0 as f64 + pair[0], pos.1 as f64 + pair[1])),
                        (false, Some(m)) => round((pair[0] * m.0 + m.2, pair[1] * m.1 + m.3)),
                        (false, None) => round((pair[0], pair[1])),
                    };
                    if down {
                        total += 1;
                        if total > MAX_POINTS {
                            return None;
                        }
                        cur.get_or_insert_with(|| Polyline {
                            pen,
                            points: vec![pos],
                        })
                        .points
                        .push(to);
                    } else {
                        finish(&mut cur, &mut plot);
                    }
                    pos = to;
                }
                if down && f.is_empty() && cur.is_none() {
                    cur = Some(Polyline {
                        pen,
                        points: vec![pos],
                    });
                }
            }
            _ => plot.ignored += 1,
        }
    }
    finish(&mut cur, &mut plot);
    Some(plot)
}

/// One command of a plot with the place where it starts (line and column, both counted from 1, the column in characters).
struct Command<'a> {
    text: &'a str,
    line: usize,
    column: usize,
}

/// The commands of a plot, split where [`parse_with`] splits them (a `;` or a line break), each with the place of its first character that is not a blank.
/// One at a time: a file of nothing but separators would otherwise make a list of many times its size.
fn commands(text: &str) -> impl Iterator<Item = Command<'_>> {
    const ENDS: [char; 3] = [';', '\n', '\r'];
    let (mut line, mut column) = (1usize, 1usize);
    text.split_inclusive(ENDS).map(move |piece| {
        let raw = piece.strip_suffix(ENDS).unwrap_or(piece);
        let blanks = raw.chars().take_while(|c| c.is_whitespace()).count();
        let command = Command {
            text: raw.trim(),
            line,
            column: column + blanks,
        };
        if piece.ends_with('\n') {
            line += 1;
            column = 1;
        } else {
            column += piece.chars().count();
        }
        command
    })
}

/// The commands whose arguments are numbers.
const NUMERIC: [&str; 10] = ["SP", "SC", "IP", "CI", "AA", "AR", "PU", "PD", "PA", "PR"];

/// The commands that move or cut the work and that the reader does not follow (it only counts them in [`Plot::ignored`]).
const UNFOLLOWED: [&str; 22] = [
    "LB", "CP", "EA", "ER", "RA", "RR", "EW", "WG", "PM", "EP", "FP", "AT", "RT", "BZ", "BR", "PE",
    "UC", "RP", "RO", "IW", "IR", "CT",
];

/// The commands that move the pen or cut, and so use the scaling in force.
const DRAWING: [&str; 7] = ["CI", "AA", "AR", "PU", "PD", "PA", "PR"];

/// Whether an unfollowed command changes what is cut: `RO`, `IW`, `IR` and `CT` with no argument (or with the usual value, zero) only put things back.
fn changes_geometry(op: &str, args: &str) -> bool {
    if op == "SM" {
        return !args.trim().is_empty();
    }
    if matches!(op, "RO" | "IW" | "IR" | "CT") {
        let usual = args.trim().is_empty()
            || (matches!(op, "RO" | "CT") && floats(args).first() == Some(&0.0));
        return !usual;
    }
    UNFOLLOWED.contains(&op)
}

/// Whether an `SC` or an `IP` with these arguments is not applied as it is written: it needs no argument (which turns it off) or the four of the two
/// corners; a fifth argument of `SC` other than zero asks for another kind of scaling.
fn misread_scaling(op: &str, f: &[f64]) -> bool {
    if f.is_empty() {
        return false;
    }
    if op == "IP" {
        return f.len() != 4;
    }
    !(f.len() == 4 || (f.len() == 5 && f[4] == 0.0)) || f[0] == f[1] || f[2] == f[3]
}

/// What the reader of a plot ([`parse_with`]) drops or does not follow without a word: a number it cannot read (`EH3D-FORMATS-006`, with the column of the
/// field), the last coordinate of a position command (`PU`, `PD`, `PA`, `PR`) that has no pair (`EH3D-FORMATS-007`, with the column of the command), a command
/// that changes what is cut and is not followed, such as a rotation (`EH3D-FORMATS-012`), and a scaling that is not applied as written (`EH3D-FORMATS-013`:
/// an `SC` or `IP` without its arguments, or user units drawn with no `IP` to lay them on). The reading of a file is the same whether or not this is asked;
/// a clean file gives an empty list. At most [`MAX_FINDINGS`] problems are told.
pub fn diagnose(text: &str) -> Vec<FormatError> {
    let mut found = Vec::new();
    // the user units asked for and the plotter points they are laid on, as the reader keeps them
    let (mut scaled, mut points, mut told) = (false, false, false);
    for cmd in commands(text) {
        if found.len() >= MAX_FINDINGS {
            break;
        }
        if cmd.text.len() < 2 || !cmd.text.is_char_boundary(2) {
            continue;
        }
        let (op, args) = cmd.text.split_at(2);
        let op = op.to_ascii_uppercase();
        let problem = |code| FormatError {
            code,
            line: Some(cmd.line),
            column: Some(cmd.column),
            detail: cmd.text.to_string(),
        };
        if changes_geometry(&op, args) {
            found.push(problem(Code::HpglUnsupportedGeometry));
        }
        match op.as_str() {
            "IN" => (scaled, points, told) = (false, false, false),
            "DF" => (scaled, told) = (false, false),
            _ => {}
        }
        if !NUMERIC.contains(&op.as_str()) {
            continue;
        }
        let first_bad = found.len();
        let (mut numbers, mut at) = (0usize, 0usize);
        let mut field = String::new();
        // the fields are cut at a comma or a blank; `at` is the column (in characters from the start of the command) where the open field began
        let mut close = |field: &mut String, at: usize, found: &mut Vec<FormatError>| {
            if field.is_empty() {
                return;
            }
            if field.parse::<f64>().is_ok() {
                numbers += 1;
            } else if found.len() < MAX_FINDINGS {
                found.push(FormatError {
                    code: Code::HpglBadNumber,
                    line: Some(cmd.line),
                    column: Some(cmd.column + at),
                    detail: field.clone(),
                });
            }
            field.clear();
        };
        for (k, c) in args.chars().enumerate() {
            if c == ',' || c.is_whitespace() {
                close(&mut field, at, &mut found);
            } else {
                if field.is_empty() {
                    at = k + 2;
                }
                field.push(c);
            }
        }
        close(&mut field, at, &mut found);
        if found.len() == first_bad && matches!(op.as_str(), "SC" | "IP") {
            let f = floats(args);
            if op == "SC" {
                (scaled, told) = (f.len() >= 4, false);
            } else {
                points = f.len() >= 4;
            }
            if misread_scaling(&op, &f) {
                found.push(problem(Code::HpglScaling));
                // one word for one mistake: the drawing that follows is not told again
                told = true;
            }
        }
        // an `IP` may still come after the `SC`: the lack of it counts when something is drawn
        if scaled && !points && !told && DRAWING.contains(&op.as_str()) {
            found.push(problem(Code::HpglScaling));
            told = true;
        }
        if found.len() == first_bad
            && matches!(op.as_str(), "PU" | "PD" | "PA" | "PR")
            && numbers % 2 == 1
        {
            found.push(FormatError {
                code: Code::HpglOddCoordinates,
                line: Some(cmd.line),
                column: Some(cmd.column),
                detail: cmd.text.to_string(),
            });
        }
    }
    found
}

/// [`parse_with`], refusing a file that [`diagnose`] finds something in: the first problem is the error. A file that is read without a problem gives
/// exactly the plot of [`parse_with`].
pub fn parse_strict(text: &str, segments_per_circle: u32) -> Result<Plot, FormatError> {
    crate::limits::ReaderLimits::default().guard(text)?;
    match diagnose(text).into_iter().next() {
        Some(problem) => Err(problem),
        None => read_plot(text, segments_per_circle).ok_or_else(too_many_points),
    }
}

/// [`parse_with`] after the check of the size of the file: a file past a hard limit of `limits` is refused with `EH3D-FORMATS-011`, one past a warning
/// limit is read and the verdict says so, so that a program can tell the user.
pub fn parse_limited(
    text: &str,
    segments_per_circle: u32,
    limits: &crate::limits::ReaderLimits,
) -> Result<(Plot, crate::limits::LimitVerdict), FormatError> {
    let verdict = limits.guard(text)?;
    let plot = read_plot(text, segments_per_circle).ok_or_else(too_many_points)?;
    Ok((plot, verdict))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plot_past_the_limit_is_refused_and_a_big_one_is_warned() {
        use crate::limits::{LimitVerdict, ReaderLimits};
        let l = ReaderLimits::from_config(
            "max_bytes = 40
max_lines = 100
warn_bytes = 10
warn_lines = 50
",
        )
        .unwrap();
        let e = parse_limited(&"PU0,0;".repeat(10), 36, &l).unwrap_err();
        assert_eq!(e.code, crate::error::Code::FileTooLarge);
        let (_, v) = parse_limited("PU0,0;PD5,5;", 36, &l).unwrap();
        assert!(matches!(v, LimitVerdict::Warn(_)));
    }

    fn bounds(p: &Plot) -> (i32, i32, i32, i32) {
        let pts: Vec<_> = p
            .paths
            .iter()
            .flat_map(|q| q.points.iter().copied())
            .collect();
        (
            pts.iter().map(|p| p.0).min().unwrap(),
            pts.iter().map(|p| p.1).min().unwrap(),
            pts.iter().map(|p| p.0).max().unwrap(),
            pts.iter().map(|p| p.1).max().unwrap(),
        )
    }

    #[test]
    fn a_circle_is_cut_into_chords_round_the_pen() {
        let p = parse("SP1;PU1000,1000;CI200;");
        assert_eq!(p.paths.len(), 1);
        assert_eq!(p.paths[0].points.len() as u32, SEGMENTS_PER_CIRCLE + 1);
        assert_eq!(bounds(&p), (800, 800, 1200, 1200));
        // closed: it ends where it began
        assert_eq!(p.paths[0].points.first(), p.paths[0].points.last());
        // the chords of the configuration of the machine
        assert_eq!(parse_with("CI200;", 36).paths[0].points.len(), 37);
        // a chord angle in the command is the one that counts
        assert_eq!(parse("CI200,10;").paths[0].points.len(), 37);
    }

    #[test]
    fn an_arc_goes_round_its_centre_from_where_the_pen_is() {
        // from (100,0) a quarter turn counterclockwise round the origin ends at (0,100)
        let p = parse("PU100,0;PD;AA0,0,90;");
        assert_eq!(p.paths.len(), 1);
        assert_eq!(p.paths[0].points.first(), Some(&(100, 0)));
        assert_eq!(p.paths[0].points.last(), Some(&(0, 100)));
        // clockwise
        assert_eq!(
            parse("PU100,0;PD;AA0,0,-90;").paths[0].points.last(),
            Some(&(0, -100))
        );
        // the centre given relative to the pen
        assert_eq!(
            parse("PU100,50;PD;AR-100,-50,90;").paths[0].points.last(),
            Some(&(-50, 100))
        );
        // with the pen up an arc only moves it
        let s = parse("PU100,0;AA0,0,90;PD;PA10,10;");
        assert_eq!(s.paths[0].points.first(), Some(&(0, 100)));
    }

    #[test]
    fn the_scaling_lays_the_user_units_on_the_plotter() {
        // 0..100 user units on the plotter points 0..4000 (40 points each)
        let p = parse("IP0,0,4000,4000;SC0,100,0,100;PU0,0;PD50,50,100,0;");
        assert_eq!(bounds(&p), (0, 0, 4000, 2000));
        // a circle of 10 user units is 400 plotter points
        let c = parse("IP0,0,4000,4000;SC0,100,0,100;PU50,50;CI10;");
        assert_eq!(bounds(&c), (1600, 1600, 2400, 2400));
        // a scaling without the points to lay it on is left alone
        assert_eq!(
            bounds(&parse("SC0,100,0,100;PU0,0;PD50,50;")),
            (0, 0, 50, 50)
        );
    }

    #[test]
    fn the_old_commands_read_as_they_did() {
        let p = parse("IN;SP1;PU0,0;PD400,0,400,800;SP2;PU40,40;PD80,80;");
        assert_eq!(p.paths.len(), 2);
        assert_eq!(p.paths[0].points, vec![(0, 0), (400, 0), (400, 800)]);
        assert_eq!(p.paths[1].pen, 2);
        assert_eq!(p.ignored, 0);
        assert_eq!(parse("LT2;").ignored, 1);
    }

    #[test]
    fn the_chord_angle_of_the_configuration_gives_the_chords_of_a_circle() {
        assert_eq!(segments_for_chord(5), 72);
        assert_eq!(segments_for_chord(-5), 72);
        assert_eq!(segments_for_chord(10), 36);
        assert_eq!(segments_for_chord(0), SEGMENTS_PER_CIRCLE);
        assert_eq!(segments_for_chord(60), 6);
        assert_eq!(segments_for_chord(1), 360);
    }

    #[test]
    fn what_the_reader_drops_is_told_with_its_code_line_and_column() {
        let found = diagnose("IN;\nSP1;PU0,0;PD1,2,3;PA10,x;\n");
        let places: Vec<(Code, Option<usize>, Option<usize>)> =
            found.iter().map(|e| (e.code, e.line, e.column)).collect();
        assert_eq!(
            places,
            [
                (Code::HpglOddCoordinates, Some(2), Some(11)),
                (Code::HpglBadNumber, Some(2), Some(24)),
            ]
        );
        assert_eq!(found[1].detail, "x");
        assert_eq!(
            found[1].to_string(),
            "EH3D-FORMATS-006 line 2 column 24: a number of the plot command cannot be read \"x\""
        );
        // blanks before the command and a Windows line break
        let blanks = diagnose("  PU 5");
        assert_eq!((blanks[0].line, blanks[0].column), (Some(1), Some(3)));
        let windows = diagnose("PU0,0\r\nPD1;");
        assert_eq!((windows[0].line, windows[0].column), (Some(2), Some(1)));
    }

    #[test]
    fn a_clean_plot_reads_the_same_with_or_without_the_check() {
        let text = "IN;SP1;PU0,0;PD400,0,400,800;SP2;PU40,40;PD80,80;LT2;";
        assert!(diagnose(text).is_empty());
        assert_eq!(parse_strict(text, 72).unwrap(), parse_with(text, 72));
        let e = parse_strict("PU0,0;PD5;", 72).unwrap_err();
        assert_eq!(e.code.id(), "EH3D-FORMATS-007");
    }

    #[test]
    fn a_plot_written_as_hpgl_reads_back_the_same() {
        let p = parse("SP1;PU0,0;PD400,0,400,800;SP2;PU40,40;PD80,80,120,40;");
        let back = parse(&p.to_hpgl());
        assert_eq!(back, p);
    }
}
