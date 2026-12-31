// =============================================================================
// EH3D-COMMON - crates/formats/src/dxf.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The drawing of a board in a DXF file (the text form, as every drawing program writes it) turned into the routing paths of a plot: the
//! lines (`LINE`), the polylines of the light kind (`LWPOLYLINE`, with their arcs given as bulges), the arcs (`ARC`) and the circles
//! (`CIRCLE`). Strokes that meet end to end are joined into one path so that the router does not lift between them. The colours and the text mean
//! nothing for a cut and are skipped. What the drawing does not show is left out and counted: the paper space, the invisible entities and the layers
//! that are off or frozen. A shape that would be cut and is not followed (a spline, an ellipse, an old polyline, a block put in place) refuses the file:
//! half an outline must not be cut.

use crate::error::{Code, FormatError};
use crate::hpgl::{
    arc_points, too_many_points, Plot, Polyline, MAX_POINTS, SEGMENTS_PER_CIRCLE, UNIT_MM,
};

/// The file extension of a drawing.
pub const EXTENSION: &str = "dxf";

/// How close the end of a stroke has to be to the start of the next one (mm) to join them.
const JOIN_MM: f64 = 0.005;

/// What the entity being read has collected.
#[derive(Default)]
struct Entity {
    kind: String,
    closed: bool,
    x: f64,
    y: f64,
    x2: f64,
    y2: f64,
    radius: f64,
    start: f64,
    end: f64,
    /// The vertices of a light polyline with the bulge of the stroke that leaves each one.
    vertices: Vec<(f64, f64, f64)>,
    layer: String,
    /// In the paper space (group 67) or invisible (group 60).
    hidden: bool,
    /// The drawing plane is looked at from below (group 230 negative): the X of an arc, a circle or a light polyline is the other way round.
    mirrored: bool,
    /// The line of its name in the file, and the first measure of it that is not a number (its line and text).
    line: usize,
    bad: Option<(usize, String)>,
}

/// The entities that draw a shape and are not followed.
const NOT_FOLLOWED: [&str; 11] = [
    "POLYLINE", "SPLINE", "ELLIPSE", "INSERT", "MLINE", "SOLID", "TRACE", "3DFACE", "RAY", "XLINE",
    "HELIX",
];

/// The millimetres of a drawing unit (`$INSUNITS`); a drawing that does not say is taken to be in millimetres. `None` for a unit that is not known.
fn unit_mm(code: i64) -> Option<f64> {
    Some(match code {
        0 | 4 => 1.0,
        1 => 25.4,
        2 => 304.8,
        5 => 10.0,
        6 => 1000.0,
        8 => 0.000_025_4,
        9 => 0.0254,
        10 => 914.4,
        13 => 0.001,
        14 => 100.0,
        _ => return None,
    })
}

/// The strokes of an entity, each as a list of points in the drawing's own unit; `None` when it has more than `room` points.
fn strokes(e: &Entity, chord: f64, room: usize) -> Option<Vec<Vec<(f64, f64)>>> {
    let out = match e.kind.as_str() {
        "LINE" => vec![vec![(e.x, e.y), (e.x2, e.y2)]],
        "CIRCLE" if e.radius > 0.0 => {
            let start = (e.x + e.radius, e.y);
            let mut p = vec![start];
            p.extend(arc_points(start, (e.x, e.y), 360.0, chord));
            vec![p]
        }
        "ARC" if e.radius > 0.0 => {
            let a0 = e.start.to_radians();
            let start = (e.x + e.radius * a0.cos(), e.y + e.radius * a0.sin());
            let mut sweep = (e.end - e.start).rem_euclid(360.0);
            if sweep == 0.0 {
                sweep = 360.0;
            }
            let mut p = vec![start];
            p.extend(arc_points(start, (e.x, e.y), sweep, chord));
            vec![p]
        }
        "LWPOLYLINE" if e.vertices.len() > 1 => {
            let mut v = e.vertices.clone();
            if e.closed {
                v.push(v[0]);
            }
            let mut pts = vec![(v[0].0, v[0].1)];
            for w in v.windows(2) {
                let (a, b) = ((w[0].0, w[0].1), (w[1].0, w[1].1));
                if w[0].2 == 0.0 {
                    pts.push(b);
                    continue;
                }
                // a bulge is the tangent of a quarter of the angle the stroke turns through (counterclockwise when it is positive)
                let theta = 4.0 * w[0].2.atan();
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let c = dx.hypot(dy);
                if c == 0.0 {
                    continue;
                }
                let d = (c / 2.0) / (theta / 2.0).tan();
                let center = (
                    (a.0 + b.0) / 2.0 - dy / c * d,
                    (a.1 + b.1) / 2.0 + dx / c * d,
                );
                let mut arc = arc_points(a, center, theta.to_degrees(), chord);
                if let Some(last) = arc.last_mut() {
                    *last = b;
                }
                pts.extend(arc);
                // asked at every stroke: a polyline of many bulges is one entity
                if pts.len() > room {
                    return None;
                }
            }
            vec![pts]
        }
        _ => Vec::new(),
    };
    (out.iter().map(Vec::len).sum::<usize>() <= room).then_some(out)
}

