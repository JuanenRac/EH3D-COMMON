// =============================================================================
// EH3D-COMMON - crates/controller/src/lib.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The interface every machine controller of the suite speaks, so that a machine-control program asks the same questions and gives the same
//! orders whatever is behind: a Bungard CCD through its node, a HYDRA-UMC controller, GRBL on a serial port, and the rest of the families
//! of the market (free software and closed controllers alike). A controller is a [`Controller`]; what it can do is its [`Capabilities`];
//! what it is doing is its [`Status`]; what it is told to do is a [`Command`].
//!
//! The families that are known are in [`Family`], with the way each one is reached; the ones that have a controller written here are in
//! [`grbl`] (GRBL, grblHAL and FluidNC), [`marlin`] and [`klipper`] (through Moonraker, over the HTTP transport of [`httprpc`]). Beside them are what every program that drives one
//! of them needs to try it with nothing connected: the [`sim`] machine, the simulated GRBL ([`grblsim`]), Marlin ([`marlin::MarlinDevice`])
//! and Klipper ([`klippersim`]), the [`wire`] that spoils the bytes by a fixed seed, the [`faulty`] wrapper that makes any controller fall
//! silent, and the words of the errors in eight languages ([`dialtext`]). A controller that has no implementation yet is still listed, so that the program can say that it is not driven yet rather
//! than pretend it is.

pub mod codes;
pub mod dialtext;
pub mod faulty;
pub mod grbl;
pub mod grblsim;
pub mod httprpc;
pub mod klipper;
pub mod klippersim;
pub mod marlin;
pub mod mock;
pub mod serial;
pub mod sim;
pub mod urgent;
pub mod wire;

use std::fmt;

/// The axes a controller can have, in the order of the programs.
pub const AXES: usize = 6;

/// A family of controllers. Each one has its own protocol; some are free software, some are closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// The Bungard CCD machines (the EH3D node, the serial port of the control unit).
    Bungard,
    /// The HYDRA-UMC controllers.
    HydraUmc,
    /// GRBL 1.1 and its relatives.
    Grbl,
    /// grblHAL.
    GrblHal,
    /// FluidNC.
    FluidNc,
    /// Marlin.
    Marlin,
    /// Smoothieware.
    Smoothie,
    /// LinuxCNC.
    LinuxCnc,
    /// Klipper (through Moonraker).
    Klipper,
    /// PlanetCNC (the Mk1 to Mk4 controllers).
    PlanetCnc,
    /// Mach3 and Mach4.
    Mach,
    /// UCCNC and the controllers of CNCdrive.
    Uccnc,
    /// Masso.
    Masso,
    /// The DDCS family of offline controllers.
    Ddcs,
}

/// How a family is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// A serial port (or a USB serial adapter).
    Serial,
    /// A network socket (TCP, WebSocket, an HTTP interface).
    Network,
    /// A USB device with its own protocol.
    Usb,
    /// A library of the maker, loaded by the program.
    Library,
}

