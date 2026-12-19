// =============================================================================
// EH3D-COMMON - crates/project/tests/flow_example.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! A whole example of one `.eh3d` file made by five programs one after another: the board
//! (PCB), the case that fits it (CAD), the print of the case (3DP), the cut of the board outline
//! on a plate (LASER) and the milling of a part of the case (CNC). Every program keeps to its own
//! branch, takes what it needs from another one with a reference that remembers the state of its
//! source, and notices when a source changed. All the data is made up for this test and says
//! nothing about any real design. The text of `docs/EXAMPLE_FLOW.md` follows these steps.

mod support;

use std::path::Path;

use eh3d_project::appbranch::{
    conversion_report, counted, extract, list, BranchKit, Conversion, Identity, TAKEN_DIR,
};
use eh3d_project::meta::ORIGIN_DIR;
use support::canon;
use tempfile::tempdir;

const PCB: BranchKit<'static> = BranchKit::new("pcb", "1.0", "pcb.json", "0.1.0");
const CAD: BranchKit<'static> = BranchKit::new("cad", "1.0", "cad.json", "0.1.0");
const PRINT: BranchKit<'static> = BranchKit::new("3dp", "1.0", "3dp.json", "0.1.0");
const LASER: BranchKit<'static> = BranchKit::new("laser", "1.0", "laser.json", "0.1.0");
const CNC: BranchKit<'static> = BranchKit::new("cnc", "1.0", "cnc.json", "0.1.0");

fn json(value: serde_json::Value) -> Vec<u8> {
    canon(&value)
}

fn nothing_wrong(_: &[u8]) -> eh3d_project::appbranch::BranchResult<()> {
    Ok(())
}

/// Step 1: the board program imports a board file of another program (kept byte for byte with
/// its report) and writes its own files.
fn board(path: &Path, outline: &str) {
    let original = b"made up board: outline rect 40x30, two holes".to_vec();
    let report = conversion_report(
        "example-importer",
        "0.1.0",
        "example-board",
        "board.example",
        &original,
        Conversion {
            read: vec![counted("outline", 1, None), counted("holes", 2, None)],
            not_read: vec![counted("silkscreen", 1, Some("not supported"))],
            export_losses: vec![],
        },
    );
    // a name and an identifier are only for a file that is being made
    let identity = if path.exists() {
        Identity::default()
    } else {
        Identity {
            name: Some("Example flow".into()),
            id: Some("00000000-0000-4000-8000-0000000000f1".into()),
        }
    };
    PCB.import(path, &identity, original, &report, |copy, kept| {
        copy.put(
            "board.json",
            json(serde_json::json!({"layers": 2, "original": kept})),
        )?;
        copy.put(
            "outline.json",
            json(serde_json::json!({"outline": outline})),
        )?;
        copy.choose("outline", "outline.json", "outline.json");
        Ok(())
    })
    .unwrap();
}

/// Step 2: the case program takes the outline, and writes the case round it.
fn case(path: &Path) {
    let (taken, _) = CAD
        .take(
            path,
            "pcb",
            "outline.json",
            "outline2d",
            nothing_wrong,
            |copy, taken| copy.set("board_outline", taken),
        )
        .unwrap();
    assert_eq!(taken, format!("{TAKEN_DIR}pcb/outline.json"));
    CAD.update(path, &Identity::default(), |_, copy| {
        copy.put(
            "case.json",
            json(serde_json::json!({"inner": "rect 40x30", "wall_mm": 2, "height_mm": 12})),
        )
    })
    .unwrap();
}

