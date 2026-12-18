// =============================================================================
// EH3D-COMMON - crates/packages/src/ipc.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The names of the footprints by the public convention of IPC-7351B, written and read back.
//!
//! The convention writes the shape in the name: the letters of the family (`RESC`, `CAPC`, `SOIC`, `QFP`...),
//! the sizes in hundredths of a millimetre, the pins and a letter for the density of the land (`L` least,
//! `N` nominal, `M` most):
//!
//! * a chip is `RESC1608X55N`: the body 1.6 by 0.8 mm, written in tenths as `16` and `08`, and the height 0.55 mm;
//! * a part with leads on two sides is `SOIC127P600X175-8N`: pitch 1.27, span over the leads 6.00, height 1.75, 8 pins;
//! * a part with leads on four sides is `QFP50P1000X1000X160-48N`: pitch 0.5, body 10.00 by 10.00, height 1.60, 48 pins.
//!
//! This reads and writes those names and nothing else: it holds no table of land patterns, no size comes
//! from memory, and a name made here is not checked against the standard.

/// The density of the land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    /// `L`: the least.
    Least,
    /// `N`: the nominal.
    Nominal,
    /// `M`: the most.
    Most,
}

impl Density {
    /// The letter of the name.
    pub fn letter(self) -> char {
        match self {
            Density::Least => 'L',
            Density::Nominal => 'N',
            Density::Most => 'M',
        }
    }

    fn from_letter(c: char) -> Option<Density> {
        match c {
            'L' => Some(Density::Least),
            'N' => Some(Density::Nominal),
            'M' => Some(Density::Most),
            _ => None,
        }
    }
}

/// The shape a name writes; every size is in hundredths of a millimetre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A chip with two terminals.
    Chip {
        /// The long side of the body.
        long: u32,
        /// The short side of the body.
        short: u32,
        /// The height.
        height: u32,
    },
    /// Leads on two sides.
    TwoSided {
        /// The pitch.
        pitch: u32,
        /// The span over the leads.
        span: u32,
        /// The height.
        height: u32,
        /// The number of pins.
        pins: u32,
    },
    /// Leads on four sides.
    FourSided {
        /// The pitch.
        pitch: u32,
        /// The body, one side.
        long: u32,
        /// The body, the other side.
        short: u32,
        /// The height.
        height: u32,
        /// The number of pins.
        pins: u32,
    },
}

/// A name of IPC-7351B taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IpcName {
    /// The letters of the family, such as `RESC` or `SOIC`.
    pub family: String,
    /// The shape.
    pub shape: Shape,
    /// The density of the land.
    pub density: Density,
}

/// Millimetres of a size written in hundredths.
pub fn mm(hundredths: u32) -> f64 {
    f64::from(hundredths) / 100.0
}

fn number(text: &str) -> Result<u32, String> {
    if text.is_empty() || text.len() > 6 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("'{text}' is not a size of up to six digits"));
    }
    text.parse::<u32>().map_err(|e| e.to_string())
}

/// Takes a name apart.
pub fn parse(name: &str) -> Result<IpcName, String> {
    let name = name.trim();
    if name.len() > 64 || !name.is_ascii() {
        return Err("the name is too long or has a character that is not ASCII".into());
    }
    let letters = name.bytes().take_while(u8::is_ascii_uppercase).count();
    if letters < 2 {
        return Err("a name starts with the two or more capital letters of the family".into());
    }
    let (family, rest) = name.split_at(letters);
    let density = rest
        .chars()
        .last()
        .and_then(Density::from_letter)
        .ok_or("a name ends with the density letter L, N or M")?;
    let body = &rest[..rest.len() - 1];
    let shape = if let Some((sizes, height)) = body.split_once('X').filter(|_| !body.contains('P'))
    {
        // a chip: LLWW X HH
        if sizes.len() != 4 {
            return Err(
                "a chip writes its body as four digits (two tenths of a millimetre each)".into(),
            );
        }
        Shape::Chip {
            long: number(&sizes[..2])? * 10,
            short: number(&sizes[2..])? * 10,
            height: number(height)?,
        }
    } else {
        let (pitch, after) = body
            .split_once('P')
            .ok_or("a name has the body or the pitch and a P")?;
        let (dims, pins) = after
            .split_once('-')
            .ok_or("a name with a pitch has a dash and the pins")?;
        let parts: Vec<&str> = dims.split('X').collect();
        let pins = number(pins)?;
        let pitch = number(pitch)?;
        match parts.as_slice() {
            [span, height] => Shape::TwoSided {
                pitch,
                span: number(span)?,
                height: number(height)?,
                pins,
            },
            [long, short, height] => Shape::FourSided {
                pitch,
                long: number(long)?,
                short: number(short)?,
                height: number(height)?,
                pins,
            },
            _ => return Err("a name with a pitch has two or three sizes after the P".into()),
        }
    };
    Ok(IpcName {
        family: family.to_string(),
        shape,
        density,
    })
}

