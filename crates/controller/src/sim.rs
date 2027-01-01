// =============================================================================
// EH3D-COMMON - crates/controller/src/sim.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! A controller that is not there: a machine in memory that takes the orders and the lines of G-code of a real one and answers as one
//! would. It lets a machine-control program be tried (jog, zero, a program run, the alarms) with nothing connected.
//!
//! The G-code it understands is the one of the jobs of the suite: `G0`/`G1` (with `X Y Z A` and `F`), the arcs `G2`/`G3` of the XY plane by
//! their centre (`I`, `J`; the whole path is held to the travel), `G4 P<seconds>`, `G90`/`G91`, `G20`/`G21`, `G28`/`G30`, `G92` (the work
//! zero), `M3`/`M4`/`M5` with `S`, `M7`/`M8`/`M9`, `M2`/`M30`. The modes a program states are taken where they are the only ones it has: `G17`
//! (the XY plane), `G54` (its one work zero), `G94` (feed per minute), `G40` (no cutter compensation) and `G80` (no motion mode).
//!
//! - `G38.2` probes straight down in Z and stops on [`SimController::probe_surface_z_mm`]; not touching is an alarm.
//! - `G43 H<n>` takes the length of the tool from [`SimController::tool_lengths_mm`] (a tool that is not there is refused) and `G49` gives
//!   it up.
//! - `M0` and `M6` (which also turns the spindle and the coolant off) leave the machine in [`State::Hold`] until it is resumed. A real
//!   controller holds the answer of such a line back until then; the simulator cannot, so a line that follows is taken as the program
//!   going on.
//!
//! A line that is anything else is refused with the controller's own kind of message, and nothing of it is carried out.
//!
//! The `$` lines of GRBL that are safe are taken too: `$H` (a homing cycle that lasts [`SimController::home_duration`] on the clock of the
//! simulator and leaves the machine at its home), `$X`, `$G`, `$$`, `$#`, `$I`, `$N`, `$J=...` and the numbered settings (`$100=250`).
//! `$RST` (which wipes the memory of the controller) and every other `$` line are refused.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

use crate::urgent::{Urgent, UrgentChannel};
use crate::{Capabilities, Command, Controller, Error, Family, State, Status, AXES};

/// The mode of moving that is in force: a line with coordinates and no code of its own repeats it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Motion {
    /// `G0`, `G1`.
    Straight,
    /// `G2` (clockwise), `G3`.
    Arc { clockwise: bool },
    /// `G38.2`: it is not repeated by a line without its code.
    Probe,
    /// `G80`, and what is left after a probe: coordinates alone are refused.
    Cancelled,
}

/// The simulated machine.
#[derive(Debug, Clone)]
pub struct SimController {
    /// Where the machine is, in mm (the axes X, Y, Z, A, B, C).
    machine: [f64; AXES],
    /// The machine position of the work zero: work = machine - zero.
    zero: [f64; AXES],
    absolute: bool,
    inches: bool,
    feed: f64,
    spindle_rpm: f64,
    spindle_on: bool,
    coolant: bool,
    state: State,
    alarm: Option<String>,
    /// The two stored positions, `G28` and `G30` (machine mm), set with `G28.1` and `G30.1`.
    stored: [[f64; AXES]; 2],
    /// The limits of the travel, in mm, per axis (min, max).
    pub travel: [(f64, f64); AXES],
    /// Every line taken, for the tests and the log of the program.
    pub log: Vec<String>,
    /// How long a homing cycle (`$H`) lasts.
    pub home_duration: Duration,
    /// The time the simulated machine has spent in cycles that last (homing); it adds up.
    pub clock: Duration,
    /// Whether a cycle that lasts really waits that long (off by default, so that a program can be tried at once).
    pub real_time: bool,
    /// The numbered settings written with `$N=value`.
    pub settings: BTreeMap<u32, f64>,
    /// The length in mm of each tool that `G43 H<n>` may name (none by default).
    pub tool_lengths_mm: BTreeMap<u32, f64>,
    /// The height, in work coordinates (mm), of the surface `G38.2` touches: by default the work zero. `None`: there is nothing to touch.
    pub probe_surface_z_mm: Option<f64>,
    motion: Motion,
    /// The length of the tool in force (`G43`), in mm.
    tool_z: f64,
    /// The machine is held by an `M0` or an `M6` of the program.
    program_pause: bool,
    /// Check mode (`$C`): the lines are read and judged but the machine does not move.
    check_mode: bool,
    /// The bytes that are sent out of turn (the stop, the hold, the reset), taken at the start of the next thing the simulator does.
    urgent: UrgentChannel,
}

impl Default for SimController {
    fn default() -> Self {
        let mut travel = [(0.0, 0.0); AXES];
        travel[0] = (0.0, 500.0);
        travel[1] = (0.0, 300.0);
        travel[2] = (-100.0, 50.0);
        SimController {
            machine: [0.0; AXES],
            zero: [0.0; AXES],
            absolute: true,
            inches: false,
            feed: 500.0,
            spindle_rpm: 0.0,
            spindle_on: false,
            coolant: false,
            state: State::Idle,
            alarm: None,
            travel,
            stored: {
                let mut a = [[0.0; AXES]; 2];
                a[0][2] = 50.0;
                a
            },
            log: Vec::new(),
            home_duration: Duration::from_secs(20),
            clock: Duration::ZERO,
            real_time: false,
            settings: BTreeMap::new(),
            tool_lengths_mm: BTreeMap::new(),
            probe_surface_z_mm: Some(0.0),
            motion: Motion::Straight,
            tool_z: 0.0,
            program_pause: false,
            check_mode: false,
            urgent: UrgentChannel::new(),
        }
    }
}

impl SimController {
    pub fn new() -> Self {
        Self::default()
    }

    /// Does what was asked out of turn: as the real controller does with the bytes of the protocol, whatever it was doing.
    fn apply_urgent(&mut self) {
        for u in self.urgent.take() {
            match u {
                Urgent::Status => {}
                Urgent::Hold => {
                    if self.state != State::Alarm {
                        self.state = State::Hold;
                        self.program_pause = false;
                    }
                }
                Urgent::Resume => {
                    if self.state == State::Hold {
                        self.state = State::Idle;
                        self.program_pause = false;
                    }
                }
                Urgent::StopJob => {
                    if self.state != State::Alarm {
                        self.state = State::Idle;
                    }
                    self.spindle_on = false;
                    self.end_of_job_modes();
                }
                Urgent::Reset => {
                    self.end_of_job_modes();
                    self.spindle_on = false;
                    self.coolant = false;
                    self.alarm = Some("emergency stop".to_string());
                    self.state = State::Alarm;
                }
            }
        }
    }

