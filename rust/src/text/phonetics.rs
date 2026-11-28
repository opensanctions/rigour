// Metaphone and Soundex wrappers around the `rphonetic` crate. Output can
// differ from the Python `jellyfish` package on edge cases (H/W handling in
// Soundex; silent letters, GH, CIA, SCH in Metaphone). Metaphone gets a large
// max_code_len to avoid rphonetic's default 4-char truncation.

use rphonetic::{Encoder, Metaphone, Soundex};

// Jellyfish's metaphone doesn't truncate; rphonetic defaults to 4 characters.
// Use a bound large enough that no realistic input hits it.
const METAPHONE_MAX_LEN: usize = 64;

/// Compute the Metaphone phonetic key for `token`.
///
/// Metaphone is an English phonetic algorithm and only makes sense
/// for pure-ASCII input; the upstream `rphonetic` crate also slices
/// internally on byte offsets, so handing it non-ASCII input will
/// panic on a char-boundary violation. Both cases produce `""` here
/// so callers don't have to guard.
pub fn metaphone(token: &str) -> String {
    if token.is_empty() || !token.is_ascii() {
        return String::new();
    }
    Metaphone::new(Some(METAPHONE_MAX_LEN)).encode(token)
}

/// Compute the Soundex phonetic key for `token`. ASCII-only for the
/// same reasons as [`metaphone`]; non-ASCII input returns `""`.
pub fn soundex(token: &str) -> String {
    if token.is_empty() || !token.is_ascii() {
        return String::new();
    }
    Soundex::default().encode(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phonetic_codes() {
        let cases = [
            ("", "", ""),
            ("Robert", "RBRT", "R163"),
            ("Philadelphia", "FLTLF", "P434"),
            ("Ashcraft", "AXKRFT", "A261"),
        ];
        for (input, meta, sndx) in cases {
            assert_eq!(metaphone(input), meta, "{input:?}");
            assert_eq!(soundex(input), sndx, "{input:?}");
        }
    }

    #[test]
    fn non_ascii_is_safe() {
        // rphonetic panics on multi-byte chars; both wrappers return "".
        for input in ["ALAĸSANDRAVIC", "müller"] {
            assert_eq!(metaphone(input), "", "{input:?}");
            assert_eq!(soundex(input), "", "{input:?}");
        }
    }
}
