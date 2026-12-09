// =============================================================================
// EH3D-COMMON - crates/safepath/tests/reading.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
use std::cell::Cell;
use std::io::{self, Cursor, Read};
use std::path::Path;
use std::rc::Rc;

use eh3d_safepath::{decode_text, read_text_file, read_text_from, SafeCode, UTF8_BOM};

fn code_of_bytes(bytes: &[u8], max: u64) -> SafeCode {
    read_text_from(Cursor::new(bytes.to_vec()), max)
        .expect_err("should be refused")
        .code
}

/// A source with no end that counts what was asked of it.
struct Endless {
    given: Rc<Cell<u64>>,
}

impl Read for Endless {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        buf.fill(b'a');
        self.given.set(self.given.get() + buf.len() as u64);
        Ok(buf.len())
    }
}

/// A source that fails after some bytes.
struct Breaks {
    left: usize,
}

impl Read for Breaks {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 {
            return Err(io::Error::other("the disk went away"));
        }
        let n = self.left.min(buf.len()).min(3);
        buf[..n].fill(b'x');
        self.left -= n;
        Ok(n)
    }
}

/// A source that is interrupted before every byte it gives.
struct Interrupted {
    data: Vec<u8>,
    at: usize,
    interrupt_next: bool,
}

impl Read for Interrupted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.interrupt_next {
            self.interrupt_next = false;
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        self.interrupt_next = true;
        if self.at >= self.data.len() || buf.is_empty() {
            return Ok(0);
        }
        buf[0] = self.data[self.at];
        self.at += 1;
        Ok(1)
    }
}

#[test]
fn plain_text_is_read_whole() {
    assert_eq!(decode_text(b"").unwrap(), "");
    assert_eq!(decode_text(b"hello").unwrap(), "hello");
    assert_eq!(
        decode_text("ñandú 日本語 \u{1F600}".as_bytes()).unwrap(),
        "ñandú 日本語 \u{1F600}"
    );
    assert_eq!(
        decode_text(b"line1\r\nline2\n").unwrap(),
        "line1\r\nline2\n"
    );
    assert_eq!(decode_text(b"with\0nul").unwrap(), "with\0nul");
}

#[test]
fn one_byte_order_mark_at_the_start_is_taken_away() {
    assert_eq!(decode_text(&UTF8_BOM).unwrap(), "");
    assert_eq!(decode_text(b"\xEF\xBB\xBF{\"a\":1}").unwrap(), "{\"a\":1}");
    assert_eq!(decode_text(b"\xEF\xBB\xBFa").unwrap(), "a");
    // only the first: the second is a character of the text
    assert_eq!(
        decode_text(b"\xEF\xBB\xBF\xEF\xBB\xBFa").unwrap(),
        "\u{feff}a"
    );
    // in the middle it is a character too
    assert_eq!(decode_text(b"a\xEF\xBB\xBFb").unwrap(), "a\u{feff}b");
}

#[test]
fn bytes_that_are_not_utf8_are_refused_with_one_code_and_say_where() {
    let cases: [&[u8]; 12] = [
        b"\xFF",
        b"\xFE\xFF",
        b"\xFF\xFEa\x00",
        b"a\xC0\x80",
        b"\xC3",
        b"\xE2\x82",
        b"\xF0\x9F\x98",
        b"\xED\xA0\x80",
        b"\xF4\x90\x80\x80",
        b"abc\x80def",
        b"\xEF\xBB",
        b"\xEF\xBB\xBF\xFF",
    ];
    for bytes in cases {
        let error = decode_text(bytes).unwrap_err();
        assert_eq!(error.code, SafeCode::NotUtf8, "{bytes:?}");
        assert!(error.detail.contains("byte"), "{}", error.detail);
        assert_eq!(code_of_bytes(bytes, 100), SafeCode::NotUtf8);
    }
    assert!(decode_text(b"abc\x80def")
        .unwrap_err()
        .detail
        .ends_with("byte 3"));
    // the offset counts the byte order mark that was taken away
    assert!(decode_text(b"\xEF\xBB\xBFab\xFF")
        .unwrap_err()
        .detail
        .ends_with("byte 5"));
    // the detail never repeats the content
    assert!(!decode_text(b"secret\xFF")
        .unwrap_err()
        .detail
        .contains("secret"));
}