    fn axis_of(c: char) -> Option<usize> {
        match c {
            'X' => Some(0),
            'Y' => Some(1),
            'Z' => Some(2),
            'A' => Some(3),
            'B' => Some(4),
            'C' => Some(5),
            _ => None,
        }
    }

    /// What a reset of the controller takes away: the motion mode, the length of the tool and the pause of the program.
    fn end_of_job_modes(&mut self) {
        self.motion = Motion::Straight;
        self.tool_z = 0.0;
        self.program_pause = false;
    }

    /// The machine position of the zero of axis `i` for a line: the work zero and, in Z, the length of the tool.
    fn origin(&self, i: usize) -> f64 {
        self.zero[i] + if i == 2 { self.tool_z } else { 0.0 }
    }

    fn raise(&mut self, msg: String) -> Error {
        self.alarm = Some(msg.clone());
        self.state = State::Alarm;
        Error::Alarm(msg)
    }

    /// Refuses a machine position outside the travel: that is an alarm, as a soft limit is.
    fn within(&mut self, at: [f64; AXES]) -> Result<(), Error> {
        for (i, &v) in at.iter().enumerate() {
            let (lo, hi) = self.travel[i];
            if hi > lo && (v < lo - 1e-9 || v > hi + 1e-9) {
                let axis = ["X", "Y", "Z", "A", "B", "C"][i];
                return Err(self.raise(format!("soft limit on axis {axis}")));
            }
        }
        Ok(())
    }

    /// Goes along the arc of the XY plane from where the machine is to `to`, round the centre that is `(i, j)` mm from the start. The whole
    /// path is held to the travel, not only its end.
    fn arc(&mut self, to: [f64; AXES], i: f64, j: f64, clockwise: bool) -> Result<(), Error> {
        let from = self.machine;
        let (cx, cy) = (from[0] + i, from[1] + j);
        let radius = i.hypot(j);
        let start = (-j).atan2(-i);
        let end = (to[1] - cy).atan2(to[0] - cx);
        let turn = |angle: f64| {
            if clockwise {
                (start - angle).rem_euclid(TAU)
            } else {
                (angle - start).rem_euclid(TAU)
            }
        };
        let mut sweep = turn(end);
        // an arc that ends where it starts is the whole circle
        if sweep < 5e-7 {
            sweep = TAU;
        }
        // the path reaches farthest where it crosses the directions of the axes
        for (quarter, (dx, dy)) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)]
            .into_iter()
            .enumerate()
        {
            if turn(quarter as f64 * FRAC_PI_2) <= sweep {
                let mut far = from;
                far[0] = cx + dx * radius;
                far[1] = cy + dy * radius;
                self.within(far)?;
            }
        }
        self.go_to(to)
    }

    /// `G38.2`: goes down towards `to` until the surface is touched; to get there without touching it is an alarm.
    fn probe(&mut self, to: [f64; AXES]) -> Result<(), Error> {
        self.within(to)?;
        if self.check_mode {
            return Ok(());
        }
        match self.probe_surface_z_mm.map(|s| self.origin(2) + s) {
            Some(surface) if self.machine[2] <= surface + 1e-9 => {
                Err(self.raise("probe fail: it touches before it moves".into()))
            }
            Some(surface) if to[2] <= surface => {
                self.machine[2] = surface;
                Ok(())
            }
            _ => {
                self.machine = to;
                Err(self.raise("probe fail: nothing was touched".into()))
            }
        }
    }

    /// Moves to the machine position `to` (mm), refusing what is outside the travel.
    fn go_to(&mut self, to: [f64; AXES]) -> Result<(), Error> {
        self.within(to)?;
        if !self.check_mode {
            self.machine = to;
        }
        Ok(())
    }

    /// A `$` line of GRBL. Only the safe ones are taken; `$RST` and the rest are refused as the controller would.
    fn dollar(&mut self, line: &str) -> Result<(), Error> {
        let rest = line.trim()[1..].trim().to_ascii_uppercase();
        let rest = rest.as_str();
        match rest {
            // reports: they only say something
            "" | "$" | "#" | "G" | "I" | "N" => Ok(()),
            // the unlock and the homing cycle are taken in an alarm, which they end
            "C" => {
                self.check_free()?;
                self.check_mode = !self.check_mode;
                self.state = if self.check_mode {
                    State::Check
                } else {
                    State::Idle
                };
                Ok(())
            }
            "X" => {
                self.alarm = None;
                self.state = State::Idle;
                Ok(())
            }
            "H" => {
                let mut to = self.machine;
                to[0] = self.travel[0].0;
                to[1] = self.travel[1].0;
                to[2] = self.travel[2].1;
                self.alarm = None;
                self.check_mode = false;
                self.state = State::Idle;
                self.go_to(to)?;
                self.clock += self.home_duration;
                if self.real_time {
                    std::thread::sleep(self.home_duration);
                }
                Ok(())
            }
            _ if rest.starts_with("RST") => Err(Error::Refused(
                "error:3 ($RST wipes the memory of the controller and is not taken)".into(),
            )),
            _ if rest.starts_with("J=") => self.jog_line(&rest[2..]),
            _ => {
                if let Some((n, v)) = rest.split_once('=') {
                    if let (Ok(n), Ok(v)) = (n.trim().parse::<u32>(), v.trim().parse::<f64>()) {
                        self.settings.insert(n, v);
                        return Ok(());
                    }
                }
                Err(Error::Refused(format!(
                    "error:3 (${rest} is not supported)"
                )))
            }
        }
    }

    /// `$J=...`: one move that changes no mode and needs a feed.
    fn jog_line(&mut self, body: &str) -> Result<(), Error> {
        self.check_free()?;
        let (mut absolute, mut inches) = (self.absolute, self.inches);
        let mut target = [None::<f64>; AXES];
        let mut feed = None;
        for (l, v) in Self::words(body)? {
            match l {
                'G' => match v as i32 {
                    90 => absolute = true,
                    91 => absolute = false,
                    20 => inches = true,
                    21 => inches = false,
                    _ => return Err(Error::Refused(format!("error:20 (G{v} in a jog)"))),
                },
                'F' => feed = Some(v),
                other => match Self::axis_of(other) {
                    Some(i) => target[i] = Some(v),
                    None => return Err(Error::Refused(format!("error:20 ({other} in a jog)"))),
                },
            }
        }
        if feed.is_none() {
            return Err(Error::Refused("error:33 (a jog needs a feed)".into()));
        }
        if target.iter().all(Option::is_none) {
            return Err(Error::Refused("error:33 (a jog needs an axis)".into()));
        }
        let scale = if inches { 25.4 } else { 1.0 };
        let mut to = self.machine;
        for (i, t) in target.iter().enumerate() {
            if let Some(v) = t {
                to[i] = if absolute {
                    self.origin(i) + v * scale
                } else {
                    self.machine[i] + v * scale
                };
            }
        }
        self.go_to(to)
    }

    fn check_free(&self) -> Result<(), Error> {
        match &self.alarm {
            Some(a) => Err(Error::Alarm(a.clone())),
            None => Ok(()),
        }
    }

    /// The words of a line of G-code: the letter and its number.
    fn words(line: &str) -> Result<Vec<(char, f64)>, Error> {
        let clean = line.split(';').next().unwrap_or("");
        let mut out = Vec::new();
        let mut it = clean.chars().filter(|c| !c.is_whitespace()).peekable();
        while let Some(c) = it.next() {
            if c == '(' {
                for d in it.by_ref() {
                    if d == ')' {
                        break;
                    }
                }
                continue;
            }
            let letter = c.to_ascii_uppercase();
            if !letter.is_ascii_alphabetic() {
                return Err(Error::Refused(format!("error:1 (bad character '{c}')")));
            }
            let mut num = String::new();
            while let Some(&n) = it.peek() {
                if n.is_ascii_digit() || n == '.' || n == '-' || n == '+' {
                    num.push(n);
                    it.next();
                } else {
                    break;
                }
            }
            let v = num
                .parse::<f64>()
                .map_err(|_| Error::Refused(format!("error:2 (no number after {letter})")))?;
            out.push((letter, v));
        }
        Ok(out)
    }
}

