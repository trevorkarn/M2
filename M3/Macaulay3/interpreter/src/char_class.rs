// this replaces d/ctype.d

//! Character classes for M2 source text: which bytes are letters, whitespace,
//! or math operators, and which strings are valid symbol names.

use crate::strings::utf8_char_len;

// Some of the functions defined in d/ctype.d have native Rust implementations
// isdigit(c) -> c.is_ascii_digit()
// ishex(c) -> c.is_ascii_hexdigit()
// isbinary(c) -> matches!(c, b'0' | b'1')
// isnewline(c) -> c == b'\n'
// isquote(c) -> c == b'"'

/// Like `u8::is_ascii_alphabetic`, but also accepts bytes 128–255,
/// so that UTF-8 encoded characters can appear in identifiers.
#[must_use]
pub fn is_identifier_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || !c.is_ascii()
}

/// Like `u8::is_ascii_alphanumeric`, but also accepts `$`, `'`, and bytes 128–255
/// (so identifiers like `x'`, `x$`, and `αβ` are valid in M2).
#[must_use]
pub fn is_identifier_continue(c: u8) -> bool {
    is_identifier_start(c) || c.is_ascii_digit() || matches!(c, b'$' | b'\'')
}

/// Whether `c` is a space, tab, or carriage return.
///
/// Unlike `u8::is_ascii_whitespace`, this excludes `\n`, which M2 treats as
/// significant, and form feed (`\x0c`).
#[must_use]
pub fn is_inline_whitespace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r')
}

/// Whether `c` is a space, tab, carriage return, or newline.
///
/// Unlike `u8::is_ascii_whitespace`, this excludes form feed (`\x0c`).
#[must_use]
pub fn is_whitespace(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

/// Whether the two bytes `c1 c2` begin a UTF-8 character that M2 treats as a
/// math operator (e.g. `×` is `0xC3 0x97`, `→` begins `0xE2 0x86`).
#[must_use]
pub fn is_math_operator(c1: u8, c2: u8) -> bool {
    let c = u16::from_be_bytes([c1, c2]);
    matches!(c,
        0xc2a0..=0xc2bf | // latin-1 punctuation/symbols     (U+00A0-U+00BF)
        0xc397 |          // multiplication sign
        0xc3b7 |          // division sign
        0xe286..=0xe287 | // arrows
        0xe288..=0xe28f | // math operators/misc technical
        0xe29f |          // misc math symbols/supp arrows A
        0xe2a4..=0xe2a7 | // misc math symbols/supp arrows B
        0xe2a8..=0xe2af   // supp math ops/misc sym & arrows
    )
}

/// Whether `s` is a valid M2 symbol name: either an identifier (a letter, then
/// letters, digits, `$` or `'`), or a single math-operator character such as `→`.
/// The empty string counts as valid.
#[must_use]
pub fn is_valid_symbol(s: &[u8]) -> bool {
    match s {
        [] => true,
        &[a, b, ..] if is_math_operator(a, b) => s.len() == utf8_char_len(a),
        &[first, ..] => {
            is_identifier_start(first)
                && s.iter().copied().all(is_identifier_continue)
                && !s.windows(2).any(|w| is_math_operator(w[0], w[1]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // AI generated test
    #[test]
    fn math_operator_matches_d_masks() {
        fn d_version(c: u16) -> bool {
            // this is a direct copy of the logic from ctype.d
            (c & 0xffe0) == 0xc2a0
                || c == 0xc397
                || c == 0xc3b7
                || (c & 0xfffe) == 0xe286
                || (c & 0xfff8) == 0xe288
                || c == 0xe29f
                || (c & 0xfffc) == 0xe2a4
                || (c & 0xfff8) == 0xe2a8
        }

        // exhaustive check both postive and negative between Rust and original d versions
        for c in 0..=u16::MAX {
            let [c1, c2] = c.to_be_bytes();
            assert_eq!(
                is_math_operator(c1, c2),
                d_version(c),
                "mismatch at {c:#06x}"
            );
        }
    }

    #[test]
    fn check_weird_alnums() {
        assert!(is_identifier_continue(b'$'), "mismatch with $");
        assert!(
            is_identifier_continue(b'\''),
            "mismatch with single quote \'"
        );
        assert!(
            !is_identifier_continue(b'"'),
            "mismatch with double quote \""
        );
        assert!(is_identifier_continue(b'M'), "mismatch with M");
        assert!(is_identifier_continue(b'2'), "mismatch with 2");
        assert!(is_identifier_continue(200), "mismatch with unicode");
        assert!(!is_identifier_continue(b'_'), "mismatch with underscore");
    }

    // AI generated test
    #[test]
    fn valid_symbols() {
        assert!(is_valid_symbol(b""));
        assert!(is_valid_symbol(b"x"));
        assert!(is_valid_symbol(b"x'"));
        assert!(is_valid_symbol(b"x$"));
        assert!(is_valid_symbol(b"M2"));
        assert!(is_valid_symbol("αβ".as_bytes()));
        assert!(is_valid_symbol("→".as_bytes()));
        assert!(is_valid_symbol("×".as_bytes()));
    }

    // AI generated test
    #[test]
    fn invalid_symbols() {
        assert!(!is_valid_symbol(b"1x"));
        assert!(!is_valid_symbol(b"_x"));
        assert!(!is_valid_symbol(b"$x")); // $ and ' may follow a letter, not start a symbol
        assert!(!is_valid_symbol(b"'x"));
        assert!(!is_valid_symbol(b"x y"));
        assert!(!is_valid_symbol("→x".as_bytes()));
        assert!(!is_valid_symbol("x→y".as_bytes()));
    }
}
