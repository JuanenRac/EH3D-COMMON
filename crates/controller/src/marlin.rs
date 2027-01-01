// =============================================================================
// EH3D-COMMON - crates/controller/src/marlin.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! Marlin on a serial line: a [`Controller`] of the suite written against the dialect of Marlin 2, and the simulated Marlin it is tried on.
//!
//! Marlin answers `ok` to every line it has taken; it has no state report (the position comes from `M114`), no jog (a jog is a relative
//! move between `G91` and `G90`), no hold that can be resumed (the quick stop `M410` empties the queue) and no numbers for its errors (it
//! says them in words, and this module gives each kind of error a number of its own, 101 and up, so that they are told apart and cannot be
//! mistaken for the numbers of GRBL). Lines can be numbered with a checksum (`N12 G1 X5*97`), and then a line that arrived spoiled is asked
//! for again (`Resend: 12`); with the numbering off, which is how Marlin is usually driven, a spoiled line is executed as it arrived, so the
//! numbering is a choice of the program that drives it (`with_numbering`). The emergency stop is `M112`; a halted Marlin refuses everything but
//! `M999`. Nothing here has run on a real Marlin: the evidence is the simulator.
//!
//! **When the numbers are lost.** A board that restarted, or an answer that never came, leaves the program and the board on different numbers.
//! So after any numbered line that failed the next one is preceded by `M110 N0` again. A board that asks for another line than the one that
//! was just sent (it restarted and its greeting was not heard) gets that line refused with the error 102 and not sent again, and nothing is
//! trusted until a homing. The stop orders (`M410`, `M5` and `M9` of a stop, `M999`, `M112`) go without a number: Marlin takes them whatever
//! line it is waiting for.
//!
//! **The machine position.** `M114` reports the position in the coordinates in force and Marlin does not say how far they are from the
//! machine, so the controller follows it: around every line that changes them without moving (`G92` and `G92.1`, `G53` to `G59.3` on a line of
//! their own, `G10 L`, `M206`, `M428`, `M501`, `M502`) it asks for the position before and after. [`Controller::machine_trusted`] is `true`
//! for an axis only when it was homed through this controller and everything that happened since could be followed. A new controller trusts
//! nothing until the homing. The place of the home that the first clean homing shows is what lets a later homing recover an offset that
//! could not be known. What is lost, and why: an offset set before the first homing, after that homing (whether Marlin keeps it is not
//! documented; a restart of the board recovers); the place after a quick stop, an emergency stop, a halt, disabled motors (`M18`, `M84`),
//! `M92` or a broken link (home again); the offset after a lost answer, a file of the card (`M24`, `M32`) or a stored macro (`M810` to
//! `M819`) (home again); and everything after a restart. Not followed: the offsets of the hotends of a tool change, the bed levelling, and
//! what a person or another program tells the board by another way.
//!
//! **The jog and the travel.** Once the travel is known (given with `with_travel`, or read by `M211` when the program asks for it with
//! [`Controller::max_travel`]) a jog that would leave it is refused whole, with the error 109 ([`E_TRAVEL`]) and before anything is sent
//! (the board would clamp the step, which is not what the person asked for); where the position of the axis cannot be believed (see above)
//! the controller does not judge. The check is on by default and `with_jog_limits(false)` leaves it to the board.
//!
//! **The probe.** `G38.2` is sent as any line and a failed probing is the error 105; the simulated board stops at `surface_z`. The zero of
//! the work after a touch is `G92`, which this controller follows (Marlin does not take `G10 L20` for that).

use std::collections::BTreeMap;
use std::io;
use std::time::{Duration, Instant};

use crate::grbl::{LineTransport, Timeouts, MAX_BUSY_WAIT};
use crate::urgent::{Urgent, UrgentChannel};
use crate::wire::Device;
use crate::{Capabilities, Command, Controller, Error, Family, State, Status, AXES};

/// The numbers of the kinds of error of Marlin.
pub const E_UNKNOWN: u32 = 101;
pub const E_LINE_NUMBER: u32 = 102;
pub const E_CHECKSUM: u32 = 103;
pub const E_HOMING: u32 = 104;
pub const E_PROBE: u32 = 105;
pub const E_HALTED: u32 = 106;
pub const E_THERMAL: u32 = 107;
pub const E_OTHER: u32 = 108;
/// A jog this controller refused because it would leave the travel of the machine (the controller never sent it).
pub const E_TRAVEL: u32 = 109;

/// How many times a line that arrived spoiled is sent again before the program gives up.
pub const MAX_RESENDS: u32 = 3;

/// What a line that was cut short by an urgent stop says (as the GRBL controller of the suite says it).
const INTERRUPTED: &str = "interrupted by an urgent stop";

/// What a controller that restarted by itself is told as.
const RESTARTED: &str =
    "the controller restarted by itself: the position and the modal state are lost";

/// The kind of error a line of Marlin is, with the number of the kind and whether it is an alarm (the machine is halted or in danger) or
/// a refusal of one line. `None` for a line that is not an error.
pub fn classify(line: &str) -> Option<(u32, bool)> {
    let l = line.trim();
    let lower = l.to_ascii_lowercase();
    if lower.starts_with("echo:unknown command") {
        return Some((E_UNKNOWN, false));
    }
    let body = lower
        .strip_prefix("error:")
        .or_else(|| lower.strip_prefix("!!"))?;
    let kind = if body.contains("printer halted") || body.contains("printer stopped") {
        (E_HALTED, true)
    } else if body.contains("mintemp")
        || body.contains("maxtemp")
        || body.contains("thermal runaway")
        || body.contains("heating failed")
    {
        (E_THERMAL, true)
    } else if body.contains("line number") {
        (E_LINE_NUMBER, false)
    } else if body.contains("checksum") {
        (E_CHECKSUM, false)
    } else if body.contains("homing failed") || body.contains("homing error") {
        (E_HOMING, false)
    } else if body.contains("probing failed") || body.contains("probe") {
        (E_PROBE, false)
    } else if l.starts_with("!!") {
        (E_HALTED, true)
    } else {
        (E_OTHER, false)
    };
    Some(kind)
}

/// The XOR of the bytes, as Marlin checks a numbered line.
pub fn checksum(text: &str) -> u8 {
    text.bytes().fold(0, |a, b| a ^ b)
}

/// A line with its number and its checksum (`N12 G1 X5*97`).
pub fn frame(number: u32, text: &str) -> String {
    let body = format!("N{number} {text}");
    format!("{body}*{}", checksum(&body))
}

/// Reads the position of an `M114` answer (`X:10.00 Y:0.00 Z:0.00 E:0.00 Count X:800 ...`): the three axes before the word `Count`.
pub fn parse_position(line: &str) -> Option<[f64; 3]> {
    let head = line.split("Count").next()?;
    let mut found: [Option<f64>; 3] = [None; 3];
    for token in head.split_whitespace() {
        let Some((k, v)) = token.split_once(':') else {
            continue;
        };
        let slot = match k {
            "X" => 0,
            "Y" => 1,
            "Z" => 2,
            _ => continue,
        };
        found[slot] = v.parse::<f64>().ok().filter(|n| n.is_finite());
    }
    match found {
        [Some(x), Some(y), Some(z)] => Some([x, y, z]),
        _ => None,
    }
}

/// Reads the longest travel of an `M211` answer (`Soft endstops: ON Min: X:0.00 ... Max: X:200.00 Y:200.00 Z:180.00`).
pub fn parse_max_travel(line: &str) -> Option<[f64; 3]> {
    let after = line.split("Max:").nth(1)?;
    parse_position(after)
}

/// Reads the shortest and the longest travel of an `M211` answer (`Soft endstops: ON Min: X:0.00 ... Max: X:200.00 Y:200.00 Z:180.00`), as
/// `(min, max)` of each axis; `None` when either end is missing.
pub fn parse_travel(line: &str) -> Option<[(f64, f64); 3]> {
    let after_min = line.split("Min:").nth(1)?;
    let min = parse_position(after_min.split("Max:").next()?)?;
    let max = parse_max_travel(line)?;
    Some([(min[0], max[0]), (min[1], max[1]), (min[2], max[2])])
}

/// Whether a step of `dist` mm from `pos` (machine coordinates, mm) stays inside the `range` of its axis. A step is never cut to fit: it
/// goes whole or it does not go. From outside the travel (the zero was lost) a step towards the inside is allowed as long as it does not
/// pass the far end; one that goes further out is not. Numbers that are not finite refuse the step.
pub fn jog_stays_in(pos: f64, dist: f64, range: (f64, f64)) -> bool {
    const EPS: f64 = 1e-6;
    let (lo, hi) = range;
    if !(pos.is_finite() && dist.is_finite() && lo.is_finite() && hi.is_finite()) || hi < lo {
        return false;
    }
    let target = pos + dist;
    if (lo - EPS..=hi + EPS).contains(&target) {
        return true;
    }
    if pos > hi + EPS {
        target < pos && target >= lo - EPS
    } else if pos < lo - EPS {
        target > pos && target <= hi + EPS
    } else {
        false
    }
}

/// What a line holds, outside its comments, that no controller reads: a letter or a sign that is not ASCII (a typographic minus sign, a full-width
/// digit). Leaving it out would send another order (`Z\u{2212}5` would be sent as `Z5`), so the line is refused.
pub(crate) fn refuse_foreign(line: &str) -> Result<(), Error> {
    let mut depth = 0u32;
    for c in line.chars() {
        match c {
            ';' if depth == 0 => break,
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth > 0 || c.is_ascii() || c.is_whitespace() || c == '\u{feff}' => {}
            c => {
                return Err(Error::Refused(format!(
                    "the line holds the character U+{:04X}, which the controller does not read: nothing of it was sent",
                    u32::from(c)
                )))
            }
        }
    }
    Ok(())
}

