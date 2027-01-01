// =============================================================================
// EH3D-COMMON - crates/controller/src/sim.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! A controller that is not there: a machine in memory that takes the orders and the lines of G-code of a real one and answers as one
//! would. It lets a machine-control program be tried (jog, zero, a program run, the alarms) with nothing connected.
//!
//! The G-code it understands is the basic one: `G0`/`G1` (with `X Y Z A` and `F`), `G90`/`G91`, `G20`/`G21`, `G92` (the work zero),
//! `M3`/`M4`/`M5` with `S`, `M7`/`M8`/`M9`. The modes a program states at its start are taken where they are the only ones it has: `G17` (the XY
//! plane), `G54` (its one work zero) and `G94` (feed per minute). A line that is anything else is refused with the controller's own kind of message.
//!
//! The `$` lines of GRBL that are safe are taken too: `$H` (a homing cycle that lasts [`SimController::home_duration`] on the clock of the
//! simulator and leaves the machine at its home), `$X`, `$G`, `$$`, `$#`, `$I`, `$N`, `$J=...` and the numbered settings (`$100=250`).
//! `$RST` (which wipes the memory of the controller) and every other `$` line are refused.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::urgent::{Urgent, UrgentChannel};
use crate::{Capabilities, Command, Controller, Error, Family, State, Status, AXES};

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
                    }
                }
                Urgent::Resume => {
                    if self.state == State::Hold {
                        self.state = State::Idle;
                    }
                }
                Urgent::StopJob => {
                    if self.state != State::Alarm {
                        self.state = State::Idle;
                    }
                    self.spindle_on = false;
                }
                Urgent::Reset => {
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

    /// Moves to the machine position `to` (mm), refusing what is outside the travel: that is an alarm, as a soft limit is.
    fn go_to(&mut self, to: [f64; AXES]) -> Result<(), Error> {
        for (i, &v) in to.iter().enumerate() {
            let (lo, hi) = self.travel[i];
            if hi > lo && (v < lo - 1e-9 || v > hi + 1e-9) {
                let msg = format!("soft limit on axis {}", ["X", "Y", "Z", "A", "B", "C"][i]);
                self.alarm = Some(msg.clone());
                self.state = State::Alarm;
                return Err(Error::Alarm(msg));
            }
        }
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
                    self.zero[i] + v * scale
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
            probe: false,
            jog: true,
            pause: true,
            emergency_stop: true,
            tool_changer: false,
            gcode: true,
        }
    }

    fn status(&mut self) -> Result<Status, Error> {
        self.apply_urgent();
        let mut work = [0.0; AXES];
        for (w, (m, z)) in work.iter_mut().zip(self.machine.iter().zip(&self.zero)) {
            *w = m - z;
        }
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
                Ok(())
            }
            Command::Pause => {
                self.check_free()?;
                self.state = State::Hold;
                Ok(())
            }
            Command::Resume => {
                self.check_free()?;
                self.state = State::Idle;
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
                        self.zero[a] = self.machine[a];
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
        let mut target_present = [None::<f64>; AXES];
        // the stored positions: `G28` and `G30` go to them, `G28.1` and `G30.1` store where the machine is
        let (mut goto, mut store) = (None::<usize>, None::<usize>);
        for &(l, v) in &words {
            match l {
                'G' if (v - 28.0).abs() < 1e-9 => goto = Some(0),
                'G' if (v - 30.0).abs() < 1e-9 => goto = Some(1),
                'G' if (v - 28.1).abs() < 1e-9 => store = Some(0),
                'G' if (v - 30.1).abs() < 1e-9 => store = Some(1),
                // the arcs of the programs give their centre from where they start, which is all there is here
                'G' if (v - 91.1).abs() < 1e-9 => {}
                // any other code with a decimal is not the code of its whole part
                'G' if v.fract() != 0.0 => {
                    return Err(Error::Refused(format!("error:20 (G{v} is not supported)")))
                }
                'G' => match v as i32 {
                    0 | 1 => {}
                    90 => self.absolute = true,
                    91 => self.absolute = false,
                    20 => self.inches = true,
                    21 => self.inches = false,
                    92 => {}
                    // the XY plane, the one work zero and the feed per minute: what the machine is in already
                    17 | 54 | 94 => {}
                    _ => return Err(Error::Refused(format!("error:20 (G{v} is not supported)"))),
                },
                'M' => match v as i32 {
                    3 | 4 => self.spindle_on = true,
                    5 => self.spindle_on = false,
                    7 | 8 => self.coolant = true,
                    9 => self.coolant = false,
                    30 | 2 => self.state = State::Idle,
                    _ => return Err(Error::Refused(format!("error:20 (M{v} is not supported)"))),
                },
                'F' => self.feed = v * if self.inches { 25.4 } else { 1.0 },
                'S' => self.spindle_rpm = v,
                'N' | 'T' => {}
                other => {
                    if let Some(i) = Self::axis_of(other) {
                        target_present[i] = Some(v);
                    } else {
                        return Err(Error::Refused(format!("error:20 (unknown word {other})")));
                    }
                }
            }
        }
        if let Some(k) = store {
            self.stored[k] = self.machine;
            return Ok(());
        }
        if let Some(k) = goto {
            let to = self.stored[k];
            self.go_to(to)?;
            return Ok(());
        }
        // G92 sets the work zero where the machine is, to the values given
        if words.iter().any(|&(l, v)| l == 'G' && v as i32 == 92) {
            for (i, t) in target_present.iter().enumerate() {
                if let Some(v) = t {
                    let scale = if self.inches { 25.4 } else { 1.0 };
                    self.zero[i] = self.machine[i] - v * scale;
                }
            }
            return Ok(());
        }
        if target_present.iter().any(Option::is_some) {
            let scale = if self.inches { 25.4 } else { 1.0 };
            let mut to = self.machine;
            for (i, t) in target_present.iter().enumerate() {
                if let Some(v) = t {
                    to[i] = if self.absolute {
                        self.zero[i] + v * scale
                    } else {
                        self.machine[i] + v * scale
                    };
                }
            }
            self.go_to(to)?;
            if !self.check_mode {
                self.state = State::Idle;
            }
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
        assert!(matches!(s.send_line("G38.2 Z-5"), Err(Error::Refused(_))));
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