impl Family {
    pub const ALL: [Family; 14] = [
        Family::Bungard,
        Family::HydraUmc,
        Family::Grbl,
        Family::GrblHal,
        Family::FluidNc,
        Family::Marlin,
        Family::Smoothie,
        Family::LinuxCnc,
        Family::Klipper,
        Family::PlanetCnc,
        Family::Mach,
        Family::Uccnc,
        Family::Masso,
        Family::Ddcs,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Family::Bungard => "Bungard CCD",
            Family::HydraUmc => "HYDRA-UMC",
            Family::Grbl => "GRBL",
            Family::GrblHal => "grblHAL",
            Family::FluidNc => "FluidNC",
            Family::Marlin => "Marlin",
            Family::Smoothie => "Smoothieware",
            Family::LinuxCnc => "LinuxCNC",
            Family::Klipper => "Klipper",
            Family::PlanetCnc => "PlanetCNC",
            Family::Mach => "Mach3 / Mach4",
            Family::Uccnc => "UCCNC",
            Family::Masso => "Masso",
            Family::Ddcs => "DDCS",
        }
    }

    /// The key of the configuration files (`bungard`, `grbl`...).
    pub fn key(self) -> &'static str {
        match self {
            Family::Bungard => "bungard",
            Family::HydraUmc => "hydra-umc",
            Family::Grbl => "grbl",
            Family::GrblHal => "grblhal",
            Family::FluidNc => "fluidnc",
            Family::Marlin => "marlin",
            Family::Smoothie => "smoothie",
            Family::LinuxCnc => "linuxcnc",
            Family::Klipper => "klipper",
            Family::PlanetCnc => "planetcnc",
            Family::Mach => "mach",
            Family::Uccnc => "uccnc",
            Family::Masso => "masso",
            Family::Ddcs => "ddcs",
        }
    }

    pub fn from_key(key: &str) -> Option<Family> {
        let k = key.trim().to_ascii_lowercase();
        Family::ALL.into_iter().find(|f| f.key() == k)
    }

    pub fn link(self) -> Link {
        match self {
            Family::Bungard => Link::Serial,
            Family::HydraUmc | Family::FluidNc | Family::Klipper | Family::Masso => Link::Network,
            Family::Grbl | Family::GrblHal | Family::Marlin | Family::Smoothie | Family::Ddcs => {
                Link::Serial
            }
            Family::LinuxCnc => Link::Network,
            Family::PlanetCnc => Link::Usb,
            Family::Mach | Family::Uccnc => Link::Library,
        }
    }

    /// Whether the family is free software (its firmware or its program can be read and rebuilt).
    pub fn is_free(self) -> bool {
        matches!(
            self,
            Family::Bungard
                | Family::HydraUmc
                | Family::Grbl
                | Family::GrblHal
                | Family::FluidNc
                | Family::Marlin
                | Family::Smoothie
                | Family::LinuxCnc
                | Family::Klipper
        )
    }

    /// Whether this crate has a controller for it that can reach a real machine: GRBL, grblHAL and FluidNC (the GRBL controller) and Marlin
    /// (the Marlin controller), all over a line transport such as the serial port, and Klipper (the Klipper controller) over the HTTP
    /// transport of [`httprpc`], which opens a socket with nothing but `std::net`. Klipper over a WebSocket, with the notifications that
    /// Moonraker pushes, is not written.
    pub fn is_driven(self) -> bool {
        matches!(
            self,
            Family::Grbl | Family::GrblHal | Family::FluidNc | Family::Marlin | Family::Klipper
        )
    }
}

/// What a controller can do.
#[derive(Debug, Clone, PartialEq)]
pub struct Capabilities {
    pub axes: usize,
    pub spindle: bool,
    pub spindle_speed: bool,
    pub coolant: bool,
    pub homing: bool,
    pub probe: bool,
    pub jog: bool,
    pub pause: bool,
    pub emergency_stop: bool,
    pub tool_changer: bool,
    /// The controller takes G-code lines; the others take moves.
    pub gcode: bool,
    /// The controller cannot hold the move in progress (Marlin, Klipper): a pause is the program sending no more lines, and what is sent out
    /// of turn to hold it ([`urgent::Urgent::Hold`]) stops the job instead. Where it is `false`, `pause` says whether the controller holds.
    pub pause_between_lines: bool,
}

/// What the machine is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Run,
    Hold,
    Jog,
    Home,
    Alarm,
    Door,
    Check,
    Sleep,
    /// The controller said something that is not known.
    Unknown,
}

/// The answer to "how are you": the state, where the machine is, how fast it goes and how full its buffer is.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub state: State,
    /// The position of the machine and the position of the work, in mm, for the axes the controller has.
    pub machine_mm: [f64; AXES],
    pub work_mm: [f64; AXES],
    /// False while the controller has not said where the zero of the work is (GRBL sends it from time to time): `work_mm` is then only the position
    /// of the machine and must not be shown as the position of the work.
    pub work_known: bool,
    pub feed_mm_min: f64,
    pub spindle_rpm: f64,
    /// How much of the buffer of the controller is in use, in percent (`None` when it does not say).
    pub buffer_percent: Option<u8>,
    /// The inputs that are on, as a text of the pins the controller reports (`XYZPDHRS` for GRBL).
    pub pins: String,
}