/// A line without its comments (`( ... )` and `;` to the end), without anything that is not plain ASCII and without the `*` that starts
/// a checksum and what follows it: what is left is what Marlin is told.
pub(crate) fn clean(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = 0u32;
    for c in line.chars() {
        match c {
            ';' | '*' if depth == 0 => break,
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            c if c.is_ascii() && !c.is_ascii_control() || c == ' ' || c == '\t' => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

fn axis_name(axis: usize) -> Result<char, Error> {
    ['X', 'Y', 'Z']
        .get(axis)
        .copied()
        .ok_or(Error::Unsupported("that axis"))
}

enum Reply {
    Done,
    Resend(u32),
}

/// The axes that Marlin has here (X, Y and Z).
const MARLIN_AXES: usize = 3;

/// An offset smaller than this (mm) is none: `M114` says hundredths.
const NO_OFFSET: f64 = 0.005;

/// The words of a line, upper case: the letter and its number, when it has one (`G92X0 y` is `G` 92, `X` 0 and `Y`). A leading line number
/// is left out.
pub(crate) fn gcode_words(text: &str) -> Vec<(char, Option<f64>)> {
    let mut found: Vec<(char, String)> = Vec::new();
    // the number of the last word may still grow
    let mut open = false;
    for c in text.chars() {
        if c.is_ascii_alphabetic() {
            found.push((c.to_ascii_uppercase(), String::new()));
            open = true;
        } else if let Some((_, number)) = found.last_mut() {
            if open && (c.is_ascii_digit() || "+-.".contains(c)) {
                number.push(c);
            } else {
                // a space may stand between the letter and its number, not inside or after it
                open &= c.is_whitespace() && number.is_empty();
            }
        }
    }
    let mut words: Vec<(char, Option<f64>)> = found
        .into_iter()
        .map(|(letter, number)| (letter, number.parse::<f64>().ok()))
        .collect();
    if matches!(words.first(), Some(('N', Some(_)))) {
        words.remove(0);
    }
    words
}

/// What a line does to what the controller knows about the position.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Effect {
    /// Nothing that has to be followed.
    None,
    /// The coordinates change and the machine does not move: the position before and after tells by how much.
    Offset,
    /// A homing of these axes; `skippable` when Marlin may leave out an axis it trusts (`G28 O`).
    Home {
        axes: [bool; MARLIN_AXES],
        skippable: bool,
    },
    /// These axes are no longer where the controller thinks (stopped short, disabled, rescaled).
    Lose([bool; MARLIN_AXES]),
    /// The coordinates may change in a way that cannot be measured.
    Unknown,
}

/// The axes a line names; all of them when it names none.
fn named_axes(words: &[(char, Option<f64>)]) -> [bool; MARLIN_AXES] {
    let named = ['X', 'Y', 'Z'].map(|a| words.iter().any(|(l, _)| *l == a));
    if named == [false; MARLIN_AXES] {
        [true; MARLIN_AXES]
    } else {
        named
    }
}

/// Reads a line (without comments) for what it does to the position. Marlin takes one command per line (`G53` in front of a move apart).
fn effect(text: &str) -> Effect {
    let words = gcode_words(text);
    let Some(&(letter, Some(code))) = words.first() else {
        return Effect::None;
    };
    let rest = &words[1..];
    let has = |letters: &str| rest.iter().any(|(l, _)| letters.contains(*l));
    let changes = |c: f64| (92.0..93.0).contains(&c) || (54.0..60.0).contains(&c);
    match letter {
        'G' if (92.0..93.0).contains(&code) => {
            // `G92 E0`, the commonest line of a print, touches no axis of the machine
            if has("XYZ") || code != 92.0 || rest.is_empty() {
                Effect::Offset
            } else {
                Effect::None
            }
        }
        'G' if code == 53.0 && rest.iter().any(|(l, _)| *l == 'G') => Effect::None,
        'G' if (53.0..60.0).contains(&code) => {
            if has("XYZ") {
                Effect::Unknown
            } else {
                Effect::Offset
            }
        }
        'G' if code == 10.0 && has("L") => Effect::Offset,
        'G' if code == 28.0 => Effect::Home {
            axes: named_axes(rest),
            skippable: has("O"),
        },
        // a second command on the line that Marlin may or may not take
        'G' if rest
            .iter()
            .any(|(l, n)| *l == 'G' && n.is_some_and(changes)) =>
        {
            Effect::Unknown
        }
        'M' if [206.0, 428.0, 501.0, 502.0].contains(&code) => Effect::Offset,
        'M' if code == 410.0 || code == 112.0 => Effect::Lose([true; MARLIN_AXES]),
        // with `S` it only sets the time of inactivity; with `E` alone it is the extruder
        'M' if (code == 18.0 || code == 84.0) && !has("S") && (has("XYZ") || !has("E")) => {
            Effect::Lose(named_axes(rest))
        }
        'M' if code == 92.0 && has("XYZ") => Effect::Lose(named_axes(rest)),
        'M' if code == 24.0 || code == 32.0 || (810.0..=819.0).contains(&code) => Effect::Unknown,
        _ => Effect::None,
    }
}

/// Marlin over a line transport.
pub struct MarlinController<T: LineTransport> {
    transport: T,
    timeouts: Timeouts,
    busy_max: Duration,
    urgent: UrgentChannel,
    /// Lines are numbered and carry a checksum.
    numbering: bool,
    started: bool,
    next_n: u32,
    /// The lines the last exchange read that were not an answer to it (the data of `M114`, `M211`...).
    capture: Vec<String>,
    /// The offset of the work from the machine, which `G92` and its relatives make and Marlin does not report.
    offset: [f64; AXES],
    /// The offset of the axis is the one in force.
    offset_known: [bool; MARLIN_AXES],
    /// The axis was homed through this controller and has not been lost since.
    homed: [bool; MARLIN_AXES],
    /// Where the home of the axis is in machine coordinates, once a clean homing has shown it.
    home: [Option<f64>; MARLIN_AXES],
    feed: f64,
    spindle_rpm: f64,
    halted: bool,
    /// An urgent stop or a timeout left lines on the way that nobody has read: the next exchange reads them off first.
    resync: bool,
    /// A reset went out and its greeting is expected.
    reset_expected: bool,
    /// The last `G20` or `G21` the program sent: inches are in force.
    inches: bool,
    /// The last `G90` or `G91` the program sent: its moves are relative.
    relative: bool,
    /// The travel of each axis in machine coordinates (minimum, maximum), when it is known: given by the program that drives this controller
    /// ([`MarlinController::with_travel`]) or read by `M211` ([`Controller::max_travel`]).
    travel: Option<[(f64, f64); 3]>,
    /// A jog that would leave `travel` is refused whole (on by default; off only to leave the check to the board).
    jog_limits: bool,
}

impl<T: LineTransport> MarlinController<T> {
    pub fn new(transport: T) -> Self {
        MarlinController {
            transport,
            timeouts: Timeouts::default(),
            busy_max: MAX_BUSY_WAIT,
            urgent: UrgentChannel::new(),
            numbering: false,
            started: false,
            next_n: 1,
            capture: Vec::new(),
            offset: [0.0; AXES],
            offset_known: [true; MARLIN_AXES],
            homed: [false; MARLIN_AXES],
            home: [None; MARLIN_AXES],
            feed: 0.0,
            spindle_rpm: 0.0,
            halted: false,
            resync: false,
            reset_expected: false,
            inches: false,
            relative: false,
            travel: None,
            jog_limits: true,
        }
    }

    /// Tells the controller the travel of the machine (minimum and maximum of each axis, machine coordinates, mm) so that a jog that would
    /// leave it is refused before anything is sent. Without it (and until `M211` is read) a jog is limited by the board alone.
    pub fn with_travel(mut self, travel: [(f64, f64); 3]) -> Self {
        self.travel = Some(travel);
        self
    }

    /// Turns the refusal of a jog past the travel on or off (it is on by default).
    pub fn with_jog_limits(mut self, on: bool) -> Self {
        self.jog_limits = on;
        self
    }

    /// Refuses a step that would leave the travel: only where the travel is known, the position of the axis can be believed, and the check
    /// is on. The position is asked of the board (`M114`) and the offset of the work is added, so the limits are in machine coordinates.
    fn check_jog(&mut self, axis: usize, distance_mm: f64) -> Result<(), Error> {
        let Some(travel) = self.travel.filter(|_| self.jog_limits) else {
            return Ok(());
        };
        if axis >= MARLIN_AXES || !(self.homed[axis] && self.offset_known[axis]) {
            return Ok(());
        }
        // `M114` is taken as mm whatever `G20` says, as the rest of this controller takes it (not tried on a real board)
        let machine = self.work_position()?[axis] + self.offset[axis];
        if jog_stays_in(machine, distance_mm, travel[axis]) {
            return Ok(());
        }
        Err(Error::Refused(format!(
            "error {E_TRAVEL}: a jog of {distance_mm:.3} mm on axis {} would leave the travel {:.3} to {:.3} mm from {machine:.3} mm",
            axis_name(axis).unwrap_or('?'),
            travel[axis].0,
            travel[axis].1
        )))
    }

    /// Numbers the lines and gives each a checksum, so that a line spoiled on the way is asked for again (off by default).
    pub fn with_numbering(mut self, on: bool) -> Self {
        self.numbering = on;
        self
    }

    pub fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// The most a line waits while the controller says it is busy (a limit of zero waits for the ordinary time only).
    pub fn with_busy_limit(mut self, limit: Duration) -> Self {
        self.busy_max = limit;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Whether the controller said it is halted (until `M999` is accepted).
    pub fn halted(&self) -> bool {
        self.halted
    }

    fn link(e: io::Error) -> Error {
        Error::Link(e.to_string())
    }

    /// The board started again: its offsets are gone, and so is the place of the machine.
    fn restarted(&mut self) {
        self.offset = [0.0; AXES];
        self.offset_known = [true; MARLIN_AXES];
        self.homed = [false; MARLIN_AXES];
        self.home = [None; MARLIN_AXES];
        self.inches = false;
        self.relative = false;
        self.spindle_rpm = 0.0;
        // the settings of the soft endstops may not be the same after a start: they are read again
        self.travel = None;
        // and the board waits for line 1 again
        self.started = false;
    }

    /// The machine is no longer where it was thought to be (a homing finds it again).
    fn lose_place(&mut self) {
        self.homed = [false; MARLIN_AXES];
    }

    fn lose_offset(&mut self) {
        self.offset_known = [false; MARLIN_AXES];
    }

    /// The position in the coordinates in force, by `M114`.
    fn work_position(&mut self) -> Result<[f64; 3], Error> {
        self.exchange("M114")?;
        self.capture
            .iter()
            .find_map(|l| parse_position(l))
            .ok_or_else(|| Error::Link("the controller gave no position".to_string()))
    }

    /// Sends a line of the program or of an order, following what it does to the position.
    fn run(&mut self, text: &str) -> Result<(), Error> {
        match effect(text) {
            Effect::None => self.exchange(text),
            Effect::Offset => self.follow_offset(text),
            Effect::Home { axes, skippable } => self.follow_homing(text, axes, skippable),
            Effect::Lose(axes) => {
                for (homed, lost) in self.homed.iter_mut().zip(axes) {
                    *homed &= !lost;
                }
                self.exchange(text)
            }
            Effect::Unknown => {
                self.lose_offset();
                self.exchange(text)
            }
        }
    }

    /// A line that changes the coordinates without moving. When the position cannot be read first, the line is not sent.
    fn follow_offset(&mut self, text: &str) -> Result<(), Error> {
        let before = self.work_position()?;
        let done = self.exchange(text);
        match &done {
            Ok(()) => {}
            Err(Error::Refused(t)) if t == RESTARTED => return done,
            Err(Error::Refused(t)) if t != INTERRUPTED => {}
            Err(_) => {
                self.lose_offset();
                return done;
            }
        }
        // a refused line is measured too: whatever the board did with it is what it reports
        match self.work_position() {
            Ok(after) => {
                for (offset, (was, is)) in self.offset.iter_mut().zip(before.iter().zip(after)) {
                    *offset += was - is;
                }
                done
            }
            Err(e) => {
                if !matches!(&e, Error::Refused(t) if t == RESTARTED) {
                    self.lose_offset();
                }
                done.and(Err(e))
            }
        }
    }

    /// A homing leaves the machine at a fixed place, so what `M114` then says is the offset, whatever Marlin did with the one it had.
    fn follow_homing(
        &mut self,
        text: &str,
        axes: [bool; MARLIN_AXES],
        skippable: bool,
    ) -> Result<(), Error> {
        let none = |offset: f64, known: bool| known && offset.abs() < NO_OFFSET;
        let named = (0..MARLIN_AXES).filter(|&i| axes[i]);
        if skippable {
            // the axis may not have moved at all: nothing is learned, and an offset may or may not have been dropped
            for i in named.clone() {
                if !none(self.offset[i], self.offset_known[i]) {
                    self.offset_known[i] = false;
                }
            }
            return self.exchange(text);
        }
        for i in named.clone() {
            self.homed[i] = false;
        }
        self.exchange(text)?;
        let after = match self.work_position() {
            Ok(after) => after,
            Err(e) => {
                if !matches!(&e, Error::Refused(t) if t == RESTARTED) {
                    for i in named {
                        self.offset_known[i] = false;
                    }
                }
                return Err(e);
            }
        };
        for i in named {
            self.homed[i] = true;
            if let Some(home) = self.home[i] {
                self.offset[i] = home - after[i];
                self.offset_known[i] = true;
            } else if none(self.offset[i], self.offset_known[i]) {
                self.offset[i] = 0.0;
                self.home[i] = Some(after[i]);
            } else {
                self.offset_known[i] = false;
            }
        }
        Ok(())
    }

    fn watched(&self) -> bool {
        self.urgent.handles() > 1
    }

    /// Sends `M5` or `M9` behind a stop. A board built without that output does not know the order, and has nothing to turn off.
    fn tool_off(&mut self, line: &str) -> Result<(), Error> {
        match self.exchange_bare(line) {
            Err(e) if e.code() == Some(E_UNKNOWN) => Ok(()),
            done => done,
        }
    }

    /// The stop: `M410` only stops the motors, so the spindle and the coolant are turned off behind it, whatever the answers are.
    fn stop(&mut self) -> Result<(), Error> {
        let motors = self.quick_stop();
        let spindle = self.tool_off("M5");
        if spindle.is_ok() {
            self.spindle_rpm = 0.0;
        }
        let coolant = self.tool_off("M9");
        motors.and(spindle).and(coolant)
    }

    /// The quick stop: the queue of the board is emptied and the place of the machine is lost.
    fn quick_stop(&mut self) -> Result<(), Error> {
        self.lose_place();
        self.exchange_bare("M410")
    }

    /// Writes what was asked to go out of turn. `Ok(true)` when it ended the job.
    fn flush_urgent(&mut self) -> Result<bool, Error> {
        let mut ended = false;
        for u in self.urgent.take() {
            let bytes: Option<&[u8]> = match u {
                // Marlin has no report that can be asked for out of turn, and no hold that can be resumed: a hold is the quick stop, which
                // is the safe side, and a resume has nothing to resume. The tool goes off behind it, as with `Command::Stop`
                Urgent::Hold | Urgent::StopJob => {
                    self.spindle_rpm = 0.0;
                    Some(b"M410\nM5\nM9\n")
                }
                Urgent::Reset => {
                    self.halted = true;
                    self.spindle_rpm = 0.0;
                    Some(b"M112\n")
                }
                Urgent::Status | Urgent::Resume => None,
            };
            if let Some(b) = bytes {
                self.lose_place();
                self.transport.write_all(b).map_err(Self::link)?;
                self.resync = true;
            }
            ended |= u.ends_job() || (matches!(u, Urgent::Hold));
        }
        Ok(ended)
    }

    /// Before something new is written: what was asked to go out of turn goes first, and when it ended the job nothing follows it.
    fn check_urgent(&mut self) -> Result<(), Error> {
        if self.flush_urgent()? {
            return Err(Error::Refused(INTERRUPTED.to_string()));
        }
        Ok(())
    }

    /// Sends a line that puts a mode of the program back. It goes out even when a stop came in the way: it moves nothing.
    fn restore(&mut self, text: &str) -> Result<(), Error> {
        match self.exchange(text) {
            Err(Error::Refused(t)) if t == INTERRUPTED => self.exchange(text),
            done => done,
        }
    }

    fn read_next(&mut self, left: Duration) -> Result<Option<String>, Error> {
        const POLL: Duration = Duration::from_millis(25);
        if !self.watched() {
            if self.flush_urgent()? {
                return Err(Error::Refused(INTERRUPTED.to_string()));
            }
            return self.transport.read_line(left).map_err(Self::link);
        }
        let end = Instant::now() + left;
        loop {
            if self.flush_urgent()? {
                return Err(Error::Refused(INTERRUPTED.to_string()));
            }
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }
            if let Some(l) = self
                .transport
                .read_line(remaining.min(POLL))
                .map_err(Self::link)?
            {
                return Ok(Some(l));
            }
        }
    }

    /// Reads off what is on the way and belongs to no order.
    fn drain(&mut self) {
        let wait = self.timeouts.line.min(Duration::from_millis(50));
        let mut n = 0;
        while n < 256 {
            match self.transport.read_line(wait) {
                Ok(Some(l)) => {
                    // a start read off here is a start all the same
                    if l.trim() == "start" {
                        self.restarted();
                    }
                    n += 1;
                }
                _ => break,
            }
        }
    }

    /// Waits for the end of the order that was sent: `ok` is done; the errors are told by their kind; the keep-alive lines of a busy controller
    /// start the wait again (until the busy limit); the other lines are kept for whoever asked for data.
    fn wait_reply(&mut self, limit: Duration) -> Result<Reply, Error> {
        let began = Instant::now();
        let mut end = began + limit;
        let mut pending: Option<Error> = None;
        let mut resend: Option<u32> = None;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(pending.unwrap_or(Error::Timeout));
            }
            let Some(raw) = self.read_next(left)? else {
                return Err(pending.unwrap_or(Error::Timeout));
            };
            let l = raw.trim();
            if l == "start" {
                self.restarted();
                if self.reset_expected {
                    self.reset_expected = false;
                    continue;
                }
                self.resync = true;
                return Err(Error::Refused(RESTARTED.to_string()));
            }
            if l == "ok" || l.starts_with("ok ") {
                if let Some(r) = resend {
                    return Ok(Reply::Resend(r));
                }
                if l.len() > 2 {
                    self.capture.push(l.to_string());
                }
                return match pending {
                    Some(e) => Err(e),
                    None => Ok(Reply::Done),
                };
            }
            if let Some(r) = l.strip_prefix("Resend:") {
                resend = r.trim().parse().ok();
                continue;
            }
            if l.starts_with("echo:busy:") {
                if began.elapsed() < self.busy_max {
                    end = Instant::now() + limit;
                }
                continue;
            }
            if let Some((class, alarm)) = classify(l) {
                let e = if alarm {
                    Error::Alarm(format!("alarm {class}: {l}"))
                } else {
                    Error::Refused(format!("error {class}: {l}"))
                };
                if matches!(class, E_HALTED | E_THERMAL) {
                    self.halted = true;
                    self.lose_place();
                    return Err(e);
                }
                pending = Some(e);
                continue;
            }
            self.capture.push(l.to_string());
        }
    }

    /// Whether a line moves the machine (a rapid, a cut, an arc, the homing, a probe). A line of coordinates with no code of its own
    /// repeats the move before it on a board that keeps its motion mode, so it counts as one.
    fn moves(text: &str) -> bool {
        let words = gcode_words(text);
        let motion = |(l, n): &(char, Option<f64>)| {
            *l == 'G'
                && n.is_some_and(|g| {
                    [0.0, 1.0, 2.0, 3.0, 28.0].contains(&g) || (38.0..39.0).contains(&g)
                })
        };
        // `G53` may stand in front of the move
        let skip = usize::from(words.first() == Some(&('G', Some(53.0))));
        let rest = &words[skip..];
        // the words of a `G`, `M` or `T` command are its own: `M92 X80` moves nothing
        let modal = !matches!(rest.first(), Some(('G' | 'M' | 'T', _)))
            && rest.iter().any(|(l, n)| "XYZ".contains(*l) && n.is_some());
        modal || rest.first().is_some_and(motion)
    }

    /// Sends one line and waits for its end. A link that failed leaves nothing certain behind it.
    fn exchange(&mut self, text: &str) -> Result<(), Error> {
        self.exchange_as(text, self.numbering)
    }

    /// [`Self::exchange`] without a number, also when the lines are numbered: a stop must not depend on which line the board waits for.
    fn exchange_bare(&mut self, text: &str) -> Result<(), Error> {
        self.exchange_as(text, false)
    }

    fn exchange_as(&mut self, text: &str, numbered: bool) -> Result<(), Error> {
        let done = self.transmit(text, numbered);
        if matches!(done, Err(Error::Link(_))) {
            self.lose_place();
            self.lose_offset();
        }
        done
    }

    /// Sends one line and waits for its end, asking for it again when it arrived spoiled.
    fn transmit(&mut self, text: &str, numbered: bool) -> Result<(), Error> {
        let limit = if text.trim().to_ascii_uppercase().starts_with("G28") {
            self.timeouts.homing
        } else {
            self.timeouts.line
        };
        self.check_urgent()?;
        if self.resync {
            self.drain();
            self.resync = false;
        }
        if numbered {
            let done = self.transmit_numbered(text, limit);
            if done.is_err() {
                // nobody knows which line the board waits for now: the numbers are set again before the next one
                self.started = false;
            }
            return done;
        }
        self.capture.clear();
        // a stop may have come while the old answers were read off
        self.check_urgent()?;
        self.transport
            .write_all(format!("{text}\n").as_bytes())
            .map_err(Self::link)?;
        let done = self.wait_reply(limit).and_then(|r| match r {
            Reply::Done => Ok(()),
            Reply::Resend(_) => Err(Error::Refused(format!(
                "error {E_LINE_NUMBER}: the controller asked for a line again, and this line has no number"
            ))),
        });
        self.after(text, done)
    }

    /// The next numbered line, with `M110` in front of it when the numbers are not set.
    fn transmit_numbered(&mut self, text: &str, limit: Duration) -> Result<(), Error> {
        if !self.started {
            self.send_numbered("M110 N0", 0, limit)?;
            self.started = true;
            self.next_n = 1;
            // `M110` cut in two on its way is taken and answered twice (it needs no checksum): what the second half said is not the
            // answer to the line that follows
            self.drain();
        }
        self.capture.clear();
        let n = self.next_n;
        self.send_numbered(text, n, limit)?;
        self.next_n = n.wrapping_add(1);
        Ok(())
    }

    fn send_numbered(&mut self, text: &str, n: u32, limit: Duration) -> Result<(), Error> {
        let framed = frame(n, text);
        let mut tries = 0;
        loop {
            self.check_urgent()?;
            self.transport
                .write_all(format!("{framed}\n").as_bytes())
                .map_err(Self::link)?;
            match self.wait_reply(limit) {
                Ok(Reply::Done) => return Ok(()),
                Ok(Reply::Resend(r)) => {
                    // `M110` is taken whatever its number is, so it is only sent again. Any other line the board does not ask for by its
                    // own number means that the board is elsewhere (it restarted): that line is not run on it
                    if n != 0 && r != n {
                        self.lose_place();
                        self.lose_offset();
                        return Err(Error::Refused(format!(
                            "error {E_LINE_NUMBER}: the controller asked for line {r} and this was line {n}: it may have restarted, home again"
                        )));
                    }
                    tries += 1;
                    if tries > MAX_RESENDS {
                        return Err(Error::Refused(format!(
                            "error {E_CHECKSUM}: the line did not arrive after {tries} tries"
                        )));
                    }
                    // a line that was cut in two on its way is answered twice: what the second half said is not the answer to the line
                    // that is sent again
                    self.drain();
                }
                Err(e) => return self.after(text, Err(e)),
            }
        }
    }

    /// Whatever the end of an order was, a move that got no answer is not left running, nor is the tool left turning: the quick stop only stops
    /// the motors, so `M5` and `M9` go behind it, without waiting for answers that may not come.
    fn after(&mut self, text: &str, done: Result<(), Error>) -> Result<(), Error> {
        if done == Err(Error::Timeout) {
            // an answer that comes late must not be taken for the answer to the next line
            self.resync = true;
            if Self::moves(text) {
                self.lose_place();
                if self.transport.write_all(b"M410\nM5\nM9\n").is_ok() {
                    self.spindle_rpm = 0.0;
                }
            }
        }
        done
    }

    fn motion_state(&self) -> State {
        if self.halted {
            State::Alarm
        } else {
            State::Idle
        }
    }
}

