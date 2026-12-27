// this replaces d/strings.d
//
// d/varstrin.d has no Rust counterpart: varstring is Vec<u8>
//   (<< is push / extend_from_slice, blankfill is resize, takestring is mem::take).
//   hash(varstring) is still to do, with varnets.d / NetFile.
// d/strings1.d has no Rust counterpart: tostring(int) is to_string().into_bytes().

//! Byte-string utilities. M2 strings are arbitrary bytes, not guaranteed UTF-8.

use crate::arithmetic::HashCode;
use std::cmp::Ordering;

/// Length in bytes of the UTF-8 character whose first byte is `c`.
///
/// Assumes `c` is a start byte: continuation bytes (`10xxxxxx`) and invalid
/// bytes are not detected and return 4.
pub fn utf8_char_length(c: u8) -> usize {
    // Same fallback as utf8charlength in d/strings.d.
    match c {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

/// Split up a string into UTF8 characters
pub fn utf8_characters(s: &[u8]) -> impl Iterator<Item = &[u8]> {
    // This is a slight modification from the behavior of
    // the d function utf8characters.
    // This modification is more robust to invalid input
    // since it checks every byte.

    // A stray continuation byte joins the preceding characters
    // so that nothing ever gets swallowed.
    s.chunk_by(|_, &next| next & 0xC0 == 0x80)
}

/// This gets the number of actual UTF8 characters from
/// the string, which may contain more bytes than characters
/// It works by counting the number of chunks, which are split up
/// according to UTF8 bytes
pub fn utf8_width(s: &[u8]) -> usize {
    // TODO: this counts characters, not terminal columns. Some characters are
    // 2 columns wide (CJK, many emoji) and some are 0 wide (combining accents),
    // so nets containing them will be misaligned. Consider the `unicode-width`
    // crate (UnicodeWidthStr::width) for true display width. Invalid bytes would
    // still need handling, since that crate works on &str, not &[u8].
    utf8_characters(s).count()
}

/// Return the substring of `s` of length `width` starting at `start`.
/// width is the number of characters, not the number of bytes. It also
/// stops early if s is too short. If start + width is past the end of s
/// then the result goes until the end of s.
pub fn utf8_substr(s: &[u8], start: usize, width: usize) -> &[u8] {
    let mut chars = utf8_characters(s);
    // get the index in s of the start
    let begin: usize = chars.by_ref().take(start).map(|c| c.len()).sum();
    // get the index in s of the end
    let end: usize = begin + chars.take(width).map(|c| c.len()).sum::<usize>();
    &s[begin..end]
}

/// M2's string hash: `h = 31·h + byte` with wrapping arithmetic, masked to 31 bits.
pub fn hash(s: &[u8]) -> HashCode {
    // Bytes are treated as unsigned (0–255). D's version used C `char`, so its
    // result for non-ASCII bytes depended on the platform; this one doesn't.
    let mut h: HashCode = 0;
    for &c in s {
        h = h.wrapping_mul(31).wrapping_add(HashCode::from(c));
    }
    h & 0x7fff_ffff
}

/// This function is responsible for sorting M2 strings.
/// It follows normal dictionary alphabetical order, except
/// when looking at digits. It will sort (e.g.) "x9" < "x10",
/// even though dictionary ordering would do the opposite.
///
/// Comparison of strings is implemented so that symbols come
/// before alphanumeric characters, upper and lower case
/// characters are sorted together, and strings of digits are
/// sorted by size of the implied number.
///
/// Two details are easy to miss. Strings that differ only in case sort
/// uppercase first, decided by the first position where the case differs
/// ("Ab" < "aB"). And a run of digits is compared by its length before its
/// value, so leading zeros make a number "longer": "x9" < "x02" < "x10".
pub fn strnumcmp(s: &[u8], t: &[u8]) -> Ordering {
    // This intentionally uses the ASCII classes (is_ascii_alphanumeric,
    // is_ascii_digit), not ctype::is_alnum. ctype describes which bytes may
    // appear in an M2 identifier, where ' and $ and bytes >= 128 count as
    // alphanumeric; M2's sort order treats all of those as symbols, so that
    // "a'" < "ab" and "é" < "a". The strnumcmp_*_before_letter tests check this.
    let mut tie = Ordering::Equal;
    // walk through both strings position by position
    for (i, (&a, &b)) in s.iter().zip(t).enumerate() {
        // if both are digits, compare by length
        if a.is_ascii_digit() && b.is_ascii_digit() {
            let s_digit = s[i..].iter().take_while(|b| b.is_ascii_digit());
            let s_digit_len = s_digit.count();

            let t_digit = t[i..].iter().take_while(|b| b.is_ascii_digit());
            let t_digit_len = t_digit.count();

            let o = s_digit_len.cmp(&t_digit_len);

            if o != Ordering::Equal {
                return o;
            }
        }

        match (a.is_ascii_alphanumeric(), b.is_ascii_alphanumeric()) {
            (true, false) => return Ordering::Greater,
            (false, true) => return Ordering::Less,
            (false, false) => {
                if a != b {
                    return a.cmp(&b);
                }
            }
            (true, true) =>
            // this is the lexicographic check
            {
                let o = a.to_ascii_uppercase().cmp(&b.to_ascii_uppercase());
                if o != Ordering::Equal {
                    return o;
                } else if tie == Ordering::Equal {
                    // in this case, the letters are the same,
                    // but perhaps different cases. Remember only
                    // The first case difference
                    if a != b {
                        tie = a.cmp(&b)
                    }
                }
            }
        }
    }
    s.len().cmp(&t.len()).then(tie)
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

    // AI generated test
    #[test]
    fn characters_valid_utf8() {
        let got: Vec<&[u8]> = utf8_characters("a→b".as_bytes()).collect();
        assert_eq!(got, vec![&b"a"[..], "→".as_bytes(), b"b"]);

        let got: Vec<&[u8]> = utf8_characters("αβ🦀".as_bytes()).collect();
        assert_eq!(got, vec!["α".as_bytes(), "β".as_bytes(), "🦀".as_bytes()]);

        assert_eq!(utf8_characters(b"").count(), 0);
    }

    // AI generated test
    #[test]
    fn characters_invalid_utf8() {
        // stray continuation byte joins the preceding character
        let got: Vec<&[u8]> = utf8_characters(b"a\x80").collect();
        assert_eq!(got, vec![&b"a\x80"[..]]);

        // stray continuation byte at the start forms its own chunk
        let got: Vec<&[u8]> = utf8_characters(b"\x80abc").collect();
        assert_eq!(got, vec![&b"\x80"[..], b"a", b"b", b"c"]);

        // truncated character does not swallow the following 'a' (D's version would)
        let got: Vec<&[u8]> = utf8_characters(b"\xe2a").collect();
        assert_eq!(got, vec![&b"\xe2"[..], b"a"]);
    }

    // AI generated test
    #[test]
    fn width() {
        assert_eq!(utf8_width(b""), 0);
        assert_eq!(utf8_width(b"abc"), 3);
        assert_eq!(utf8_width("a→b".as_bytes()), 3);
        assert_eq!(utf8_width("🦀".as_bytes()), 1);
        // invalid input: agrees with utf8_characters
        assert_eq!(utf8_width(b"a\xe2"), 2);
        assert_eq!(utf8_width(b"\x80abc"), 4);
    }

    // AI generated test
    #[test]
    fn substr() {
        let s = "a→bc".as_bytes();
        assert_eq!(utf8_substr(s, 1, 2), "→b".as_bytes());
        assert_eq!(utf8_substr(s, 0, 4), s);
        assert_eq!(utf8_substr(s, 0, 0), b"");
        // width runs past the end: stops at the end
        assert_eq!(utf8_substr(s, 2, 10), b"bc");
        // start past the end: empty, no panic
        assert_eq!(utf8_substr(s, 10, 2), b"");
        assert_eq!(utf8_substr(b"", 0, 5), b"");
    }

    // AI generated test
    #[test]
    fn hash_values() {
        assert_eq!(hash(b""), 0);
        // 31^2 * 97 + 31 * 98 + 99
        assert_eq!(hash(b"abc"), 96354);
        // bytes are unsigned: a lone 0xC3 hashes to 195, not a negative value
        assert_eq!(hash(&[0xC3]), 0xC3);
    }

    // AI generated test
    #[test]
    fn hash_long_string_wraps() {
        // overflows u64 many times over; must not panic in debug builds
        let h = hash(&[b'x'; 100]);
        assert!(h <= 0x7fff_ffff, "result must be masked to 31 bits");
    }

    #[test]
    fn digit_sort() {
        let expected_order = vec![
            "7", "007", "a#", "a1b2", "a1b10", "ab", "apple", "Banana", "x", "x1a", "x2", "X9",
            "x9", "x02", "x10", "xa",
        ];
        let mut w = expected_order.clone();
        w.reverse(); // now the wrong order
        w.sort_by(|a, b| strnumcmp(a.as_bytes(), b.as_bytes()));

        assert_eq!(w, expected_order);
    }

    #[test]
    fn capital_sort() {
        // This is the order from Macaulay2, version 1.26.05
        let expected_order = vec!["Apple", "apple"];
        let mut w = expected_order.clone();
        w.reverse(); // now the wrong order
        w.sort_by(|a, b| strnumcmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    #[test]
    fn doctest_sort() {
        // This comes directly from M2 documentation
        let mut w = vec!["a11", "a1", "a2", "A11", "A1", "A2", "B2"];
        w.sort_by(|a, b| strnumcmp(a.as_bytes(), b.as_bytes()));
        let expected_order = vec!["A1", "a1", "A2", "a2", "A11", "a11", "B2"];
        assert_eq!(w, expected_order);
    }

    #[test]
    fn samelen_digit_sort() {
        let expected_order = vec!["x100", "x101"];
        let mut w = vec!["x101", "x100"];
        w.sort_by(|a, b| strnumcmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    #[test]
    fn difflen_digit_sort() {
        let expected_order = vec!["23", "1000"];
        let mut w = expected_order.clone();
        w.reverse();
        w.sort_by(|a, b| strnumcmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    #[test]
    fn basic_numbers_sort() {
        let expected_order = vec!["10", "11", "12", "23", "55", "1000"];
        let mut w = expected_order.clone();
        w.reverse();
        w.sort_by(|a, b| strnumcmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    #[test]
    fn x_strings() {
        let expected_order = vec!["x", "x1a", "x2", "X9", "x9", "x02", "x10", "xa"];
        let mut w = vec!["X9", "x1a", "x2", "x9", "x02", "x10", "xa", "x"];
        w.sort_by(|a, b| strnumcmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    // AI generated test helper
    // checks that s sorts before t, in both argument orders
    fn assert_before(s: &str, t: &str) {
        assert_eq!(
            strnumcmp(s.as_bytes(), t.as_bytes()),
            Ordering::Less,
            "{s:?} vs {t:?}"
        );
        assert_eq!(
            strnumcmp(t.as_bytes(), s.as_bytes()),
            Ordering::Greater,
            "{t:?} vs {s:?}"
        );
    }

    // AI generated test
    #[test]
    fn strnumcmp_first_case_difference_decides() {
        // M2: sort {"aB", "Ab"} gives {Ab, aB}; the later b/B difference must not win
        assert_before("Ab", "aB");
    }

    // AI generated test
    #[test]
    fn strnumcmp_symbol_before_letter() {
        // M2: sort {"a", "_"} gives {_, a}, although '_' (95) > 'A' (65)
        assert_before("_", "a");
    }

    // AI generated test
    #[test]
    fn strnumcmp_non_ascii_before_letter() {
        // M2: sort {"a", "é"} gives {é, a}; bytes >= 128 are not alphanumeric here
        assert_before("é", "a");
    }

    // AI generated test
    #[test]
    fn strnumcmp_apostrophe_before_letter() {
        // M2: sort {"ab", "a'"} gives {a', ab}; ' is not alphanumeric here
        assert_before("a'", "ab");
    }
}