#[test]
fn five_programs_make_one_file_and_each_one_notices_what_changed_before_it() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("flow.eh3d");

    board(&path, "rect 40x30");
    case(&path);
    // 3DP takes the case, LASER takes the outline of the board, CNC takes the case too
    PRINT
        .take(
            &path,
            "cad",
            "case.json",
            "mesh3d",
            nothing_wrong,
            |copy, taken| copy.set("model", taken),
        )
        .unwrap();
    PRINT
        .update(&path, &Identity::default(), |_, copy| {
            copy.put(
                "print.json",
                json(serde_json::json!({"layer_height_mm": 0.2})),
            )
        })
        .unwrap();
    LASER
        .take(
            &path,
            "pcb",
            "outline.json",
            "outline2d",
            nothing_wrong,
            |copy, taken| copy.set("drawing", taken),
        )
        .unwrap();
    LASER
        .update(&path, &Identity::default(), |_, copy| {
            copy.put("cut.json", json(serde_json::json!({"power_percent": 30})))
        })
        .unwrap();
    CNC.take(
        &path,
        "cad",
        "case.json",
        "mesh3d",
        nothing_wrong,
        |copy, taken| copy.set("stock_model", taken),
    )
    .unwrap();
    CNC.update(&path, &Identity::default(), |_, copy| {
        copy.put(
            "part.json",
            json(serde_json::json!({"material": "aluminium"})),
        )
    })
    .unwrap();

    // every program reads its own branch back with nothing out of date and nothing wrong
    for kit in [PCB, CAD, PRINT, LASER, CNC] {
        let (_, copy, warnings) = kit.open(&path).unwrap();
        assert!(warnings.is_empty(), "{}: {warnings:?}", kit.branch);
        assert!(copy.file(kit.manifest).is_some(), "{}", kit.branch);
    }
    // the board keeps the original it was made from, with its report
    let (_, board_copy, _) = PCB.open(&path).unwrap();
    assert_eq!(
        board_copy.file(&format!("{ORIGIN_DIR}board.example")),
        Some(&b"made up board: outline rect 40x30, two holes"[..])
    );
    assert_eq!(
        board_copy.report().unwrap().unwrap().not_read[0].item,
        "silkscreen"
    );
    // and who depends on whom
    let uses = |kit: BranchKit<'_>| -> Vec<String> {
        let (_, copy, _) = kit.open(&path).unwrap();
        copy.depends().iter().map(|d| d.branch.clone()).collect()
    };
    assert!(uses(PCB).is_empty());
    assert_eq!(uses(CAD), ["pcb"]);
    assert_eq!(uses(PRINT), ["cad"]);
    assert_eq!(uses(LASER), ["pcb"]);
    assert_eq!(uses(CNC), ["cad"]);

    // the board changes: the programs that took from it say so, the others do not
    board(&path, "rect 50x30");
    let (_, _, warnings) = CAD.open(&path).unwrap();
    let stale: Vec<&String> = warnings
        .iter()
        .filter(|w| w.starts_with("OUT OF DATE"))
        .collect();
    assert!(
        stale
            .iter()
            .any(|w| w.contains("'cad' was derived from 'pcb'")),
        "{warnings:?}"
    );
    assert!(
        stale
            .iter()
            .any(|w| w.contains("'laser' was derived from 'pcb'")),
        "{warnings:?}"
    );
    assert!(!stale.iter().any(|w| w.contains("'3dp'")), "{warnings:?}");
    let listing = list(&path).unwrap();
    for (id, out_of_date) in [
        ("pcb", false),
        ("cad", true),
        ("laser", true),
        ("3dp", false),
    ] {
        let row = listing.rows.iter().find(|r| r.id == id).unwrap();
        assert_eq!(
            row.notes.contains(&"OUT OF DATE"),
            out_of_date,
            "{id}: {:?}",
            row.notes
        );
    }

    // the case program takes the new outline: it is up to date, and what took from it is not
    case(&path);
    let (_, _, warnings) = PRINT.open(&path).unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("'3dp' was derived from 'cad'")
                || w.contains("'cnc' was derived from 'cad'")),
        "{warnings:?}"
    );
    assert!(
        !warnings
            .iter()
            .any(|w| w.contains("'cad' was derived from 'pcb'")),
        "{warnings:?}"
    );

    // a branch can be taken out of the file on its own
    let out = dir.path().join("cnc");
    assert!(extract(&path, "cnc", &out).unwrap() >= 3);
    assert!(out.join("part.json").is_file());
}