impl<T: LineTransport> Controller for MarlinController<T> {
    fn family(&self) -> Family {
        Family::Marlin
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            axes: 3,
            spindle: true,
            spindle_speed: true,
            coolant: true,
            homing: true,
            probe: true,
            jog: true,
            pause: false,
            emergency_stop: true,
            tool_changer: false,
            gcode: true,
            pause_between_lines: true,
        }
    }

    /// `machine_mm` is the best the controller can say; [`Controller::machine_trusted`] says whether it may be believed.
    fn status(&mut self) -> Result<Status, Error> {
        // a pending stop goes out first and the question is still asked
        self.flush_urgent()?;
        let work = self.work_position()?;
        let mut st = Status {
            state: self.motion_state(),
            feed_mm_min: self.feed,
            spindle_rpm: self.spindle_rpm,
            ..Status::default()
        };
        for (i, w) in work.iter().enumerate() {
            st.work_mm[i] = *w;
            st.machine_mm[i] = w + self.offset[i];
        }
        Ok(st)
    }

    fn machine_trusted(&self) -> [bool; AXES] {
        let mut trusted = [false; AXES];
        for (i, t) in trusted.iter_mut().take(MARLIN_AXES).enumerate() {
            *t = self.homed[i] && self.offset_known[i];
        }
        trusted
    }

    fn command(&mut self, command: Command) -> Result<(), Error> {
        // after a stop that was still waiting, only another stop is carried out
        if self.flush_urgent()?
            && !matches!(
                command,
                Command::JogStop | Command::Stop | Command::EmergencyStop
            )
        {
            return Err(Error::Refused(INTERRUPTED.to_string()));
        }
        match command {
            Command::Jog {
                axis,
                distance_mm,
                feed_mm_min,
            } => {
                let a = axis_name(axis)?;
                // a step past the travel is refused whole, before anything is sent
                self.check_jog(axis, distance_mm)?;
                // the distance and the feed are in mm: a program that left inches on would go 25.4 times as far
                let inches = self.inches;
                if inches {
                    self.exchange("G21")?;
                }
                let mode = if self.relative { "G91" } else { "G90" };
                let moved = self.exchange("G91").and_then(|()| {
                    self.exchange(&format!("G1 {a}{distance_mm:.3} F{feed_mm_min:.0}"))
                });
                // the mode of the program comes back whatever happened: a board that did not answer `G91` may have taken it
                let back = self.restore(mode);
                let done = moved.and(back);
                if inches {
                    // the units of the program come back
                    let units = self.restore("G20");
                    return done.and(units);
                }
                done
            }
            Command::JogStop => self.quick_stop(),
            Command::Stop => self.stop(),
            Command::Home(axes) => {
                let mut line = String::from("G28");
                for a in axes {
                    line.push(' ');
                    line.push(axis_name(a)?);
                }
                self.run(&line)
            }
            Command::Pause => Err(Error::Unsupported("pause")),
            Command::Resume => Err(Error::Unsupported("resume")),
            Command::EmergencyStop => {
                self.halted = true;
                self.spindle_rpm = 0.0;
                self.resync = true;
                self.lose_place();
                self.transport.write_all(b"M112\n").map_err(Self::link)
            }
            Command::Unlock => {
                self.exchange_bare("M999")?;
                self.halted = false;
                Ok(())
            }
            Command::ZeroWork(axes) => {
                let axes = if axes.is_empty() { vec![0, 1, 2] } else { axes };
                let mut words = String::new();
                for a in axes {
                    words.push_str(&format!(" {}0", axis_name(a)?));
                }
                self.run(&format!("G92{words}"))
            }
            Command::Spindle { rpm, clockwise } => {
                let line = if rpm <= 0.0 {
                    "M5".to_string()
                } else {
                    format!("{} S{rpm:.0}", if clockwise { "M3" } else { "M4" })
                };
                self.exchange(&line)?;
                self.spindle_rpm = rpm.max(0.0);
                Ok(())
            }
            Command::Coolant(on) => self.exchange(if on { "M8" } else { "M9" }),
        }
    }

    fn send_line(&mut self, line: &str) -> Result<(), Error> {
        refuse_foreign(line)?;
        let text = clean(line);
        if text.is_empty() {
            return Ok(());
        }
        self.run(&text)?;
        // what the program tells the spindle is what the status says
        let words = gcode_words(&text);
        match words.first() {
            Some(&('M', Some(5.0))) => self.spindle_rpm = 0.0,
            Some(&('M', Some(m))) if m == 3.0 || m == 4.0 => {
                if let Some(s) = words.iter().find_map(|&(l, n)| n.filter(|_| l == 'S')) {
                    self.spindle_rpm = s.max(0.0);
                }
            }
            _ => {}
        }
        // the feed of the program is what the status says, and its units are what a jog has to put back. The words are read with or
        // without blanks between them (`G20G1X1`); a line of another command (a message) is not looked at
        if matches!(words.first(), Some(('G' | 'F', _))) {
            let mut feed = None;
            for &(letter, number) in &words {
                match (letter, number) {
                    ('G', Some(20.0)) => self.inches = true,
                    ('G', Some(21.0)) => self.inches = false,
                    ('G', Some(90.0)) => self.relative = false,
                    ('G', Some(91.0)) => self.relative = true,
                    ('F', Some(n)) => feed = Some(n),
                    _ => {}
                }
            }
            if let Some(f) = feed {
                // shown in mm/min
                self.feed = if self.inches { f * 25.4 } else { f };
            }
        }
        Ok(())
    }

    fn max_travel(&mut self) -> Result<Option<[f64; 3]>, Error> {
        self.exchange("M211")?;
        let found = self.capture.iter().find_map(|l| parse_max_travel(l));
        let found = found.filter(|m| m.iter().all(|v| *v > 0.0));
        // the same answer tells where each axis begins: the jog is limited by both ends (a travel that is not given keeps the one known)
        if found.is_some() {
            if let Some(travel) = self.capture.iter().find_map(|l| parse_travel(l)) {
                self.travel = Some(travel);
            }
        }
        Ok(found)
    }

    fn urgent_channel(&self) -> Option<UrgentChannel> {
        Some(self.urgent.clone())
    }
}

