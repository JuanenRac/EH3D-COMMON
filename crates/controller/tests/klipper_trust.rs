// =============================================================================
// EH3D-COMMON - crates/controller/tests/klipper_trust.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The Klipper controller does not believe the machine position until the homing, as the Marlin controller does not: a new controller
//! trusts nothing, an axis is trusted only after a homing taken through the controller, a `G92` before the first homing earns nothing, and
//! what takes the place away (a stop, a restart, the motors turned off, a homing that was refused, Klipper forgetting the homing by
//! itself) takes the trust with it. Nothing here has run on a real Klipper.

use eh3d_controller::klipper::KlipperController;
use eh3d_controller::klippersim::{KlipperDevice, RpcLink};
use eh3d_controller::wire::{Impair, Seed};
use eh3d_controller::{Command, Controller};

type Sim = KlipperController<RpcLink<KlipperDevice>>;

const NONE: [bool; 3] = [false; 3];
const ALL: [bool; 3] = [true; 3];

fn controller() -> Sim {
    KlipperController::new(RpcLink::new(KlipperDevice::new(), Impair::clean()))
}

fn trusted(c: &Sim) -> [bool; 3] {
    let t = c.machine_trusted();
    assert!(
        t[3..].iter().all(|x| !x),
        "an axis that Klipper does not give is never trusted"
    );
    [t[0], t[1], t[2]]
}

#[test]
fn a_new_controller_trusts_nothing_and_the_status_does_not_change_that() {
    let mut c = controller();
    assert_eq!(trusted(&c), NONE);
    let st = c.status().unwrap();
    assert_eq!(st.machine_mm[..3], [0.0; 3]);
    assert_eq!(trusted(&c), NONE);
}

#[test]
fn a_g92_before_the_first_homing_earns_no_trust() {
    let mut c = controller();
    c.send_line("G92 X0 Y0 Z0").unwrap();
    assert_eq!(trusted(&c), NONE);
    c.command(Command::ZeroWork(vec![])).unwrap();
    assert_eq!(trusted(&c), NONE);
    c.send_line("G92 X5").unwrap();
    c.status().unwrap();
    assert_eq!(trusted(&c), NONE);
    // and once homed, a G92 takes nothing away: the machine position does not depend on it
    c.command(Command::Home(vec![])).unwrap();
    assert_eq!(trusted(&c), ALL);
    c.send_line("G92 X7 Y8 Z9").unwrap();
    c.command(Command::ZeroWork(vec![0])).unwrap();
    c.status().unwrap();
    assert_eq!(trusted(&c), ALL);
}

#[test]
fn each_axis_is_trusted_by_its_own_homing() {
    let mut c = controller();
    c.command(Command::Home(vec![0])).unwrap();
    assert_eq!(trusted(&c), [true, false, false]);
    c.send_line("G28 Z").unwrap();
    assert_eq!(trusted(&c), [true, false, true]);
    c.send_line("G28 Y").unwrap();
    assert_eq!(trusted(&c), ALL);
    c.status().unwrap();
    assert_eq!(trusted(&c), ALL);
}

#[test]
fn a_homing_written_in_any_way_is_followed() {
    for (line, expected) in [
        ("G28", ALL),
        ("g28", ALL),
        ("G28 X Y Z", ALL),
        ("G28 x", [true, false, false]),
        ("G28X", [true, false, false]),
        ("G28XY", [true, true, false]),
        ("N10 G28", ALL),
        ("N10G28Z", [false, false, true]),
        ("G28 Y ; the bed", [false, true, false]),
    ] {
        let mut c = controller();
        c.send_line(line).unwrap();
        assert_eq!(trusted(&c), expected, "{line}");
    }
}

#[test]
fn the_motors_turned_off_take_the_trust_and_the_homing_gives_it_back() {
    for off in ["M84", "M18", "m84"] {
        let mut c = controller();
        c.command(Command::Home(vec![])).unwrap();
        assert_eq!(trusted(&c), ALL);
        c.send_line(off).unwrap();
        assert_eq!(trusted(&c), NONE, "{off}");
        c.status().unwrap();
        assert_eq!(trusted(&c), NONE, "{off}");
        c.command(Command::Home(vec![])).unwrap();
        assert_eq!(trusted(&c), ALL, "{off}");
    }
}