/// The outline drawn in the file as the paths of a plot, in plotter units. `segments_per_circle` is how many chords a whole circle is
/// cut into. An error says what cannot be read, with its code (see [`outline_checked`]).
pub fn outline(text: &str, segments_per_circle: u32) -> Result<Plot, String> {
    outline_checked(text, segments_per_circle).map_err(|e| e.to_string())
}

/// Like [`outline`], with the error as a [`FormatError`]: its stable code, the line of the group code that is not a number and its column.
pub fn outline_checked(text: &str, segments_per_circle: u32) -> Result<Plot, FormatError> {
    crate::limits::ReaderLimits::default().guard(text)?;
    let chord = 360.0 / f64::from(segments_per_circle.clamp(4, 3600));
    let lines: Vec<&str> = text.lines().collect();
    let mut pairs: Vec<(i64, &str)> = Vec::with_capacity(lines.len() / 2);
    for (k, c) in lines.chunks(2).enumerate() {
        if let [code, value] = c {
            let number = code.trim().parse::<i64>().map_err(|_| FormatError {
                code: Code::DxfNotDxf,
                line: Some(2 * k + 1),
                column: Some(1 + code.chars().take_while(|c| c.is_whitespace()).count()),
                detail: code.trim().to_string(),
            })?;
            pairs.push((number, value.trim()));
        }
    }
    if pairs.is_empty() {
        return Err(FormatError {
            code: Code::DxfEmpty,
            line: None,
            column: None,
            detail: String::new(),
        });
    }
    let mut mm = 1.0;
    let mut in_entities = false;
    let mut section_open = false;
    let mut cur: Option<Entity> = None;
    let mut done: Vec<Entity> = Vec::new();
    // the layers of the table that are off (a negative colour) or frozen (flag 1)
    let mut off_layers: Vec<String> = Vec::new();
    let mut layer: Option<(String, bool)> = None;
    let mut i = 0;
    while i < pairs.len() {
        let (code, value) = pairs[i];
        i += 1;
        if code == 9 && value.eq_ignore_ascii_case("$INSUNITS") {
            if let Some((70, v)) = pairs.get(i) {
                mm = v
                    .parse::<i64>()
                    .ok()
                    .and_then(unit_mm)
                    .ok_or_else(|| FormatError {
                        code: Code::DxfUnit,
                        line: Some(2 * i + 2),
                        column: None,
                        detail: (*v).to_string(),
                    })?;
            }
            continue;
        }
        if code == 0 {
            if let Some(e) = cur.take() {
                done.push(e);
            }
            if let Some((name, true)) = layer.take() {
                off_layers.push(name);
            }
            if value == "LAYER" && !in_entities {
                layer = Some((String::new(), false));
                continue;
            }
            match value {
                "SECTION" => section_open = true,
                "ENDSEC" => {
                    in_entities = false;
                    section_open = false;
                }
                "EOF" => break,
                other if in_entities => {
                    cur = Some(Entity {
                        kind: other.to_string(),
                        line: 2 * i,
                        ..Default::default()
                    })
                }
                _ => {}
            }
            continue;
        }
        if code == 2 && section_open && value.eq_ignore_ascii_case("ENTITIES") {
            in_entities = true;
            continue;
        }
        if let Some((name, off)) = layer.as_mut() {
            match code {
                2 => *name = value.to_lowercase(),
                62 => *off |= value.parse::<i64>().is_ok_and(|colour| colour < 0),
                70 => *off |= value.parse::<i64>().is_ok_and(|flags| flags & 1 == 1),
                _ => {}
            }
        }
        let Some(e) = cur.as_mut() else { continue };
        let num = value.parse::<f64>().ok().filter(|v| v.is_finite());
        if num.is_none() && matches!(code, 10 | 11 | 20 | 21 | 40 | 42 | 50 | 51) && e.bad.is_none()
        {
            e.bad = Some((2 * i, value.to_string()));
        }
        let num = num.unwrap_or(0.0);
        match code {
            8 => e.layer = value.to_lowercase(),
            60 => e.hidden |= num as i64 == 1,
            67 => e.hidden |= num as i64 == 1,
            230 => e.mirrored = num < 0.0,
            10 => {
                if e.kind == "LWPOLYLINE" {
                    e.vertices.push((num, 0.0, 0.0));
                } else {
                    e.x = num;
                }
            }
            20 => {
                if e.kind == "LWPOLYLINE" {
                    if let Some(v) = e.vertices.last_mut() {
                        v.1 = num;
                    }
                } else {
                    e.y = num;
                }
            }
            42 => {
                if let Some(v) = e.vertices.last_mut() {
                    v.2 = num;
                }
            }
            11 => e.x2 = num,
            21 => e.y2 = num,
            40 => e.radius = num,
            50 => e.start = num,
            51 => e.end = num,
            70 => e.closed = (num as i64) & 1 == 1,
            _ => {}
        }
    }
    if let Some(e) = cur.take() {
        done.push(e);
    }

    // the strokes, joined where one ends where the next begins
    let mut paths: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut total = 0usize;
    let mut ignored = 0usize;
    for e in &done {
        if e.hidden || off_layers.contains(&e.layer) {
            ignored += 1;
            continue;
        }
        if NOT_FOLLOWED.contains(&e.kind.as_str()) {
            return Err(FormatError {
                code: Code::DxfUnsupported,
                line: Some(e.line),
                column: None,
                detail: e.kind.clone(),
            });
        }
        let followed = matches!(e.kind.as_str(), "LINE" | "CIRCLE" | "ARC" | "LWPOLYLINE");
        if let Some((line, text)) = e.bad.as_ref().filter(|_| followed) {
            return Err(FormatError {
                code: Code::DxfBadNumber,
                line: Some(*line),
                column: None,
                detail: text.clone(),
            });
        }
        // the ends of a line are written in the coordinates of the drawing, the other entities in their own plane
        let flip = if e.mirrored && e.kind != "LINE" {
            -mm
        } else {
            mm
        };
        for s in strokes(e, chord, MAX_POINTS - total).ok_or_else(too_many_points)? {
            total += s.len();
            let s: Vec<(f64, f64)> = s.into_iter().map(|(x, y)| (x * flip, y * mm)).collect();
            let (Some(first), Some(_)) = (s.first().copied(), s.last()) else {
                continue;
            };
            match paths.last_mut() {
                Some(p)
                    if p.last()
                        .is_some_and(|l| (l.0 - first.0).hypot(l.1 - first.1) <= JOIN_MM) =>
                {
                    p.extend(s.into_iter().skip(1));
                }
                _ => paths.push(s),
            }
        }
    }
    if paths.is_empty() {
        return Err(FormatError {
            code: Code::DxfNoDrawing,
            line: None,
            column: None,
            detail: String::new(),
        });
    }
    let units = |v: f64| (v / UNIT_MM).round() as i32;
    Ok(Plot {
        paths: paths
            .into_iter()
            .map(|p| Polyline {
                pen: 1,
                points: p.into_iter().map(|(x, y)| (units(x), units(y))).collect(),
            })
            .collect(),
        ignored,
    })
}

