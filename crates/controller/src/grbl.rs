// =============================================================================
// EH3D-COMMON - crates/controller/src/grbl.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! GRBL 1.1 over a line transport (a serial port in practice): the status report, the orders and the lines of G-code, as the free firmware
//! defines them. grblHAL and FluidNC speak the same protocol, so the same controller drives them (each reports itself as its own family).
//!
//! The lines are sent one at a time and each one waits for its `ok` (or `error:N`): simple and safe, not the fastest way to stream.
//!
//! A pause is the feed hold (`!`), which leaves the spindle turning. [`GrblController::with_spindle_stop_on_pause`] (off by default) adds the
//! safety door byte (`0x84`), with which the firmware also turns the spindle and the coolant off, and turns them on again when it resumes.
//!
//! A line that gets no answer is not left running, whatever that option says: a homing is reset, and a jog is cancelled or anything else held
//! with the safety door byte behind it, so that the tool is turned off too. The same is tried when the link fails on a line.

use std::io;
use std::time::{Duration, Instant};

use crate::urgent::{Urgent, UrgentChannel};
use crate::{Capabilities, Command, Controller, Error, Family, State, Status, AXES};

/// What the controller needs from the link: bytes out, and lines in with a time limit.
pub trait LineTransport {
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// The next line, or `None` when nothing came in the time given.
    fn read_line(&mut self, timeout: Duration) -> io::Result<Option<String>>;
}

/// The control bytes of the protocol.
const STATUS: u8 = b'?';
const HOLD: u8 = b'!';
const RESUME: u8 = b'~';
const RESET: u8 = 0x18;
const JOG_CANCEL: u8 = 0x85;
const SAFETY_DOOR: u8 = 0x84;

/// The millimetres of an inch, for a controller set to report in inches (`$13=1`).
const INCH_MM: f64 = 25.4;

/// How long a pause that stops the spindle waits for the controller to say it is in the door state.
const DOOR_CONFIRM: Duration = Duration::from_secs(2);

/// What a pause that was asked to stop the spindle says when the controller does not confirm it.
const SPINDLE_NOT_STOPPED: &str =
    "the feed is held, but the controller did not confirm that it stopped the spindle";

/// How long the controller waits for the end of a line, by the kind of line. Most lines are taken at once; a homing cycle (`$H`) and a
/// jog (`$J=...`) answer only when the machine has finished moving, which can take a long time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    /// Any line that is not one of the two below, the status report and the settings.
    pub line: Duration,
    /// The homing cycle (`$H`).
    pub homing: Duration,
    /// A jog (`$J=...`).
    pub jog: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Timeouts {
            line: Duration::from_secs(5),
            homing: Duration::from_secs(120),
            jog: Duration::from_secs(60),
        }
    }
}

/// The most a line may wait for its answer while the machine says it is working (unless the program sets another limit).
pub const MAX_BUSY_WAIT: Duration = Duration::from_secs(4 * 3600);

/// How often a controller that is waiting looks at its [`UrgentChannel`], when somebody else holds a handle of it.
const URGENT_POLL: Duration = Duration::from_millis(25);

/// What a line that was cut short by an urgent stop says.
const INTERRUPTED: &str = "interrupted by an urgent stop";

enum Probe {
    Answered(Result<(), Error>),
    Busy,
    Silent,
}

/// The kinds of line that wait for different times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Homing,
    Jog,
}

impl Kind {
    fn of(text: &str) -> Kind {
        let t = text.trim().to_ascii_uppercase();
        if t.starts_with("$J=") {
            Kind::Jog
        } else if t.starts_with("$H") {
            Kind::Homing
        } else {
            Kind::Plain
        }
    }
}

/// How long a dwell (`G4 P<seconds>`) holds its answer back; zero for any other line.
fn dwell_of(text: &str) -> Duration {
    let words = crate::marlin::gcode_words(text);
    if !words.contains(&('G', Some(4.0))) {
        return Duration::ZERO;
    }
    words
        .iter()
        .find_map(|&(letter, n)| n.filter(|_| letter == 'P'))
        .filter(|s| s.is_finite() && *s > 0.0)
        .map_or(Duration::ZERO, |s| Duration::from_secs_f64(s.min(3600.0)))
}

pub struct GrblController<T: LineTransport> {
    transport: T,
    family: Family,
    timeouts: Timeouts,
    /// The offset of the work from the machine, which GRBL reports from time to time (`WCO:`).
    wco: [f64; AXES],
    /// The bytes another thread asks to send out of turn.
    urgent: UrgentChannel,
    /// The most a line waits for its answer while the machine says it is working.
    busy_max: Duration,
    /// A reset went out and its greeting has not been read yet: that greeting is expected, not a restart of the controller by itself.
    reset_sent: bool,
    /// A pause also stops the spindle and the coolant (the safety door of the firmware).
    stop_spindle_on_pause: bool,
    /// The controller reports positions and feeds in inches (`$13=1`), as far as its settings have been seen.
    report_inches: bool,
    /// A line was not answered in time: what is on the way is read off before the next one.
    resync: bool,
}

/// What a controller that restarted by itself (a power dip, a noisy cable, its own button) is told as: it comes back idle, with the spindle off and its modal state lost.
const RESTARTED: &str =
    "the controller restarted by itself: the position and the modal state are lost";

/// Whether a line is the greeting a GRBL prints when it starts (`Grbl 1.1h ['$' for help]`, `GrblHAL 1.1f ...`).
fn is_greeting(line: &str) -> bool {
    line.trim().starts_with("Grbl")
}

impl<T: LineTransport> GrblController<T> {
    pub fn new(transport: T) -> Self {
        GrblController {
            transport,
            family: Family::Grbl,
            timeouts: Timeouts::default(),
            // not reported yet
            wco: [f64::NAN; AXES],
            urgent: UrgentChannel::new(),
            busy_max: MAX_BUSY_WAIT,
            reset_sent: false,
            stop_spindle_on_pause: false,
            report_inches: false,
            resync: false,
        }
    }

    /// Makes a pause ([`Command::Pause`] and [`Urgent::Hold`]) stop the spindle and the coolant as well as the motion; off by default.
    ///
    /// After the feed hold the safety door byte (`0x84`) is sent: the firmware goes to its door state and turns both off. A resume is the
    /// same `~` as always: the firmware turns them on again and waits its own delay before the machine moves. A firmware built to park does
    /// so. [`Command::Pause`] asks for the state and is an error when the door state is not confirmed (the feed stays held); a pause sent
    /// through the [`UrgentChannel`] cannot wait for that answer, so look at the status. A door byte during a homing ends it with an alarm.
    pub fn with_spindle_stop_on_pause(mut self, on: bool) -> Self {
        self.stop_spindle_on_pause = on;
        self
    }

    /// Whether the reports are being read as inches: a `$13=1` has been seen among the settings (in [`Controller::max_travel`], in the answer
    /// to `$$` or in a line sent). The positions and the feed of [`Status`] are in mm all the same.
    pub fn reports_in_inches(&self) -> bool {
        self.report_inches
    }

    /// Reads a status report in the units the controller is set to; what comes out is in mm.
    fn read_report(&mut self, line: &str) -> Option<Status> {
        let scale = if self.report_inches { INCH_MM } else { 1.0 };
        parse_status_scaled(line, &mut self.wco, scale)
    }

    /// Learns the unit of the reports from a line of the settings.
    fn note_setting(&mut self, line: &str) {
        if let Some((13, value)) = parse_setting(line) {
            self.report_inches = value != 0.0;
        }
    }