#[test]
fn a_stop_and_the_restart_after_it_take_the_trust_and_only_a_homing_gives_it_back() {
    let mut c = controller();
    c.command(Command::Home(vec![])).unwrap();
    c.command(Command::EmergencyStop).unwrap();
    assert_eq!(trusted(&c), NONE);
    c.command(Command::Unlock).unwrap();
    assert_eq!(trusted(&c), NONE);
    c.status().unwrap();
    assert_eq!(trusted(&c), NONE);
    c.command(Command::Home(vec![])).unwrap();
    assert_eq!(trusted(&c), ALL);
}

#[test]
fn a_restart_asked_in_a_line_takes_the_trust() {
    for line in ["FIRMWARE_RESTART", "RESTART", "M112"] {
        let mut c = controller();
        c.command(Command::Home(vec![])).unwrap();
        // the line may be refused or the machine shut down: either way the place is not believed
        let _ = c.send_line(line);
        assert_eq!(trusted(&c), NONE, "{line}");
    }
}

#[test]
fn a_homing_that_was_refused_is_not_trusted_and_loses_what_it_named() {
    let mut c = controller();
    c.transport_mut()
        .device_mut()
        .fail
        .insert(1, "Move out of range: 1 2 3".to_string());
    assert!(c.command(Command::Home(vec![])).is_err());
    assert_eq!(trusted(&c), NONE);
    c.command(Command::Home(vec![])).unwrap();
    assert_eq!(trusted(&c), ALL);
    // a second homing of Y that is refused: the place of Y is no longer believed, the others stay
    c.transport_mut()
        .device_mut()
        .fail
        .insert(3, "Move out of range: 1 2 3".to_string());
    assert!(c.command(Command::Home(vec![1])).is_err());
    assert_eq!(trusted(&c), [true, false, true]);
}

#[test]
fn what_klipper_forgets_by_itself_is_lost_for_good_when_the_status_shows_it() {
    let mut c = controller();
    c.command(Command::Home(vec![])).unwrap();
    c.transport_mut().device_mut().forget_homing();
    // not yet seen: the controller cannot know
    assert_eq!(trusted(&c), ALL);
    c.status().unwrap();
    assert_eq!(trusted(&c), NONE);
    c.status().unwrap();
    assert_eq!(trusted(&c), NONE);
    c.command(Command::Home(vec![2])).unwrap();
    assert_eq!(trusted(&c), [false, false, true]);
}

#[test]
fn a_controller_put_on_a_machine_that_was_homed_before_does_not_believe_it() {
    let mut first = controller();
    first.command(Command::Home(vec![])).unwrap();
    let device = std::mem::take(first.transport_mut().device_mut());
    let mut second = KlipperController::new(RpcLink::new(device, Impair::clean()));
    assert_eq!(trusted(&second), NONE);
    second.status().unwrap();
    assert_eq!(trusted(&second), NONE);
}

/// The operations of the fuzz run.
fn step(c: &mut Sim, model: &mut [bool; 3], halted: &mut bool, op: usize) {
    match op {
        0 => {
            if !*halted && c.command(Command::Home(vec![])).is_ok() {
                *model = ALL;
            }
        }
        1..=3 => {
            let a = op - 1;
            if !*halted && c.command(Command::Home(vec![a])).is_ok() {
                model[a] = true;
            }
        }
        4 => {
            let _ = c.send_line("G92 X0 Y0 Z0");
        }
        5 => {
            let _ = c.command(Command::ZeroWork(vec![]));
        }
        6 => {
            let _ = c.command(Command::Jog {
                axis: 0,
                distance_mm: 1.0,
                feed_mm_min: 600.0,
            });
        }
        7 => {
            if !*halted && c.send_line("M84").is_ok() {
                *model = NONE;
            }
        }
        8 => {
            c.command(Command::EmergencyStop).unwrap();
            *halted = true;
            *model = NONE;
        }
        9 => {
            if c.command(Command::Unlock).is_ok() {
                *halted = false;
            }
            *model = NONE;
        }
        10 => {
            c.transport_mut().device_mut().forget_homing();
            let _ = c.status();
            *model = NONE;
        }
        _ => {
            let _ = c.status();
        }
    }
}

#[test]
fn a_seeded_run_of_every_order_never_trusts_what_was_not_homed() {
    let mut seed = Seed::new(0x4B4C_4950_5045_5231);
    for _run in 0..40 {
        let mut c = controller();
        let mut model = NONE;
        let mut halted = false;
        for n in 0..60 {
            let op = seed.below(12);
            step(&mut c, &mut model, &mut halted, op);
            // the model only gains an axis through a homing that was taken, so this is also "nothing is trusted that was not homed"
            assert_eq!(trusted(&c), model, "step {n}, order {op}");
        }
    }
}
