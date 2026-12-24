// =============================================================================
// EH3D-COMMON - crates/formats/tests/spec_differential.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Synthetic drill and Gerber files with the result that the format gives, for the points where this reader and the reader of EH3D-CORE-LIBS
//! did not agree. The same files are read by both there (`tests/differential_spec.rs` of its parsers).

use eh3d_bungard_formats::error::Code;
use eh3d_bungard_formats::{gerber, ncd};

fn holes(text: &str) -> Vec<(u8, i32, i32)> {
    ncd::parse(text)
        .expect(text)
        .holes
        .iter()
        .map(|h| (h.tool, h.x_mil, h.y_mil))
        .collect()
}

fn left_out(text: &str) -> Vec<usize> {
    ncd::parse(text)
        .expect(text)
        .ignored
        .iter()
        .map(|i| i.line)
        .collect()
}

#[test]
fn a_comment_in_the_body_is_not_a_line_that_cannot_be_read() {
    let text = "M48\nINCH\n;TYPE=PLATED\n%\n; first tool\nT1\n;X9Y9\nX100Y200\nM30\n";
    assert_eq!(holes(text), [(1, 100, 200)]);
}

#[test]
fn a_number_with_a_point_is_a_value_in_the_unit_of_the_header() {
    let file = ncd::parse_declared("M48\nINCH\nT1C0.032\n%\nT1\nX1.5Y0.25\nM30\n").unwrap();
    assert_eq!((file.holes[0].x_mil, file.holes[0].y_mil), (1500, 250));
    // whole numbers after `INCH` alone are still mils, and still told as supposed
    let mixed = "M48\nINCH\n%\nT1\nX1.5Y250\n";
    assert_eq!(holes(mixed), [(1, 1500, 250)]);
    assert_eq!(ncd::diagnose(mixed)[0].code, Code::NcdFormatAssumed);
}

#[test]
fn incremental_coordinates_are_added_to_the_last_position() {
    let g91 = "M48\nMETRIC\n%\nT1\nX25400Y25400\nG91\nX25400\nY-25400\nG90\nX25400Y25400\n";
    assert_eq!(
        holes(g91),
        [
            (1, 1000, 1000),
            (1, 2000, 1000),
            (1, 2000, 0),
            (1, 1000, 1000)
        ]
    );
    let ici = "M48\nMETRIC\nICI,ON\n%\nT1\nX25400Y0\nX25400Y0\n";
    assert_eq!(holes(ici), [(1, 1000, 0), (1, 2000, 0)]);
}

#[test]
fn a_move_with_the_tool_down_is_not_a_hole() {
    let text = "M48\nINCH\n%\nT1\nX100Y100\nG00X500Y500\nM15\nX900Y500\nM17\nG05\nX700\n";
    assert_eq!(holes(text), [(1, 100, 100), (1, 700, 500)]);
    assert_eq!(left_out(text), [6, 7, 8, 9]);
}

#[test]
fn nothing_is_drilled_after_the_end_of_the_program_and_it_is_said() {
    let text = "M48\nINCH\n%\nT1\nX100Y100\nM30\nX200Y200\n";
    assert_eq!(holes(text), [(1, 100, 100)]);
    assert_eq!(left_out(text), [7]);
}

#[test]
fn a_repeated_pattern_a_canned_text_and_a_mirror_are_said() {
    let text = "M48\nINCH\n%\nM80\nT1\nX100Y100\nM02X500Y0\nM97,AB\nM30X0Y0\n";
    assert_eq!(left_out(text), [4, 7, 8]);
}

#[test]
fn tools_defined_in_the_body_and_with_a_decimal_comma_keep_their_diameter() {
    let body = "METRIC\nT1C0.8\nT2F200S3C1,5\n%\nT2\nX2540Y2540\nT01F200\nX0Y0\n";
    let file = ncd::parse(body).unwrap();
    assert_eq!(file.diameters, [(1, 0.8), (2, 1.5)]);
    assert_eq!(file.tools, [2, 1]);
    assert_eq!(file.holes.len(), 2);
    let header = "M48\nMETRIC\nT1F200C0,8\n%\nT1\nX0Y0\n";
    assert_eq!(ncd::parse(header).unwrap().diameters, [(1, 0.8)]);
}

#[test]
fn more_digits_than_the_format_holds_are_refused() {
    let text = "M48\nINCH,TZ\n;FILE_FORMAT=2:4\n%\nT1\nX1234567Y0\n";
    assert_eq!(ncd::parse(text).unwrap_err().line(), 6);
    // zeros in front add nothing
    assert_eq!(holes("M48\nINCH,TZ\n%\nT1\nX0005000Y0\n"), [(1, 500, 0)]);
}