    /// After a line that got no answer: reads off what arrived late, so that an old `ok` is not taken for the answer to the next line.
    fn drain_late(&mut self) -> Result<(), Error> {
        if !self.resync {
            return Ok(());
        }
        self.resync = false;
        let wait = self.timeouts.line.min(Duration::from_millis(50));
        for _ in 0..256 {
            match self.transport.read_line(wait).map_err(Self::link)? {
                Some(l) if is_greeting(&l) => self.greeting()?,
                Some(_) => {}
                None => break,
            }
        }
        Ok(())
    }

    /// Asks for the state until the controller says it is in the door state, at most `limit`.
    fn confirm_door(&mut self, limit: Duration) -> Result<(), Error> {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            self.byte(STATUS)?;
            let ask_until = Instant::now() + Duration::from_millis(250);
            loop {
                let left = ask_until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                let Some(l) = self.transport.read_line(left).map_err(Self::link)? else {
                    return Err(Error::Refused(SPINDLE_NOT_STOPPED.to_string()));
                };
                let l = l.trim();
                if is_greeting(l) {
                    self.greeting()?;
                    continue;
                }
                if let Some(code) = l.strip_prefix("ALARM:") {
                    return Err(Error::Alarm(format!("alarm {code}")));
                }
                if l.starts_with("<Door") {
                    return Ok(());
                }
                if l.starts_with('<') {
                    std::thread::sleep(Duration::from_millis(25));
                    break;
                }
            }
        }
        Err(Error::Refused(SPINDLE_NOT_STOPPED.to_string()))
    }

    /// The same protocol reported as another family (grblHAL, FluidNC).
    pub fn as_family(mut self, family: Family) -> Self {
        self.family = family;
        self
    }

    /// The time to wait for an ordinary line (the others keep theirs).
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeouts.line = timeout;
        self
    }

    /// The times to wait for each kind of line.
    pub fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// The most a line waits for its answer while the machine says it is working (a limit of zero waits for the ordinary time only).
    pub fn with_busy_limit(mut self, limit: Duration) -> Self {
        self.busy_max = limit;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    fn link(e: io::Error) -> Error {
        Error::Link(e.to_string())
    }

    /// Whether somebody else holds a handle of the urgent channel, so that the waits must look at it.
    fn watched(&self) -> bool {
        self.urgent.handles() > 1
    }

    /// Writes the urgent bytes that are waiting. `Ok(true)` when one of them ended the job (the stop, the reset).
    fn flush_urgent(&mut self) -> Result<bool, Error> {
        let mut ended = false;
        for u in self.urgent.take() {
            match u {
                Urgent::StopJob => {
                    // as `Command::Stop`: hold, wait until the machine stands still, then reset
                    self.byte(HOLD)?;
                    self.wait_hold_done(Duration::from_secs(3));
                    self.byte(RESET)?;
                }
                Urgent::Hold if self.stop_spindle_on_pause => {
                    self.byte(HOLD)?;
                    self.byte(SAFETY_DOOR)?;
                }
                other => {
                    if matches!(other, Urgent::Reset) {
                        self.reset_sent = true;
                    }
                    self.transport
                        .write_all(other.bytes())
                        .map_err(Self::link)?
                }
            }
            ended |= u.ends_job();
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

    /// The next line, waiting at most `left`. When somebody can send urgent bytes the wait is cut in short slices and the channel is looked
    /// at between them, so that an urgent byte goes out within a few milliseconds whatever the line is waiting for; a reset or a stop
    /// that went out ends the wait with an error, because the line will not be answered.
    fn read_next(&mut self, left: Duration) -> Result<Option<String>, Error> {
        if !self.watched() {
            // nobody can add to the channel during a plain wait, but what was added before it goes out first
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
                .read_line(remaining.min(URGENT_POLL))
                .map_err(Self::link)?
            {
                return Ok(Some(l));
            }
        }
    }

    /// Asks for the state until the hold is complete (`Hold:0`, or idle or alarm), at most `limit`.
    fn wait_hold_done(&mut self, limit: Duration) {
        let end = Instant::now() + limit;
        while Instant::now() < end {
            if self.byte(STATUS).is_err() {
                return;
            }
            let ask_until = Instant::now() + Duration::from_millis(250);
            while Instant::now() < ask_until {
                let left = ask_until.saturating_duration_since(Instant::now());
                match self.transport.read_line(left) {
                    Ok(Some(l)) => {
                        let l = l.trim();
                        if l.starts_with("<Hold:0")
                            || l.starts_with("<Door:0")
                            || l.starts_with("<Door:1")
                            || l.starts_with("<Idle")
                            || l.starts_with("<Alarm")
                        {
                            return;
                        }
                        if l.starts_with('<') {
                            break;
                        }
                    }
                    Ok(None) | Err(_) => return,
                }
            }
        }
    }

    /// Waits for the end of an order, at most `limit` in all: `ok` is done; `error:N` and `ALARM:N` are refused; the other lines
    /// (messages, reports) are skipped.
    fn wait_ok(&mut self, limit: Duration) -> Result<(), Error> {
        let end = Instant::now() + limit;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Timeout);
            }
            match self.read_next(left)? {
                None => return Err(Error::Timeout),
                Some(l) => {
                    let l = l.trim();
                    if is_greeting(l) {
                        self.greeting()?;
                        continue;
                    }
                    if l == "ok" {
                        return Ok(());
                    }
                    if let Some(code) = l.strip_prefix("error:") {
                        return Err(Error::Refused(format!("error {code}")));
                    }
                    if let Some(code) = l.strip_prefix("ALARM:") {
                        return Err(Error::Alarm(format!("alarm {code}")));
                    }
                    // a report that answers a status request sent out of turn: it is left for whoever watches the position
                    if let Some(status) = self.read_report(l) {
                        self.urgent.publish_report(status);
                    }
                    self.note_setting(l);
                }
            }
        }
    }

    fn line(&mut self, text: &str) -> Result<(), Error> {
        let kind = Kind::of(text);
        let limit = match kind {
            Kind::Plain => self.timeouts.line + dwell_of(text),
            Kind::Homing => self.timeouts.homing,
            Kind::Jog => self.timeouts.jog,
        };
        let done = self.exchange_line(text, kind, limit);
        if matches!(done, Err(Error::Link(_))) {
            // the link failed with the machine possibly moving: the stop is tried all the same, as the bytes may still get through
            self.resync = true;
            self.stop_unanswered(kind);
        }
        done
    }

    /// Never leaves the machine moving nor the tool turning: a homing cycle ignores a hold, so it is reset (which stops the tool too); a
    /// jog is cancelled and the rest is held, and the safety door byte behind either turns the spindle and the coolant off. Each byte is
    /// tried whatever became of the one before.
    fn stop_unanswered(&mut self, kind: Kind) {
        let bytes: &[u8] = match kind {
            Kind::Homing => &[RESET],
            Kind::Jog => &[JOG_CANCEL, SAFETY_DOOR],
            Kind::Plain => &[HOLD, SAFETY_DOOR],
        };
        for &b in bytes {
            let _ = self.byte(b);
        }
    }

    /// Writes one line and waits for its end.
    fn exchange_line(&mut self, text: &str, kind: Kind, limit: Duration) -> Result<(), Error> {
        // what was asked to go out of turn goes first
        self.check_urgent()?;
        self.drain_late()?;
        // a stop may have come while the old answers were read off
        self.check_urgent()?;
        self.transport
            .write_all(format!("{text}\n").as_bytes())
            .map_err(Self::link)?;
        let mut done = self.wait_ok(limit);
        // GRBL answers `ok` when the line enters its buffer, which with the buffer full is when an older block ends: a slow move, a dwell or
        // a spindle change can keep it from answering far longer than the limit while the machine works. As long as it says it is busy, wait on.
        let mut waited = limit;
        while kind == Kind::Plain && done == Err(Error::Timeout) && waited < self.busy_max {
            match self.probe_busy() {
                Probe::Answered(r) => {
                    done = r;
                    break;
                }
                Probe::Busy => {
                    done = self.wait_ok(limit);
                    waited += limit;
                }
                Probe::Silent => break,
            }
        }
        if done.is_ok() {
            // a setting the program wrote itself
            self.note_setting(text);
        }
        // after an alarm or a restart of the controller, an `ok` still on its way belongs to this line, not to the next one
        if matches!(&done, Err(Error::Alarm(_)))
            || matches!(&done, Err(Error::Refused(t)) if t == RESTARTED)
        {
            self.resync = true;
        }
        if done == Err(Error::Timeout) {
            self.resync = true;
            self.stop_unanswered(kind);
        }
        done
    }

    /// Asks for the state while an order has not been answered: tells whether the answer came meanwhile, the machine is working or it is silent.
    fn probe_busy(&mut self) -> Probe {
        if self.byte(STATUS).is_err() {
            return Probe::Silent;
        }
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Probe::Silent;
            }
            match self.read_next(left) {
                Err(e @ Error::Refused(_)) => return Probe::Answered(Err(e)),
                Ok(Some(l)) => {
                    let l = l.trim();
                    if is_greeting(l) {
                        return match self.greeting() {
                            Ok(()) => Probe::Silent,
                            Err(e) => Probe::Answered(Err(e)),
                        };
                    }
                    if l == "ok" {
                        return Probe::Answered(Ok(()));
                    }
                    if let Some(code) = l.strip_prefix("error:") {
                        return Probe::Answered(Err(Error::Refused(format!("error {code}"))));
                    }
                    if let Some(code) = l.strip_prefix("ALARM:") {
                        return Probe::Answered(Err(Error::Alarm(format!("alarm {code}"))));
                    }
                    if l.starts_with("<Run")
                        || l.starts_with("<Hold")
                        || l.starts_with("<Door")
                        || l.starts_with("<Jog")
                        || l.starts_with("<Home")
                    {
                        return Probe::Busy;
                    }
                    if l.starts_with('<') {
                        return Probe::Silent;
                    }
                }
                _ => return Probe::Silent,
            }
        }
    }

    /// Reads the greeting of a start: expected after a reset this program sent (then it is only consumed), otherwise the controller restarted
    /// by itself between two lines and the program must stop.
    fn greeting(&mut self) -> Result<(), Error> {
        if self.reset_sent {
            self.reset_sent = false;
            Ok(())
        } else {
            Err(Error::Refused(RESTARTED.to_string()))
        }
    }

    fn byte(&mut self, b: u8) -> Result<(), Error> {
        self.transport.write_all(&[b]).map_err(Self::link)?;
        // only a reset that went out has a greeting to be expected: otherwise the next one is a restart of the controller by itself
        if b == RESET {
            self.reset_sent = true;
        }
        Ok(())
    }
}

