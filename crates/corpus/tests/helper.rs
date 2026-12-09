// =============================================================================
// EH3D-COMMON - crates/corpus/tests/helper.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
use eh3d_corpus_private::{
    corpus_root_from, files_in, mutate, redacted_label, short_hash, Variant, MAX_FILE_BYTES,
};
use std::fs;

const SAMPLE: &[u8] = b"hola \xc3\xb1\r\nsegunda\nfin\n";

#[test]
fn there_are_ten_variants_with_distinct_names() {
    let mut names: Vec<&str> = Variant::ALL.iter().map(|v| v.name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 10);
}

#[test]
fn the_variants_for_any_bytes_are_not_text_only() {
    for v in Variant::FOR_ANY_BYTES {
        assert!(!v.is_text_only());
    }
    assert!(Variant::Crlf.is_text_only());
    assert!(Variant::Latin1.is_text_only());
}

#[test]
fn empty_and_truncated_copies() {
    assert!(mutate(SAMPLE, Variant::Empty).is_empty());
    assert_eq!(
        mutate(SAMPLE, Variant::TruncatedHalf),
        SAMPLE[..SAMPLE.len() / 2].to_vec()
    );
    assert_eq!(mutate(SAMPLE, Variant::Truncated10), SAMPLE[..10].to_vec());
    assert_eq!(mutate(b"abc", Variant::Truncated10), b"abc".to_vec());
    assert!(mutate(b"", Variant::TruncatedHalf).is_empty());
}

#[test]
fn nul_fill_and_garbage() {
    let nul = mutate(SAMPLE, Variant::NulFill);
    assert_eq!(nul.len(), SAMPLE.len() / 2 + 4096);
    assert!(nul[SAMPLE.len() / 2..].iter().all(|&b| b == 0));
    let tail = mutate(SAMPLE, Variant::TrailingGarbage);
    assert!(tail.starts_with(SAMPLE));
    assert!(tail.len() > SAMPLE.len());
}

#[test]
fn text_variants() {
    assert_eq!(&mutate(SAMPLE, Variant::BomUtf8)[..3], &[0xEF, 0xBB, 0xBF]);
    let crlf = mutate(SAMPLE, Variant::Crlf);
    let text = String::from_utf8(crlf).unwrap();
    assert_eq!(text.matches("\r\n").count(), 3);
    assert_eq!(text.matches('\n').count(), 3);
    let le = mutate(b"ab", Variant::Utf16Le);
    assert_eq!(le, vec![0xFF, 0xFE, b'a', 0, b'b', 0]);
    let be = mutate(b"ab", Variant::Utf16Be);
    assert_eq!(be, vec![0xFE, 0xFF, 0, b'a', 0, b'b']);
    let latin = mutate(b"ab", Variant::Latin1);
    assert!(std::str::from_utf8(&latin).is_err());
    assert!(latin.starts_with(b"ab\n; caf\xe9"));
}

#[test]
fn bytes_that_are_not_utf8_are_read_one_by_one() {
    let out = mutate(&[0xFF, 0x41], Variant::Utf16Le);
    assert_eq!(out, vec![0xFF, 0xFE, 0xFF, 0, 0x41, 0]);
}

#[test]
fn the_hash_is_stable_and_the_label_names_no_file() {
    assert_eq!(short_hash(b""), "811c9dc5");
    assert_eq!(short_hash(b"a"), short_hash(b"a"));
    assert_ne!(short_hash(b"a"), short_hash(b"b"));
    let label = redacted_label(Variant::Crlf, "Panic", b"a");
    assert!(label.starts_with("crlf: Panic ("));
}

#[test]
fn the_root_must_be_a_folder_without_dots() {
    let dir = tempfile::tempdir().unwrap();
    assert!(corpus_root_from(dir.path()).is_some());
    let file = dir.path().join("a.txt");
    fs::write(&file, b"x").unwrap();
    assert!(corpus_root_from(&file).is_none());
    assert!(corpus_root_from(&dir.path().join("..")).is_none());
    assert!(corpus_root_from(std::path::Path::new("")).is_none());
    assert!(corpus_root_from(&dir.path().join("missing")).is_none());
}

#[test]
fn files_are_found_sorted_by_extension_and_never_outside() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("cad").join("deep");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("b.STEP"), b"1").unwrap();
    fs::write(sub.join("a.step"), b"1").unwrap();
    fs::write(sub.join("c.stl"), b"1").unwrap();
    let found = files_in(dir.path(), "cad", "step");
    assert_eq!(found.len(), 2);
    assert!(found[0].ends_with("a.step"));
    assert!(found[1].ends_with("b.STEP"));
    assert!(files_in(dir.path(), "../cad", "step").is_empty());
    assert!(files_in(dir.path(), "missing", "step").is_empty());
}

#[test]
fn the_limit_of_size_is_the_documented_one() {
    assert_eq!(MAX_FILE_BYTES, 64 * 1024 * 1024);
}

#[test]
fn without_the_variable_a_test_is_skipped() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static REACHED: AtomicBool = AtomicBool::new(false);
    // the macro returns from the function, so the line after it never runs when the variable is missing
    fn body() {
        let _root = eh3d_corpus_private::skip_unless_corpus!();
        REACHED.store(true, Ordering::SeqCst);
    }
    body();
    assert_eq!(
        REACHED.load(Ordering::SeqCst),
        eh3d_corpus_private::corpus_root().is_some()
    );
}

#[test]
fn samples_that_prove_nothing_are_named_and_the_others_pass() {
    use eh3d_corpus_private::samples_problem;
    assert!(samples_problem(0, 0)
        .unwrap()
        .contains("no sample was read"));
    assert!(samples_problem(5, 1)
        .unwrap()
        .contains("1 samples could not be read"));
    assert!(samples_problem(3, 0).is_none());
}

#[test]
fn require_samples_passes_with_samples_read() {
    eh3d_corpus_private::require_samples("require_samples_passes_with_samples_read", 2, 0);
}

#[test]
#[should_panic(expected = "no sample was read")]
fn require_samples_fails_when_nothing_was_read() {
    eh3d_corpus_private::require_samples("require_samples_fails_when_nothing_was_read", 0, 0);
}
