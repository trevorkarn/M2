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
#[must_use]
pub fn utf8_char_len(c: u8) -> usize {
    // Same fallback as utf8charlength in d/strings.d.
    match c {
        0x00..=0x7f => 1,
        0xc0..=0xdf => 2,
        0xe0..=0xef => 3,
        _ => 4,
    }
}

/// Whether `b` is a UTF-8 continuation byte (`10xxxxxx`), i.e. any byte of a
/// multi-byte character other than its first.
#[must_use]
pub fn is_continuation_byte(b: u8) -> bool {
    b & 0xC0 == 0x80
}

/// Splits `s` into UTF-8 characters, as slices borrowed from `s`.
///
/// Every byte that is not a continuation byte (`10xxxxxx`) starts a new
/// character. Invalid input never hides valid characters: a stray continuation
/// byte joins the preceding character (or stands alone at the very start), and
/// a truncated character stands alone.
pub fn utf8_characters(s: &[u8]) -> impl Iterator<Item = &[u8]> {
    // This differs from utf8characters in d/strings.d, which trusted each start
    // byte's announced length and could swallow the valid characters after an
    // invalid byte.
    s.chunk_by(|_, &next| is_continuation_byte(next))
}

/// Number of characters in `s`, as split by [`utf8_characters`].
///
/// This counts characters, not bytes: `"é"` has width 1 but length 2.
#[must_use]
pub fn char_count(s: &[u8]) -> usize {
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
#[must_use]
pub fn char_slice(s: &[u8], start: usize, width: usize) -> &[u8] {
    let mut chars = utf8_characters(s);
    // get the index in s of the start
    let begin: usize = chars.by_ref().take(start).map(<[u8]>::len).sum();
    // get the index in s of the end
    let end: usize = begin + chars.take(width).map(<[u8]>::len).sum::<usize>();
    &s[begin..end]
}

/// M2's string hash: `h = 31·h + byte` with wrapping arithmetic, masked to 31 bits.
#[must_use]
pub fn hash(s: &[u8]) -> HashCode {
    // Bytes are treated as unsigned (0–255). D's version used C `char`, so its
    // result for non-ASCII bytes depended on the platform; this one doesn't.
    //
    // Known weaknesses, kept on purpose: this is Java's String.hashCode, so
    // collisions are easy to construct ("Aa" and "BB" both hash to 2112), and
    // the net hash, built from row hashes, inherits them. Multiplying and adding
    // mod 2^64 only carries information upward, so the low bits of the result
    // depend only on the low bits of the input, and M2's hash tables pick a
    // bucket from exactly those low bits (`h & (size - 1)` in d/hashtables.dd).
    //
    // Do not "improve" the formula: hash values are user-visible, are asserted
    // by M2's own tests (m2/basictests/hashcodes.m2 expects
    // hash "asdf" == 3003444), and determine hash-table iteration order, which
    // shows up in printed output. If bucket distribution matters, fix it when
    // porting the hash tables instead, by passing the hash through a 64-bit
    // finalizer (e.g. SplitMix64's) before taking the bucket index. Never use
    // std's DefaultHasher for user-visible hashes: it is randomly seeded per
    // process.
    let mut h: HashCode = 0;
    for &c in s {
        h = h.wrapping_mul(31).wrapping_add(HashCode::from(c));
    }
    h & 0x7fff_ffff
}

/// Compares two strings in M2's natural sort order.
///
/// This is dictionary order, except that numbers compare by value:
/// "x9" < "x10", even though plain byte order would give the opposite.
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
#[must_use]
pub fn natural_cmp(s: &[u8], t: &[u8]) -> Ordering {
    // This intentionally uses the ASCII classes (is_ascii_alphanumeric,
    // is_ascii_digit), not char_class::is_identifier_continue. char_class
    // describes which bytes may appear in an M2 identifier, where ' and $ and
    // bytes >= 128 count as alphanumeric; M2's sort order treats all of those as
    // symbols, so that "a'" < "ab" and "é" < "a". The
    // natural_cmp_*_before_letter tests check this.
    let mut tie = Ordering::Equal;
    // walk through both strings position by position
    for (i, (&a, &b)) in s.iter().zip(t).enumerate() {
        // if both are digits, compare by length
        if a.is_ascii_digit() && b.is_ascii_digit() {
            let run_len = |x: &[u8]| x[i..].iter().take_while(|c| c.is_ascii_digit()).count();

            let o = run_len(s).cmp(&run_len(t));

            if o.is_ne() {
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
            (true, true) => {
                // this is the lexicographic check
                let o = a.to_ascii_uppercase().cmp(&b.to_ascii_uppercase());
                if o.is_ne() {
                    return o;
                }
                if tie.is_eq() && a != b {
                    // in this case, the letters are the same,
                    // but perhaps different cases. Remember only
                    // the first case difference
                    tie = a.cmp(&b);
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
        assert_eq!(utf8_char_len(b'a'), 1);
        assert_eq!(utf8_char_len(0xc3), 2); // first byte of ×
        assert_eq!(utf8_char_len(0xe2), 3); // first byte of →
        assert_eq!(utf8_char_len(0xf0), 4); // first byte of emoji
    }

    // AI generated test
    #[test]
    fn lengths_match_std() {
        for s in ["a", "é", "×", "→", "αβ", "🦀"] {
            let first = s.as_bytes()[0];
            let expected = s.chars().next().unwrap().len_utf8();
            assert_eq!(utf8_char_len(first), expected, "for {s:?}");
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
    fn char_counts() {
        assert_eq!(char_count(b""), 0);
        assert_eq!(char_count(b"abc"), 3);
        assert_eq!(char_count("a→b".as_bytes()), 3);
        assert_eq!(char_count("🦀".as_bytes()), 1);
        // invalid input: agrees with utf8_characters
        assert_eq!(char_count(b"a\xe2"), 2);
        assert_eq!(char_count(b"\x80abc"), 4);
    }

    // AI generated test
    #[test]
    fn char_slices() {
        let s = "a→bc".as_bytes();
        assert_eq!(char_slice(s, 1, 2), "→b".as_bytes());
        assert_eq!(char_slice(s, 0, 4), s);
        assert_eq!(char_slice(s, 0, 0), b"");
        // width runs past the end: stops at the end
        assert_eq!(char_slice(s, 2, 10), b"bc");
        // start past the end: empty, no panic
        assert_eq!(char_slice(s, 10, 2), b"");
        assert_eq!(char_slice(b"", 0, 5), b"");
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
        w.sort_by(|a, b| natural_cmp(a.as_bytes(), b.as_bytes()));

        assert_eq!(w, expected_order);
    }

    #[test]
    fn capital_sort() {
        // This is the order from Macaulay2, version 1.26.05
        let expected_order = vec!["Apple", "apple"];
        let mut w = expected_order.clone();
        w.reverse(); // now the wrong order
        w.sort_by(|a, b| natural_cmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    #[test]
    fn doctest_sort() {
        // This comes directly from M2 documentation
        let mut w = vec!["a11", "a1", "a2", "A11", "A1", "A2", "B2"];
        w.sort_by(|a, b| natural_cmp(a.as_bytes(), b.as_bytes()));
        let expected_order = vec!["A1", "a1", "A2", "a2", "A11", "a11", "B2"];
        assert_eq!(w, expected_order);
    }

    #[test]
    fn samelen_digit_sort() {
        let expected_order = vec!["x100", "x101"];
        let mut w = vec!["x101", "x100"];
        w.sort_by(|a, b| natural_cmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    #[test]
    fn difflen_digit_sort() {
        let expected_order = vec!["23", "1000"];
        let mut w = expected_order.clone();
        w.reverse();
        w.sort_by(|a, b| natural_cmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    #[test]
    fn basic_numbers_sort() {
        let expected_order = vec!["10", "11", "12", "23", "55", "1000"];
        let mut w = expected_order.clone();
        w.reverse();
        w.sort_by(|a, b| natural_cmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    #[test]
    fn x_strings() {
        let expected_order = vec!["x", "x1a", "x2", "X9", "x9", "x02", "x10", "xa"];
        let mut w = vec!["X9", "x1a", "x2", "x9", "x02", "x10", "xa", "x"];
        w.sort_by(|a, b| natural_cmp(a.as_bytes(), b.as_bytes()));
        assert_eq!(w, expected_order);
    }

    // AI generated test helper
    // checks that s sorts before t, in both argument orders
    fn assert_before(s: &str, t: &str) {
        assert_eq!(
            natural_cmp(s.as_bytes(), t.as_bytes()),
            Ordering::Less,
            "{s:?} vs {t:?}"
        );
        assert_eq!(
            natural_cmp(t.as_bytes(), s.as_bytes()),
            Ordering::Greater,
            "{t:?} vs {s:?}"
        );
    }

    // AI generated test
    #[test]
    fn natural_cmp_first_case_difference_decides() {
        // M2: sort {"aB", "Ab"} gives {Ab, aB}; the later b/B difference must not win
        assert_before("Ab", "aB");
    }

    // AI generated test
    #[test]
    fn natural_cmp_symbol_before_letter() {
        // M2: sort {"a", "_"} gives {_, a}, although '_' (95) > 'A' (65)
        assert_before("_", "a");
    }

    // AI generated test
    #[test]
    fn natural_cmp_non_ascii_before_letter() {
        // M2: sort {"a", "é"} gives {é, a}; bytes >= 128 are not alphanumeric here
        assert_before("é", "a");
    }

    // AI generated test
    #[test]
    fn natural_cmp_apostrophe_before_letter() {
        // M2: sort {"ab", "a'"} gives {a', ab}; ' is not alphanumeric here
        assert_before("a'", "ab");
    }
}