/// A line without its comments (`( ... )` and `;` to the end) and without the characters that GRBL takes as real-time commands wherever they
/// are in the stream (`!`, `~`, `?`, the reset and everything that is not ASCII): a comment such as `(tool change!)` would otherwise hold the feed.
fn without_comments_and_realtime(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = 0u32;
    for c in line.chars() {
        match c {
            ';' if depth == 0 => break,
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            '!' | '~' | '?' | '\u{18}' => {}
            c if c.is_ascii() && !c.is_ascii_control() || c == ' ' || c == '\t' => out.push(c),
            _ => {}
        }
    }
    out
}

/// Reads a line of the settings (`$130=500.000`): the number and the value. `None` when the line is not one.
fn parse_setting(line: &str) -> Option<(u32, f64)> {
    let (key, value) = line.trim().strip_prefix('$')?.split_once('=')?;
    let value: f64 = value.split_whitespace().next()?.parse().ok()?;
    value
        .is_finite()
        .then_some((key.trim().parse().ok()?, value))
}

fn axis_name(axis: usize) -> Result<char, Error> {
    ['X', 'Y', 'Z', 'A', 'B', 'C']
        .get(axis)
        .copied()
        .ok_or(Error::Unsupported("that axis"))
}

/// Reads a status report (`<Idle|MPos:1.000,2.000,3.000|FS:0,0|...>`); `wco` is the work offset known so far and is updated when the
/// report brings one. `None` when the line is not a report.
pub fn parse_status(line: &str, wco: &mut [f64; AXES]) -> Option<Status> {
    parse_status_scaled(line, wco, 1.0)
}

/// [`parse_status`] for a controller that reports lengths in a unit of `scale` mm: X, Y, Z and the feed are multiplied by it (the other
/// axes are left as they come).
fn parse_status_scaled(line: &str, wco: &mut [f64; AXES], scale: f64) -> Option<Status> {
    let body = line.trim().strip_prefix('<')?.strip_suffix('>')?;
    let mut parts = body.split('|');
    let head = parts.next()?;
    let state = match head.split(':').next()? {
        "Idle" => State::Idle,
        "Run" => State::Run,
        "Hold" => State::Hold,
        "Jog" => State::Jog,
        "Home" => State::Home,
        "Alarm" => State::Alarm,
        "Door" => State::Door,
        "Check" => State::Check,
        "Sleep" => State::Sleep,
        _ => State::Unknown,
    };
    let mut st = Status {
        state,
        ..Status::default()
    };
    // one number that cannot be read refuses the whole report: leaving it out would give the ones after it to other axes
    let nums = |v: &str| -> Option<Vec<f64>> {
        v.split(',')
            .map(|n| n.trim().parse::<f64>().ok().filter(|x| x.is_finite()))
            .collect()
    };
    let lengths = |v: &str| -> Option<Vec<f64>> {
        Some(
            nums(v)?
                .into_iter()
                .enumerate()
                .map(|(i, n)| if i < 3 { n * scale } else { n })
                .collect(),
        )
    };
    let mut mpos: Option<Vec<f64>> = None;
    let mut wpos: Option<Vec<f64>> = None;
    for p in parts {
        let Some((k, v)) = p.split_once(':') else {
            continue;
        };
        match k {
            "MPos" => mpos = Some(lengths(v)?),
            "WPos" => wpos = Some(lengths(v)?),
            "WCO" => {
                for (i, n) in lengths(v)?.into_iter().take(AXES).enumerate() {
                    wco[i] = n;
                }
            }
            "FS" => {
                let n = nums(v)?;
                st.feed_mm_min = n.first().copied().unwrap_or(0.0) * scale;
                st.spindle_rpm = n.get(1).copied().unwrap_or(0.0);
            }
            "F" => st.feed_mm_min = nums(v)?.first().copied().unwrap_or(0.0) * scale,
            "Bf" => {
                // free blocks of the planner (of 15 here) and free bytes of the serial buffer
                let n = nums(v)?;
                if let Some(&blocks) = n.first() {
                    st.buffer_percent =
                        Some((100.0 - blocks.min(15.0) / 15.0 * 100.0).round() as u8);
                }
            }
            "Pn" => st.pins = v.to_string(),
            _ => {}
        }
    }
    match (mpos, wpos) {
        (Some(m), w) => {
            for (i, n) in m.into_iter().take(AXES).enumerate() {
                st.machine_mm[i] = n;
                // an offset not reported yet is not zero: the place of the work is then not known
                if wco[i].is_nan() {
                    st.work_mm[i] = n;
                    st.work_known = false;
                } else {
                    st.work_mm[i] = n - wco[i];
                }
            }
            if let Some(w) = w {
                st.work_known = true;
                for (i, n) in w.into_iter().take(AXES).enumerate() {
                    st.work_mm[i] = n;
                }
            }
        }
        (None, Some(w)) => {
            for (i, n) in w.into_iter().take(AXES).enumerate() {
                st.work_mm[i] = n;
                st.machine_mm[i] = if wco[i].is_nan() { n } else { n + wco[i] };
            }
        }
        (None, None) => {}
    }
    Some(st)
}