/// The simulated Marlin: a point that moves to its target inside the travel, with the dialect of Marlin 2 on the line.
#[derive(Debug)]
pub struct MarlinDevice {
    machine: [f64; 3],
    offset: [f64; 3],
    relative: bool,
    halted: bool,
    last_n: u32,
    rx: Vec<u8>,
    /// How many commands were executed (a line that was asked for again, or refused for its number, does not count).
    count: usize,
    /// The command number N (from 1) answers with this text instead of working: a line that starts with `Error:` is an error that does
    /// not end the command (it is followed by `ok`) unless it says the printer is halted; one that starts with `echo:` is a message.
    pub fail: BTreeMap<usize, String>,
    /// What was executed, in order, as the device had it.
    pub executed: Vec<String>,
    /// The lines that were not a command it knows.
    pub unknown: Vec<String>,
    /// The travel of each axis, from 0 to this many mm (Marlin clamps what goes past it).
    pub travel: [f64; 3],
    /// Where a homing leaves each axis (mm).
    pub home: [f64; 3],
    /// Whether a homing drops the offset of `G92` on the axes it homes (off: the offset stays). Both are tried, as the documentation of
    /// Marlin does not say which one a board does.
    pub homing_clears_offset: bool,
    /// The machine height (mm) of a surface a probe (`G38.2`) touches going down; `None` is nothing within reach (the probing fails).
    pub surface_z: Option<f64>,
    /// The home offsets of `M206` and `M428`.
    home_offset: [f64; 3],
    /// The workspaces of `G54` to `G59.3` (1 to 9); 0 is the machine itself.
    workspaces: [[f64; 3]; 10],
    workspace: usize,
}

impl Default for MarlinDevice {
    fn default() -> Self {
        MarlinDevice::new()
    }
}

impl MarlinDevice {
    pub fn new() -> MarlinDevice {
        MarlinDevice {
            machine: [0.0; 3],
            offset: [0.0; 3],
            relative: false,
            halted: false,
            last_n: 0,
            rx: Vec::new(),
            count: 0,
            fail: BTreeMap::new(),
            executed: Vec::new(),
            unknown: Vec::new(),
            travel: [200.0, 200.0, 100.0],
            home: [0.0; 3],
            homing_clears_offset: false,
            surface_z: None,
            home_offset: [0.0; 3],
            workspaces: [[0.0; 3]; 10],
            workspace: 0,
        }
    }

    /// The board starts again, as after a reset: the offsets of the session are gone and the position is zero. The greeting is not sent
    /// ([`WireLink::push_unsolicited`](crate::wire::WireLink::push_unsolicited) does that).
    pub fn restart(&mut self) {
        self.machine = [0.0; 3];
        self.offset = [0.0; 3];
        self.workspaces = [[0.0; 3]; 10];
        self.workspace = 0;
        self.relative = false;
        self.halted = false;
        self.last_n = 0;
        self.rx.clear();
    }

    /// How far the coordinates in force are from the machine.
    fn shift(&self, ax: usize) -> f64 {
        self.offset[ax] + self.workspaces[self.workspace][ax] - self.home_offset[ax]
    }

    /// The greeting of a start, as the controller prints it when it is reset.
    pub fn greeting() -> &'static [u8] {
        b"start\necho:Marlin 2.1.2.5\necho: Last Updated: 2024-01-01 | Author: (none)\n"
    }

    pub fn position(&self) -> [f64; 3] {
        self.machine
    }

    pub fn halted(&self) -> bool {
        self.halted
    }

    fn work(&self) -> [f64; 3] {
        [
            self.machine[0] - self.shift(0),
            self.machine[1] - self.shift(1),
            self.machine[2] - self.shift(2),
        ]
    }

    /// Takes the number and the checksum off a line. `Err` is what the device answers.
    fn unframe(&mut self, text: &str) -> Result<String, String> {
        let last = self.last_n;
        let resend = |what: &str| {
            format!(
                "Error:{what}, Last Line: {last}\nResend: {}\nok\n",
                last + 1
            )
        };
        let numbered = text
            .strip_prefix('N')
            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
        if !numbered {
            if text.contains('*') {
                return Err(resend("No Line Number with checksum"));
            }
            return Ok(text.to_string());
        }
        let (body, given) = match text.split_once('*') {
            Some((b, c)) => (b, Some(c.trim())),
            None => (text, None),
        };
        match given {
            Some(c) if c.parse::<u8>().ok() != Some(checksum(body)) => {
                return Err(resend("checksum mismatch"));
            }
            None if !text.to_ascii_uppercase().contains("M110") => {
                return Err(resend("No Checksum with line number"));
            }
            _ => {}
        }
        let digits: String = body[1..].chars().take_while(char::is_ascii_digit).collect();
        let Ok(n) = digits.parse::<u32>() else {
            return Err(resend("Line Number is not Last Line Number+1"));
        };
        let rest = body[1 + digits.len()..].trim().to_string();
        let is_m110 = rest.to_ascii_uppercase().starts_with("M110");
        if !is_m110 && n != last + 1 {
            return Err(resend("Line Number is not Last Line Number+1"));
        }
        self.last_n = n;
        if is_m110 {
            // M110 N<n> sets the number the next line must follow
            if let Some(v) = rest
                .to_ascii_uppercase()
                .split_whitespace()
                .find_map(|w| w.strip_prefix('N').and_then(|v| v.parse::<u32>().ok()))
            {
                self.last_n = v;
            }
        }
        Ok(rest)
    }

    fn words(text: &str) -> Vec<(char, f64)> {
        text.split_whitespace()
            .filter_map(|w| {
                let mut c = w.chars();
                let letter = c.next()?.to_ascii_uppercase();
                let rest = c.as_str();
                // a word with no number (`X` in `G28 X`) is there with NaN; a number that is not one is not a word
                let n = if rest.is_empty() {
                    f64::NAN
                } else {
                    rest.parse::<f64>().ok()?
                };
                Some((letter, n))
            })
            .collect()
    }

    fn process(&mut self, raw: &str) -> String {
        let text = raw.trim();
        if text.is_empty() {
            return String::new();
        }
        if self.halted {
            if text.eq_ignore_ascii_case("M999") {
                self.halted = false;
                return "ok\n".to_string();
            }
            return "Error:Printer stopped due to errors. Fix the error and use M999 to restart.\n"
                .to_string();
        }
        let body = match self.unframe(text) {
            Ok(b) => b,
            Err(answer) => return answer,
        };
        if body.is_empty() {
            return "ok\n".to_string();
        }
        self.count += 1;
        self.executed.push(body.clone());
        if let Some(said) = self.fail.get(&self.count).cloned() {
            if said.starts_with("Error:") && said.to_ascii_lowercase().contains("halted") {
                self.halted = true;
                return format!("{said}\n");
            }
            return format!("{said}\nok\n");
        }
        let up = body.to_ascii_uppercase();
        let words = Self::words(&up);
        let code = words.first().copied();
        // the words of the axes that carry a number
        let axes: Vec<(usize, f64)> = words
            .iter()
            .skip(1)
            .filter(|(_, n)| !n.is_nan())
            .filter_map(|(l, n)| ['X', 'Y', 'Z'].iter().position(|a| a == l).map(|i| (i, *n)))
            .collect();
        // `G53` in front of a move: that move is told in machine coordinates
        let native = code == Some(('G', 53.0))
            && matches!(words.get(1), Some(('G', g)) if *g == 0.0 || *g == 1.0);
        let reply = match code {
            Some(('G', g)) if g == 0.0 || g == 1.0 || native => {
                for (letter, n) in &words[1..] {
                    let ax = match letter {
                        'X' => 0,
                        'Y' => 1,
                        'Z' => 2,
                        _ => continue,
                    };
                    if n.is_nan() {
                        continue;
                    }
                    let target = if self.relative {
                        self.machine[ax] + n
                    } else if native {
                        *n
                    } else {
                        n + self.shift(ax)
                    };
                    self.machine[ax] = target.clamp(0.0, self.travel[ax]);
                }
                "ok\n".to_string()
            }
            Some(('G', 28.0)) => {
                let which: Vec<usize> = words[1..]
                    .iter()
                    .filter_map(|(l, _)| match l {
                        'X' => Some(0),
                        'Y' => Some(1),
                        'Z' => Some(2),
                        _ => None,
                    })
                    .collect();
                let all = which.is_empty();
                for ax in 0..3 {
                    if all || which.contains(&ax) {
                        self.machine[ax] = self.home[ax];
                        if self.homing_clears_offset {
                            self.offset[ax] = 0.0;
                        }
                    }
                }
                "echo:busy: processing\necho:busy: processing\nok\n".to_string()
            }
            Some(('G', 90.0)) => {
                self.relative = false;
                "ok\n".to_string()
            }
            Some(('G', 91.0)) => {
                self.relative = true;
                "ok\n".to_string()
            }
            Some(('G', 92.0)) => {
                // with a workspace in force it is that workspace that moves
                for &(ax, n) in &axes {
                    let want = self.machine[ax] - n + self.home_offset[ax];
                    if self.workspace == 0 {
                        self.offset[ax] = want;
                    } else {
                        self.workspaces[self.workspace][ax] = want - self.offset[ax];
                    }
                }
                "ok\n".to_string()
            }
            Some(('G', 92.1)) => {
                if self.workspace == 0 {
                    self.offset = [0.0; 3];
                } else {
                    self.workspaces[self.workspace] = [0.0; 3];
                }
                "ok\n".to_string()
            }
            Some(('G', g)) if (53.0..60.0).contains(&g) => {
                // G53 is the machine, G54 to G59 the workspaces 1 to 6, G59.1 to G59.3 the workspaces 7 to 9
                self.workspace = if g > 59.0 {
                    6 + ((g - 59.0) * 10.0).round() as usize
                } else {
                    (g - 53.0).round() as usize
                }
                .min(9);
                "ok\n".to_string()
            }
            Some(('M', 206.0)) => {
                for &(ax, n) in &axes {
                    self.home_offset[ax] = n;
                }
                "ok\n".to_string()
            }
            Some(('M', 428.0)) => {
                // where the machine is becomes zero, and the shift of G92 goes
                self.offset = [0.0; 3];
                for ax in 0..3 {
                    self.home_offset[ax] = self.workspaces[self.workspace][ax] - self.machine[ax];
                }
                "ok\n".to_string()
            }
            Some(('M', m)) if m == 501.0 || m == 502.0 => {
                self.home_offset = [0.0; 3];
                "ok\n".to_string()
            }
            Some(('G', 38.2)) => {
                // a probe moves towards its target and stops where the surface is (`surface_z`, a machine height); with nothing in the
                // way it reaches the target and the probing failed
                let mut touched = false;
                for &(ax, n) in &axes {
                    let target = if self.relative {
                        self.machine[ax] + n
                    } else {
                        n + self.shift(ax)
                    };
                    let target = target.clamp(0.0, self.travel[ax]);
                    match self.surface_z.filter(|_| ax == 2) {
                        Some(s) if target <= s && self.machine[ax] >= s => {
                            self.machine[ax] = s;
                            touched = true;
                        }
                        _ => self.machine[ax] = target,
                    }
                }
                if touched {
                    "ok\n".to_string()
                } else {
                    "Error:Probing Failed\nok\n".to_string()
                }
            }
            Some(('G', g)) if g == 20.0 || g == 21.0 || g == 4.0 => "ok\n".to_string(),
            Some(('M', 114.0)) => {
                let w = self.work();
                format!(
                    "X:{:.2} Y:{:.2} Z:{:.2} E:0.00 Count X:{} Y:{} Z:{}\nok\n",
                    w[0],
                    w[1],
                    w[2],
                    (w[0] * 80.0).round(),
                    (w[1] * 80.0).round(),
                    (w[2] * 400.0).round()
                )
            }
            Some(('M', 211.0)) => format!(
                "Soft endstops: ON    Min:  X:0.00  Y:0.00  Z:0.00    Max:  X:{:.2}  Y:{:.2}  Z:{:.2}\nok\n",
                self.travel[0], self.travel[1], self.travel[2]
            ),
            Some(('M', 112.0)) => {
                self.halted = true;
                "Error:Printer halted. kill() called!\n".to_string()
            }
            Some(('M', 105.0)) => "ok T:21.0 /0.0 B:21.0 /0.0\n".to_string(),
            Some(('M', m))
                if [
                    3.0, 4.0, 5.0, 7.0, 8.0, 9.0, 17.0, 18.0, 24.0, 32.0, 84.0, 92.0, 110.0, 400.0,
                    410.0, 810.0, 999.0,
                ]
                .contains(&m) =>
            {
                "ok\n".to_string()
            }
            _ => format!("echo:Unknown command: \"{body}\"\nok\n"),
        };
        if reply.starts_with("echo:Unknown command") {
            // not a command of this machine: it is told apart from what was executed
            self.executed.pop();
            self.unknown.push(body);
        }
        reply
    }
}

