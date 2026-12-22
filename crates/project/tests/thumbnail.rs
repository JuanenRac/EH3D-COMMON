// =============================================================================
// EH3D-COMMON - crates/project/tests/thumbnail.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The optional thumbnail of a project: what is accepted, what is refused, a project that has none
//! reads and writes as before, and a fuzz run with a fixed seed. Every picture here is made up.

mod support;

use eh3d_container::{ContainerError, PkgCode};
use eh3d_project::thumbnail::{
    check_for_writing, read_thumbnail, validate_png, ThumbnailError, ThumbnailLimits,
    DEFAULT_MAX_BYTES, DEFAULT_MAX_SIDE, HARD_MAX_BYTES, HARD_MAX_SIDE, THUMBNAIL_FILE,
};
use eh3d_project::{BranchUpdate, Checks};
use support::*;
use tempfile::tempdir;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
    out
}

fn header(width: u32, height: u32, depth: u8, color: u8, interlace: u8) -> Vec<u8> {
    let mut data = width.to_be_bytes().to_vec();
    data.extend_from_slice(&height.to_be_bytes());
    data.extend_from_slice(&[depth, color, 0, 0, interlace]);
    data
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// A zlib stream of stored blocks that holds `raw`.
fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut blocks = raw.chunks(60_000).peekable();
    if blocks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    while let Some(block) = blocks.next() {
        out.push(u8::from(blocks.peek().is_none()));
        out.extend_from_slice(&(block.len() as u16).to_le_bytes());
        out.extend_from_slice(&(!(block.len() as u16)).to_le_bytes());
        out.extend_from_slice(block);
    }
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// A valid RGBA picture of `width` x `height`, all transparent.
fn rgba(width: u32, height: u32) -> Vec<u8> {
    let raw = vec![0u8; (height * (width * 4 + 1)) as usize];
    let mut out = SIG.to_vec();
    out.extend(chunk(b"IHDR", &header(width, height, 8, 6, 0)));
    out.extend(chunk(b"IDAT", &zlib_stored(&raw)));
    out.extend(chunk(b"IEND", &[]));
    out
}

fn with_chunk_before_idat(extra: &[u8]) -> Vec<u8> {
    let raw = vec![0u8; 4 * 9];
    let mut out = SIG.to_vec();
    out.extend(chunk(b"IHDR", &header(2, 4, 8, 6, 0)));
    out.extend_from_slice(extra);
    out.extend(chunk(b"IDAT", &zlib_stored(&raw)));
    out.extend(chunk(b"IEND", &[]));
    out
}

fn limits() -> ThumbnailLimits {
    ThumbnailLimits::default()
}

fn message(error: ThumbnailError) -> String {
    error.to_string()
}

#[test]
fn a_small_png_is_accepted_and_says_what_a_decoder_must_produce() {
    let png = rgba(16, 8);
    let info = validate_png(&png, &limits()).unwrap();
    assert_eq!((info.width, info.height), (16, 8));
    assert_eq!((info.color_type, info.bit_depth), (6, 8));
    assert_eq!(info.bytes, png.len());
    assert_eq!(info.raw_len, 8 * (16 * 4 + 1));
    assert_eq!(check_for_writing(&png, &limits()).unwrap(), info);
}

#[test]
fn the_limits_are_settings_with_fixed_ceilings() {
    let defaults = ThumbnailLimits::default();
    assert_eq!(defaults.max_bytes, DEFAULT_MAX_BYTES);
    assert_eq!(defaults.max_side, DEFAULT_MAX_SIDE);
    let huge = ThumbnailLimits {
        max_bytes: u64::MAX,
        max_side: u32::MAX,
    }
    .effective();
    assert_eq!(
        (huge.max_bytes, huge.max_side),
        (HARD_MAX_BYTES, HARD_MAX_SIDE)
    );
    let zero = ThumbnailLimits {
        max_bytes: 0,
        max_side: 0,
    }
    .effective();
    assert_eq!((zero.max_bytes, zero.max_side), (1, 1));
}

#[test]
fn a_file_over_the_byte_limit_or_the_pixel_limit_is_refused() {
    let png = rgba(16, 8);
    let small = ThumbnailLimits {
        max_bytes: png.len() as u64 - 1,
        max_side: 512,
    };
    assert!(matches!(
        validate_png(&png, &small),
        Err(ThumbnailError::TooLarge { .. })
    ));
    let narrow = ThumbnailLimits {
        max_bytes: 1 << 20,
        max_side: 15,
    };
    assert!(matches!(
        validate_png(&png, &narrow),
        Err(ThumbnailError::Dimensions { width: 16, .. })
    ));
    // Above the default side, and a ceiling that no setting raises.
    assert!(matches!(
        validate_png(&rgba(513, 1), &limits()),
        Err(ThumbnailError::Dimensions { .. })
    ));
    let loose = ThumbnailLimits {
        max_bytes: u64::MAX,
        max_side: u32::MAX,
    };
    assert!(matches!(
        validate_png(&rgba(1025, 1), &loose),
        Err(ThumbnailError::Dimensions { .. })
    ));
    for (w, h) in [(0, 4), (4, 0)] {
        let mut png = SIG.to_vec();
        png.extend(chunk(b"IHDR", &header(w, h, 8, 6, 0)));
        png.extend(chunk(b"IDAT", &zlib_stored(&[0])));
        png.extend(chunk(b"IEND", &[]));
        assert!(matches!(
            validate_png(&png, &limits()),
            Err(ThumbnailError::Dimensions { .. })
        ));
    }
}

#[test]
fn a_picture_that_declares_more_than_its_data_can_hold_is_refused() {
    // 1024 x 1024 in four bytes a pixel is about 4 MB of decoded data: 24 bytes cannot hold it.
    let mut png = SIG.to_vec();
    png.extend(chunk(b"IHDR", &header(1024, 1024, 8, 6, 0)));
    let mut stream = vec![0x78, 0x01];
    stream.extend_from_slice(&[0u8; 20]);
    png.extend(chunk(b"IDAT", &stream));
    png.extend(chunk(b"IEND", &[]));
    let loose = ThumbnailLimits {
        max_bytes: 1 << 20,
        max_side: 1024,
    };
    let error = validate_png(&png, &loose).unwrap_err();
    assert!(message(error).contains("too short"), "a bomb is refused");
}

#[test]
fn text_metadata_and_unknown_chunks_are_refused() {
    for kind in [
        b"tEXt", b"zTXt", b"iTXt", b"eXIf", b"iCCP", b"acTL", b"fcTL", b"fdAT", b"bKGD", b"tIME",
        b"zzZz", b"prVt",
    ] {
        let png = with_chunk_before_idat(&chunk(kind, b"Comment\0hello"));
        assert!(
            matches!(
                validate_png(&png, &limits()),
                Err(ThumbnailError::ForbiddenChunk(ref name)) if name.as_bytes() == kind
            ),
            "{}",
            String::from_utf8_lossy(kind)
        );
    }
    // The chunks that only describe how to draw are fine.
    let mut extra = chunk(b"sRGB", &[0]);
    extra.extend(chunk(b"gAMA", &45455u32.to_be_bytes()));
    extra.extend(chunk(b"pHYs", &[0, 0, 11, 19, 0, 0, 11, 19, 1]));
    assert!(validate_png(&with_chunk_before_idat(&extra), &limits()).is_ok());
}

#[test]
fn a_damaged_or_odd_structure_is_refused() {
    let png = rgba(8, 8);
    // Not a PNG, and a cut at every length.
    assert_eq!(validate_png(b"", &limits()), Err(ThumbnailError::NotPng));
    assert_eq!(
        validate_png(b"GIF89a-not-a-png", &limits()),
        Err(ThumbnailError::NotPng)
    );
    for cut in 0..png.len() {
        assert!(
            validate_png(&png[..cut], &limits()).is_err(),
            "cut at {cut}"
        );
    }
    // A wrong CRC in the header and in the data.
    for at in [8 + 8 + 13, png.len() - 1] {
        let mut bad = png.clone();
        bad[at] ^= 0x55;
        assert!(
            matches!(
                validate_png(&bad, &limits()),
                Err(ThumbnailError::BadCrc(_))
            ),
            "crc at {at}"
        );
    }
    // Bytes after the end.
    let mut trailing = png.clone();
    trailing.push(0);
    assert!(message(validate_png(&trailing, &limits()).unwrap_err()).contains("after the end"));
    // No end chunk.
    let open = &png[..png.len() - 12];
    assert_eq!(
        validate_png(open, &limits()),
        Err(ThumbnailError::Truncated)
    );
    // Interlaced, a colour type that does not exist, a depth that does not fit it.
    for (depth, color, interlace) in [(8, 6, 1), (8, 5, 0), (4, 6, 0), (16, 3, 0)] {
        let mut odd = SIG.to_vec();
        odd.extend(chunk(b"IHDR", &header(2, 2, depth, color, interlace)));
        odd.extend(chunk(b"IDAT", &zlib_stored(&[0; 32])));
        odd.extend(chunk(b"IEND", &[]));
        assert!(
            validate_png(&odd, &limits()).is_err(),
            "{depth} {color} {interlace}"
        );
    }
    // The header must come first and only once.
    let mut second = SIG.to_vec();
    second.extend(chunk(b"IDAT", &zlib_stored(&[0])));
    second.extend(chunk(b"IHDR", &header(1, 1, 8, 6, 0)));
    second.extend(chunk(b"IEND", &[]));
    assert!(validate_png(&second, &limits()).is_err());
    let twice = with_chunk_before_idat(&chunk(b"IHDR", &header(2, 4, 8, 6, 0)));
    assert!(validate_png(&twice, &limits()).is_err());
    // Data chunks that are not together, and a zlib header that is not a plain one.
    let mut split = SIG.to_vec();
    split.extend(chunk(b"IHDR", &header(1, 1, 8, 6, 0)));
    let stream = zlib_stored(&[0; 5]);
    split.extend(chunk(b"IDAT", &stream[..4]));
    split.extend(chunk(b"gAMA", &[0, 0, 0, 1]));
    split.extend(chunk(b"IDAT", &stream[4..]));
    split.extend(chunk(b"IEND", &[]));
    assert!(validate_png(&split, &limits()).is_err());
    for head in [[0x79u8, 0x01], [0x78, 0x20], [0x78, 0x02], [0x88, 0x01]] {
        let mut stream = zlib_stored(&[0; 5]);
        stream[0] = head[0];
        stream[1] = head[1];
        let mut odd = SIG.to_vec();
        odd.extend(chunk(b"IHDR", &header(1, 1, 8, 6, 0)));
        odd.extend(chunk(b"IDAT", &stream));
        odd.extend(chunk(b"IEND", &[]));
        assert!(validate_png(&odd, &limits()).is_err(), "{head:?}");
    }
}

#[test]
fn a_palette_picture_needs_its_palette_and_its_transparency_must_fit() {
    let mut png = SIG.to_vec();
    png.extend(chunk(b"IHDR", &header(2, 2, 8, 3, 0)));
    png.extend(chunk(b"PLTE", &[1, 2, 3, 4, 5, 6]));
    png.extend(chunk(b"tRNS", &[255, 0]));
    png.extend(chunk(b"IDAT", &zlib_stored(&[0; 6])));
    png.extend(chunk(b"IEND", &[]));
    assert!(validate_png(&png, &limits()).is_ok());
    let mut missing = SIG.to_vec();
    missing.extend(chunk(b"IHDR", &header(2, 2, 8, 3, 0)));
    missing.extend(chunk(b"IDAT", &zlib_stored(&[0; 6])));
    missing.extend(chunk(b"IEND", &[]));
    assert!(validate_png(&missing, &limits()).is_err());
    let mut long = SIG.to_vec();
    long.extend(chunk(b"IHDR", &header(2, 2, 8, 3, 0)));
    long.extend(chunk(b"PLTE", &[1, 2, 3]));
    long.extend(chunk(b"tRNS", &[255, 0, 9]));
    long.extend(chunk(b"IDAT", &zlib_stored(&[0; 6])));
    long.extend(chunk(b"IEND", &[]));
    assert!(validate_png(&long, &limits()).is_err());
}

fn project_with(dir: &std::path::Path, png: Option<&[u8]>) -> eh3d_project::Project {
    let project = save(
        new_project(dir),
        "pcb",
        pcb_update("rect 40x30"),
        "2000-02-01T00:00:00Z",
    );
    let mut update = meta_update();
    if let Some(png) = png {
        update = update.with_entry(THUMBNAIL_FILE, png);
    }
    save(project, "any", update, "2000-02-02T00:00:00Z")
}

fn error_codes(project: &mut eh3d_project::Project) -> Vec<PkgCode> {
    project
        .diagnose(&Checks::default())
        .iter()
        .filter(|f| f.is_error())
        .map(|f| f.code)
        .collect()
}

#[test]
fn a_project_with_no_thumbnail_reads_and_checks_as_before() {
    let dir = tempdir().unwrap();
    let mut project = project_with(dir.path(), None);
    assert!(read_thumbnail(&mut project, &limits()).unwrap().is_none());
    assert!(error_codes(&mut project).is_empty());
}

#[test]
fn a_thumbnail_is_kept_read_back_and_leaves_the_other_branches_alone() {
    let dir = tempdir().unwrap();
    let before = project_with(dir.path(), None);
    let pcb_hash = before.branch("pcb").unwrap().hash.clone();
    let png = rgba(32, 24);
    let mut after = save(
        before,
        "any",
        meta_update().with_entry(THUMBNAIL_FILE, &png),
        "2000-02-03T00:00:00Z",
    );
    assert_eq!(after.branch("pcb").unwrap().hash, pcb_hash);
    assert!(error_codes(&mut after).is_empty());
    let (info, bytes) = read_thumbnail(&mut after, &limits()).unwrap().unwrap();
    assert_eq!(bytes, png);
    assert_eq!((info.width, info.height), (32, 24));
}

#[test]
fn a_stored_thumbnail_that_is_not_valid_is_found_by_the_check_and_refused_by_the_reader() {
    let dir = tempdir().unwrap();
    let with_text = with_chunk_before_idat(&chunk(b"tEXt", b"Comment\0secret"));
    let mut project = project_with(dir.path(), Some(&with_text));
    assert_eq!(error_codes(&mut project), [PkgCode::BranchRecord]);
    let refused = read_thumbnail(&mut project, &limits()).unwrap_err();
    assert!(
        matches!(&refused, ContainerError::Rejected(v) if v.code == PkgCode::BranchRecord),
        "{refused}"
    );

    // A file that is not a PNG, and a thumbnail over the byte limit.
    let dir = tempdir().unwrap();
    let mut project = project_with(dir.path(), Some(b"MZ-not-a-picture"));
    assert_eq!(error_codes(&mut project), [PkgCode::BranchRecord]);
    let dir = tempdir().unwrap();
    let big = rgba(300, 60);
    let tight = ThumbnailLimits {
        max_bytes: 1000,
        max_side: 512,
    };
    assert!(big.len() > 1000);
    let mut project = project_with(dir.path(), Some(&big));
    assert!(error_codes(&mut project).is_empty());
    assert!(read_thumbnail(&mut project, &tight).is_err());
}

#[test]
fn nothing_else_may_live_in_the_thumbnail_folder() {
    let dir = tempdir().unwrap();
    let update: BranchUpdate = meta_update()
        .with_entry(THUMBNAIL_FILE, &rgba(4, 4))
        .with_entry("thumbnail/second.png", &rgba(4, 4));
    let mut project = save(
        new_project(dir.path()),
        "any",
        update,
        "2000-02-04T00:00:00Z",
    );
    assert_eq!(error_codes(&mut project), [PkgCode::BranchRecord]);
}

/// A small generator with a fixed seed (xorshift), so a failure repeats.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn check_invariants(bytes: &[u8], l: &ThumbnailLimits) {
    if let Ok(info) = validate_png(bytes, l) {
        let e = l.effective();
        assert!(bytes.len() as u64 <= e.max_bytes);
        assert!(info.width >= 1 && info.width <= e.max_side);
        assert!(info.height >= 1 && info.height <= e.max_side);
        assert_eq!(info.bytes, bytes.len());
        assert!(info.raw_len <= u64::from(HARD_MAX_SIDE) * (u64::from(HARD_MAX_SIDE) * 8 + 1));
        assert!(bytes.starts_with(&SIG));
    }
}