impl<T: LineTransport> Controller for GrblController<T> {
    fn family(&self) -> Family {
        self.family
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
            pause: true,
            emergency_stop: true,
            tool_changer: false,
            gcode: true,
            pause_between_lines: false,
        }
    }

    fn status(&mut self) -> Result<Status, Error> {
        self.flush_urgent()?;
        self.byte(STATUS)?;
        // one limit for the whole answer: lines that keep coming and are no report must not hold the program for ever
        let until = Instant::now() + self.timeouts.line;
        loop {
            match self
                .transport
                .read_line(self.timeouts.line)
                .map_err(Self::link)?
            {
                None => return Err(Error::Timeout),
                Some(l) => {
                    if is_greeting(&l) {
                        self.greeting()?;
                        continue;
                    }
                    if let Some(st) = self.read_report(&l) {
                        return Ok(st);
                    }
                    if Instant::now() >= until {
                        return Err(Error::Timeout);
                    }
                }
            }
        }
    }

    fn command(&mut self, command: Command) -> Result<(), Error> {
        // after a stop that was still waiting, only what stops or holds is carried out
        if self.flush_urgent()?
            && !matches!(
                command,
                Command::Pause | Command::JogStop | Command::Stop | Command::EmergencyStop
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
                self.line(&format!("$J=G91G21{a}{distance_mm:.3}F{feed_mm_min:.0}"))
            }
            Command::JogStop => self.byte(JOG_CANCEL),
            Command::Home(axes) => {
                if axes.is_empty() {
                    self.line("$H")
                } else {
                    // GRBL 1.1 homes all the axes with one command
                    Err(Error::Unsupported("homing some of the axes"))
                }
            }
            Command::Pause => {
                self.byte(HOLD)?;
                if !self.stop_spindle_on_pause {
                    return Ok(());
                }
                self.byte(SAFETY_DOOR)?;
                self.confirm_door(DOOR_CONFIRM)
            }
            Command::Resume => self.byte(RESUME),
            Command::Stop => {
                // hold first so that the machine stops moving; the reset waits until it has (a reset while it still moves loses steps
                // and raises ALARM:3); when it does not say so in time the reset goes anyway and the position must be taken as lost
                self.byte(HOLD)?;
                self.wait_hold_done(Duration::from_secs(3));
                self.byte(RESET)
            }
            Command::EmergencyStop => self.byte(RESET),
            Command::Unlock => self.line("$X"),
            Command::ZeroWork(axes) => {
                let mut words = String::new();
                let axes = if axes.is_empty() { vec![0, 1, 2] } else { axes };
                for a in axes {
                    words.push_str(&format!("{}0", axis_name(a)?));
                }
                // P0 is the work system in use (G54 to G59), whichever line of the program or of the operator chose it
                self.line(&format!("G10L20P0{words}"))
            }
            Command::Spindle { rpm, clockwise } => {
                if rpm <= 0.0 {
                    self.line("M5")
                } else {
                    self.line(&format!("{}S{rpm:.0}", if clockwise { "M3" } else { "M4" }))
                }
            }
            Command::Coolant(on) => self.line(if on { "M8" } else { "M9" }),
        }
    }

    fn urgent_channel(&self) -> Option<UrgentChannel> {
        Some(self.urgent.clone())
    }

    fn max_travel(&mut self) -> Result<Option<[f64; 3]>, Error> {
        self.flush_urgent()?;
        self.drain_late()?;
        self.transport.write_all(b"$$\n").map_err(Self::link)?;
        let end = Instant::now() + self.timeouts.line;
        let mut found: [Option<f64>; 3] = [None; 3];
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Timeout);
            }
            match self.transport.read_line(left).map_err(Self::link)? {
                None => return Err(Error::Timeout),
                Some(l) => {
                    let l = l.trim();
                    if is_greeting(l) {
                        self.greeting()?;
                        continue;
                    }
                    if l == "ok" {
                        break;
                    }
                    if let Some(code) = l.strip_prefix("error:") {
                        return Err(Error::Refused(format!("error {code}")));
                    }
                    self.note_setting(l);
                    if let Some((n, v)) = parse_setting(l) {
                        if (130..=132).contains(&n) {
                            found[(n - 130) as usize] = Some(v);
                        }
                    }
                }
            }
        }
        Ok(match found {
            [Some(x), Some(y), Some(z)] if x > 0.0 && y > 0.0 && z > 0.0 => Some([x, y, z]),
            _ => None,
        })
    }

    fn send_line(&mut self, line: &str) -> Result<(), Error> {
        crate::marlin::refuse_foreign(line)?;
        let clean = without_comments_and_realtime(line);
        let l = clean.trim();
        if l.is_empty() {
            return Ok(());
        }
        self.line(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockTransport;
    use crate::urgent::Urgent;

    /// A link that fails: its first `failing_writes` writes are lost, and nothing can be read from it.
    struct BrokenLink {
        tried: Vec<u8>,
        failing_writes: usize,
    }

    impl LineTransport for BrokenLink {
        fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.tried.extend_from_slice(bytes);
            if self.failing_writes > 0 {
                self.failing_writes -= 1;
                return Err(io::Error::from(io::ErrorKind::BrokenPipe));
            }
            Ok(())
        }

        fn read_line(&mut self, _: Duration) -> io::Result<Option<String>> {
            Err(io::Error::from(io::ErrorKind::BrokenPipe))
        }
    }

    #[test]
    fn a_link_that_fails_on_a_line_still_gets_the_stop_tried() {
        for (line, stop) in [
            ("G1 X10 F100", &[HOLD, SAFETY_DOOR][..]),
            ("$J=G91X10F100", &[JOG_CANCEL, SAFETY_DOOR][..]),
            ("$H", &[RESET][..]),
        ] {
            // the line is not written at all, or it is and its answer cannot be read; the first byte of the stop may be lost too
            for failing_writes in [0, 1, 2] {
                let mut c = GrblController::new(BrokenLink {
                    tried: Vec::new(),
                    failing_writes,
                });
                assert!(
                    matches!(c.send_line(line), Err(Error::Link(_))),
                    "{line} {failing_writes}"
                );
                let mut want = format!("{line}\n").into_bytes();
                want.extend_from_slice(stop);
                assert_eq!(c.transport().tried, want, "{line} {failing_writes}");
                // a reset that did not go out has no greeting to be expected
                assert_eq!(
                    c.reset_sent,
                    stop == [RESET] && failing_writes < 2,
                    "{line} {failing_writes}"
                );
            }
        }
    }

    #[test]
    fn the_longest_travel_is_read_from_the_settings_of_the_controller() {
        let mock = MockTransport::with_replies(&[
            "$100=250.000",
            "$130=300.000",
            "$131=200.500",
            "$132=45.000",
            "ok",
        ]);
        let mut g = GrblController::new(mock);
        assert_eq!(g.max_travel(), Ok(Some([300.0, 200.5, 45.0])));
        assert_eq!(g.transport().text(), "$$\n");
    }

    #[test]
    fn a_controller_that_does_not_give_all_three_travels_or_does_not_answer_says_so() {
        // one of the three is missing, or it is not a positive number: nothing is claimed
        let mut g = GrblController::new(MockTransport::with_replies(&[
            "$130=300.000",
            "$131=200.000",
            "ok",
        ]));
        assert_eq!(g.max_travel(), Ok(None));
        let mut g = GrblController::new(MockTransport::with_replies(&[
            "$130=300.000",
            "$131=0.000",
            "$132=45.000",
            "ok",
        ]));
        assert_eq!(g.max_travel(), Ok(None));
        // silence is a timeout; a refusal is a refusal
        let mut g = GrblController::new(MockTransport::with_replies(&["$130=300.000"]));
        assert_eq!(g.max_travel(), Err(Error::Timeout));
        let mut g = GrblController::new(MockTransport::with_replies(&["error:3"]));
        assert!(matches!(g.max_travel(), Err(Error::Refused(_))));
        assert_eq!(parse_setting("$130=300.000"), Some((130, 300.0)));
        assert_eq!(parse_setting("<Idle>"), None);
        assert_eq!(parse_setting("$130=abc"), None);
    }

    #[test]
    fn a_status_report_is_read_with_the_work_offset() {
        let mut wco = [0.0; AXES];
        let s = parse_status(
            "<Idle|MPos:10.000,20.000,-1.500|FS:0,0|WCO:2.000,3.000,0.500>",
            &mut wco,
        )
        .unwrap();
        assert_eq!(s.state, State::Idle);
        assert_eq!(&s.machine_mm[..3], &[10.0, 20.0, -1.5]);
        assert_eq!(&s.work_mm[..3], &[8.0, 17.0, -2.0]);
        // a later report that does not bring the offset keeps the one known
        let s = parse_status(
            "<Run|MPos:11.000,20.000,-1.500|FS:600,12000|Bf:10,100|Pn:XZ>",
            &mut wco,
        )
        .unwrap();
        assert_eq!(s.state, State::Run);
        assert_eq!(s.work_mm[0], 9.0);
        assert_eq!((s.feed_mm_min, s.spindle_rpm), (600.0, 12000.0));
        assert_eq!(s.pins, "XZ");
        assert_eq!(s.buffer_percent, Some(33));
        // work position reports
        let s = parse_status("<Hold:0|WPos:1.000,2.000,3.000>", &mut wco).unwrap();
        assert_eq!(s.state, State::Hold);
        assert_eq!(&s.work_mm[..3], &[1.0, 2.0, 3.0]);
        assert_eq!(&s.machine_mm[..3], &[3.0, 5.0, 3.5]);
        // not a report
        assert!(parse_status("ok", &mut wco).is_none());
        assert!(parse_status("[MSG:Caution]", &mut wco).is_none());
        assert_eq!(
            parse_status("<Weird|MPos:0,0,0>", &mut wco).unwrap().state,
            State::Unknown
        );
    }

    #[test]
    fn the_status_is_asked_with_a_question_mark_and_skips_what_is_not_a_report() {
        let t =
            MockTransport::with_replies(&["[MSG:Hello]", "<Idle|MPos:0.000,0.000,0.000|FS:0,0>"]);
        let mut c = GrblController::new(t);
        assert_eq!(c.status().unwrap().state, State::Idle);
        assert_eq!(c.transport().text(), "?");
        let mut c =
            GrblController::new(MockTransport::default()).with_timeout(Duration::from_millis(1));
        assert_eq!(c.status(), Err(Error::Timeout));
    }

    #[test]
    fn the_orders_are_the_lines_and_the_bytes_of_the_protocol() {
        let t = MockTransport::with_replies(&["ok"; 12]);
        let mut c = GrblController::new(t);
        c.command(Command::Jog {
            axis: 0,
            distance_mm: -2.5,
            feed_mm_min: 300.0,
        })
        .unwrap();
        c.command(Command::Home(vec![])).unwrap();
        c.command(Command::Unlock).unwrap();
        c.command(Command::ZeroWork(vec![0, 1])).unwrap();
        c.command(Command::Spindle {
            rpm: 12000.0,
            clockwise: true,
        })
        .unwrap();
        c.command(Command::Spindle {
            rpm: 0.0,
            clockwise: true,
        })
        .unwrap();
        c.command(Command::Coolant(true)).unwrap();
        c.command(Command::Pause).unwrap();
        c.command(Command::Resume).unwrap();
        c.command(Command::JogStop).unwrap();
        c.command(Command::EmergencyStop).unwrap();
        assert_eq!(
            c.transport().text(),
            "$J=G91G21X-2.500F300\n$H\n$X\nG10L20P0X0Y0\nM3S12000\nM5\nM8\n!~\u{85}\u{18}"
        );
        // Stop holds and then resets
        let mut c = GrblController::new(MockTransport::default());
        c.command(Command::Stop).unwrap();
        assert_eq!(c.transport().written, vec![b'!', b'?', 0x18]);
    }

    #[test]
    fn a_line_keeps_waiting_while_the_machine_is_working() {
        let quick = Timeouts {
            line: Duration::from_millis(1),
            homing: Duration::from_millis(1),
            jog: Duration::from_millis(1),
        };
        // no answer within the limit, the machine says it runs, then the ok comes
        struct Script(std::collections::VecDeque<Option<&'static str>>, Vec<u8>);
        impl LineTransport for Script {
            fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
                self.1.extend_from_slice(bytes);
                Ok(())
            }
            fn read_line(&mut self, _timeout: Duration) -> io::Result<Option<String>> {
                Ok(self.0.pop_front().flatten().map(String::from))
            }
        }
        let t = Script(
            [None, Some("<Run|MPos:0.000,0.000,0.000>"), Some("ok")]
                .into_iter()
                .collect(),
            Vec::new(),
        );
        let mut c = GrblController::new(t).with_timeouts(quick);
        assert_eq!(c.send_line("G1 X100 F60"), Ok(()));
        assert!(
            !c.transport().1.contains(&HOLD),
            "the machine was working: no feed hold"
        );
    }

    /// A transport that gives its reads in the order written (`None` is a read that gets nothing) and keeps what is sent.
    struct Reads(std::collections::VecDeque<Option<&'static str>>, Vec<u8>);

    impl LineTransport for Reads {
        fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
            self.1.extend_from_slice(bytes);
            Ok(())
        }
        fn read_line(&mut self, _timeout: Duration) -> io::Result<Option<String>> {
            Ok(self.0.pop_front().flatten().map(String::from))
        }
    }

    #[test]
    fn a_status_among_endless_other_lines_ends_at_the_limit() {
        struct Chatter(usize);
        impl LineTransport for Chatter {
            fn write_all(&mut self, _bytes: &[u8]) -> io::Result<()> {
                Ok(())
            }
            fn read_line(&mut self, _timeout: Duration) -> io::Result<Option<String>> {
                self.0 += 1;
                std::thread::sleep(Duration::from_millis(1));
                // it stops after a long while, so that a controller without the limit fails the test and does not hang it
                Ok(Some(match self.0 {
                    n if n < 500 => "[MSG:noise]".to_string(),
                    _ => "<Idle|MPos:0.000,0.000,0.000>".to_string(),
                }))
            }
        }
        let quick = Timeouts {
            line: Duration::from_millis(20),
            ..Timeouts::default()
        };
        let mut c = GrblController::new(Chatter(0)).with_timeouts(quick);
        assert_eq!(c.status().unwrap_err(), Error::Timeout);
    }

    fn reads(script: &[Option<&'static str>]) -> GrblController<Reads> {
        GrblController::new(Reads(script.iter().copied().collect(), Vec::new()))
    }

    #[test]
    fn a_pause_is_the_feed_hold_alone_unless_the_spindle_stop_is_asked_for() {
        let mut c = GrblController::new(MockTransport::default());
        c.command(Command::Pause).unwrap();
        assert_eq!(c.transport().written, vec![b'!']);

        let mock = MockTransport::with_replies(&[
            "<Hold:1|MPos:0.000,0.000,0.000>",
            "<Door:0|MPos:0.000,0.000,0.000>",
        ]);
        let mut c = GrblController::new(mock).with_spindle_stop_on_pause(true);
        assert_eq!(c.command(Command::Pause), Ok(()));
        assert_eq!(c.transport().written, vec![b'!', SAFETY_DOOR, b'?', b'?']);
        c.command(Command::Resume).unwrap();
        assert_eq!(c.transport().written.last(), Some(&b'~'));
    }

    #[test]
    fn a_pause_that_cannot_confirm_the_spindle_stop_says_so_and_an_alarm_is_told() {
        let mut c = reads(&[None]).with_spindle_stop_on_pause(true);
        assert_eq!(
            c.command(Command::Pause),
            Err(Error::Refused(SPINDLE_NOT_STOPPED.to_string()))
        );
        assert_eq!(c.transport().1[..2], [b'!', SAFETY_DOOR]);
        let mut c = reads(&[Some("ALARM:6")]).with_spindle_stop_on_pause(true);
        assert!(matches!(c.command(Command::Pause), Err(Error::Alarm(_))));
    }

    #[test]
    fn an_urgent_hold_carries_the_door_byte_only_when_the_spindle_stop_is_asked_for() {
        for (stop, expected) in [(false, vec![b'!']), (true, vec![b'!', SAFETY_DOOR])] {
            let mut c = GrblController::new(MockTransport::default())
                .with_spindle_stop_on_pause(stop)
                .with_timeout(Duration::from_millis(1));
            c.urgent_channel().unwrap().send(Urgent::Hold);
            assert_eq!(c.status(), Err(Error::Timeout));
            let mut written = c.transport().written.clone();
            assert_eq!(written.pop(), Some(b'?'));
            assert_eq!(written, expected);
        }
    }

    #[test]
    fn a_line_waits_while_the_machine_is_in_the_door_state() {
        let mut c = reads(&[None, Some("<Door:0|MPos:0.000,0.000,0.000>"), Some("ok")]);
        assert_eq!(c.send_line("G1 X100 F60"), Ok(()));
        assert!(!c.transport().1.contains(&HOLD));
    }

    #[test]
    fn a_stop_after_a_door_pause_resets_as_soon_as_the_machine_stands_still() {
        let mock = MockTransport::with_replies(&["<Door:0|MPos:0.000,0.000,0.000>"]);
        let mut c = GrblController::new(mock);
        c.command(Command::Stop).unwrap();
        assert_eq!(c.transport().written, vec![b'!', b'?', RESET]);
    }

    #[test]
    fn a_late_ok_is_not_taken_for_the_answer_to_the_next_line() {
        // no answer, a silent probe, then the `ok` of the old line arrives late; the next line is refused
        let mut c = reads(&[None, None, Some("ok"), None, Some("error:20")]);
        assert_eq!(c.send_line("G1 X1 F100"), Err(Error::Timeout));
        assert_eq!(
            c.send_line("G99"),
            Err(Error::Refused("error 20".to_string()))
        );
    }

    #[test]
    fn a_controller_set_to_inches_is_read_in_mm() {
        let mock = MockTransport::with_replies(&[
            "$13=1",
            "$130=300.000",
            "$131=200.000",
            "$132=45.000",
            "ok",
            "<Idle|MPos:1.000,2.000,-1.000|FS:10,12000|WCO:0.500,0.000,0.000>",
            "ok",
            "<Idle|MPos:1.000,2.000,-1.000|FS:10,0>",
        ]);
        let mut c = GrblController::new(mock);
        // the travel settings are in mm whatever the reports are in
        assert_eq!(c.max_travel(), Ok(Some([300.0, 200.0, 45.0])));
        assert!(c.reports_in_inches());
        let s = c.status().unwrap();
        assert!((s.machine_mm[0] - 25.4).abs() < 1e-9);
        assert!((s.machine_mm[2] + 25.4).abs() < 1e-9);
        assert!((s.work_mm[0] - 12.7).abs() < 1e-9);
        assert!((s.feed_mm_min - 254.0).abs() < 1e-9);
        assert_eq!(s.spindle_rpm, 12000.0);
        // a setting the program writes itself is learnt too
        c.send_line("$13=0").unwrap();
        assert!(!c.reports_in_inches());
        assert_eq!(c.status().unwrap().machine_mm[0], 1.0);
    }

    #[test]
    fn a_restart_seen_while_the_settings_are_read_is_told() {
        let mut c = GrblController::new(MockTransport::with_replies(&[
            "Grbl 1.1h ['$' for help]",
            "ok",
        ]));
        assert_eq!(c.max_travel(), Err(Error::Refused(RESTARTED.to_string())));
    }

    #[test]
    fn comments_and_real_time_characters_do_not_reach_the_controller() {
        let mut c = GrblController::new(MockTransport::with_replies(&["ok", "ok", "ok"]));
        c.send_line("G1 X1 (tool change!) F100 ; what?").unwrap();
        c.send_line("(only a comment!)").unwrap();
        c.send_line("M3 S1000 ?!~").unwrap();
        assert_eq!(c.transport().text(), "G1 X1  F100\nM3 S1000\n");
    }

    #[test]
    fn stop_resets_only_after_the_hold_is_complete() {
        let t = MockTransport::with_replies(&[
            "<Hold:1|MPos:0.000,0.000,0.000>",
            "<Hold:0|MPos:0.000,0.000,0.000>",
        ]);
        let mut c = GrblController::new(t);
        c.command(Command::Stop).unwrap();
        assert_eq!(c.transport().written, vec![b'!', b'?', b'?', 0x18]);
    }

    #[test]
    fn a_line_waits_for_its_ok_and_an_error_or_an_alarm_is_said() {
        let t = MockTransport::with_replies(&["ok", "error:20", "ALARM:1"]);
        let mut c = GrblController::new(t);
        assert_eq!(c.send_line("G0 X1"), Ok(()));
        assert_eq!(c.send_line("G99"), Err(Error::Refused("error 20".into())));
        assert!(matches!(c.send_line("G1 X5"), Err(Error::Alarm(_))));
        assert_eq!(c.send_line("   "), Ok(()));
        assert_eq!(c.transport().text(), "G0 X1\nG99\nG1 X5\n");
    }

    #[test]
    fn a_greeting_that_nobody_asked_for_is_a_restart_and_stops_the_program() {
        // the controller restarted between two lines: it greets and answers the next line with ok as if nothing had happened
        let t = MockTransport::with_replies(&["Grbl 1.1h ['$' for help]", "ok"]);
        let mut c = GrblController::new(t);
        assert!(
            matches!(c.send_line("G1 X5 F300"), Err(Error::Refused(m)) if m.contains("restarted by itself"))
        );
        let t = MockTransport::with_replies(&[
            "Grbl 1.1h ['$' for help]",
            "<Idle|MPos:0.000,0.000,0.000>",
        ]);
        let mut c = GrblController::new(t);
        assert!(matches!(c.status(), Err(Error::Refused(m)) if m.contains("restarted")));
    }

    #[test]
    fn the_greeting_after_a_reset_of_ours_is_only_read() {
        let t = MockTransport::with_replies(&[
            "Grbl 1.1h ['$' for help]",
            "ok",
            "Grbl 1.1h ['$' for help]",
            "ok",
        ]);
        let mut c = GrblController::new(t);
        c.command(Command::EmergencyStop).unwrap();
        assert_eq!(c.send_line("G0 X1"), Ok(()));
        // the flag is spent: a second greeting is a restart by itself
        assert!(matches!(c.send_line("G0 X2"), Err(Error::Refused(_))));
        // a reset asked from another thread is ours as well
        let t = MockTransport::with_replies(&["Grbl 1.1h ['$' for help]", "ok"]);
        let mut c = GrblController::new(t);
        c.urgent_channel().unwrap().send(Urgent::Reset);
        assert!(c.send_line("G0 X1").is_err());
        assert_eq!(c.send_line("G0 X1"), Ok(()));
    }

    #[test]
    fn a_stop_asked_between_two_lines_goes_out_and_the_line_does_not() {
        for what in [Urgent::Reset, Urgent::StopJob] {
            let mut c = GrblController::new(MockTransport::with_replies(&["<Hold:0>"]));
            c.urgent_channel().unwrap().send(what);
            assert_eq!(
                c.send_line("G1 X50 F300"),
                Err(Error::Refused(INTERRUPTED.to_string())),
                "{what:?}"
            );
            assert_eq!(c.transport().written.last(), Some(&0x18), "{what:?}");
            assert!(!c.transport().text().contains("G1"), "{what:?}");
        }
        // a hold does not end the job: the line goes in behind it
        let mut c = GrblController::new(MockTransport::with_replies(&["ok"]));
        c.urgent_channel().unwrap().send(Urgent::Hold);
        assert_eq!(c.send_line("G1 X50"), Ok(()));
        assert_eq!(c.transport().written, b"!G1 X50\n".to_vec());
    }

    #[test]
    fn a_stop_asked_before_an_order_refuses_the_order_but_not_a_stop() {
        let mut c = GrblController::new(MockTransport::default());
        let channel = c.urgent_channel().unwrap();
        channel.send(Urgent::Reset);
        assert_eq!(
            c.command(Command::Spindle {
                rpm: 9000.0,
                clockwise: true
            }),
            Err(Error::Refused(INTERRUPTED.to_string()))
        );
        assert_eq!(c.transport().written, vec![0x18]);
        channel.send(Urgent::Reset);
        assert_eq!(c.command(Command::EmergencyStop), Ok(()));
    }

    #[test]
    fn a_stop_that_comes_while_old_answers_are_read_off_still_holds_the_line_back() {
        struct StopOnRead(MockTransport, Option<crate::urgent::UrgentChannel>);
        impl LineTransport for StopOnRead {
            fn write_all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
                self.0.write_all(bytes)
            }
            fn read_line(&mut self, timeout: Duration) -> std::io::Result<Option<String>> {
                match self.1.take() {
                    Some(channel) => {
                        channel.send(Urgent::Reset);
                        Ok(None)
                    }
                    None => self.0.read_line(timeout),
                }
            }
        }
        let mut c = GrblController::new(StopOnRead(MockTransport::default(), None));
        c.transport.1 = c.urgent_channel();
        c.resync = true;
        assert_eq!(
            c.send_line("G1 X5"),
            Err(Error::Refused(INTERRUPTED.to_string()))
        );
        assert_eq!(c.transport.0.written, vec![0x18]);
    }

    #[test]
    fn a_sign_that_is_not_ascii_refuses_the_line() {
        let mut c = GrblController::new(MockTransport::with_replies(&["ok"; 4]));
        assert!(matches!(
            c.send_line("G0 Z\u{2212}5"),
            Err(Error::Refused(_))
        ));
        assert!(c.transport.written.is_empty());
        // in a comment it is only a comment
        c.send_line("G0 Z5 (profundidad \u{2212}5) ; \u{e9}")
            .unwrap();
        assert_eq!(c.transport.written, b"G0 Z5\n");
    }

    #[test]
    fn the_late_ok_of_a_line_with_an_alarm_does_not_answer_the_next_one() {
        let mut c = GrblController::new(MockTransport::with_replies(&["ALARM:1", "ok"]));
        assert!(matches!(c.send_line("G0 X1"), Err(Error::Alarm(_))));
        assert_eq!(c.send_line("G0 X2"), Err(Error::Timeout));
    }

    #[test]
    fn each_kind_of_line_waits_its_own_time() {
        let mut c =
            GrblController::new(MockTransport::with_replies(&["ok"; 4])).with_timeouts(Timeouts {
                line: Duration::from_secs(2),
                homing: Duration::from_secs(90),
                jog: Duration::from_secs(30),
            });
        c.send_line("G0 X1").unwrap();
        c.send_line("$H").unwrap();
        c.send_line("$J=G91X5F100").unwrap();
        c.send_line("$G").unwrap();
        let secs: Vec<u64> = c.transport().timeouts.iter().map(|t| t.as_secs()).collect();
        // each wait is at most the time of its kind (a little less: the time already spent is taken off)
        assert!(secs[0] <= 2 && secs[1] <= 90 && secs[1] >= 89);
        assert!(secs[2] <= 30 && secs[2] >= 29 && secs[3] <= 2);
        assert_eq!(Timeouts::default().homing, Duration::from_secs(120));
    }

    #[test]
    fn a_line_that_does_not_end_stops_the_machine_by_its_kind() {
        let quick = Timeouts {
            line: Duration::from_millis(1),
            homing: Duration::from_millis(1),
            jog: Duration::from_millis(1),
        };
        let mut c = GrblController::new(MockTransport::default()).with_timeouts(quick);
        assert_eq!(c.send_line("$H"), Err(Error::Timeout));
        assert_eq!(c.transport().written.last(), Some(&0x18));
        let mut c = GrblController::new(MockTransport::default()).with_timeouts(quick);
        assert_eq!(c.send_line("$J=G91X5F100"), Err(Error::Timeout));
        assert!(c.transport().written.ends_with(&[JOG_CANCEL, SAFETY_DOOR]));
        let mut c = GrblController::new(MockTransport::default()).with_timeouts(quick);
        assert_eq!(c.send_line("G1 X5 F100"), Err(Error::Timeout));
        assert!(c.transport().written.ends_with(&[b'!', SAFETY_DOOR]));
    }

    #[test]
    fn what_the_controller_cannot_do_is_said_and_the_family_can_be_another_of_the_same_protocol() {
        let mut c = GrblController::new(MockTransport::default()).as_family(Family::FluidNc);
        assert_eq!(c.family(), Family::FluidNc);
        assert_eq!(
            c.command(Command::Home(vec![0])),
            Err(Error::Unsupported("homing some of the axes"))
        );
        assert_eq!(
            c.command(Command::Jog {
                axis: 9,
                distance_mm: 1.0,
                feed_mm_min: 100.0
            }),
            Err(Error::Unsupported("that axis"))
        );
        let caps = c.capabilities();
        assert!(caps.gcode && caps.emergency_stop && !caps.tool_changer);
    }

    /// A link in real time: it answers `ok` after `ok_at`, answers a status question with a report, and keeps what was written.
    struct Timed {
        start: Instant,
        ok_at: Duration,
        ok_given: bool,
        written: Vec<u8>,
        reports: std::collections::VecDeque<String>,
        report: &'static str,
    }

    impl Timed {
        fn new(ok_at: Duration, report: &'static str) -> Timed {
            Timed {
                start: Instant::now(),
                ok_at,
                ok_given: false,
                written: Vec::new(),
                reports: Default::default(),
                report,
            }
        }
    }

    impl LineTransport for Timed {
        fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
            if bytes == b"?" {
                self.reports.push_back(self.report.to_string());
            }
            self.written.extend_from_slice(bytes);
            Ok(())
        }
        fn read_line(&mut self, timeout: Duration) -> io::Result<Option<String>> {
            // like a port: it gives a line as soon as there is one and nothing only when the whole time has passed
            let end = Instant::now() + timeout;
            loop {
                if let Some(r) = self.reports.pop_front() {
                    return Ok(Some(r));
                }
                if !self.ok_given && self.start.elapsed() >= self.ok_at {
                    self.ok_given = true;
                    return Ok(Some("ok".to_string()));
                }
                if Instant::now() >= end {
                    return Ok(None);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    fn after(
        ms: u64,
        channel: crate::urgent::UrgentChannel,
        what: Urgent,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            channel.send(what);
        })
    }

    #[test]
    fn a_reset_goes_out_while_the_line_waits_for_an_ok_that_never_comes() {
        let link = Timed::new(Duration::from_secs(3600), "<Run|MPos:0.000,0.000,0.000>");
        let mut c = GrblController::new(link).with_timeout(Duration::from_secs(30));
        let channel = c.urgent_channel().expect("GRBL has an urgent channel");
        let t0 = Instant::now();
        let sender = after(40, channel, Urgent::Reset);
        let r = c.send_line("G1 X5 F100");
        sender.join().unwrap();
        assert_eq!(r, Err(Error::Refused(INTERRUPTED.to_string())));
        assert!(
            t0.elapsed() < Duration::from_secs(5),
            "the reset did not wait for the ok"
        );
        assert_eq!(c.transport().written, b"G1 X5 F100\n\x18".to_vec());
    }

    #[test]
    fn the_report_that_answers_a_status_request_during_the_wait_is_left_in_the_channel() {
        let link = Timed::new(
            Duration::from_millis(250),
            "<Run|MPos:1.000,2.000,3.000|FS:500,0>",
        );
        let mut c = GrblController::new(link).with_timeout(Duration::from_secs(30));
        let channel = c.urgent_channel().unwrap();
        assert!(channel.take_report().is_none(), "nothing before a request");
        let status = after(30, channel.clone(), Urgent::Status);
        assert_eq!(c.send_line("G1 X5 F100"), Ok(()));
        status.join().unwrap();
        let report = channel.take_report().expect("the report was kept");
        assert_eq!(report.state, State::Run);
        assert_eq!(report.machine_mm[..3], [1.0, 2.0, 3.0]);
        assert!(channel.take_report().is_none(), "a report is taken once");
    }

    #[test]
    fn a_hold_goes_out_without_ending_the_wait_and_the_line_still_gets_its_ok() {
        let link = Timed::new(
            Duration::from_millis(250),
            "<Hold:0|MPos:0.000,0.000,0.000>",
        );
        let mut c = GrblController::new(link).with_timeout(Duration::from_secs(30));
        let channel = c.urgent_channel().unwrap();
        let hold = after(30, channel.clone(), Urgent::Hold);
        let status = after(60, channel, Urgent::Status);
        assert_eq!(c.send_line("G1 X5 F100"), Ok(()));
        hold.join().unwrap();
        status.join().unwrap();
        assert_eq!(c.transport().written, b"G1 X5 F100\n!?".to_vec());
    }

    #[test]
    fn a_stop_of_the_job_holds_waits_for_the_hold_and_then_resets() {
        let link = Timed::new(Duration::from_secs(3600), "<Hold:0|MPos:0.000,0.000,0.000>");
        let mut c = GrblController::new(link).with_timeout(Duration::from_secs(30));
        let channel = c.urgent_channel().unwrap();
        let sender = after(30, channel, Urgent::StopJob);
        assert!(matches!(c.send_line("G1 X5 F100"), Err(Error::Refused(_))));
        sender.join().unwrap();
        assert_eq!(c.transport().written, b"G1 X5 F100\n!?\x18".to_vec());
    }

    #[test]
    fn an_urgent_byte_left_in_the_channel_goes_before_the_next_order() {
        let mut c = GrblController::new(MockTransport::with_replies(&["ok"]));
        let channel = c.urgent_channel().unwrap();
        channel.send(Urgent::Hold);
        c.send_line("G0 X1").unwrap();
        assert_eq!(c.transport().text(), "!G0 X1\n");
        // without a handle outside nothing changes: no slices, one read for the whole wait
        drop(channel);
        let mut c = GrblController::new(MockTransport::with_replies(&["ok"]));
        c.send_line("G0 X1").unwrap();
        assert_eq!(c.transport().timeouts.len(), 1);
    }

    #[test]
    fn the_time_a_busy_machine_is_waited_for_can_be_set() {
        let quick = Timeouts {
            line: Duration::from_millis(1),
            homing: Duration::from_millis(1),
            jog: Duration::from_millis(1),
        };
        let link = Timed::new(Duration::from_secs(3600), "<Run|MPos:0.000,0.000,0.000>");
        let mut c = GrblController::new(link)
            .with_timeouts(quick)
            .with_busy_limit(Duration::from_millis(4));
        let t0 = Instant::now();
        assert_eq!(c.send_line("G1 X5 F100"), Err(Error::Timeout));
        assert!(t0.elapsed() < Duration::from_secs(5));
        // it asked how the machine was a few times and then held it, with the tool off
        assert!(c.transport().written.ends_with(&[b'!', SAFETY_DOOR]));
        assert!(c.transport().written.iter().filter(|&&b| b == b'?').count() >= 2);
    }

    #[test]
    fn a_report_with_a_number_that_cannot_be_read_is_refused_whole() {
        for bad in [
            "<Idle|MPos:1.000,x,3.000>",
            "<Idle|MPos:1.000,,3.000>",
            "<Idle|WPos:1.000,2.0.0,3.000>",
            "<Idle|MPos:1.000,2.000,3.000|WCO:0.000,nan,0.000>",
        ] {
            let mut wco = [0.0; AXES];
            assert!(parse_status(bad, &mut wco).is_none(), "{bad}");
        }
    }

    /// Answers `ok` to everything and keeps the longest time it was asked to wait.
    struct Patient(Duration);

    impl LineTransport for Patient {
        fn write_all(&mut self, _bytes: &[u8]) -> io::Result<()> {
            Ok(())
        }

        fn read_line(&mut self, timeout: Duration) -> io::Result<Option<String>> {
            self.0 = self.0.max(timeout);
            Ok(Some("ok".to_string()))
        }
    }

    #[test]
    fn a_dwell_is_waited_for_longer_than_a_plain_line() {
        let mut c = GrblController::new(Patient(Duration::ZERO));
        c.send_line("G4 P12").unwrap();
        assert!(
            c.transport().0 > Duration::from_secs(14),
            "{:?}",
            c.transport().0
        );
    }

    #[test]
    fn until_the_offset_is_reported_the_work_is_not_said_to_be_known() {
        let t = MockTransport::with_replies(&[
            "<Idle|MPos:10.000,20.000,30.000|FS:0,0>",
            "<Idle|MPos:10.000,20.000,30.000|FS:0,0|WCO:1.000,2.000,3.000>",
            "<Idle|MPos:10.000,20.000,30.000|FS:0,0>",
        ]);
        let mut c = GrblController::new(t);
        assert!(!c.status().unwrap().work_known);
        for _ in 0..2 {
            let s = c.status().unwrap();
            assert!(s.work_known);
            assert_eq!(&s.work_mm[..3], &[9.0, 18.0, 27.0]);
        }
    }
}