/// Writes a name; a chip body must be a whole number of tenths of a millimetre (`16` for 1.6).
pub fn compose(name: &IpcName) -> Result<String, String> {
    let letter = name.density.letter();
    let fam = &name.family;
    if fam.len() < 2 || !fam.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err("the family is two or more capital letters".into());
    }
    match name.shape {
        Shape::Chip {
            long,
            short,
            height,
        } => {
            if long % 10 != 0 || short % 10 != 0 || long / 10 > 99 || short / 10 > 99 {
                return Err(
                    "a chip body is a whole number of tenths of a millimetre, at most 9.9".into(),
                );
            }
            Ok(format!(
                "{fam}{:02}{:02}X{height}{letter}",
                long / 10,
                short / 10
            ))
        }
        Shape::TwoSided {
            pitch,
            span,
            height,
            pins,
        } => Ok(format!("{fam}{pitch}P{span}X{height}-{pins}{letter}")),
        Shape::FourSided {
            pitch,
            long,
            short,
            height,
            pins,
        } => Ok(format!(
            "{fam}{pitch}P{long}X{short}X{height}-{pins}{letter}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_shapes_of_the_convention_are_read() {
        let chip = parse("RESC1608X55N").unwrap();
        assert_eq!(chip.family, "RESC");
        assert_eq!(
            chip.shape,
            Shape::Chip {
                long: 160,
                short: 80,
                height: 55
            }
        );
        let soic = parse("SOIC127P600X175-8N").unwrap();
        assert_eq!(
            soic.shape,
            Shape::TwoSided {
                pitch: 127,
                span: 600,
                height: 175,
                pins: 8
            }
        );
        let qfp = parse("QFP50P1000X1000X160-48M").unwrap();
        assert_eq!(
            qfp.shape,
            Shape::FourSided {
                pitch: 50,
                long: 1000,
                short: 1000,
                height: 160,
                pins: 48
            }
        );
        assert_eq!(qfp.density, Density::Most);
    }

    #[test]
    fn a_name_written_is_the_name_read() {
        for name in [
            "RESC1608X55N",
            "CAPC0603X33L",
            "SOIC127P600X175-8N",
            "QFP50P1000X1000X160-48M",
        ] {
            assert_eq!(compose(&parse(name).unwrap()).unwrap(), name);
        }
    }

    #[test]
    fn names_that_are_not_names_are_refused() {
        for bad in [
            "",
            "R1608X55N",
            "RESC1608X55",
            "RESC160X55N",
            "SOIC127P600X175-N",
            "SOIC127P600-8N",
            "QFP50P1X2X3X4-8N",
            "RÉSC1608X55N",
            "RESC16A8X55N",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_chip_body_that_is_not_in_tenths_cannot_be_written() {
        let name = IpcName {
            family: "RESC".into(),
            shape: Shape::Chip {
                long: 165,
                short: 80,
                height: 55,
            },
            density: Density::Nominal,
        };
        assert!(compose(&name).is_err());
        assert!((mm(127) - 1.27).abs() < 1e-9);
    }
}