impl Default for Status {
    fn default() -> Self {
        Status {
            state: State::Unknown,
            machine_mm: [0.0; AXES],
            work_mm: [0.0; AXES],
            work_known: true,
            feed_mm_min: 0.0,
            spindle_rpm: 0.0,
            buffer_percent: None,
            pins: String::new(),
        }
    }
}

/// An order to the machine.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Moves an axis by this distance (mm) at this feed (mm/min), until it has gone or until [`Command::JogStop`].
    Jog {
        axis: usize,
        distance_mm: f64,
        feed_mm_min: f64,
    },
    JogStop,
    /// Finds the home of every axis (or of the axes given).
    Home(Vec<usize>),
    /// Holds the job where it is, and goes on.
    Pause,
    Resume,
    /// Stops the job and clears what is queued; the machine stays where it is.
    Stop,
    /// Stops everything at once and puts the controller out of use until it is reset.
    EmergencyStop,
    /// Clears an alarm.
    Unlock,
    /// Makes the work position here zero for these axes.
    ZeroWork(Vec<usize>),
    /// Spindle on at this speed (0 is off).
    Spindle {
        rpm: f64,
        clockwise: bool,
    },
    Coolant(bool),
}

/// What went wrong with a controller.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The link failed or has not been opened.
    Link(String),
    /// The controller did not answer in time.
    Timeout,
    /// The controller refused a line or an order (its own text or number).
    Refused(String),
    /// The controller cannot do this (`what` it was asked).
    Unsupported(&'static str),
    /// The controller is in an alarm and must be unlocked first.
    Alarm(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Link(e) => write!(f, "link: {e}"),
            Error::Timeout => write!(f, "the controller did not answer"),
            Error::Refused(e) => write!(f, "refused: {e}"),
            Error::Unsupported(w) => write!(f, "not supported: {w}"),
            Error::Alarm(e) => write!(f, "alarm: {e}"),
        }
    }
}

impl Error {
    /// The number the controller gave in a refusal (`error:20`) or an alarm (`ALARM:3`), or the number of the HTTP transport of Klipper in a
    /// failure of the link (`error 218: ...`, see [`httprpc`]); `None` for the other errors and for a text with no number.
    pub fn code(&self) -> Option<u32> {
        match self {
            Error::Link(text) => text
                .strip_prefix("error ")
                .and_then(|rest| rest.split(':').next())
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|n| httprpc::is_http_code(*n)),
            Error::Refused(text) | Error::Alarm(text) => text
                .split(|c: char| !c.is_ascii_digit())
                .find(|part| !part.is_empty())
                .and_then(|part| part.parse().ok()),
            _ => None,
        }
    }

    /// The text GRBL documents for that number (see [`codes`]), when the error is a refusal or an alarm of a number it uses.
    pub fn official_text(&self) -> Option<&'static str> {
        let code = self.code()?;
        match self {
            Error::Refused(_) => codes::grbl_error_text(code),
            Error::Alarm(_) => codes::grbl_alarm_text(code),
            _ => None,
        }
    }
}

impl std::error::Error for Error {}