impl Controller for SimController {
    fn family(&self) -> Family {
        Family::Grbl
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            axes: 4,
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
        self.apply_urgent();
        let mut work = [0.0; AXES];
        for (w, (m, z)) in work.iter_mut().zip(self.machine.iter().zip(&self.zero)) {
            *w = m - z;
        }
        work[2] -= self.tool_z;
        Ok(Status {
            state: self.state,
            machine_mm: self.machine,
            work_mm: work,
            work_known: true,
            feed_mm_min: self.feed,
            spindle_rpm: if self.spindle_on {
                self.spindle_rpm
            } else {
                0.0
            },
            buffer_percent: Some(0),
            pins: String::new(),
        })
    }

    fn command(&mut self, command: Command) -> Result<(), Error> {
        self.apply_urgent();
        match command {
            Command::EmergencyStop => {
                self.end_of_job_modes();
                self.spindle_on = false;
                self.coolant = false;
                self.alarm = Some("emergency stop".to_string());
                self.state = State::Alarm;
                Ok(())
            }
            Command::Unlock => {
                self.alarm = None;
                self.state = State::Idle;
                Ok(())
            }
            Command::Stop => {
                self.check_free()?;
                self.state = State::Idle;
                self.spindle_on = false;
                self.end_of_job_modes();
                Ok(())
            }
            Command::Pause => {
                self.check_free()?;
                self.state = State::Hold;
                self.program_pause = false;
                Ok(())
            }
            Command::Resume => {
                self.check_free()?;
                self.state = State::Idle;
                self.program_pause = false;
                Ok(())
            }
            Command::JogStop => Ok(()),
            Command::Jog {
                axis, distance_mm, ..
            } => {
                self.check_free()?;
                if axis >= AXES {
                    return Err(Error::Unsupported("that axis"));
                }
                let mut to = self.machine;
                to[axis] += distance_mm;
                self.go_to(to)
            }
            Command::Home(axes) => {
                self.check_free()?;
                let all: Vec<usize> = if axes.is_empty() {
                    (0..3).collect()
                } else {
                    axes
                };
                let mut to = self.machine;
                for a in all {
                    if a < AXES {
                        // Z goes up to its top and X and Y to their zero, as the usual machine homes
                        to[a] = if a == 2 {
                            self.travel[2].1
                        } else {
                            self.travel[a].0
                        };
                    }
                }
                self.go_to(to)
            }
            Command::ZeroWork(axes) => {
                let all: Vec<usize> = if axes.is_empty() {
                    (0..AXES).collect()
                } else {
                    axes
                };
                for a in all {
                    if a < AXES {
                        self.zero[a] = self.machine[a] - if a == 2 { self.tool_z } else { 0.0 };
                    }
                }
                Ok(())
            }
            Command::Spindle { rpm, clockwise: _ } => {
                self.check_free()?;
                self.spindle_rpm = rpm.max(0.0);
                self.spindle_on = rpm > 0.0;
                Ok(())
            }
            Command::Coolant(on) => {
                self.check_free()?;
                self.coolant = on;
                Ok(())
            }
        }
    }

    fn set_travel(&mut self, travel: [(f64, f64); AXES]) -> bool {
        self.travel = travel;
        true
    }

    fn urgent_channel(&self) -> Option<UrgentChannel> {
        Some(self.urgent.clone())
    }

    fn send_line(&mut self, line: &str) -> Result<(), Error> {
        self.apply_urgent();
        if line.trim_start().starts_with('$') {
            self.log.push(line.to_string());
            return self.dollar(line);
        }
        self.check_free()?;
        self.log.push(line.to_string());
        let words = Self::words(line)?;
        if words.is_empty() {
            return Ok(());
        }
        // a real controller answers an `M0` only once it is resumed, so what follows it is the program going on
        if std::mem::take(&mut self.program_pause) && self.state == State::Hold {
            self.state = if self.check_mode {
                State::Check
            } else {
                State::Idle
            };
        }
        self.run_block(Block::read(&words)?)
    }
}

