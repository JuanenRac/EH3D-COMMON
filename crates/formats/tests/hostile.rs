// =============================================================================
// EH3D-COMMON - crates/formats/tests/hostile.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Files of a few hundred kilobytes that ask for millions of points or of problems.

use eh3d_bungard_formats::{dxf, gerber, hpgl};

fn circles(n: usize) -> String {
    format!(
        "0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
        "0\nCIRCLE\n40\n1\n".repeat(n)
    )
}

fn arcs(n: usize) -> String {
    format!(
        "%FSLAX24Y24*%\n%MOMM*%\nG03*\nX10000Y0D02*\n{}M02*\n",
        "I-1D01*\n".repeat(n)
    )
}

#[test]
fn a_gerber_outline_of_millions_of_points_is_refused() {
    let e = gerber::outline_checked(&arcs(20_000), 3600).unwrap_err();
    assert_eq!(e.code.id(), "EH3D-FORMATS-011", "{e}");
    assert!(gerber::outline_checked(&arcs(1000), 3600).is_ok());
}

#[test]
fn a_drawing_of_millions_of_points_is_refused() {
    let e = dxf::outline_checked(&circles(20_000), 3600).unwrap_err();
    assert_eq!(e.code.id(), "EH3D-FORMATS-011", "{e}");
    assert!(dxf::outline_checked(&circles(1000), 3600).is_ok());
}

#[test]
fn one_polyline_of_many_bulges_is_refused() {
    let vertices = "10\n0\n20\n0\n42\n100\n10\n1\n20\n0\n42\n100\n".repeat(10_000);
    let text = format!("0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n{vertices}0\nENDSEC\n0\nEOF\n");
    let e = dxf::outline_checked(&text, 3600).unwrap_err();
    assert_eq!(e.code.id(), "EH3D-FORMATS-011", "{e}");
}

#[test]
fn a_plot_of_millions_of_points_gives_no_path() {
    let text = "CI9,.5;".repeat(20_000);
    let plot = hpgl::parse(&text);
    assert!(plot.paths.is_empty(), "{} paths", plot.paths.len());
    assert_eq!(plot.ignored, 1);
    let e = hpgl::parse_strict(&text, 72).unwrap_err();
    assert_eq!(e.code.id(), "EH3D-FORMATS-011", "{e}");
    assert_eq!(hpgl::parse(&"CI9,.5;".repeat(100)).paths.len(), 100);
}

#[test]
fn the_length_of_a_cut_past_the_range_of_an_integer_is_right() {
    let plot = hpgl::parse("PU-3000000000,0;PD3000000000,0;");
    // the two ends are held at the ends of the range of an i32
    let mm = plot.cut_length_mm();
    assert!((mm - f64::from(u32::MAX) * 0.025).abs() < 1.0, "{mm}");
}

#[test]
fn the_problems_of_a_plot_are_not_told_without_end() {
    let found = hpgl::diagnose(&format!("PU{}", " a".repeat(100_000)));
    assert_eq!(found.len(), 10_000);
    let found = hpgl::diagnose(&"PU1;".repeat(100_000));
    assert_eq!(found.len(), 10_000);
    // the place of a problem is told as before
    let found = hpgl::diagnose("IN;\r\n  PU1,x;PD2");
    assert_eq!((found[0].line, found[0].column), (Some(2), Some(7)));
    assert_eq!((found[1].line, found[1].column), (Some(2), Some(9)));
}
