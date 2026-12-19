// this replaces d/strings.d (only utf8_char_length so far)

//! Byte-string utilities. M2 strings are arbitrary bytes, not guaranteed UTF-8.

/// Length in bytes of the UTF-8 character whose first byte is `c`.
///
/// Assumes `c` is a start byte: continuation bytes (`10xxxxxx`) and invalid
/// bytes are not detected and return 4, matching `utf8charlength` in D.
pub fn utf8_char_length(c: u8) -> usize {
    match c {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // AI generated test
    #[test]
    fn char_lengths() {
        assert_eq!(utf8_char_length(b'a'), 1);
        assert_eq!(utf8_char_length(0xc3), 2); // first byte of ×
        assert_eq!(utf8_char_length(0xe2), 3); // first byte of →
        assert_eq!(utf8_char_length(0xf0), 4); // first byte of emoji
    }

    // AI generated test
    #[test]
    fn lengths_match_std() {
        for s in ["a", "é", "×", "→", "αβ", "🦀"] {
            let first = s.as_bytes()[0];
            let expected = s.chars().next().unwrap().len_utf8();
            assert_eq!(utf8_char_length(first), expected, "for {s:?}");
        }
    }
}