/// The words of one line of G-code, sorted by what they ask for. Nothing of it has been carried out yet.
#[derive(Debug, Default)]
struct Block {
    axes: [Option<f64>; AXES],
    /// The motion mode the line states.
    motion: Option<Motion>,
    absolute: Option<bool>,
    inches: Option<bool>,
    feed: Option<f64>,
    speed: Option<f64>,
    spindle: Option<bool>,
    coolant: Option<bool>,
    /// The stored position of `G28`/`G30` to go to, and the one `G28.1`/`G30.1` store.
    goto: Option<usize>,
    store: Option<usize>,
    set_zero: bool,
    dwell: bool,
    length_on: bool,
    length_off: bool,
    p: Option<f64>,
    h: Option<f64>,
    i: Option<f64>,
    j: Option<f64>,
    /// `M0`, `M6`.
    pause: bool,
    tool_change: bool,
    /// `M2`, `M30`.
    end: bool,
}

impl Block {
    fn read(words: &[(char, f64)]) -> Result<Block, Error> {
        let mut b = Block::default();
        for &(l, v) in words {
            match l {
                'G' => b.g(v)?,
                'M' => match v as i32 {
                    0 => b.pause = true,
                    6 => b.tool_change = true,
                    3 | 4 => b.spindle = Some(true),
                    5 => b.spindle = Some(false),
                    7 | 8 => b.coolant = Some(true),
                    9 => b.coolant = Some(false),
                    30 | 2 => b.end = true,
                    _ => return Err(Error::Refused(format!("error:20 (M{v} is not supported)"))),
                },
                'F' => b.feed = Some(v),
                'S' => b.speed = Some(v),
                'P' => b.p = Some(v),
                'H' => b.h = Some(v),
                'I' => b.i = Some(v),
                'J' => b.j = Some(v),
                'N' | 'T' => {}
                other => match SimController::axis_of(other) {
                    Some(k) => b.axes[k] = Some(v),
                    None => {
                        return Err(Error::Refused(format!("error:20 (unknown word {other})")));
                    }
                },
            }
        }
        Ok(b)
    }

    fn g(&mut self, v: f64) -> Result<(), Error> {
        let unsupported = || Error::Refused(format!("error:20 (G{v} is not supported)"));
        // the code in tenths: a code with a decimal is not the code of its whole part
        let tenths = (v * 10.0).round();
        if (v * 10.0 - tenths).abs() > 1e-6 {
            return Err(unsupported());
        }
        match tenths as i64 {
            0 | 10 => self.state_motion(Motion::Straight)?,
            20 => self.state_motion(Motion::Arc { clockwise: true })?,
            30 => self.state_motion(Motion::Arc { clockwise: false })?,
            382 => self.state_motion(Motion::Probe)?,
            800 => self.state_motion(Motion::Cancelled)?,
            40 => self.dwell = true,
            // the XY plane, the one work zero, the feed per minute and no cutter compensation: what the machine is in already. The
            // arcs give their centre from where they start (`G91.1`), which is all there is here
            170 | 540 | 940 | 400 | 911 => {}
            200 => self.inches = Some(true),
            210 => self.inches = Some(false),
            280 => self.goto = Some(0),
            300 => self.goto = Some(1),
            281 => self.store = Some(0),
            301 => self.store = Some(1),
            430 => self.length_on = true,
            490 => self.length_off = true,
            900 => self.absolute = Some(true),
            910 => self.absolute = Some(false),
            920 => self.set_zero = true,
            _ => return Err(unsupported()),
        }
        Ok(())
    }

    fn state_motion(&mut self, motion: Motion) -> Result<(), Error> {
        if self.motion.is_some_and(|m| m != motion) {
            return Err(Error::Refused(
                "error:21 (two ways of moving on one line)".into(),
            ));
        }
        self.motion = Some(motion);
        Ok(())
    }
}