#[test]
fn utf16_files_are_refused_not_guessed() {
    let mut le = vec![0xFF, 0xFE];
    le.extend("ab".encode_utf16().flat_map(u16::to_le_bytes));
    let mut be = vec![0xFE, 0xFF];
    be.extend("ab".encode_utf16().flat_map(u16::to_be_bytes));
    assert_eq!(code_of_bytes(&le, 100), SafeCode::NotUtf8);
    assert_eq!(code_of_bytes(&be, 100), SafeCode::NotUtf8);
}

#[test]
fn the_limit_counts_the_bytes_of_the_file_and_the_mark_is_one_of_them() {
    assert_eq!(
        read_text_from(Cursor::new(b"abcd".to_vec()), 4).unwrap(),
        "abcd"
    );
    assert_eq!(code_of_bytes(b"abcde", 4), SafeCode::TooLarge);
    assert_eq!(
        read_text_from(Cursor::new(b"\xEF\xBB\xBFabc".to_vec()), 6).unwrap(),
        "abc"
    );
    assert_eq!(code_of_bytes(b"\xEF\xBB\xBFabc", 5), SafeCode::TooLarge);
    assert_eq!(read_text_from(Cursor::new(Vec::new()), 1).unwrap(), "");
    assert_eq!(read_text_from(Cursor::new(b"a".to_vec()), 1).unwrap(), "a");
    assert_eq!(code_of_bytes(b"ab", 1), SafeCode::TooLarge);
    // too large wins over not UTF-8: the rest is not looked at
    assert_eq!(
        code_of_bytes(b"\xFF\xFF\xFF\xFF\xFF", 4),
        SafeCode::TooLarge
    );
    assert_eq!(
        read_text_from(Cursor::new(b"abc".to_vec()), u64::MAX).unwrap(),
        "abc"
    );
}

#[test]
fn a_limit_of_zero_is_a_mistake_and_nothing_is_read() {
    let given = Rc::new(Cell::new(0));
    let source = Endless {
        given: Rc::clone(&given),
    };
    assert_eq!(
        read_text_from(source, 0).unwrap_err().code,
        SafeCode::InvalidLimit
    );
    assert_eq!(given.get(), 0);
    assert_eq!(code_of_bytes(b"", 0), SafeCode::InvalidLimit);
    assert_eq!(
        read_text_file(Path::new("does-not-matter"), 0)
            .unwrap_err()
            .code,
        SafeCode::InvalidLimit
    );
}

#[test]
fn a_source_with_no_end_is_cut_one_byte_after_the_limit() {
    for limit in [1u64, 2, 7, 100, 4096, 70_000] {
        let given = Rc::new(Cell::new(0));
        let source = Endless {
            given: Rc::clone(&given),
        };
        let error = read_text_from(source, limit).unwrap_err();
        assert_eq!(error.code, SafeCode::TooLarge, "limit {limit}");
        // the reads come in blocks, but the source is asked for no more than one more byte than the limit allows
        assert!(given.get() > limit, "limit {limit}: {}", given.get());
        assert!(
            given.get() <= limit + 1 + 8192,
            "limit {limit}: {}",
            given.get()
        );
    }
}

#[test]
fn a_failing_source_gives_the_unreadable_code_and_an_interrupted_one_is_retried() {
    let error = read_text_from(Breaks { left: 7 }, 100).unwrap_err();
    assert_eq!(error.code, SafeCode::Unreadable);
    assert!(error.detail.contains("disk"), "{}", error.detail);
    let source = Interrupted {
        data: b"through the interruptions".to_vec(),
        at: 0,
        interrupt_next: true,
    };
    assert_eq!(
        read_text_from(source, 100).unwrap(),
        "through the interruptions"
    );
}

#[test]
fn a_regular_file_is_read_with_or_without_the_mark() {
    let folder = tempfile::tempdir().unwrap();
    let plain = folder.path().join("plain.txt");
    std::fs::write(&plain, "hello\nñ").unwrap();
    assert_eq!(read_text_file(&plain, 100).unwrap(), "hello\nñ");
    let marked = folder.path().join("marked.json");
    std::fs::write(&marked, b"\xEF\xBB\xBF{\"k\":\"v\"}").unwrap();
    assert_eq!(read_text_file(&marked, 100).unwrap(), "{\"k\":\"v\"}");
    let empty = folder.path().join("empty.txt");
    std::fs::write(&empty, b"").unwrap();
    assert_eq!(read_text_file(&empty, 1).unwrap(), "");
}