/// The box of the outline in millimetres, to a hundredth.
fn bounds(text: &str) -> (f64, f64, f64, f64) {
    let plot = gerber::outline(text, 64).expect(text);
    let b = plot.bounds_mm().expect("a path");
    let round = |v: f64| (v * 10.0).round() / 10.0;
    (round(b.0), round(b.1), round(b.2), round(b.3))
}

fn refused(text: &str) -> Code {
    gerber::outline_checked(text, 64).expect_err(text).code
}

#[test]
fn the_old_codes_of_the_units_are_followed() {
    let mm = "%FSLAX33Y33*%\nG71*\nX0Y0D02*\nX10000Y10000D01*\nM02*";
    assert_eq!(bounds(mm), (0.0, 0.0, 10.0, 10.0));
    let inch = "%FSLAX24Y24*%\nG70*\nX0Y0D02*\nX10000Y10000D01*\nM02*";
    assert_eq!(bounds(inch), (0.0, 0.0, 25.4, 25.4));
}

#[test]
fn incremental_coordinates_of_an_outline_are_added() {
    let square = "X10000Y0D01*\nX0Y10000D01*\nX-10000Y0D01*\nX0Y-10000D01*\nM02*";
    let fs = format!("%FSLIX33Y33*%\n%MOMM*%\nX0Y0D02*\n{square}");
    assert_eq!(bounds(&fs), (0.0, 0.0, 10.0, 10.0));
    let g91 = format!("%FSLAX33Y33*%\n%MOMM*%\nX0Y0D02*\nG91*\n{square}");
    assert_eq!(bounds(&g91), (0.0, 0.0, 10.0, 10.0));
}

#[test]
fn a_single_quadrant_arc_takes_the_centre_that_makes_a_quarter_at_most() {
    // from (10,0) to (0,10) round the origin, I given without its sign
    let text = "%FSLAX33Y33*%\n%MOMM*%\nG74*\nX10000Y0D02*\nG03*\nX0Y10000I10000J0D01*\nM02*";
    assert_eq!(bounds(text), (0.0, 0.0, 10.0, 10.0));
}

#[test]
fn a_step_and_repeat_draws_every_copy() {
    let text = "%FSLAX33Y33*%\n%MOMM*%\n%SRX3Y2I20.0J15.0*%\nX0Y0D02*\nX10000Y0D01*\nX10000Y5000D01*\n%SR*%\nM02*";
    let plot = gerber::outline(text, 64).unwrap();
    assert_eq!(plot.paths.len(), 6);
    assert_eq!(bounds(text), (0.0, 0.0, 50.0, 20.0));
    // closed by the end of the file, and refused when it cannot be read
    assert_eq!(
        gerber::outline(&text.replace("%SR*%\n", ""), 64)
            .unwrap()
            .paths
            .len(),
        6
    );
    assert_eq!(
        refused(&text.replace("X3Y2I20.0J15.0", "X3")),
        Code::GerberUnsupported
    );
}

#[test]
fn what_is_drawn_inside_a_block_is_not_part_of_the_board_and_a_flash_of_it_is_refused() {
    let head = "%FSLAX33Y33*%\n%MOMM*%\n%ADD10C,0.1*%\n%ABD12*%\nD10*\nX90000Y90000D02*\nX99000Y99000D01*\n%AB*%\n";
    let outline = "D10*\nX0Y0D02*\nX10000Y10000D01*\n";
    assert_eq!(
        bounds(&format!("{head}{outline}M02*")),
        (0.0, 0.0, 10.0, 10.0)
    );
    assert_eq!(
        refused(&format!("{head}{outline}D12*\nX0Y0D03*\nM02*")),
        Code::GerberUnsupported
    );
}

#[test]
fn a_moved_or_mirrored_image_and_an_arc_without_a_centre_are_refused_with_a_code() {
    let line = "%FSLAX33Y33*%\n%MOMM*%\nX0Y0D02*\nX10000Y0D01*\nM02*";
    for command in [
        "%OFA1.0B0*%",
        "%SFA2B1*%",
        "%MIA1B0*%",
        "%IR90*%",
        "%ASAYBX*%",
    ] {
        assert_eq!(
            refused(&format!("{command}\n{line}")),
            Code::GerberUnsupported,
            "{command}"
        );
    }
    for command in [
        "%OFA0B0*%",
        "%SFA1.0B1.0*%",
        "%IR0*%",
        "%ASAXBY*%",
        "%IPPOS*%",
    ] {
        assert_eq!(bounds(&format!("{command}\n{line}")).2, 10.0, "{command}");
    }
    let arc = "%FSLAX33Y33*%\n%MOMM*%\nX0Y0D02*\nG03*\nX10000Y10000D01*\nM02*";
    assert_eq!(refused(arc), Code::GerberUnsupported);
    let long = "%FSLAX24Y24*%\n%MOMM*%\nX0Y0D02*\nX12345678Y0D01*\nM02*";
    assert_eq!(refused(long), Code::GerberBadCoordinate);
}