impl SimController {
    /// Judges the whole line and, only when all of it can be done, does it.
    fn run_block(&mut self, b: Block) -> Result<(), Error> {
        let refused = |what: &str| Err(Error::Refused(what.to_string()));
        let motion = b.motion.unwrap_or(self.motion);
        let has_axes = b.axes.iter().any(Option::is_some);
        // `G28`, `G30` and `G92` take the coordinates of their line for themselves
        let moves = has_axes && b.goto.is_none() && b.store.is_none() && !b.set_zero;
        let dwell = match (b.dwell, b.p) {
            (false, None) => Duration::ZERO,
            (false, Some(_)) => return refused("error:36 (a P word with nothing that takes it)"),
            (true, p) => match p.map(Duration::try_from_secs_f64) {
                Some(Ok(time)) => time,
                _ => return refused("error:28 (a dwell needs its time, P in seconds)"),
            },
        };
        let length = match (b.length_on, b.length_off, b.h) {
            (true, true, _) => return refused("error:21 (G43 and G49 on one line)"),
            (true, false, Some(h)) => {
                let tool = self
                    .tool_lengths_mm
                    .get(&(h as u32))
                    .filter(|_| h >= 0.0 && h.fract() == 0.0);
                match tool {
                    Some(&mm) => Some(mm),
                    None => {
                        return Err(Error::Refused(format!(
                            "error:38 (the length of tool {h} is not known)"
                        )))
                    }
                }
            }
            (true, false, None) => return refused("error:28 (G43 needs the tool, H)"),
            (false, _, Some(_)) => return refused("error:36 (an H word without G43)"),
            (false, true, None) => Some(0.0),
            (false, false, None) => None,
        };
        let arc = matches!(motion, Motion::Arc { .. });
        let arc_words = b.i.is_some() || b.j.is_some();
        if arc_words && !(arc && moves) {
            return refused("error:36 (I and J without an arc)");
        }
        if arc && (moves || b.motion.is_some()) {
            if !moves || (b.axes[0].is_none() && b.axes[1].is_none()) {
                return refused("error:26 (an arc needs the X or the Y of its end)");
            }
            if !arc_words {
                return refused("error:35 (an arc needs its centre, I or J)");
            }
        }
        if b.motion == Some(Motion::Probe) && (!moves || b.axes[2].is_none()) {
            return refused("error:26 (a probe needs the Z it goes down to)");
        }
        if moves && (motion == Motion::Cancelled || (motion == Motion::Probe && b.motion.is_none()))
        {
            return refused("error:31 (coordinates with no motion mode in force)");
        }

        // where the line would take the machine, with the modes it states
        let absolute = b.absolute.unwrap_or(self.absolute);
        let inches = b.inches.unwrap_or(self.inches);
        let scale = if inches { 25.4 } else { 1.0 };
        let tool_z = length.unwrap_or(self.tool_z);
        let mut to = self.machine;
        for (i, t) in b.axes.iter().enumerate() {
            if let Some(v) = t {
                let length = if i == 2 { tool_z } else { 0.0 };
                to[i] = if absolute {
                    self.zero[i] + length + v * scale
                } else {
                    self.machine[i] + v * scale
                };
            }
        }
        let (ci, cj) = (b.i.unwrap_or(0.0) * scale, b.j.unwrap_or(0.0) * scale);
        if arc && moves {
            // how far the end may be from the circle of the start, as GRBL judges it
            let radius = ci.hypot(cj);
            let (cx, cy) = (self.machine[0] + ci, self.machine[1] + cj);
            let gap = ((to[0] - cx).hypot(to[1] - cy) - radius).abs();
            if radius <= 0.0 || gap > 0.5 || (gap > 0.005 && gap > 0.001 * radius) {
                return refused("error:33 (the end of the arc is not on its circle)");
            }
        }
        if motion == Motion::Probe && moves {
            let sideways = (0..AXES).any(|i| i != 2 && (to[i] - self.machine[i]).abs() > 1e-9);
            if sideways || to[2] >= self.machine[2] {
                return refused(
                    "error:20 (only a probe that goes straight down in Z is simulated)",
                );
            }
        }

        // from here on the line is taken
        self.absolute = absolute;
        self.inches = inches;
        if let Some(f) = b.feed {
            self.feed = f * scale;
        }
        self.spindle_rpm = b.speed.unwrap_or(self.spindle_rpm);
        self.spindle_on = b.spindle.unwrap_or(self.spindle_on);
        self.coolant = b.coolant.unwrap_or(self.coolant);
        self.tool_z = tool_z;
        self.motion = motion;
        if b.end {
            self.state = State::Idle;
            self.motion = Motion::Straight;
        }
        if b.dwell && !self.check_mode {
            self.clock += dwell;
            if self.real_time {
                std::thread::sleep(dwell);
            }
        }

        if let Some(k) = b.store {
            self.stored[k] = self.machine;
        } else if let Some(k) = b.goto {
            self.go_to(self.stored[k])?;
        } else if b.set_zero {
            // G92 sets the work zero where the machine is, to the values given
            for (i, t) in b.axes.iter().enumerate() {
                if let Some(v) = t {
                    let length = if i == 2 { self.tool_z } else { 0.0 };
                    self.zero[i] = self.machine[i] - length - v * scale;
                }
            }
        } else if moves {
            match motion {
                Motion::Arc { clockwise } => self.arc(to, ci, cj, clockwise)?,
                Motion::Probe => {
                    // what is left in force after a probe is not repeated here
                    self.motion = Motion::Cancelled;
                    self.probe(to)?;
                }
                Motion::Straight | Motion::Cancelled => self.go_to(to)?,
            }
            if !self.check_mode {
                self.state = State::Idle;
            }
        }

        // the program stops after what the line moves
        if (b.pause || b.tool_change) && !self.check_mode {
            if b.tool_change {
                self.spindle_on = false;
                self.coolant = false;
            }
            self.state = State::Hold;
            self.program_pause = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jog_moves_the_machine_and_the_work_zero_follows_it() {
        let mut s = SimController::new();
        s.command(Command::Jog {
            axis: 0,
            distance_mm: 10.0,
            feed_mm_min: 500.0,
        })
        .unwrap();
        s.command(Command::ZeroWork(vec![0])).unwrap();
        s.command(Command::Jog {
            axis: 0,
            distance_mm: 5.0,
            feed_mm_min: 500.0,
        })
        .unwrap();
        let st = s.status().unwrap();
        assert_eq!((st.machine_mm[0], st.work_mm[0]), (15.0, 5.0));
    }

    #[test]
    fn g_code_moves_in_absolute_and_relative_and_in_inches() {
        let mut s = SimController::new();
        s.send_line("G21 G90 G1 X10 Y20 F300").unwrap();
        let st = s.status().unwrap();
        assert_eq!(
            (st.machine_mm[0], st.machine_mm[1], st.feed_mm_min),
            (10.0, 20.0, 300.0)
        );
        s.send_line("G91 G0 X5").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[0], 15.0);
        s.send_line("G20 G90 G0 X1").unwrap();
        assert!((s.status().unwrap().machine_mm[0] - 25.4).abs() < 1e-9);
        // G92 makes the work zero here
        s.send_line("G21 G92 X0 Y0").unwrap();
        let st = s.status().unwrap();
        assert_eq!((st.work_mm[0], st.work_mm[1]), (0.0, 0.0));
        s.send_line("G90 G1 X10").unwrap();
        assert!((s.status().unwrap().machine_mm[0] - 35.4).abs() < 1e-9);
    }

    #[test]
    fn the_modes_the_machine_has_are_taken_and_the_ones_it_has_not_are_refused() {
        let mut s = SimController::new();
        for l in [
            "G17",
            "G54",
            "G94",
            "G21 G90 G17 G94 G54",
            "G21G90G17G94G54M5S0",
        ] {
            assert_eq!(s.send_line(l), Ok(()), "{l}");
        }
        assert_eq!(s.status().unwrap().machine_mm, [0.0; AXES]);
        // another plane, another work zero and another kind of feed would change what the lines after them mean
        for l in ["G18", "G19", "G55", "G95", "G54.1"] {
            assert!(matches!(s.send_line(l), Err(Error::Refused(_))), "{l}");
        }
        // on the line of a move they leave the move as it is
        s.send_line("G17 G54 G94 G1 X10 Y5 F300").unwrap();
        let st = s.status().unwrap();
        assert_eq!((st.machine_mm[0], st.machine_mm[1]), (10.0, 5.0));
    }

    #[test]
    fn the_programs_of_a_demo_machine_run_to_their_end() {
        // the examples of the CNC program (the long spiral is cut to its ends) and the shape of a job the server makes
        const SQUARE: &str = "; the simplest program: a square of 40 mm drawn at the surface\nG21 G90\nG0 X10 Y10\nG1 X50 Y10 F600\n\
            G1 X50 Y50\nG1 X10 Y50\nG1 X10 Y10\nG0 X0 Y0\nM30\n";
        const FRAME: &str = "; a demo: a frame and a pocket\nG21 G90\nG0 Z5\nG0 X20 Y20\nM3 S10000\nG1 Z-1 F200\nG1 X180 Y20 F600\n\
            G1 X180 Y120\nG1 X20 Y120\nG1 X20 Y20\nG0 Z5\nG0 X60 Y50\nG1 Z-1 F200\nG1 X140 Y50 F600\nG1 X140 Y90\nG1 X60 Y90\n\
            G1 X60 Y50\nG0 Z5\nM5\nG0 X0 Y0\nM30\n";
        const SPIRAL: &str = "; a spiral of straight pieces\nG21 G90\nG0 X150 Y150\nM3 S8000\nG1 X152.53 Y150.35 F800\n\
            G1 X152.87 Y232.25 F800\nG1 X251.00 Y150.00 F800\nM5\nG0 X0 Y0\nM30\n";
        const JOB: &str =
            "G21\nG90\nG17\nG0 Z2\nM3 S12000\nG0 X5 Y5\nG1 Z-1 F100\nG1 X10 F200\nG0 Z2\nM5\nM2\n";
        for (program, end) in [
            (SQUARE, [0.0, 0.0, 0.0]),
            (FRAME, [0.0, 0.0, 5.0]),
            (SPIRAL, [0.0, 0.0, 0.0]),
            (JOB, [10.0, 5.0, 2.0]),
        ] {
            let mut s = SimController::new();
            // the modes the server sets before a program
            s.send_line("G21 G90 G17 G94 G54").unwrap();
            for line in program.lines() {
                assert_eq!(s.send_line(line), Ok(()), "{line}");
            }
            let st = s.status().unwrap();
            assert_eq!(st.state, State::Idle, "{program}");
            assert_eq!(st.machine_mm[..3], end, "{program}");
            assert_eq!(st.spindle_rpm, 0.0, "{program}");
        }
    }

    #[test]
    fn the_programs_in_the_shape_the_cam_of_the_server_writes_run_on_the_demo_machine() {
        const DRILL: &str = "(drill)\nG21\nG90\nG17\nG0 Z2\nM3 S12000\nM5\nM0 (change to a 0.8 mm drill)\nM3 S12000\n\
            G0 X10 Y10\nG1 Z-1.8 F100\nG0 Z2\nG0 X20 Y10\nG1 Z-0.9 F100\nG0 Z2\nG0 Z-0.7\nG1 Z-1.8 F100\nG0 Z2\n\
            G0 Z2\nM5\nM2\n";
        const OUTLINE: &str =
            "(outline)\nG21\nG90\nG17\nG0 Z2\nM3 S12000\nG0 X4 Y4\nG1 Z-0.6 F100\nG1 X56 Y4 F100\n\
            G1 X56 Y46\nG1 X4 Y46\nG1 X4 Y4\nG0 Z2\nM5\nM2\n";
        const PASTE: &str =
            "(paste)\nG21\nG90\nG17\nG0 Z2\nM3 S12000\nG0 X20.5 Y20\nG1 Z-0.12 F100\n\
            G2 X20.5 Y20 I-0.5 J0\nG0 Z2\nG0 Z2\nM5\nM2\n";
        const PROBE: &str = "(autolevel probe)\nG21\nG90\nG17\nG0 Z2\n(probe row 0 column 0)\nG0 X5 Y10\nG38.2 Z-1.5 F30\n\
            G0 Z2\n(probe row 0 column 1)\nG0 X45 Y10\nG38.2 Z-1.5 F30\nG0 Z2\nG0 Z2\nM2\n";
        for (program, end) in [
            (DRILL, [20.0, 10.0, 2.0]),
            (OUTLINE, [4.0, 4.0, 2.0]),
            (PASTE, [20.5, 20.0, 2.0]),
            (PROBE, [45.0, 10.0, 2.0]),
        ] {
            let mut s = SimController::new();
            s.send_line("G21 G90 G17 G94 G54").unwrap();
            for line in program.lines() {
                assert_eq!(s.send_line(line), Ok(()), "{line}");
                if line.starts_with("M0") {
                    let st = s.status().unwrap();
                    assert_eq!((st.state, st.spindle_rpm), (State::Hold, 0.0), "{line}");
                }
            }
            let st = s.status().unwrap();
            assert_eq!(st.state, State::Idle, "{program}");
            assert_eq!(st.machine_mm[..3], end, "{program}");
            assert_eq!(st.spindle_rpm, 0.0, "{program}");
        }
    }

    #[test]
    fn the_whole_path_of_an_arc_is_held_to_the_travel() {
        // from, an arc that stays in, the same ends turning the other way or round the other centre, which leaves it
        for (from, inside, outside) in [
            ("G0 X10 Y2", "G2 X20 Y2 I5 J0", "G3 X20 Y2 I5 J0"),
            ("G0 X1 Y50", "G2 X1 Y50 I5 J0", "G2 X1 Y50 I-5 J0"),
            ("G0 X498 Y50", "G2 X498 Y60 I0 J5", "G3 X498 Y60 I0 J5"),
            ("G0 X50 Y298", "G3 X60 Y298 I5 J0", "G2 X60 Y298 I5 J0"),
        ] {
            let mut s = SimController::new();
            s.send_line(from).unwrap();
            assert_eq!(s.send_line(inside), Ok(()), "{inside}");
            let mut s = SimController::new();
            s.send_line(from).unwrap();
            let before = s.status().unwrap().machine_mm;
            let e = s.send_line(outside).unwrap_err();
            assert!(matches!(e, Error::Alarm(_)), "{outside}: {e:?}");
            assert_eq!(s.status().unwrap().machine_mm, before, "{outside}");
        }
    }

    #[test]
    fn an_arc_goes_to_its_end_and_one_that_is_not_an_arc_is_refused() {
        let mut s = SimController::new();
        s.send_line("G0 X10 Y10").unwrap();
        s.send_line("G2 X20 Y20 Z-3 I10 J0 F200").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[..3], [20.0, 20.0, -3.0]);
        // the arc stays in force for a line of coordinates
        s.send_line("X30 Y10 I0 J-10").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[..2], [30.0, 10.0]);
        for l in [
            "G2 X40 Y10 I1 J0",
            "G2 X40 Y10",
            "G2 X40 Y10 R5",
            "G2 I5 J0",
            "G1 X31 I1",
            "G0 G2 X40 Y10 I5",
            "G91 M3 S100 G2 X40 Y10 I1 J0",
        ] {
            assert!(matches!(s.send_line(l), Err(Error::Refused(_))), "{l}");
        }
        // nothing of a refused line is taken: not the move, not the spindle, not the relative distances
        let st = s.status().unwrap();
        assert_eq!(
            (&st.machine_mm[..2], st.spindle_rpm),
            (&[30.0, 10.0][..], 0.0)
        );
        s.send_line("G1 X31").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[0], 31.0);
    }

    #[test]
    fn a_probe_stops_on_the_surface_and_to_touch_nothing_is_an_alarm() {
        let mut s = SimController::new();
        s.send_line("G0 Z-10").unwrap();
        s.send_line("G92 Z0").unwrap();
        s.send_line("G0 Z5").unwrap();
        s.send_line("G38.2 Z-2 F30").unwrap();
        let st = s.status().unwrap();
        assert_eq!((st.machine_mm[2], st.work_mm[2]), (-10.0, 0.0));
        // it is on the surface already
        assert!(matches!(s.send_line("G38.2 Z-2"), Err(Error::Alarm(_))));
        s.command(Command::Unlock).unwrap();
        s.send_line("G0 Z5").unwrap();
        for l in ["G38.2", "G38.2 X5", "G38.2 Z20", "G38.3 Z-1"] {
            assert!(matches!(s.send_line(l), Err(Error::Refused(_))), "{l}");
        }
        s.probe_surface_z_mm = Some(-1.0);
        s.send_line("G38.2 Z-2").unwrap();
        assert_eq!(s.status().unwrap().work_mm[2], -1.0);
        // the probe is not repeated by a line of coordinates
        assert!(matches!(s.send_line("Z-3"), Err(Error::Refused(_))));
        s.probe_surface_z_mm = None;
        s.send_line("G0 Z5").unwrap();
        assert!(matches!(s.send_line("G38.2 Z-2"), Err(Error::Alarm(_))));
        assert_eq!(s.status().unwrap().work_mm[2], -2.0);
    }

    #[test]
    fn the_length_of_a_tool_is_taken_from_the_table_and_given_up() {
        let mut s = SimController::new();
        // there is no tool in the table: nothing of the line is carried out
        assert!(matches!(
            s.send_line("G91 M3 S100 G43 H1"),
            Err(Error::Refused(_))
        ));
        assert_eq!(s.status().unwrap().spindle_rpm, 0.0);
        s.tool_lengths_mm.insert(1, 12.5);
        s.send_line("G43 H1").unwrap();
        s.send_line("G0 Z2").unwrap();
        let st = s.status().unwrap();
        assert_eq!((st.machine_mm[2], st.work_mm[2]), (14.5, 2.0));
        s.send_line("G49").unwrap();
        assert_eq!(s.status().unwrap().work_mm[2], 14.5);
        s.send_line("G43 H1 G0 Z0").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[2], 12.5);
        // a stop of the job takes it away, as the reset of the controller does
        s.command(Command::Stop).unwrap();
        assert_eq!(s.status().unwrap().work_mm[2], 12.5);
        for l in [
            "G43",
            "H1",
            "G43 H2",
            "G43 H1.5",
            "G43 H1 G49",
            "G43.1 Z1",
            "G41 D1",
            "G42 D1",
        ] {
            assert!(matches!(s.send_line(l), Err(Error::Refused(_))), "{l}");
        }
    }

    #[test]
    fn the_cancels_the_dwell_and_the_pauses_of_a_program_do_what_they_say() {
        let mut s = SimController::new();
        s.send_line("G40").unwrap();
        s.send_line("G80").unwrap();
        assert!(matches!(s.send_line("X10"), Err(Error::Refused(_))));
        s.send_line("G1 X10").unwrap();
        s.send_line("G4 P2").unwrap();
        assert_eq!(s.clock, Duration::from_secs(2));
        for l in ["G4", "G4 P-1", "P1"] {
            assert!(matches!(s.send_line(l), Err(Error::Refused(_))), "{l}");
        }
        s.send_line("M3 S100").unwrap();
        s.send_line("M8").unwrap();
        s.send_line("T2 M6").unwrap();
        let st = s.status().unwrap();
        assert_eq!((st.state, st.spindle_rpm), (State::Hold, 0.0));
        // a comment is not the program going on
        s.send_line("(change the tool)").unwrap();
        assert_eq!(s.status().unwrap().state, State::Hold);
        s.command(Command::Resume).unwrap();
        assert_eq!(s.status().unwrap().state, State::Idle);
        s.send_line("$C").unwrap();
        s.send_line("M0").unwrap();
        assert_eq!(s.status().unwrap().state, State::Check);
    }

    #[test]
    fn a_code_with_a_decimal_is_not_taken_for_its_whole_part() {
        let mut s = SimController::new();
        s.send_line("G91.1").unwrap();
        s.send_line("G0 X5").unwrap();
        s.send_line("G0 X7").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[0], 7.0);
        assert!(matches!(s.send_line("G90.1"), Err(Error::Refused(_))));
    }

    #[test]
    fn the_travel_can_be_told_and_the_limits_follow() {
        let mut s = SimController::new();
        let mut t = s.travel;
        t[0] = (0.0, 100.0);
        assert!(s.set_travel(t));
        assert!(matches!(s.send_line("G0 X150"), Err(Error::Alarm(_))));
        s.command(Command::Unlock).unwrap();
        s.send_line("G0 X90").unwrap();
        // a controller that keeps its own limits says it cannot be told
        let mut g = crate::grbl::GrblController::new(crate::mock::MockTransport::default());
        assert!(!g.set_travel(t));
    }

    #[test]
    fn the_stored_positions_are_set_and_gone_to() {
        let mut s = SimController::new();
        s.send_line("G0 X30 Y40 Z-5").unwrap();
        s.send_line("G30.1").unwrap();
        s.send_line("G0 X100").unwrap();
        s.send_line("G30").unwrap();
        let st = s.status().unwrap();
        assert_eq!(
            (st.machine_mm[0], st.machine_mm[1], st.machine_mm[2]),
            (30.0, 40.0, -5.0)
        );
        // G28 is the home until it is set
        s.send_line("G28").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[2], 50.0);
    }

    #[test]
    fn the_spindle_and_the_coolant_answer_to_m_codes() {
        let mut s = SimController::new();
        s.send_line("M3 S12000").unwrap();
        assert_eq!(s.status().unwrap().spindle_rpm, 12000.0);
        s.send_line("M5").unwrap();
        assert_eq!(s.status().unwrap().spindle_rpm, 0.0);
        s.send_line("M8 (flood)").unwrap();
        s.send_line("M9 ; off").unwrap();
    }

    #[test]
    fn what_goes_out_of_the_travel_is_an_alarm_until_it_is_unlocked() {
        let mut s = SimController::new();
        let e = s.send_line("G0 X900").unwrap_err();
        assert!(matches!(e, Error::Alarm(_)));
        assert_eq!(s.status().unwrap().state, State::Alarm);
        // nothing is taken while it is in alarm
        assert!(matches!(s.send_line("G0 X1"), Err(Error::Alarm(_))));
        s.command(Command::Unlock).unwrap();
        s.send_line("G0 X1").unwrap();
    }

    #[test]
    fn the_emergency_stop_cuts_the_spindle_and_blocks_everything() {
        let mut s = SimController::new();
        s.send_line("M3 S5000").unwrap();
        s.command(Command::EmergencyStop).unwrap();
        let st = s.status().unwrap();
        assert_eq!((st.state, st.spindle_rpm), (State::Alarm, 0.0));
        assert!(s
            .command(Command::Jog {
                axis: 0,
                distance_mm: 1.0,
                feed_mm_min: 100.0
            })
            .is_err());
    }

    #[test]
    fn a_line_that_is_not_understood_is_refused_not_ignored() {
        let mut s = SimController::new();
        assert!(matches!(s.send_line("G38.3 Z-5"), Err(Error::Refused(_))));
        assert!(matches!(s.send_line("Q5"), Err(Error::Refused(_))));
        assert!(matches!(s.send_line("X"), Err(Error::Refused(_))));
        // a comment alone is fine
        s.send_line("(just a comment)").unwrap();
    }

    #[test]
    fn homing_goes_to_the_start_of_x_and_y_and_the_top_of_z() {
        let mut s = SimController::new();
        s.send_line("G0 X50 Y60 Z-20").unwrap();
        s.command(Command::Home(vec![])).unwrap();
        let st = s.status().unwrap();
        assert_eq!(
            (st.machine_mm[0], st.machine_mm[1], st.machine_mm[2]),
            (0.0, 0.0, 50.0)
        );
    }

    #[test]
    fn the_dollar_lines_that_are_safe_are_taken_and_homing_takes_its_time() {
        let mut s = SimController::new();
        s.send_line("G0 X50 Y60 Z-20").unwrap();
        s.send_line("$H").unwrap();
        let st = s.status().unwrap();
        assert_eq!(
            (st.machine_mm[0], st.machine_mm[1], st.machine_mm[2]),
            (0.0, 0.0, 50.0)
        );
        assert_eq!(s.clock, Duration::from_secs(20));
        s.home_duration = Duration::from_secs(5);
        s.send_line("$H").unwrap();
        assert_eq!(s.clock, Duration::from_secs(25));
        for l in ["$G", "$$", "$#", "$I", "$N", "$X", "$100=250.000"] {
            s.send_line(l).unwrap();
        }
        assert_eq!(s.settings.get(&100), Some(&250.0));
        // a jog moves without changing the modes and wants a feed
        s.send_line("$J=G91 X10 F200").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[0], 10.0);
        assert!(matches!(s.send_line("$J=G91 X1"), Err(Error::Refused(_))));
        assert!(matches!(s.send_line("$J=G91 F10"), Err(Error::Refused(_))));
        assert!(matches!(
            s.send_line("$J=G91 X900 F10"),
            Err(Error::Alarm(_))
        ));
    }

    #[test]
    fn what_is_dangerous_among_the_dollar_lines_is_still_refused() {
        let mut s = SimController::new();
        s.send_line("$100=250").unwrap();
        for l in [
            "$RST=$", "$rst=*", "$RST=#", "$SLP", "$N0=G54", "$Z", "$100=abc",
        ] {
            assert!(matches!(s.send_line(l), Err(Error::Refused(_))), "{l}");
        }
        // nothing was changed by them
        assert_eq!(s.settings.len(), 1);
    }

    #[test]
    fn the_check_mode_judges_the_lines_and_does_not_move_the_machine() {
        let mut s = SimController::new();
        s.send_line("$C").unwrap();
        assert_eq!(s.status().unwrap().state, State::Check);
        s.send_line("G0 X40").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[0], 0.0);
        s.send_line("$C").unwrap();
        assert_eq!(s.status().unwrap().state, State::Idle);
        s.send_line("G0 X40").unwrap();
        assert_eq!(s.status().unwrap().machine_mm[0], 40.0);
    }

    #[test]
    fn homing_and_unlocking_are_taken_in_an_alarm_and_end_it_while_a_jog_is_not() {
        let mut s = SimController::new();
        assert!(s.send_line("G0 X900").is_err());
        assert!(matches!(s.send_line("$J=G91 X1 F10"), Err(Error::Alarm(_))));
        s.send_line("$G").unwrap();
        s.send_line("$H").unwrap();
        assert_eq!(s.status().unwrap().state, State::Idle);
    }

    #[test]
    fn the_urgent_bytes_act_on_the_simulated_machine_before_anything_else() {
        use crate::urgent::Urgent;
        let mut s = SimController::new();
        let channel = s
            .urgent_channel()
            .expect("the simulator has an urgent channel");
        channel.send(Urgent::Hold);
        assert_eq!(s.status().unwrap().state, State::Hold);
        channel.send(Urgent::Resume);
        assert_eq!(s.status().unwrap().state, State::Idle);
        channel.send(Urgent::Status);
        assert_eq!(s.status().unwrap().state, State::Idle);
        // a line sent after a reset finds the machine in alarm: the reset came first
        s.send_line("M3 S1000").unwrap();
        channel.send(Urgent::Reset);
        assert!(matches!(s.send_line("G0 X5"), Err(Error::Alarm(_))));
        let st = s.status().unwrap();
        assert_eq!((st.state, st.spindle_rpm), (State::Alarm, 0.0));
        assert_eq!(st.machine_mm[0], 0.0);
        // the stop of the job ends the program and switches the spindle off without an alarm
        s.command(Command::Unlock).unwrap();
        s.send_line("M3 S1000").unwrap();
        channel.send(Urgent::StopJob);
        let st = s.status().unwrap();
        assert_eq!((st.state, st.spindle_rpm), (State::Idle, 0.0));
    }

    #[test]
    fn the_urgent_channel_works_from_another_thread() {
        use crate::urgent::Urgent;
        let mut s = SimController::new();
        let channel = s.urgent_channel().unwrap();
        std::thread::spawn(move || channel.send(Urgent::Reset))
            .join()
            .unwrap();
        assert_eq!(s.status().unwrap().state, State::Alarm);
    }
}