/// [`outline`] with the usual number of chords of a circle.
pub fn outline_default(text: &str) -> Result<Plot, String> {
    outline(text, SEGMENTS_PER_CIRCLE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dxf(units: Option<i64>, entities: &str) -> String {
        let header = units.map_or(String::new(), |u| {
            format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n{u}\n0\nENDSEC\n")
        });
        format!("{header}0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n")
    }

    fn line(x: f64, y: f64, x2: f64, y2: f64) -> String {
        format!("0\nLINE\n8\n0\n10\n{x}\n20\n{y}\n11\n{x2}\n21\n{y2}\n")
    }

    #[test]
    fn lines_that_meet_end_to_end_are_one_path_in_plotter_units() {
        let e = [
            line(0.0, 0.0, 50.0, 0.0),
            line(50.0, 0.0, 50.0, 30.0),
            line(50.0, 30.0, 0.0, 30.0),
            line(0.0, 30.0, 0.0, 0.0),
        ]
        .concat();
        let p = outline_default(&dxf(Some(4), &e)).unwrap();
        assert_eq!(p.paths.len(), 1);
        assert_eq!(
            p.paths[0].points,
            vec![(0, 0), (2000, 0), (2000, 1200), (0, 1200), (0, 0)]
        );
        // a line that does not meet the others is a path of its own
        let e2 = [line(0.0, 0.0, 10.0, 0.0), line(20.0, 0.0, 30.0, 0.0)].concat();
        assert_eq!(outline_default(&dxf(None, &e2)).unwrap().paths.len(), 2);
    }

    #[test]
    fn the_units_of_a_drawing_are_taken_or_refused() {
        let end = |units: i64, x: f64| {
            outline_default(&dxf(Some(units), &line(0.0, 0.0, x, 0.0)))
                .map(|p| p.paths[0].points[1])
        };
        // thousandths of an inch and microns
        assert_eq!(end(9, 1000.0), Ok((1016, 0)));
        assert_eq!(end(13, 25_400.0), Ok((1016, 0)));
        assert_eq!(end(0, 25.4), Ok((1016, 0)));
        for unknown in [3, 7, 99, -1] {
            let e = end(unknown, 1.0).unwrap_err();
            assert!(e.starts_with("EH3D-FORMATS-017"), "{unknown}: {e}");
        }
    }

    #[test]
    fn a_measure_that_is_not_a_number_refuses_the_drawing() {
        for bad in ["1O", "nan", "inf", ""] {
            let entity = format!("0\nLINE\n10\n0\n20\n0\n11\n{bad}\n21\n0\n");
            let e = outline_checked(&dxf(Some(4), &entity), 72).unwrap_err();
            assert_eq!((e.code.number(), e.line.is_some()), (18, true), "{bad:?}");
        }
    }

    #[test]
    fn a_shape_that_is_not_followed_refuses_the_drawing() {
        for kind in ["POLYLINE", "SPLINE", "ELLIPSE", "INSERT"] {
            let entities = format!("{}0\n{kind}\n8\n0\n", line(0.0, 0.0, 1.0, 0.0));
            let e = outline_checked(&dxf(Some(4), &entities), 72).unwrap_err();
            assert_eq!((e.code.number(), e.detail.as_str()), (19, kind));
        }
    }

    #[test]
    fn what_the_drawing_does_not_show_is_left_out_and_counted() {
        let layer = |name: &str, colour: i32, flags: i32| {
            format!("0\nLAYER\n2\n{name}\n70\n{flags}\n62\n{colour}\n")
        };
        let tables = format!(
            "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n{}{}{}0\nENDTAB\n0\nENDSEC\n",
            layer("cut", 7, 0),
            layer("Off", -7, 0),
            layer("ice", 7, 1)
        );
        let on = |layer: &str, extra: &str, y: i32| {
            format!("0\nLINE\n8\n{layer}\n{extra}10\n0\n20\n{y}\n11\n10\n21\n{y}\n")
        };
        let entities = [
            on("cut", "", 0),
            on("cut", "67\n1\n", 10),
            on("cut", "60\n1\n", 20),
            on("off", "", 30),
            on("ICE", "", 40),
            "0\nSPLINE\n8\noff\n".to_string(),
        ]
        .concat();
        let file = format!("{tables}{}", dxf(None, &entities));
        let p = outline_default(&file).unwrap();
        assert_eq!(p.paths.len(), 1);
        assert_eq!(p.paths[0].points, vec![(0, 0), (400, 0)]);
        assert_eq!(p.ignored, 5);
    }

    #[test]
    fn an_entity_seen_from_below_is_mirrored() {
        let circle = "0\nCIRCLE\n10\n5\n20\n0\n40\n1\n230\n-1\n";
        let p = outline_default(&dxf(Some(4), circle)).unwrap();
        let b = p.bounds_mm().unwrap();
        assert!(
            (b.0 + 6.0).abs() < 0.05 && (b.2 + 4.0).abs() < 0.05,
            "{b:?}"
        );
    }

    #[test]
    fn inches_are_taken_from_the_header() {
        let p = outline_default(&dxf(Some(1), &line(0.0, 0.0, 1.0, 0.0))).unwrap();
        assert_eq!(p.paths[0].points.last(), Some(&(1016, 0)));
    }

    #[test]
    fn arcs_and_circles_are_cut_into_chords() {
        let arc = "0\nARC\n10\n0\n20\n0\n40\n10\n50\n0\n51\n90\n";
        let p = outline(&dxf(Some(4), arc), 72).unwrap();
        let pts = &p.paths[0].points;
        assert_eq!(pts.first(), Some(&(400, 0)));
        assert_eq!(pts.last(), Some(&(0, 400)));
        assert_eq!(pts.len(), 1 + 18);
        let circle = "0\nCIRCLE\n10\n5\n20\n5\n40\n2\n";
        let c = outline(&dxf(Some(4), circle), 36).unwrap();
        assert_eq!(c.paths[0].points.len(), 37);
        assert_eq!(c.paths[0].points.first(), c.paths[0].points.last());
    }

    #[test]
    fn a_light_polyline_with_a_bulge_has_its_arc() {
        // a half circle of radius 5 from (0,0) to (10,0), then the line back: a closed D shape
        let shape = |bulge: i32| {
            format!(
                "0
LWPOLYLINE
90
2
70
1
10
0
20
0
42
{bulge}
10
10
20
0
"
            )
        };
        // clockwise (a negative bulge) from the left end to the right one goes over the top
        let p = outline(&dxf(Some(4), &shape(-1)), 72).unwrap();
        let b = p.bounds_mm().unwrap();
        assert!(
            (b.0 - 0.0).abs() < 0.01 && (b.2 - 10.0).abs() < 0.01,
            "{b:?}"
        );
        assert!(b.1.abs() < 0.01 && (b.3 - 5.0).abs() < 0.05, "{b:?}");
        assert_eq!(p.paths[0].points.first(), p.paths[0].points.last());
        // counterclockwise (a positive one) goes under it
        let q = outline(&dxf(Some(4), &shape(1)), 72).unwrap();
        let b = q.bounds_mm().unwrap();
        assert!((b.1 + 5.0).abs() < 0.05 && b.3.abs() < 0.01, "{b:?}");
    }

    #[test]
    fn what_is_not_a_drawing_is_refused() {
        assert!(outline_default("").is_err());
        assert!(outline_default("hello\nworld\n").is_err());
        assert!(outline_default(&dxf(None, "0\nTEXT\n1\nhi\n")).is_err());
    }

    #[test]
    fn a_refused_drawing_is_told_with_its_code_line_and_column() {
        // the group code on the third line is not a number; it has two blanks before it
        let e = outline_checked("0\nSECTION\n  ab\nENTITIES\n", 72).unwrap_err();
        assert_eq!(e.code, Code::DxfNotDxf);
        assert_eq!((e.line, e.column), (Some(3), Some(3)));
        assert_eq!(
            e.to_string(),
            "EH3D-FORMATS-003 line 3 column 3: not a DXF file: the group code is not a number \"ab\""
        );
        // the reader that gives a text gives the same words
        assert_eq!(
            outline_default("").unwrap_err(),
            "EH3D-FORMATS-004: the drawing file is empty"
        );
        assert_eq!(
            outline_default(&dxf(None, "0\nTEXT\n1\nhi\n")).unwrap_err(),
            "EH3D-FORMATS-005: the drawing has no lines, arcs or circles"
        );
    }
}