#[test]
fn a_file_over_the_limit_is_refused_by_its_size_and_one_at_the_limit_is_read() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("big.txt");
    std::fs::write(&file, [b'a'; 1000]).unwrap();
    assert_eq!(read_text_file(&file, 1000).unwrap().len(), 1000);
    let error = read_text_file(&file, 999).unwrap_err();
    assert_eq!(error.code, SafeCode::TooLarge);
    assert!(error.detail.contains("1000"), "{}", error.detail);
    assert_eq!(
        read_text_file(&file, 1).unwrap_err().code,
        SafeCode::TooLarge
    );
}

#[test]
fn a_file_that_is_not_utf8_gives_its_code() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("latin1.txt");
    std::fs::write(&file, b"caf\xE9").unwrap();
    let error = read_text_file(&file, 100).unwrap_err();
    assert_eq!(error.code, SafeCode::NotUtf8);
    assert!(error.detail.ends_with("byte 3"), "{}", error.detail);
}

#[test]
fn a_missing_file_is_unreadable_and_a_folder_is_not_a_regular_file() {
    let folder = tempfile::tempdir().unwrap();
    let missing = folder.path().join("missing.txt");
    assert_eq!(
        read_text_file(&missing, 100).unwrap_err().code,
        SafeCode::Unreadable
    );
    assert_eq!(
        read_text_file(folder.path(), 100).unwrap_err().code,
        SafeCode::NotRegularFile
    );
    let inner = folder.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    assert_eq!(
        read_text_file(&inner, 100).unwrap_err().code,
        SafeCode::NotRegularFile
    );
}

#[test]
fn a_file_that_grew_after_it_was_measured_is_cut_at_the_limit() {
    // the size said by the folder is below the limit; what is read is not: the reader is the one that has the last word
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("grows.txt");
    std::fs::write(&file, [b'a'; 10]).unwrap();
    let handle = std::fs::File::open(&file).unwrap();
    let mut appended = std::fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap();
    io::Write::write_all(&mut appended, &[b'b'; 90]).unwrap();
    drop(appended);
    let error = read_text_from(handle, 50).unwrap_err();
    assert_eq!(error.code, SafeCode::TooLarge);
}

#[cfg(unix)]
#[test]
fn devices_and_pipes_are_refused_before_they_are_opened() {
    for device in ["/dev/zero", "/dev/null", "/dev/urandom"] {
        let path = Path::new(device);
        if path.exists() {
            let error = read_text_file(path, 1000).unwrap_err();
            assert_eq!(error.code, SafeCode::NotRegularFile, "{device}");
        }
    }
    let folder = tempfile::tempdir().unwrap();
    let pipe = folder.path().join("pipe");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    if made.is_ok_and(|status| status.success()) {
        // nobody writes into it: opening it for reading would wait for ever
        assert_eq!(
            read_text_file(&pipe, 1000).unwrap_err().code,
            SafeCode::NotRegularFile
        );
    }
}

#[cfg(unix)]
#[test]
fn a_link_to_a_regular_file_is_followed_and_a_link_to_a_device_is_not() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("real.txt");
    std::fs::write(&file, "linked").unwrap();
    let link = folder.path().join("link.txt");
    std::os::unix::fs::symlink(&file, &link).unwrap();
    assert_eq!(read_text_file(&link, 100).unwrap(), "linked");
    if Path::new("/dev/zero").exists() {
        let device_link = folder.path().join("zero.txt");
        std::os::unix::fs::symlink("/dev/zero", &device_link).unwrap();
        assert_eq!(
            read_text_file(&device_link, 100).unwrap_err().code,
            SafeCode::NotRegularFile
        );
    }
}

#[cfg(windows)]
#[test]
fn the_names_of_the_devices_of_windows_are_refused_without_asking_the_system() {
    for name in [
        "NUL",
        "nul",
        "CON",
        "AUX",
        "PRN",
        "COM1",
        "LPT9",
        "NUL.txt",
        "dir\\NUL",
        "C:\\x\\COM3.log",
    ] {
        let error = read_text_file(Path::new(name), 100).unwrap_err();
        assert_eq!(error.code, SafeCode::NotRegularFile, "{name}");
    }
}

#[cfg(not(windows))]
#[test]
fn a_file_named_like_a_device_is_an_ordinary_file_where_the_system_has_no_such_device() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("nul.txt");
    std::fs::write(&file, "ordinary").unwrap();
    assert_eq!(read_text_file(&file, 100).unwrap(), "ordinary");
}
