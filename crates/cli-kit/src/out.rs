// =============================================================================
// EH3D-COMMON - crates/cli-kit/src/out.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The output of a command, which is never taken for whole when it was cut short.

use std::io::{self, Write};

/// The output of a command. It keeps the first error of a write and the flush at the end is checked, so a result cut short (a full disk, a closed pipe)
/// ends with a failure and is never taken for a whole one.
pub struct CheckedOut<'a> {
    inner: &'a mut dyn Write,
    error: Option<io::Error>,
}

impl<'a> CheckedOut<'a> {
    /// Wraps an output.
    pub fn new(inner: &'a mut dyn Write) -> CheckedOut<'a> {
        CheckedOut { inner, error: None }
    }

    /// The first error of a write, or the error of the last flush; nothing when the whole result was written.
    pub fn finish(mut self) -> io::Result<()> {
        if let Some(error) = self.error.take() {
            return Err(error);
        }
        loop {
            match self.inner.flush() {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                result => return result,
            }
        }
    }

    fn keep<T>(&mut self, result: io::Result<T>) -> io::Result<T> {
        result.map_err(|error| {
            let kind = error.kind();
            // an interrupted write is tried again by the caller: it is not a failure
            if kind == io::ErrorKind::Interrupted {
                return error;
            }
            self.error.get_or_insert(error);
            io::Error::from(kind)
        })
    }
}

impl Write for CheckedOut<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.error.is_some() {
            return Err(io::Error::other("an earlier write failed"));
        }
        let result = self.inner.write(buf);
        self.keep(result)
    }

    fn flush(&mut self) -> io::Result<()> {
        let result = self.inner.flush();
        self.keep(result)
    }
}

/// Runs `body` over a checked output and gives the code it chose, or `failed` when the result could not be written whole (and says so on `err`).
pub fn run_checked(
    out: &mut dyn Write,
    err: &mut dyn Write,
    failed: i32,
    body: impl FnOnce(&mut CheckedOut) -> i32,
) -> i32 {
    let mut checked = CheckedOut::new(out);
    let code = body(&mut checked);
    match checked.finish() {
        Ok(()) => code,
        Err(error) => {
            let _ = writeln!(err, "error: the result could not be written: {error}");
            failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An output that takes `room` bytes and then refuses.
    struct Full {
        room: usize,
        taken: Vec<u8>,
    }

    impl Write for Full {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if self.taken.len() + buf.len() > self.room {
                return Err(io::Error::new(io::ErrorKind::StorageFull, "full"));
            }
            self.taken.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// An output whose first write is interrupted.
    struct Interrupted {
        once: bool,
        taken: Vec<u8>,
    }

    impl Write for Interrupted {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if !self.once {
                self.once = true;
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            self.taken.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn an_interrupted_write_is_not_a_result_cut_short() {
        let mut out = Interrupted {
            once: false,
            taken: Vec::new(),
        };
        let mut err = Vec::new();
        let code = run_checked(&mut out, &mut err, 1, |o| {
            let _ = writeln!(o, "fine");
            0
        });
        assert_eq!((code, out.taken.as_slice()), (0, b"fine\n".as_slice()));
    }

    #[test]
    fn a_whole_result_keeps_the_code_of_the_command() {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run_checked(&mut out, &mut err, 1, |o| {
            let _ = writeln!(o, "fine");
            0
        });
        assert_eq!(
            (code, out.as_slice(), err.len()),
            (0, b"fine\n".as_slice(), 0)
        );
    }

    #[test]
    fn a_result_cut_short_ends_with_the_failure_code_even_if_the_command_ignored_it() {
        let mut full = Full {
            room: 4,
            taken: Vec::new(),
        };
        let mut err = Vec::new();
        let code = run_checked(&mut full, &mut err, 1, |o| {
            // a command that does not look at the result of its print
            let _ = writeln!(o, "this line does not fit");
            let _ = writeln!(o, "and neither does this one");
            0
        });
        assert_eq!(code, 1);
        assert!(String::from_utf8(err)
            .unwrap()
            .contains("could not be written"));
    }

    #[test]
    fn after_the_first_failure_nothing_more_is_written() {
        let mut full = Full {
            room: 3,
            taken: Vec::new(),
        };
        let mut checked = CheckedOut::new(&mut full);
        assert!(checked.write_all(b"toolong").is_err());
        assert!(checked.write_all(b"a").is_err());
        assert!(checked.finish().is_err());
        assert!(full.taken.is_empty());
    }
}
