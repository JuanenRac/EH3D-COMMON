// =============================================================================
// EH3D-COMMON - crates/container/src/strictjson.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The stricter reading of the JSON records of a container.
//!
//! JSON libraries differ in what they make of a member name that appears twice in one object, so a
//! record that holds one is not read at all. The same goes for an escape that is half of a surrogate
//! pair, a number that overflows a double, and nesting deeper than [`MAX_DEPTH`] levels.

use std::collections::HashSet;
use std::fmt;

use serde::de::{DeserializeOwned, DeserializeSeed, Error as _, MapAccess, SeqAccess, Visitor};
use serde_json::{Deserializer, Error};

/// The deepest a record may nest; the outermost object or array is level 1.
pub const MAX_DEPTH: usize = 128;

/// Reads a JSON record.
///
/// # Errors
///
/// When the bytes are not one JSON value, nest deeper than [`MAX_DEPTH`], name a member twice in
/// one object, hold half a surrogate pair or a number out of range, or do not have the shape of `T`.
pub fn from_slice<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    // the depth is bounded first, without recursion, so the limit of the library can be lifted
    if deeper_than(bytes, MAX_DEPTH) {
        return Err(Error::custom("nested deeper than 128 levels"));
    }
    let mut reader = Deserializer::from_slice(bytes);
    reader.disable_recursion_limit();
    Unique.deserialize(&mut reader)?;
    reader.end()?;
    let mut reader = Deserializer::from_slice(bytes);
    reader.disable_recursion_limit();
    let value = T::deserialize(&mut reader)?;
    reader.end()?;
    Ok(value)
}

/// Whether the objects and arrays of the text nest deeper than `limit`.
fn deeper_than(bytes: &[u8], limit: usize) -> bool {
    let (mut depth, mut text, mut escaped) = (0usize, false, false);
    for &byte in bytes {
        if text {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => text = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => text = true,
            b'{' | b'[' => {
                depth += 1;
                if depth > limit {
                    return true;
                }
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    false
}

/// Walks a whole value and refuses a member name that appears twice in one object.
struct Unique;

impl<'de> DeserializeSeed<'de> for Unique {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(self, from: D) -> Result<(), D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Unique {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }

    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }

    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }

    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }

    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        while items.next_element_seed(Unique)?.is_some() {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<(), A::Error> {
        let mut seen = HashSet::new();
        while let Some(name) = members.next_key::<String>()? {
            if !seen.insert(name) {
                return Err(A::Error::custom(
                    "a member name appears twice in one object",
                ));
            }
            members.next_value_seed(Unique)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn read(text: &str) -> Result<Value, Error> {
        from_slice(text.as_bytes())
    }

    fn nested(levels: usize) -> String {
        format!("{}1{}", "[".repeat(levels), "]".repeat(levels))
    }

    #[test]
    fn a_member_name_appears_once_in_each_object() {
        assert!(read(r#"{"a":1,"b":{"a":2},"c":[{"a":3},{"a":4}]}"#).is_ok());
        for twice in [
            r#"{"a":1,"a":2}"#,
            r#"{"b":[{"a":1,"a":1}]}"#,
            // the same name once written with an escape
            r#"{"a":1,"\u0061":2}"#,
        ] {
            assert!(read(twice).is_err(), "{twice}");
        }
    }

    #[test]
    fn a_record_nests_at_most_128_levels() {
        assert!(read(&nested(MAX_DEPTH)).is_ok());
        assert!(read(&nested(MAX_DEPTH + 1)).is_err());
        assert!(read(&nested(100_000)).is_err());
        // brackets inside a text are not levels
        assert!(read(&format!("[\"\\\"{}\"]", "[".repeat(500))).is_ok());
    }

    #[test]
    fn half_a_surrogate_pair_and_a_number_out_of_range_are_not_read() {
        assert!(read(r#"["\ud83d\ude00", 1e308, 18446744073709551615]"#).is_ok());
        let huge = format!("[1{}]", "0".repeat(400));
        for bad in [
            r#"["\ud800"]"#,
            r#"["\udc00"]"#,
            r#"{"\ud800":1}"#,
            "[1e400]",
            "[-1e400]",
            "[NaN]",
            "{} {}",
            huge.as_str(),
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }
}