#[test]
fn fuzzing_with_a_fixed_seed_never_panics_and_never_accepts_what_breaks_a_rule() {
    let l = limits();
    let valid = rgba(12, 9);
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    // 1. Flips, cuts, insertions and repeats of a valid file.
    for _ in 0..3000 {
        let mut bytes = valid.clone();
        for _ in 0..1 + rng.below(4) {
            match rng.below(4) {
                0 => {
                    let at = rng.below(bytes.len());
                    bytes[at] ^= 1 << rng.below(8);
                }
                1 => bytes.truncate(rng.below(bytes.len() + 1)),
                2 => {
                    let at = rng.below(bytes.len() + 1);
                    bytes.insert(at, rng.next() as u8);
                }
                _ => {
                    let at = rng.below(bytes.len());
                    bytes.remove(at);
                }
            }
            if bytes.is_empty() {
                break;
            }
        }
        check_invariants(&bytes, &l);
    }
    // 2. Chunks that are well formed (the CRC is right) in a random order and with random data.
    let kinds: [&[u8; 4]; 12] = [
        b"IHDR", b"PLTE", b"tRNS", b"IDAT", b"IEND", b"sRGB", b"gAMA", b"cHRM", b"pHYs", b"tEXt",
        b"eXIf", b"zzZz",
    ];
    let mut accepted = 0usize;
    for round in 0..4000 {
        let mut png = SIG.to_vec();
        if round % 5 != 0 {
            let w = 1 + rng.below(40) as u32;
            let h = 1 + rng.below(40) as u32;
            png.extend(chunk(
                b"IHDR",
                &header(w, h, 8, [0, 2, 3, 4, 6][rng.below(5)], 0),
            ));
        }
        for _ in 0..rng.below(7) {
            let kind = kinds[rng.below(kinds.len())];
            let len = rng.below(40);
            let data: Vec<u8> = if kind == b"IDAT" && rng.below(2) == 0 {
                zlib_stored(&vec![0u8; rng.below(3000)])
            } else {
                (0..len).map(|_| rng.next() as u8).collect()
            };
            png.extend(chunk(kind, &data));
        }
        if rng.below(3) != 0 {
            png.extend(chunk(b"IEND", &[]));
        }
        check_invariants(&png, &l);
        if validate_png(&png, &l).is_ok() {
            accepted += 1;
        }
    }
    // A few random files are valid by luck; that is fine, and the rules above held for each one.
    assert!(accepted < 4000);
    // 3. Random bytes after a good signature.
    for _ in 0..1000 {
        let mut bytes = SIG.to_vec();
        bytes.extend((0..rng.below(80)).map(|_| rng.next() as u8));
        check_invariants(&bytes, &l);
    }
}