/// A machine controller, whatever family it is.
pub trait Controller {
    fn family(&self) -> Family;
    fn capabilities(&self) -> Capabilities;
    /// Asks the controller how it is (and so tells whether it is there).
    fn status(&mut self) -> Result<Status, Error>;
    /// Which axes of [`Status::machine_mm`] can be believed, as of the last order or question. The default is all of them: a controller
    /// whose machine reports its own position has nothing to doubt here (it says nothing about whether the machine was homed). A controller
    /// that has to work the position out, as the Marlin one does, or whose position before a homing is not real, as the Klipper one's, answers `false` for an axis while it cannot know it; a program that
    /// protects something by the machine position (jog limits, a tool sensor, a fixed place of the table) asks before it relies on it.
    fn machine_trusted(&self) -> [bool; AXES] {
        [true; AXES]
    }
    /// Gives an order.
    fn command(&mut self, command: Command) -> Result<(), Error>;
    /// Sends a line of G-code and waits until the controller has taken it.
    fn send_line(&mut self, line: &str) -> Result<(), Error>;
    /// Tells the controller the limits of the travel of each axis, in mm (minimum and maximum). A controller that has them in its own
    /// settings cannot be told: it answers `false`.
    fn set_travel(&mut self, _travel: [(f64, f64); AXES]) -> bool {
        false
    }
    /// The longest travel of X, Y and Z in mm that the controller holds in its own settings (GRBL `$130` to `$132`). `Ok(None)` when it
    /// does not keep them or does not give all three; an error when it did not answer.
    fn max_travel(&mut self) -> Result<Option<[f64; 3]>, Error> {
        Ok(None)
    }
    /// The way in for the bytes that cannot wait (the stop, the hold, the reset, the status report): a handle another thread keeps and uses
    /// while this controller is busy waiting for the `ok` of a line. What is put in is sent to the machine without waiting for that `ok`
    /// and without queueing behind lines. `None` when the controller has no such way, and then a stop can only be given between lines.
    fn urgent_channel(&self) -> Option<urgent::UrgentChannel> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_controller_says_when_it_can_only_be_paused_between_lines() {
        let t = crate::mock::MockTransport::default;
        let klipper = crate::klippersim::RpcLink::new(
            crate::klippersim::KlipperDevice::new(),
            crate::wire::Impair::clean(),
        );
        assert!(
            crate::marlin::MarlinController::new(t())
                .capabilities()
                .pause_between_lines
        );
        assert!(
            crate::klipper::KlipperController::new(klipper)
                .capabilities()
                .pause_between_lines
        );
        assert!(
            !crate::grbl::GrblController::new(t())
                .capabilities()
                .pause_between_lines
        );
        assert!(
            !crate::sim::SimController::new()
                .capabilities()
                .pause_between_lines
        );
    }

    #[test]
    fn every_controller_that_reaches_a_machine_can_take_a_stop_out_of_turn() {
        let t = crate::mock::MockTransport::default;
        let klipper = crate::klippersim::RpcLink::new(
            crate::klippersim::KlipperDevice::new(),
            crate::wire::Impair::clean(),
        );
        assert!(crate::grbl::GrblController::new(t())
            .urgent_channel()
            .is_some());
        assert!(crate::marlin::MarlinController::new(t())
            .urgent_channel()
            .is_some());
        assert!(crate::klipper::KlipperController::new(klipper)
            .urgent_channel()
            .is_some());
        assert!(crate::sim::SimController::new().urgent_channel().is_some());
    }

    #[test]
    fn every_family_has_a_name_a_key_and_a_way_to_be_reached() {
        for f in Family::ALL {
            assert!(!f.name().is_empty());
            assert_eq!(Family::from_key(f.key()), Some(f));
        }
        assert_eq!(Family::from_key(" GRBL "), Some(Family::Grbl));
        assert_eq!(Family::from_key("nothing"), None);
        // the keys are all different
        let mut keys: Vec<&str> = Family::ALL.iter().map(|f| f.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), Family::ALL.len());
    }

    #[test]
    fn the_free_and_the_closed_families_are_told_apart_and_only_what_is_written_is_said_to_be_driven(
    ) {
        assert!(Family::Grbl.is_free() && Family::HydraUmc.is_free() && Family::Bungard.is_free());
        assert!(!Family::PlanetCnc.is_free() && !Family::Mach.is_free());
        assert!(
            Family::Grbl.is_driven() && Family::Marlin.is_driven() && Family::FluidNc.is_driven()
        );
        // Klipper is driven since the HTTP transport exists (tests/httprpc_link.rs opens a socket and drives it)
        assert!(Family::Klipper.is_driven());
        assert!(!Family::Mach.is_driven() && !Family::Smoothie.is_driven());
        assert_eq!(Family::PlanetCnc.link(), Link::Usb);
    }
}
