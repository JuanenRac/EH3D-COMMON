// =============================================================================
// EH3D-COMMON - crates/cli-kit/src/json.rs
// Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
// GPL-3.0-or-later - see LICENSE
// =============================================================================
//! The result of a command as canonical JSON, with the hash of that text, so that two runs that say the same print the same bytes.

use eh3d_container::canonical::{canonical_string, CanonicalError};
use eh3d_container::sha256_hex;
use serde_json::Value;

/// A result as canonical JSON (RFC 8785: keys in order, no spaces, the shortest numbers) and the SHA-256 of that text in lowercase hexadecimal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printed {
    /// The canonical JSON, without a final line feed.
    pub text: String,
    /// The SHA-256 of `text`.
    pub sha256: String,
}

/// Turns a value into its canonical text and its hash. A number that is not finite, or an integer no double equals, is refused.
pub fn canonical_with_hash(value: &Value) -> Result<Printed, CanonicalError> {
    let text = canonical_string(value)?;
    let sha256 = sha256_hex(text.as_bytes());
    Ok(Printed { text, sha256 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn two_values_with_the_same_content_print_the_same_bytes_and_hash() {
        let a = canonical_with_hash(&json!({"b": 2, "a": [1, 2.5, "x"]})).unwrap();
        let b = canonical_with_hash(&json!({"a": [1, 2.5, "x"], "b": 2})).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.text, r#"{"a":[1,2.5,"x"],"b":2}"#);
        assert_eq!(a.sha256.len(), 64);
        assert!(a
            .sha256
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_uppercase()));
    }

    #[test]
    fn the_hash_is_the_one_of_the_text_and_changes_with_it() {
        let a = canonical_with_hash(&json!({"n": 1})).unwrap();
        let b = canonical_with_hash(&json!({"n": 2})).unwrap();
        assert_ne!(a.sha256, b.sha256);
        assert_eq!(a.sha256, sha256_hex(a.text.as_bytes()));
    }

    #[test]
    fn an_integer_no_double_equals_is_refused() {
        let big = json!(9_007_199_254_740_993_u64);
        assert!(canonical_with_hash(&big).is_err());
    }
}