impl Device for MarlinDevice {
    fn input(&mut self, bytes: &[u8]) -> Vec<u8> {
        let mut out = String::new();
        for &b in bytes {
            match b {
                b'\n' => {
                    let text = String::from_utf8_lossy(&std::mem::take(&mut self.rx)).to_string();
                    out.push_str(&self.process(&text));
                }
                b'\r' => {}
                _ => self.rx.push(b),
            }
        }
        out.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::{Impair, WireLink};

    type Marlin = MarlinController<WireLink<MarlinDevice>>;

    fn marlin(impair: Impair, numbering: bool) -> Marlin {
        MarlinController::new(WireLink::new(MarlinDevice::new(), impair)).with_numbering(numbering)
    }

    #[test]
    fn the_checksum_and_the_frame_are_those_of_marlin() {
        // the XOR of the bytes of the line, as the documentation of the protocol writes it
        assert_eq!(checksum("N1 G28"), 18);
        assert_eq!(
            frame(5, "G1 X1"),
            format!("N5 G1 X1*{}", checksum("N5 G1 X1"))
        );
        assert_eq!(checksum(""), 0);
        assert_eq!(checksum("A"), 65);
        assert_eq!(checksum("AB"), 65 ^ 66);
    }

    #[test]
    fn the_kinds_of_error_have_numbers_of_their_own_and_the_alarms_are_told_from_the_refusals() {
        for (line, want) in [
            ("echo:Unknown command: \"G99\"", Some((E_UNKNOWN, false))),
            (
                "Error:Printer halted. kill() called!",
                Some((E_HALTED, true)),
            ),
            (
                "Error:Printer stopped due to errors. Fix it",
                Some((E_HALTED, true)),
            ),
            (
                "Error:Extruder switched off. MINTEMP triggered !",
                Some((E_THERMAL, true)),
            ),
            (
                "Error:Thermal Runaway, system stopped!",
                Some((E_THERMAL, true)),
            ),
            (
                "Error:Line Number is not Last Line Number+1, Last Line: 4",
                Some((E_LINE_NUMBER, false)),
            ),
            (
                "Error:checksum mismatch, Last Line: 4",
                Some((E_CHECKSUM, false)),
            ),
            ("Error:Homing Failed", Some((E_HOMING, false))),
            ("Error:Probing Failed", Some((E_PROBE, false))),
            ("!! Something broke", Some((E_HALTED, true))),
            ("Error:something else", Some((E_OTHER, false))),
            ("ok", None),
            ("X:1.00 Y:2.00 Z:3.00 E:0.00 Count X:80 Y:160 Z:1200", None),
            ("echo:busy: processing", None),
        ] {
            assert_eq!(classify(line), want, "{line}");
        }
        // none of the numbers is one of the numbers of GRBL
        for n in [
            E_UNKNOWN,
            E_LINE_NUMBER,
            E_CHECKSUM,
            E_HOMING,
            E_PROBE,
            E_HALTED,
            E_THERMAL,
            E_OTHER,
            E_TRAVEL,
        ] {
            assert!(n > 100 && crate::codes::grbl_error_text(n).is_none());
        }
    }

    #[test]
    fn the_position_and_the_travel_are_read_from_their_lines() {
        assert_eq!(
            parse_position("X:10.50 Y:-2.00 Z:3.25 E:0.00 Count X:840 Y:-160 Z:1300"),
            Some([10.5, -2.0, 3.25])
        );
        assert_eq!(parse_position("X:1 Y:2"), None);
        assert_eq!(parse_position("X:a Y:2 Z:3"), None);
        assert_eq!(parse_position("ok"), None);
        assert_eq!(
            parse_max_travel("Soft endstops: ON    Min:  X:0.00  Y:0.00  Z:0.00    Max:  X:200.00  Y:210.00  Z:180.00"),
            Some([200.0, 210.0, 180.0])
        );
        assert_eq!(parse_max_travel("Soft endstops: OFF"), None);
    }

    #[test]
    fn a_line_is_sent_without_its_comments_and_without_a_checksum_mark() {
        assert_eq!(clean("G1 X1 (go) Y2 ; fast"), "G1 X1  Y2");
        assert_eq!(clean("G1 X1*99"), "G1 X1");
        assert_eq!(clean("(only a comment)"), "");
        assert_eq!(clean("G1 X\u{e9}1"), "G1 X1");
    }

    #[test]
    fn marlin_moves_reports_and_homes_through_the_dialect() {
        let mut c = marlin(Impair::clean(), false);
        c.send_line("G90").unwrap();
        c.send_line("G1 X10 Y5 F600").unwrap();
        let s = c.status().unwrap();
        assert_eq!(&s.machine_mm[..3], &[10.0, 5.0, 0.0]);
        assert_eq!((s.state, s.feed_mm_min), (State::Idle, 600.0));
        c.command(Command::Home(vec![0])).unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 0.0);
        assert_eq!(c.status().unwrap().machine_mm[1], 5.0);
        assert_eq!(c.family(), Family::Marlin);
        assert!(!c.capabilities().pause);
        assert_eq!(c.command(Command::Pause), Err(Error::Unsupported("pause")));
        assert_eq!(
            c.command(Command::Resume),
            Err(Error::Unsupported("resume"))
        );
    }

    #[test]
    fn a_jog_is_in_mm_while_the_program_is_in_inches_and_the_inches_come_back() {
        let mut c = marlin(Impair::clean(), false);
        c.send_line("G20").unwrap();
        let jog = Command::Jog {
            axis: 0,
            distance_mm: 5.0,
            feed_mm_min: 300.0,
        };
        c.command(jog.clone()).unwrap();
        assert_eq!(
            c.transport().device().executed,
            ["G20", "G21", "G91", "G1 X5.000 F300", "G90", "G20"]
        );
        // back in mm, a jog adds nothing
        c.send_line("G21").unwrap();
        c.command(jog).unwrap();
        assert_eq!(
            c.transport().device().executed[7..],
            ["G91", "G1 X5.000 F300", "G90"]
        );
    }

    #[test]
    fn a_jog_gives_the_program_its_relative_mode_back() {
        let mut c = marlin(Impair::clean(), false);
        c.send_line("G91").unwrap();
        c.command(Command::Jog {
            axis: 0,
            distance_mm: 5.0,
            feed_mm_min: 300.0,
        })
        .unwrap();
        assert_eq!(c.transport().device().executed.last().unwrap(), "G91");
    }

    #[test]
    fn a_jog_whose_first_order_gets_no_answer_still_puts_absolute_mode_back() {
        let mut c = MarlinController::new(crate::mock::MockTransport::with_replies(&[]));
        let _ = c.command(Command::Jog {
            axis: 0,
            distance_mm: 5.0,
            feed_mm_min: 300.0,
        });
        let sent = String::from_utf8_lossy(&c.transport().written).to_string();
        assert!(sent.contains("G90"), "{sent:?}");
    }

    #[test]
    fn a_jog_is_a_relative_move_and_the_machine_is_back_in_absolute_mode_after_it() {
        let mut c = marlin(Impair::clean(), false);
        c.send_line("G1 X20 F600").unwrap();
        c.command(Command::Jog {
            axis: 0,
            distance_mm: -5.0,
            feed_mm_min: 300.0,
        })
        .unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 15.0);
        let log = c.transport().device().executed.clone();
        assert_eq!(&log[1..4], &["G91", "G1 X-5.000 F300", "G90"]);
        // an absolute move afterwards is absolute
        c.send_line("G1 X3").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 3.0);
        assert_eq!(
            c.command(Command::Jog {
                axis: 4,
                distance_mm: 1.0,
                feed_mm_min: 1.0
            }),
            Err(Error::Unsupported("that axis"))
        );
    }

    #[test]
    fn zero_work_moves_the_work_but_not_the_machine() {
        let mut c = marlin(Impair::clean(), false);
        c.send_line("G1 X12 Y7 F100").unwrap();
        c.command(Command::ZeroWork(vec![0])).unwrap();
        let s = c.status().unwrap();
        assert_eq!((s.work_mm[0], s.machine_mm[0]), (0.0, 12.0));
        assert_eq!((s.work_mm[1], s.machine_mm[1]), (7.0, 7.0));
        c.command(Command::ZeroWork(vec![])).unwrap();
        let s = c.status().unwrap();
        assert_eq!(&s.work_mm[..3], &[0.0, 0.0, 0.0]);
        assert_eq!(&s.machine_mm[..2], &[12.0, 7.0]);
    }

    #[test]
    fn an_unknown_command_is_refused_with_its_number_and_the_line_after_it_still_works() {
        let mut c = marlin(Impair::clean(), false);
        let e = c.send_line("T1 M6").unwrap_err();
        assert_eq!(e.code(), Some(E_UNKNOWN));
        assert!(matches!(e, Error::Refused(_)));
        // the ok that followed the message was read with it: the next line is not answered by a stale ok
        c.send_line("G1 X4 F100").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 4.0);
    }

    #[test]
    fn errors_by_number_of_command_are_told_by_kind() {
        let mut dev = MarlinDevice::new();
        dev.fail.insert(1, "Error:Homing Failed".into());
        dev.fail.insert(2, "Error:Probing Failed".into());
        dev.fail.insert(3, "Error:Something odd".into());
        let mut c = MarlinController::new(WireLink::new(dev, Impair::clean()));
        assert_eq!(
            c.command(Command::Home(vec![])).unwrap_err().code(),
            Some(E_HOMING)
        );
        assert_eq!(
            c.send_line("G38.2 Z-5 F20").unwrap_err().code(),
            Some(E_PROBE)
        );
        assert_eq!(c.send_line("G1 X1 F10").unwrap_err().code(), Some(E_OTHER));
        // the commands that follow are not spoiled by what the errors left behind
        c.send_line("G1 X2 F10").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 2.0);
    }

    #[test]
    fn a_halted_marlin_is_an_alarm_and_refuses_everything_until_m999() {
        let mut c = marlin(Impair::clean(), false);
        c.command(Command::EmergencyStop).unwrap();
        assert!(c.halted());
        let e = c.send_line("G1 X1 F10").unwrap_err();
        assert!(matches!(e, Error::Alarm(_)), "{e:?}");
        assert_eq!(e.code(), Some(E_HALTED));
        assert_eq!(c.status().unwrap_err().code(), Some(E_HALTED));
        c.command(Command::Unlock).unwrap();
        assert!(!c.halted());
        c.send_line("G1 X1 F10").unwrap();
        assert_eq!(c.status().unwrap().state, State::Idle);
    }

    #[test]
    fn a_halt_by_the_device_itself_is_known_to_the_status() {
        let mut dev = MarlinDevice::new();
        dev.fail
            .insert(1, "Error:Printer halted. kill() called!".into());
        let mut c = MarlinController::new(WireLink::new(dev, Impair::clean()));
        assert!(matches!(
            c.send_line("G1 X1 F10").unwrap_err(),
            Error::Alarm(_)
        ));
        assert!(c.halted());
    }

    #[test]
    fn the_travel_is_read_from_the_soft_endstops() {
        let mut c = marlin(Impair::clean(), false);
        assert_eq!(c.max_travel().unwrap(), Some([200.0, 200.0, 100.0]));
    }

    #[test]
    fn spindle_and_coolant_are_plain_lines_and_the_speed_is_told_by_the_status() {
        let mut c = marlin(Impair::clean(), false);
        c.command(Command::Spindle {
            rpm: 9000.0,
            clockwise: false,
        })
        .unwrap();
        assert_eq!(c.status().unwrap().spindle_rpm, 9000.0);
        c.command(Command::Spindle {
            rpm: 0.0,
            clockwise: true,
        })
        .unwrap();
        c.command(Command::Coolant(true)).unwrap();
        c.command(Command::Coolant(false)).unwrap();
        let log = c.transport().device().executed.clone();
        assert!(log.contains(&"M4 S9000".to_string()) && log.contains(&"M5".to_string()));
        assert!(log.contains(&"M8".to_string()) && log.contains(&"M9".to_string()));
    }

    fn spinning(c: &mut MarlinController<WireLink<MarlinDevice>>) {
        c.command(Command::Spindle {
            rpm: 10000.0,
            clockwise: true,
        })
        .unwrap();
        c.command(Command::Coolant(true)).unwrap();
    }

    #[test]
    fn a_stop_turns_off_the_spindle_and_the_coolant() {
        let mut c = marlin(Impair::clean(), false);
        spinning(&mut c);
        c.command(Command::Stop).unwrap();
        let executed = &c.transport().device().executed;
        assert!(
            executed.ends_with(&["M410".to_string(), "M5".to_string(), "M9".to_string()]),
            "{executed:?}"
        );
        assert_eq!(c.status().unwrap().spindle_rpm, 0.0);
    }

    #[test]
    fn a_jog_stop_leaves_the_tool_as_it_is() {
        let mut c = marlin(Impair::clean(), false);
        spinning(&mut c);
        c.command(Command::JogStop).unwrap();
        assert_eq!(c.transport().device().executed.last().unwrap(), "M410");
        assert_eq!(c.status().unwrap().spindle_rpm, 10000.0);
    }

    #[test]
    fn a_board_without_spindle_or_coolant_still_stops_well() {
        let mut dev = MarlinDevice::new();
        dev.fail
            .insert(2, "echo:Unknown command: \"M5\"".to_string());
        dev.fail
            .insert(3, "echo:Unknown command: \"M9\"".to_string());
        let mut c = MarlinController::new(WireLink::new(dev, Impair::clean()));
        assert_eq!(c.command(Command::Stop), Ok(()));
    }

    #[test]
    fn a_stop_that_fails_still_asks_for_the_spindle_and_the_coolant_to_stop() {
        let mut dev = MarlinDevice::new();
        dev.fail.insert(1, "Error:something is wrong".to_string());
        let mut c = MarlinController::new(WireLink::new(dev, Impair::clean()));
        assert!(c.command(Command::Stop).is_err());
        let heard = c.transport().heard_text();
        assert!(heard.ends_with("M410\nM5\nM9\n"), "{heard:?}");
    }

    #[test]
    fn silence_is_a_timeout_and_a_move_that_got_no_answer_is_stopped() {
        let mut c = marlin(
            Impair {
                mute_from: Some(1),
                mute_lines: 1,
                ..Impair::clean()
            },
            false,
        );
        assert_eq!(c.send_line("G1 X5 F100"), Err(Error::Timeout));
        // the quick stop went out behind it, and the spindle and the coolant off behind that
        assert!(c.transport().heard_text().ends_with("M410\nM5\nM9\n"));
        // and the cable is good again: the next line is answered
        c.send_line("G1 X6 F100").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 6.0);
    }

    #[test]
    fn a_move_that_got_no_answer_does_not_leave_the_spindle_turning() {
        // the third line written is the move, after the spindle and the coolant
        let mut c = marlin(
            Impair {
                mute_from: Some(3),
                mute_lines: 1,
                ..Impair::clean()
            },
            false,
        );
        spinning(&mut c);
        assert_eq!(c.send_line("G1 X5 F100"), Err(Error::Timeout));
        let executed = c.transport().device().executed.clone();
        assert!(
            executed.ends_with(&["M410".to_string(), "M5".to_string(), "M9".to_string()]),
            "{executed:?}"
        );
        assert_eq!(c.status().unwrap().spindle_rpm, 0.0);
    }

    #[test]
    fn a_line_of_coordinates_with_no_answer_stops_the_machine_and_the_tool() {
        // the third line written is the coordinates, after the spindle and the coolant
        let mut c = marlin(
            Impair {
                mute_from: Some(3),
                mute_lines: 1,
                ..Impair::clean()
            },
            false,
        );
        spinning(&mut c);
        assert_eq!(c.send_line("X10"), Err(Error::Timeout));
        assert!(c.transport().heard_text().ends_with("X10\nM410\nM5\nM9\n"));
        assert_eq!(c.status().unwrap().spindle_rpm, 0.0);
        for l in ["X10", "n5 y-2.5", "Z1 F100", "F100 X1", "G53 X0"] {
            assert!(Marlin::moves(l), "{l}");
        }
        for l in ["F100", "S1000", "M92 X80", "M117 X10", "T1", "G92 X0", "E5"] {
            assert!(!Marlin::moves(l), "{l}");
        }
    }

    #[test]
    fn a_greeting_nobody_asked_for_means_the_controller_restarted_and_one_after_a_reset_does_not() {
        let mut c = marlin(Impair::clean(), false);
        let greeting: Vec<u8> = MarlinDevice::greeting().to_vec();
        c.transport_mut().push_unsolicited(&greeting);
        let e = c.send_line("G1 X1 F10").unwrap_err();
        assert!(
            matches!(e, Error::Refused(ref t) if t.contains("restarted")),
            "{e:?}"
        );
    }

    #[test]
    fn answers_cut_in_pieces_and_noise_between_the_lines_do_not_change_the_result() {
        for seed in 1..=40u64 {
            let mut c = marlin(
                Impair {
                    seed,
                    chunk_max: 3,
                    noise_per_mille: 400,
                    ..Impair::clean()
                },
                false,
            );
            c.send_line("G1 X10 Y20 F500").unwrap();
            c.command(Command::Home(vec![1])).unwrap();
            let s = c.status().unwrap();
            assert_eq!(&s.machine_mm[..2], &[10.0, 0.0], "seed {seed}");
        }
    }

    #[test]
    fn numbered_lines_are_accepted_and_a_gap_in_the_numbers_is_asked_for_again() {
        let mut c = marlin(Impair::clean(), true);
        for i in 1..=5 {
            c.send_line(&format!("G1 X{i} F100")).unwrap();
        }
        assert_eq!(c.status().unwrap().machine_mm[0], 5.0);
        let heard = c.transport().heard_text();
        assert!(heard.starts_with("N0 M110 N0*"), "{heard:?}");
        assert!(heard.contains(&frame(2, "G1 X2 F100")), "{heard:?}");
        // the device is told it is on line 12 while the program is on 7: it asks for 6 and that is not the line the program is on
        c.transport_mut()
            .device_mut()
            .input(frame(11, "M110 N11").as_bytes());
        let _ = c.transport_mut().device_mut().input(b"\n");
        let e = c.send_line("G1 X9 F100").unwrap_err();
        assert!(matches!(e, Error::Refused(_)), "{e:?}");
    }

    #[test]
    fn a_line_spoiled_on_the_wire_is_never_executed_when_the_lines_are_numbered() {
        let intended: Vec<String> = (1..=25).map(|i| format!("G1 X{i}.5 Y{i} F300")).collect();
        let mut resent_somewhere = false;
        for seed in 1..=30u64 {
            let mut c = marlin(
                Impair {
                    seed,
                    flip_per_mille: 350,
                    chunk_max: 5,
                    ..Impair::clean()
                },
                true,
            );
            for l in &intended {
                match c.send_line(l) {
                    Ok(()) => {}
                    // after three tries the program gives up on the line: that is an error the operator sees, not a wrong move
                    Err(e) => assert_eq!(e.code(), Some(E_CHECKSUM), "seed {seed}: {e:?}"),
                }
            }
            let dev = c.transport().device();
            for done in &dev.executed {
                assert!(
                    // the first line, which tells Marlin where the numbers start, moves nothing and is the one a spoiled byte can change
                    intended.contains(done) || done.starts_with("M110"),
                    "seed {seed}: the device executed '{done}'"
                );
            }
            resent_somewhere |= c.transport().flips > 0;
        }
        assert!(resent_somewhere, "the schedule never spoiled a line");
    }

    #[test]
    fn without_numbers_a_spoiled_line_reaches_the_machine_as_it_arrived() {
        // this is why the numbering exists: the same cable, the same flipped bits, and a line is executed that nobody wrote
        let intended: Vec<String> = (1..=25).map(|i| format!("G1 X{i}.5 Y{i} F300")).collect();
        let mut wrong = 0;
        for seed in 1..=30u64 {
            let mut c = marlin(
                Impair {
                    seed,
                    flip_per_mille: 350,
                    ..Impair::clean()
                },
                false,
            );
            for l in &intended {
                let _ = c.send_line(l);
            }
            wrong += c
                .transport()
                .device()
                .executed
                .iter()
                .filter(|d| !intended.contains(d))
                .count();
        }
        assert!(wrong > 0, "no spoiled line was ever executed");
    }

    /// Numbered, and the answer to the `lost`th line written is never heard (the first one is `M110`).
    fn numbered_losing(lost: usize) -> Marlin {
        marlin(
            Impair {
                mute_from: Some(lost),
                mute_lines: 1,
                ..Impair::clean()
            },
            true,
        )
    }

    #[test]
    fn a_lost_ok_of_a_numbered_line_does_not_block_the_orders_that_follow() {
        let mut c = numbered_losing(4);
        lines(&mut c, &["G1 X1 F100", "G1 X2 F100"]);
        assert_eq!(c.send_line("G1 X3 F100"), Err(Error::Timeout));
        // the board is one line ahead of what the program counted
        c.send_line("G1 X4 F100").unwrap();
        c.command(Command::Stop).unwrap();
        c.send_line("G1 X5 F100").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 5.0);
    }

    #[test]
    fn a_lost_answer_to_the_line_that_sets_the_numbers_does_not_block_either() {
        let mut c = numbered_losing(1);
        assert_eq!(c.send_line("G1 X1 F100"), Err(Error::Timeout));
        c.send_line("G1 X2 F100").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 2.0);
    }

    #[test]
    fn a_line_the_board_refuses_does_not_leave_the_numbers_behind() {
        let mut c = marlin(Impair::clean(), true);
        assert!(c.send_line("M9999").is_err());
        c.send_line("G1 X1 F100").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 1.0);
    }

    #[test]
    fn after_a_restart_with_its_greeting_the_numbers_start_again() {
        let mut c = marlin(Impair::clean(), true);
        lines(&mut c, &["G1 X1 F100", "G1 X2 F100"]);
        c.transport_mut().device_mut().restart();
        let greeting: Vec<u8> = MarlinDevice::greeting().to_vec();
        c.transport_mut().push_unsolicited(&greeting);
        let e = c.send_line("G1 X3 F100").unwrap_err();
        assert!(e.to_string().contains("restarted"), "{e:?}");
        c.send_line("G1 X4 F100").unwrap();
        c.command(Command::Stop).unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 4.0);
    }

    #[test]
    fn a_restart_nobody_heard_refuses_one_line_and_the_next_one_goes() {
        let mut c = marlin(Impair::clean(), true);
        c.command(Command::Home(vec![])).unwrap();
        lines(&mut c, &["G1 X1 F100"]);
        assert_eq!(trusted(&c), ALL);
        c.transport_mut().device_mut().restart();
        let e = c.send_line("G1 X3 F100").unwrap_err();
        assert_eq!(e.code(), Some(E_LINE_NUMBER), "{e:?}");
        // the move did not run on a board that no longer knows where it is, and the position is not believed
        assert_eq!(c.transport().device().position()[0], 0.0);
        assert_eq!(trusted(&c), NONE);
        c.send_line("G1 X4 F100").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 4.0);
    }

    #[test]
    fn the_line_that_sets_the_numbers_is_sent_again_whatever_line_is_asked_for() {
        let mut c = marlin(Impair::clean(), true);
        // what a board says when `M110` itself reached it spoiled
        c.transport_mut().push_unsolicited(b"Resend: 1\nok\n");
        c.send_line("G1 X1 F100").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 1.0);
    }

    #[test]
    fn stops_and_the_unlock_go_without_a_number() {
        let mut c = marlin(Impair::clean(), true);
        lines(&mut c, &["G1 X1 F100"]);
        c.transport_mut().device_mut().restart();
        c.command(Command::Stop).unwrap();
        assert!(c.transport().heard_text().ends_with("\nM410\nM5\nM9\n"));
        c.command(Command::JogStop).unwrap();
        assert!(c.transport().heard_text().ends_with("\nM410\n"));
        c.command(Command::EmergencyStop).unwrap();
        c.command(Command::Unlock).unwrap();
        assert!(c.transport().heard_text().ends_with("\nM999\n"));
        // the restart was not heard by any of these: the first numbered line finds it out
        let e = c.send_line("G1 X2 F100").unwrap_err();
        assert_eq!(e.code(), Some(E_LINE_NUMBER), "{e:?}");
        c.send_line("G1 X2 F100").unwrap();
    }

    const NONE: [bool; 3] = [false; 3];
    const ALL: [bool; 3] = [true; 3];

    fn trusted(c: &Marlin) -> [bool; 3] {
        let t = c.machine_trusted();
        assert_eq!(t[3..], [false; 3]);
        [t[0], t[1], t[2]]
    }

    /// The machine position the controller gives, which has to be the one of the device.
    fn machine(c: &mut Marlin) -> [f64; 3] {
        let s = c.status().unwrap();
        let real = c.transport().device().position();
        assert_eq!(&s.machine_mm[..3], &real);
        real
    }

    fn lines(c: &mut Marlin, program: &[&str]) {
        for l in program {
            c.send_line(l).unwrap_or_else(|e| panic!("{l}: {e:?}"));
        }
    }

    /// A controller on a homed machine that stands at X50 Y40 Z30.
    fn homed_at_50_40_30() -> Marlin {
        let mut c = marlin(Impair::clean(), false);
        c.command(Command::Home(vec![])).unwrap();
        lines(&mut c, &["G90", "G1 X50 Y40 Z30 F600"]);
        assert_eq!(trusted(&c), ALL);
        c
    }

    #[test]
    fn the_words_and_the_effect_of_a_line_are_read_however_it_is_written() {
        assert_eq!(
            gcode_words("n10 g92x0 Y -1.5 z"),
            vec![
                ('G', Some(92.0)),
                ('X', Some(0.0)),
                ('Y', Some(-1.5)),
                ('Z', None)
            ]
        );
        for l in [
            "G92 X0",
            "g92x1 y2",
            "N7 G92 Z5",
            "G92",
            "G92.1",
            "G92.9 X0",
            "G54",
            "G59.3",
            "G53",
            "G10 L20 P1 X0",
            "M206 X1",
            "M428",
            "M501",
            "M502",
        ] {
            assert_eq!(effect(l), Effect::Offset, "{l}");
        }
        for l in [
            "G92 E0",
            "G1 X1",
            "G53 G0 X0",
            "G10",
            "G90",
            "M84 S60",
            "M18 E",
            "M92 E93",
            "M117 G92 X0",
            "T1",
            "M999",
        ] {
            assert_eq!(effect(l), Effect::None, "{l}");
        }
        for l in ["G54 X1", "G90 G92 X0", "M24", "M32 /a.g", "M810", "M819"] {
            assert_eq!(effect(l), Effect::Unknown, "{l}");
        }
        for (l, axes) in [
            ("M410", ALL),
            ("M112", ALL),
            ("M84", ALL),
            ("M18 X", [true, false, false]),
            ("M92 Z400", [false, false, true]),
        ] {
            assert_eq!(effect(l), Effect::Lose(axes), "{l}");
        }
        assert_eq!(
            effect("G28 R10 Y"),
            Effect::Home {
                axes: [false, true, false],
                skippable: false
            }
        );
        assert_eq!(
            effect("G28 O"),
            Effect::Home {
                axes: ALL,
                skippable: true
            }
        );
        assert!(Marlin::moves("G1X5") && Marlin::moves("G53 G0 X0") && !Marlin::moves("G92 X0"));
    }

    #[test]
    fn nothing_is_trusted_until_the_homing_and_each_axis_is_trusted_by_its_own() {
        let mut c = marlin(Impair::clean(), false);
        assert_eq!(trusted(&c), NONE);
        c.status().unwrap();
        assert_eq!(trusted(&c), NONE);
        c.command(Command::Home(vec![0])).unwrap();
        assert_eq!(trusted(&c), [true, false, false]);
        c.send_line("G28").unwrap();
        assert_eq!(trusted(&c), ALL);
    }

    #[test]
    fn a_g92_sent_as_a_line_or_by_a_program_is_followed() {
        for g92 in ["G92 X0 Y10", "g92 x0 y10", "G92 X0 Y10 (zero) ; here"] {
            let mut c = homed_at_50_40_30();
            c.send_line(g92).unwrap();
            let s = c.status().unwrap();
            assert_eq!(&s.work_mm[..3], &[0.0, 10.0, 30.0], "{g92}");
            assert_eq!(machine(&mut c), [50.0, 40.0, 30.0], "{g92}");
            // and the moves of the program that follow are in the new coordinates
            lines(&mut c, &["G1 X5 Y11", "G92 X100", "G1 X101 Z31"]);
            assert_eq!(machine(&mut c), [56.0, 41.0, 31.0], "{g92}");
            assert_eq!(trusted(&c), ALL, "{g92}");
        }
    }

    #[test]
    fn a_g92_typed_with_a_workspace_in_force_and_the_zero_button_are_followed_as_well() {
        let mut c = homed_at_50_40_30();
        lines(&mut c, &["G54", "G92 Z0"]);
        assert_eq!(c.status().unwrap().work_mm[2], 0.0);
        assert_eq!(machine(&mut c), [50.0, 40.0, 30.0]);
        assert_eq!(trusted(&c), ALL);
        c.command(Command::ZeroWork(vec![0, 1])).unwrap();
        let s = c.status().unwrap();
        assert_eq!(&s.work_mm[..3], &[0.0, 0.0, 0.0]);
        assert_eq!(&s.machine_mm[..3], &[50.0, 40.0, 30.0]);
    }

    const TRAVEL: [(f64, f64); 3] = [(0.0, 200.0), (0.0, 200.0), (0.0, 100.0)];

    fn jog(axis: usize, distance_mm: f64) -> Command {
        Command::Jog {
            axis,
            distance_mm,
            feed_mm_min: 600.0,
        }
    }

    fn sent_so_far(c: &Marlin) -> usize {
        c.transport().device().executed.len()
    }

    #[test]
    fn the_travel_is_read_with_its_two_ends_and_a_step_is_judged_against_them() {
        let line = "Soft endstops: ON    Min:  X:-5.00  Y:0.00  Z:2.00    Max:  X:200.00  Y:210.00  Z:180.00";
        assert_eq!(
            parse_travel(line),
            Some([(-5.0, 200.0), (0.0, 210.0), (2.0, 180.0)])
        );
        assert_eq!(parse_travel("Soft endstops: ON"), None);
        assert_eq!(parse_travel("Max: X:1 Y:2 Z:3"), None);
        let r = (0.0, 100.0);
        assert!(jog_stays_in(10.0, 90.0, r) && jog_stays_in(10.0, -10.0, r));
        // whole or not at all: a step that does not fit is not cut to fit
        assert!(!jog_stays_in(10.0, 91.0, r) && !jog_stays_in(10.0, -11.0, r));
        // from the end of the travel outwards, and from the end inwards
        assert!(!jog_stays_in(100.0, 1.0, r) && jog_stays_in(100.0, -1.0, r));
        // from outside: towards the inside is allowed unless it goes over the far end; further out is not
        assert!(jog_stays_in(120.0, -30.0, r) && !jog_stays_in(120.0, -130.0, r));
        assert!(!jog_stays_in(120.0, 5.0, r) && jog_stays_in(-5.0, 10.0, r));
        for bad in [f64::NAN, f64::INFINITY] {
            assert!(!jog_stays_in(bad, 1.0, r) && !jog_stays_in(1.0, bad, r));
            assert!(!jog_stays_in(1.0, 1.0, (0.0, bad)));
        }
        assert!(!jog_stays_in(1.0, 1.0, (10.0, 0.0)));
    }

    #[test]
    fn a_jog_past_the_travel_is_refused_whole_and_nothing_is_sent() {
        let mut c = homed_at_50_40_30().with_travel(TRAVEL);
        let before = sent_so_far(&c);
        c.command(jog(0, 100.0)).unwrap();
        assert_eq!(machine(&mut c)[0], 150.0);
        let sent = sent_so_far(&c);
        // 150 + 100 is past 200: the board is not even asked
        let e = c.command(jog(0, 100.0)).unwrap_err();
        assert_eq!(e.code(), Some(E_TRAVEL), "{e:?}");
        assert!(matches!(e, Error::Refused(_)));
        assert!(e.official_text().is_none());
        assert_eq!(machine(&mut c)[0], 150.0);
        let executed = &c.transport().device().executed;
        assert!(executed[sent..].iter().all(|l| l == "M114"), "{executed:?}");
        assert!(sent > before);
        // the other end, and the other axes
        assert_eq!(c.command(jog(1, -41.0)).unwrap_err().code(), Some(E_TRAVEL));
        assert_eq!(c.command(jog(2, 71.0)).unwrap_err().code(), Some(E_TRAVEL));
        c.command(jog(2, 70.0)).unwrap();
        assert_eq!(machine(&mut c)[2], 100.0);
        // at the end of the travel it goes back but not out
        assert_eq!(c.command(jog(2, 1.0)).unwrap_err().code(), Some(E_TRAVEL));
        c.command(jog(2, -1.0)).unwrap();
        assert_eq!(trusted(&c), ALL);
    }

    #[test]
    fn the_limits_of_a_jog_are_in_machine_coordinates_whatever_the_zero_of_the_work() {
        let mut c = homed_at_50_40_30().with_travel(TRAVEL);
        lines(&mut c, &["G92 X1000"]);
        // the work reads 1000 and the machine is at 50: 160 more is inside, 160 and a bit is not
        c.command(jog(0, 150.0)).unwrap();
        assert_eq!(machine(&mut c)[0], 200.0);
        assert_eq!(c.command(jog(0, 0.5)).unwrap_err().code(), Some(E_TRAVEL));
    }

    #[test]
    fn a_compact_line_sets_the_inches_and_the_feed_is_shown_in_millimetres() {
        // the simulated board splits words at blanks only, so it is told to take these lines
        let mut dev = MarlinDevice::new();
        for n in 1..=6 {
            dev.fail.insert(n, "echo:taken".to_string());
        }
        let mut c = MarlinController::new(WireLink::new(dev, Impair::clean()));
        c.send_line("G20G1X1F10").unwrap();
        assert_eq!((c.inches, c.feed), (true, 254.0));
        c.send_line("G21G1X26F100").unwrap();
        assert_eq!((c.inches, c.feed), (false, 100.0));
    }

    #[test]
    fn a_jog_in_a_program_in_inches_is_judged_in_millimetres() {
        let mut c = homed_at_50_40_30().with_travel(TRAVEL);
        c.send_line("G20").unwrap();
        // 150 mm of room on X: the jog is in mm whatever the program left on
        assert_eq!(c.command(jog(0, 151.0)).unwrap_err().code(), Some(E_TRAVEL));
        c.command(jog(0, 150.0)).unwrap();
        assert_eq!(machine(&mut c)[0], 200.0);
    }

    #[test]
    fn the_refusal_needs_a_travel_a_position_to_believe_and_the_switch_on() {
        // without a travel the board alone limits the step (it clamps)
        let mut c = homed_at_50_40_30();
        c.command(jog(0, 500.0)).unwrap();
        // before the homing nothing is believed, so the controller does not judge (the session does not jog there either)
        let mut c = marlin(Impair::clean(), false).with_travel(TRAVEL);
        c.command(jog(0, 500.0)).unwrap();
        // the switch off leaves it to the board
        let mut c = homed_at_50_40_30()
            .with_travel(TRAVEL)
            .with_jog_limits(false);
        c.command(jog(0, 500.0)).unwrap();
    }

    #[test]
    fn the_travel_is_learned_from_the_board_and_forgotten_when_it_restarts() {
        let mut c = homed_at_50_40_30();
        assert_eq!(c.max_travel().unwrap(), Some([200.0, 200.0, 100.0]));
        assert_eq!(c.command(jog(0, 151.0)).unwrap_err().code(), Some(E_TRAVEL));
        c.restarted();
        assert!(c.travel.is_none());
    }

    #[test]
    fn a_probe_stops_at_the_surface_and_the_zero_of_the_work_is_set_there_with_a_g92() {
        let mut c = homed_at_50_40_30();
        c.transport_mut().device_mut().surface_z = Some(10.0);
        lines(&mut c, &["G91", "G38.2 Z-60 F60", "G90", "G92 Z1.6"]);
        assert_eq!(machine(&mut c)[2], 10.0);
        let s = c.status().unwrap();
        assert!((s.work_mm[2] - 1.6).abs() < 1e-9, "{s:?}");
        // the place of the machine is still believed after the touch and the zero
        assert_eq!(trusted(&c), ALL);
        // and the way up goes in the new coordinates
        lines(&mut c, &["G91", "G0 Z5", "G90"]);
        assert_eq!(machine(&mut c)[2], 15.0);
    }

    #[test]
    fn a_probe_is_taken_without_a_homing_and_the_place_of_the_machine_stays_unbelieved() {
        let mut c = marlin(Impair::clean(), false);
        assert_eq!(trusted(&c), [false; 3]);
        // the board that was not homed counts from where it was switched on: the head is taken up first
        lines(&mut c, &["G90", "G1 Z30 F600"]);
        c.transport_mut().device_mut().surface_z = Some(10.0);
        lines(&mut c, &["G91", "G38.2 Z-20 F60", "G90", "G92 Z1.6"]);
        assert_eq!(machine(&mut c)[2], 10.0);
        let s = c.status().unwrap();
        assert!((s.work_mm[2] - 1.6).abs() < 1e-9, "{s:?}");
        // neither the touch nor the zero of the work tells where the machine is
        assert_eq!(trusted(&c), [false; 3]);
    }

    #[test]
    fn a_probe_that_touches_nothing_fails_with_the_number_of_a_probe() {
        let mut c = homed_at_50_40_30();
        lines(&mut c, &["G91"]);
        let e = c.send_line("G38.2 Z-5 F60").unwrap_err();
        assert_eq!(e.code(), Some(E_PROBE), "{e:?}");
        // the machine went the whole way and the controller still follows it
        lines(&mut c, &["G90"]);
        assert_eq!(machine(&mut c)[2], 25.0);
    }

    #[test]
    fn the_g92_of_the_extruder_costs_no_question() {
        let mut c = marlin(Impair::clean(), false);
        // the simulated device takes the line and moves no axis
        c.send_line("G92 E0").unwrap();
        assert_eq!(c.transport().device().executed, ["G92 E0"]);
    }

    #[test]
    fn the_workspaces_the_home_offsets_and_the_reset_of_the_offsets_are_followed() {
        let mut c = homed_at_50_40_30();
        let work = |c: &mut Marlin| c.status().unwrap().work_mm[0];
        for (line, want) in [
            ("G92 X0", 0.0),
            ("G92.1", 50.0),
            ("G54", 50.0),
            ("G92 X5", 5.0),
            ("G53", 50.0),
            ("G59.3", 50.0),
            ("G92 X7", 7.0),
            ("G54", 5.0),
            ("G53", 50.0),
            ("M206 X3", 53.0),
            ("M501", 50.0),
            ("M428", 0.0),
            ("M502", 50.0),
        ] {
            c.send_line(line).unwrap();
            assert_eq!(work(&mut c), want, "{line}");
            assert_eq!(machine(&mut c), [50.0, 40.0, 30.0], "{line}");
            assert_eq!(trusted(&c), ALL, "{line}");
        }
        // a move in machine coordinates is a move, not a change of the offset
        lines(&mut c, &["G54", "G53 G0 X20"]);
        assert_eq!(machine(&mut c), [20.0, 40.0, 30.0]);
        assert_eq!(work(&mut c), -25.0);
    }

    #[test]
    fn a_homing_after_a_g92_gives_the_right_position_whatever_the_board_does_with_the_offset() {
        for clears in [false, true] {
            let mut dev = MarlinDevice::new();
            dev.home = [1.0, 2.0, 90.0];
            dev.homing_clears_offset = clears;
            let mut c = MarlinController::new(WireLink::new(dev, Impair::clean()));
            c.command(Command::Home(vec![])).unwrap();
            lines(&mut c, &["G1 X50 Y40 Z30 F600"]);
            c.command(Command::ZeroWork(vec![])).unwrap();
            c.command(Command::Home(vec![0])).unwrap();
            assert_eq!(machine(&mut c), [1.0, 40.0, 30.0], "{clears}");
            assert_eq!(c.status().unwrap().work_mm[1], 0.0, "{clears}");
            c.send_line("G28").unwrap();
            assert_eq!(machine(&mut c), [1.0, 2.0, 90.0], "{clears}");
            let want = if clears { 1.0 } else { -49.0 };
            assert_eq!(c.status().unwrap().work_mm[0], want, "{clears}");
            assert_eq!(trusted(&c), ALL, "{clears}");
        }
    }

    #[test]
    fn an_offset_made_before_the_first_homing_is_not_trusted_after_it_until_the_board_restarts() {
        let mut c = marlin(Impair::clean(), false);
        lines(&mut c, &["G1 X50 F600", "G92 X0", "G28"]);
        assert_eq!(trusted(&c), [false, true, true]);
        c.send_line("G28").unwrap();
        assert_eq!(trusted(&c), [false, true, true]);
        // the restart is told by its greeting
        c.transport_mut().device_mut().restart();
        c.transport_mut().push_unsolicited(MarlinDevice::greeting());
        assert!(c.send_line("G90").is_err());
        assert_eq!(trusted(&c), NONE);
        c.send_line("G28").unwrap();
        assert_eq!(trusted(&c), ALL);
        assert_eq!(machine(&mut c), [0.0; 3]);
    }

    #[test]
    fn a_homing_that_may_be_skipped_proves_nothing() {
        let mut c = homed_at_50_40_30();
        c.send_line("G28 O").unwrap();
        assert_eq!(trusted(&c), ALL);
        lines(&mut c, &["G1 X20 F600", "G92 X0", "G28 O"]);
        assert_eq!(trusted(&c), [false, true, true]);
        c.send_line("G28").unwrap();
        assert_eq!(trusted(&c), ALL);
        assert_eq!(machine(&mut c), [0.0; 3]);
        let mut fresh = marlin(Impair::clean(), false);
        fresh.send_line("G28 O").unwrap();
        assert_eq!(trusted(&fresh), NONE);
    }

    #[test]
    fn a_restart_drops_the_offset_and_the_trust_however_the_greeting_is_read() {
        for drained in [false, true] {
            let mut c = homed_at_50_40_30();
            c.send_line("G92 X0").unwrap();
            c.transport_mut().device_mut().restart();
            if drained {
                c.resync = true;
            }
            c.transport_mut().push_unsolicited(MarlinDevice::greeting());
            // read off before the next line, or met while its answer is waited for
            assert_eq!(c.status().is_ok(), drained);
            assert_eq!(trusted(&c), NONE, "{drained}");
            c.resync = true;
            let s = c.status().unwrap();
            assert_eq!((s.work_mm[0], s.machine_mm[0]), (0.0, 0.0), "{drained}");
        }
    }

    #[test]
    fn what_stops_or_frees_the_motors_loses_the_place_and_a_homing_finds_it_again() {
        let stop = |c: &mut Marlin| c.command(Command::Stop).unwrap();
        let jog_stop = |c: &mut Marlin| c.command(Command::JogStop).unwrap();
        let line = |c: &mut Marlin| c.send_line("M410").unwrap();
        let free = |c: &mut Marlin| c.send_line("M84").unwrap();
        let halt = |c: &mut Marlin| {
            c.command(Command::EmergencyStop).unwrap();
            c.command(Command::Unlock).unwrap();
        };
        let ways: [&dyn Fn(&mut Marlin); 5] = [&stop, &jog_stop, &line, &free, &halt];
        for (i, way) in ways.iter().enumerate() {
            let mut c = homed_at_50_40_30();
            c.send_line("G92 X0").unwrap();
            way(&mut c);
            assert_eq!(trusted(&c), NONE, "{i}");
            c.send_line("G28").unwrap();
            assert_eq!(trusted(&c), ALL, "{i}");
            assert_eq!(machine(&mut c), [0.0; 3], "{i}");
        }
        let mut c = homed_at_50_40_30();
        lines(&mut c, &["M84 S60", "M18 E"]);
        assert_eq!(trusted(&c), ALL);
    }

    #[test]
    fn a_card_file_or_a_macro_may_change_the_offset_and_a_homing_recovers_it() {
        for l in ["M24", "M810"] {
            let mut c = homed_at_50_40_30();
            c.send_line(l).unwrap();
            assert_eq!(trusted(&c), NONE, "{l}");
            c.send_line("G28").unwrap();
            assert_eq!(trusted(&c), ALL, "{l}");
        }
    }

    #[test]
    fn a_g92_whose_answer_is_lost_is_not_guessed() {
        // the lines are G28, M114, then for the G92: M114, G92, M114
        for lost in [4usize, 5] {
            let mut c = marlin(
                Impair {
                    mute_from: Some(lost),
                    mute_lines: 1,
                    ..Impair::clean()
                },
                false,
            );
            c.send_line("G28").unwrap();
            assert_eq!(c.send_line("G92 X5"), Err(Error::Timeout), "{lost}");
            assert_eq!(trusted(&c), NONE, "{lost}");
            c.send_line("G28").unwrap();
            assert_eq!(trusted(&c), ALL, "{lost}");
            assert_eq!(machine(&mut c), [0.0; 3], "{lost}");
        }
        // with no position to start from the line is not sent at all
        let mut c = marlin(
            Impair {
                mute_from: Some(1),
                mute_lines: 1,
                ..Impair::clean()
            },
            false,
        );
        assert_eq!(c.send_line("G92 X5"), Err(Error::Timeout));
        assert_eq!(c.transport().device().executed, ["M114"]);
    }

    #[test]
    fn a_refused_g92_is_measured_and_a_move_without_answer_loses_the_place() {
        let mut dev = MarlinDevice::new();
        // G28, M114, M114, then the G92 is refused
        dev.fail.insert(4, "Error:Something odd".into());
        let mut c = MarlinController::new(WireLink::new(dev, Impair::clean()));
        c.send_line("G28").unwrap();
        assert_eq!(c.send_line("G92 X5").unwrap_err().code(), Some(E_OTHER));
        assert_eq!(trusted(&c), ALL);
        assert_eq!(c.status().unwrap().work_mm[0], 0.0);
        // a move that got no answer is stopped, and where it stopped is not known
        let mut c = marlin(
            Impair {
                mute_from: Some(3),
                mute_lines: 1,
                ..Impair::clean()
            },
            false,
        );
        c.send_line("G28").unwrap();
        assert_eq!(c.send_line("G1 X5 F100"), Err(Error::Timeout));
        assert_eq!(trusted(&c), NONE);
    }

    #[test]
    fn numbered_lines_follow_the_offset_too() {
        let mut c = marlin(Impair::clean(), true);
        lines(&mut c, &["G28", "G1 X12 F100", "G92 X0", "G1 X3"]);
        assert_eq!(machine(&mut c), [15.0, 0.0, 0.0]);
        assert_eq!(trusted(&c), ALL);
    }

    #[test]
    fn a_wrapper_passes_the_trust_on_and_a_controller_that_reports_the_machine_is_trusted() {
        let mut inner = marlin(Impair::clean(), false);
        inner.send_line("G28 X").unwrap();
        let wrapped = crate::faulty::FaultyController::new(inner, Vec::new());
        assert_eq!(wrapped.machine_trusted()[..3], [true, false, false]);
        assert_eq!(
            crate::sim::SimController::new().machine_trusted(),
            [true; AXES]
        );
    }

    /// A transport that puts an urgent order in the channel the first time the controller waits, as another thread would.
    struct Interrupt {
        link: WireLink<MarlinDevice>,
        channel: Option<UrgentChannel>,
        what: Urgent,
        armed: bool,
    }

    impl LineTransport for Interrupt {
        fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.link.write_all(bytes)
        }

        fn read_line(&mut self, timeout: Duration) -> io::Result<Option<String>> {
            if self.armed {
                self.armed = false;
                if let Some(ch) = &self.channel {
                    ch.send(self.what);
                }
                return Ok(None);
            }
            self.link.read_line(timeout)
        }
    }

    fn interrupted(what: Urgent) -> MarlinController<Interrupt> {
        let mut c = MarlinController::new(Interrupt {
            link: WireLink::new(MarlinDevice::new(), Impair::clean()),
            channel: None,
            what,
            armed: false,
        });
        let ch = c.urgent_channel().unwrap();
        c.transport_mut().channel = Some(ch);
        c.transport_mut().armed = true;
        c
    }

    #[test]
    fn an_urgent_hold_is_the_quick_stop_because_marlin_cannot_resume_and_the_line_that_waits_is_cut_short(
    ) {
        let mut c = interrupted(Urgent::Hold);
        let e = c.send_line("G1 X5 F100").unwrap_err();
        assert!(
            matches!(e, Error::Refused(ref t) if t.contains("urgent")),
            "{e:?}"
        );
        assert!(c.transport().link.heard_text().ends_with("M410\nM5\nM9\n"));
        // the next exchange reads off what the stop left on the way and works
        c.send_line("G1 X6 F100").unwrap();
        assert_eq!(c.status().unwrap().machine_mm[0], 6.0);
    }

    #[test]
    fn an_urgent_stop_of_the_job_turns_off_the_spindle_and_the_coolant() {
        let mut c = interrupted(Urgent::StopJob);
        c.transport_mut().armed = false;
        c.command(Command::Spindle {
            rpm: 10000.0,
            clockwise: true,
        })
        .unwrap();
        c.transport_mut().armed = true;
        assert!(c.send_line("G1 X5 F100").is_err());
        assert!(c.transport().link.heard_text().ends_with("M410\nM5\nM9\n"));
        assert_eq!(c.status().unwrap().spindle_rpm, 0.0);
    }

    #[test]
    fn a_stop_asked_between_two_lines_goes_out_and_the_line_does_not() {
        for (what, sent) in [
            (Urgent::StopJob, "M410\nM5\nM9\n"),
            (Urgent::Hold, "M410\nM5\nM9\n"),
            (Urgent::Reset, "M112\n"),
        ] {
            let mut c = marlin(Impair::clean(), false);
            c.urgent_channel().unwrap().send(what);
            let e = c.send_line("G1 X50 F300").unwrap_err();
            assert_eq!(e, Error::Refused(INTERRUPTED.to_string()), "{what:?}");
            assert_eq!(c.transport().heard_text(), sent, "{what:?}");
        }
    }

    #[test]
    fn a_stop_asked_before_an_order_refuses_the_order_but_not_a_stop_or_the_status() {
        let mut c = marlin(Impair::clean(), false);
        let channel = c.urgent_channel().unwrap();
        channel.send(Urgent::StopJob);
        let order = c.command(Command::Spindle {
            rpm: 9000.0,
            clockwise: true,
        });
        assert_eq!(order, Err(Error::Refused(INTERRUPTED.to_string())));
        assert_eq!(c.transport().heard_text(), "M410\nM5\nM9\n");
        channel.send(Urgent::StopJob);
        c.command(Command::Stop).unwrap();
        channel.send(Urgent::StopJob);
        assert!(c.status().is_ok());
    }

    #[test]
    fn a_stop_that_comes_while_old_answers_are_read_off_still_holds_the_line_back() {
        for numbering in [false, true] {
            let mut c = interrupted(Urgent::StopJob).with_numbering(numbering);
            c.resync = true;
            let e = c.send_line("G1 X5 F100").unwrap_err();
            assert_eq!(e, Error::Refused(INTERRUPTED.to_string()), "{numbering}");
            let heard = c.transport().link.heard_text();
            assert!(!heard.contains("G1 X5"), "{numbering}: {heard:?}");
            // nothing is left half done: the next line is taken
            c.send_line("G1 X6 F100").unwrap();
        }
    }

    /// A stop that arrives just after the answer to the move of a jog has been read, before the next line is written.
    struct StopAfterMove {
        link: WireLink<MarlinDevice>,
        channel: Option<UrgentChannel>,
        moving: bool,
    }

    impl LineTransport for StopAfterMove {
        fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.moving |= bytes.starts_with(b"G1 ");
            self.link.write_all(bytes)
        }

        fn read_line(&mut self, timeout: Duration) -> io::Result<Option<String>> {
            let line = self.link.read_line(timeout)?;
            if self.moving && line.as_deref().is_some_and(|l| l.trim() == "ok") {
                self.moving = false;
                if let Some(channel) = &self.channel {
                    channel.send(Urgent::StopJob);
                }
            }
            Ok(line)
        }
    }

    #[test]
    fn a_jog_that_is_stopped_does_not_leave_the_machine_in_relative_mode() {
        let mut c = MarlinController::new(StopAfterMove {
            link: WireLink::new(MarlinDevice::new(), Impair::clean()),
            channel: None,
            moving: false,
        });
        c.transport_mut().channel = c.urgent_channel();
        // whatever the jog answers, the order that puts absolute mode back is sent
        let _ = c.command(Command::Jog {
            axis: 0,
            distance_mm: 1.0,
            feed_mm_min: 100.0,
        });
        let heard = c.transport().link.heard_text();
        assert!(heard.ends_with("M410\nM5\nM9\nG90\n"), "{heard:?}");
    }

    #[test]
    fn an_urgent_reset_is_the_emergency_stop_and_leaves_marlin_halted() {
        let mut c = interrupted(Urgent::Reset);
        let e = c.send_line("G1 X5 F100").unwrap_err();
        assert!(matches!(e, Error::Refused(_)), "{e:?}");
        assert!(c.halted());
        assert!(c.transport().link.heard_text().ends_with("M112\n"));
        let e = c.send_line("G1 X6 F100").unwrap_err();
        assert!(matches!(e, Error::Alarm(_)), "{e:?}");
        assert_eq!(e.code(), Some(E_HALTED));
    }

    #[test]
    fn the_speed_of_the_spindle_follows_the_lines_of_the_program_and_the_emergency_stop() {
        let mut c = marlin(Impair::clean(), false);
        c.send_line("M3 S9000").unwrap();
        assert_eq!(c.status().unwrap().spindle_rpm, 9000.0);
        c.send_line("M5").unwrap();
        assert_eq!(c.status().unwrap().spindle_rpm, 0.0);
        c.send_line("M4 S7000").unwrap();
        assert_eq!(c.status().unwrap().spindle_rpm, 7000.0);
        c.command(Command::EmergencyStop).unwrap();
        c.command(Command::Unlock).unwrap();
        assert_eq!(c.status().unwrap().spindle_rpm, 0.0);
    }

    #[test]
    fn a_marlin_line_with_a_sign_that_is_not_ascii_is_refused_whole() {
        let mut c = marlin(Impair::clean(), false);
        assert!(matches!(
            c.send_line("G0 Z\u{2212}5"),
            Err(Error::Refused(_))
        ));
        assert!(c.transport().heard_text().is_empty());
    }
}
