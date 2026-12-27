// this replaces d/nets.d

//! Nets: two-dimensional blocks of text with a baseline, used to print
//! expressions such as fractions, matrices, and subscripts.

use crate::arithmetic::HashCode;
use crate::strings::{hash as string_hash, strnumcmp, utf8_characters, utf8_width};
use std::cmp::Ordering;

/// A rectangular block of text rows, aligned to other nets by its baseline.
///
/// Rows are byte strings (not necessarily valid UTF-8). A row may be shorter
/// than the net's width; it is treated as padded with spaces on the right.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Net {
    height: i32,
    width: usize,
    body: Vec<Vec<u8>>,
}

impl Net {
    /// Turns a byte string into a net, one row per line, with the baseline on
    /// the first row. Tabs are expanded to the next multiple of 8 columns.
    ///
    /// Lines end at `\n` or `\r\n`. A `\r` that is not followed by `\n` is kept.
    #[must_use]
    pub fn from_bytes(s: &[u8]) -> Net {
        let mut lines: Vec<&[u8]> = s.split(|&b| b == b'\n').collect();

        // Only rows followed by \n can end in \r\n, so strip \r from every row
        // but the last. `split` always yields at least one piece, so `len() - 1`
        // cannot underflow.
        let last = lines.len() - 1;
        for line in &mut lines[..last] {
            *line = line.strip_suffix(b"\r").unwrap_or(line);
        }

        let body: Vec<Vec<u8>> = lines.into_iter().map(untabify).collect();

        let width = body.iter().map(|row| utf8_width(row)).max().unwrap_or(0);

        Net {
            height: 1,
            width,
            body,
        }
    }

    /// Number of rows above the baseline; the row at index `height - 1` sits
    /// on the baseline. Can be zero or negative when the net has been lowered,
    /// in which case the baseline lies above the first row.
    #[must_use]
    pub fn height(&self) -> i32 {
        self.height
    }

    /// Width of the net in characters (not bytes).
    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }

    /// The rows of the net, from top to bottom.
    #[must_use]
    pub fn body(&self) -> &[Vec<u8>] {
        &self.body
    }

    /// Number of rows at or below the baseline.
    ///
    /// # Panics
    ///
    /// Panics if the net has more than `i32::MAX` rows.
    #[must_use]
    pub fn depth(&self) -> i32 {
        i32::try_from(self.body.len()).expect("net has too many rows") - self.height
    }

    /// M2's hash code for the net, computed from its height, width, and rows.
    ///
    /// Nets that are `==` always have the same hash code.
    #[must_use]
    pub fn hash(&self) -> HashCode {
        // Built on strings::hash; see the comment there for its known
        // weaknesses. The values must match M2's (they are user-visible), so
        // the formula follows hash(n:Net) in d/nets.d exactly.
        let mut h = i64::from(self.height).cast_unsigned();
        let w = self.width as HashCode;

        h = h.wrapping_mul(3457).wrapping_add(w.wrapping_mul(7753));

        for s in &self.body {
            h = h.wrapping_mul(77).wrapping_add(string_hash(s));
        }
        h
    }

    /// Shifts the net up by `i` rows relative to the baseline.
    /// Negative values of `i` shift it down.
    #[must_use]
    pub fn raise(self, i: i32) -> Net {
        Net {
            height: self.height + i,
            ..self
        }
    }

    /// Shifts the net down by `i` rows relative to the baseline.
    /// Negative values of `i` shift it up.
    #[must_use]
    pub fn lower(self, i: i32) -> Net {
        self.raise(-i)
    }

    /// The rows joined with `\n`, without a trailing newline.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        self.body.join(&b'\n')
    }

    /// Stacks the nets top to bottom. The result keeps the first net's baseline
    /// (the other nets' heights are ignored) and is as wide as the widest net.
    /// An empty list gives an empty net.
    #[must_use]
    pub fn vertical_join(nets: &[Net]) -> Net {
        let Some(first) = nets.first() else {
            return Net::default();
        };
        Net {
            height: first.height,
            width: nets.iter().map(|n| n.width).max().unwrap_or(0),
            body: nets.iter().flat_map(|n| n.body.iter().cloned()).collect(),
        }
    }

    /// Places the nets side by side, left to right, with their baselines lined
    /// up. The result is as wide as the sum of the widths, and reaches as high
    /// and as low as the tallest and deepest net. An empty list gives an empty net.
    #[must_use]
    pub fn horizontal_join(nets: &[Net]) -> Net {
        if nets.is_empty() {
            return Net::default();
        }

        let mut body = Vec::new();

        let height = nets.iter().map(|n| n.height).max().unwrap_or(0);
        let depth = nets.iter().map(Net::depth).max().unwrap_or(0);
        let rows = height + depth;

        for r in 0..rows {
            let mut row = Vec::new();
            let mut end = 0;
            for n in nets {
                let k = r - height + n.height;
                match usize::try_from(k).ok().and_then(|k| n.body.get(k)) {
                    Some(line) => {
                        row.extend_from_slice(line);
                        if !line.is_empty() {
                            end = row.len();
                        }
                        let pad = n.width - utf8_width(line);
                        row.resize(row.len() + pad, b' ');
                    }
                    None => {
                        row.resize(row.len() + n.width, b' ');
                    }
                }
            }
            row.truncate(end);
            body.push(row);
        }

        Net {
            height,
            width: nets.iter().map(|n| n.width).sum(),
            body,
        }
    }
}

/// Compares the rows of `a` and `b` pairwise with `strnumcmp` and returns the
/// first difference, or `Equal` if one net's rows are a prefix of the other's.
fn rows_cmp(a: &Net, b: &Net) -> Ordering {
    for (s, t) in a.body.iter().zip(&b.body) {
        let o = strnumcmp(s, t);
        if o.is_ne() {
            return o;
        }
    }
    Ordering::Equal
}

/// Compares two nets: by height first (taller is greater), then row by row
/// in the order of [`strnumcmp`], then by number
/// of rows (fewer is less). The width is ignored, so nets that differ only in
/// width compare as equal even though they are not `==`.
#[must_use]
pub fn net_cmp(a: &Net, b: &Net) -> Ordering {
    a.height
        .cmp(&b.height)
        .then_with(|| rows_cmp(a, b))
        .then_with(|| a.body.len().cmp(&b.body.len()))
}

fn untabify(s: &[u8]) -> Vec<u8> {
    // a net is a grid where every character takes one
    // column. This function manually replaces tabs with spaces
    let mut out = Vec::new();
    let mut col = 0;

    for c in utf8_characters(s) {
        let step = if c == b"\t" {
            let d = 8 - col % 8;
            out.resize(out.len() + d, b' ');
            d
        } else {
            out.extend_from_slice(c);
            1
        };
        col += step;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untabify_check() {
        assert_eq!(utf8_width(&untabify(b"M\t2")), 9);
        // the old D version of the next test would give 8.
        assert_eq!(utf8_width(&untabify("é\t2".as_bytes())), 9);
        assert_eq!(untabify(b"\t").len(), 8);
        assert_eq!(untabify(b"Macaulay\t2").len(), 17);
        assert_eq!(untabify(b"").len(), 0);
    }

    #[test]
    fn from_bytes_check() {
        let my_net = Net::from_bytes(b"M2");
        assert_eq!(my_net.height(), 1);
        assert_eq!(my_net.width(), 2);
        assert_eq!(my_net.body(), &[b"M2".to_vec()]);
    }

    // AI generated test
    #[test]
    fn from_bytes_splits_rows() {
        let n = Net::from_bytes(b"M\n2");
        assert_eq!(n.height(), 1);
        assert_eq!(n.width(), 1);
        assert_eq!(n.body(), &[b"M".to_vec(), b"2".to_vec()]);
    }

    // AI generated test
    #[test]
    fn from_bytes_empty_is_one_empty_row() {
        let n = Net::from_bytes(b"");
        assert_eq!(n.height(), 1);
        assert_eq!(n.width(), 0);
        assert_eq!(n.body(), &[b"".to_vec()]);
    }

    // AI generated test
    #[test]
    fn from_bytes_trailing_newline_adds_empty_row() {
        let n = Net::from_bytes(b"M2\n");
        assert_eq!(n.height(), 1);
        assert_eq!(n.width(), 2);
        assert_eq!(n.body(), &[b"M2".to_vec(), b"".to_vec()]);
    }

    // AI generated test
    #[test]
    fn from_bytes_strips_windows_line_endings() {
        let n = Net::from_bytes(b"M\r\n2");
        assert_eq!(n.height(), 1);
        assert_eq!(n.width(), 1);
        assert_eq!(n.body(), &[b"M".to_vec(), b"2".to_vec()]);
    }

    // AI generated test
    #[test]
    fn from_bytes_expands_tabs() {
        let n = Net::from_bytes(b"M\t2");
        assert_eq!(n.height(), 1);
        assert_eq!(n.width(), 9);
        assert_eq!(n.body(), &[b"M       2".to_vec()]);
    }

    // AI generated test
    #[test]
    fn from_bytes_keeps_lone_trailing_cr() {
        // matches M2: only \r\n is a line ending, so a final \r is data
        let n = Net::from_bytes(b"M\r");
        assert_eq!(n.width(), 2);
        assert_eq!(n.body(), &[b"M\r".to_vec()]);
    }

    // AI generated test
    #[test]
    fn from_bytes_strips_cr_before_final_newline() {
        let n = Net::from_bytes(b"M\r\n");
        assert_eq!(n.width(), 1);
        assert_eq!(n.body(), &[b"M".to_vec(), b"".to_vec()]);
    }

    // AI generated test
    #[test]
    fn to_bytes_joins_rows_without_trailing_newline() {
        assert_eq!(Net::from_bytes(b"M\n2").to_bytes(), b"M\n2");
        // the net with no rows
        assert_eq!(Net::default().to_bytes(), b"");
        // one empty row
        assert_eq!(Net::from_bytes(b"").to_bytes(), b"");
        // the trailing empty row brings the final newline back
        assert_eq!(Net::from_bytes(b"M2\n").to_bytes(), b"M2\n");
    }

    // AI generated test
    #[test]
    fn to_bytes_round_trips() {
        // holds for any input without tabs or \r\n
        let inputs: [&[u8]; 7] = [
            b"",
            b"M2",
            b"M\n2",
            b"M2\n",
            b"\n\n",
            b"M\r",
            "é\nx".as_bytes(),
        ];
        for s in inputs {
            assert_eq!(Net::from_bytes(s).to_bytes(), s, "for {s:?}");
        }
    }

    // AI generated test
    #[test]
    fn depth_of_unraised_nets() {
        // values from M2: (height, depth) of net "a" and net "a\nb\nc"
        let n = Net::from_bytes(b"a");
        assert_eq!((n.height(), n.depth()), (1, 0));
        let n = Net::from_bytes(b"a\nb\nc");
        assert_eq!((n.height(), n.depth()), (1, 2));
    }

    // AI generated test
    #[test]
    fn raise_shifts_height_and_depth() {
        // values from M2: "a"^-3, "a"^2, and ("a"||"b"||"c")^1
        let n = Net::from_bytes(b"a").raise(-3);
        assert_eq!((n.height(), n.depth()), (-2, 3));
        let n = Net::from_bytes(b"a").raise(2);
        assert_eq!((n.height(), n.depth()), (3, -2));
        let n = Net::from_bytes(b"a\nb\nc").raise(1);
        assert_eq!((n.height(), n.depth()), (2, 1));
    }

    // AI generated test
    #[test]
    fn raise_keeps_width_and_body() {
        let original = Net::from_bytes(b"M\n22");
        let raised = original.clone().raise(5);
        assert_eq!(raised.width(), original.width());
        assert_eq!(raised.body(), original.body());
    }

    // AI generated test
    #[test]
    fn lower_shifts_height_and_depth() {
        // same values as "a"^-3 and "a"^2 in M2
        let n = Net::from_bytes(b"a").lower(3);
        assert_eq!((n.height(), n.depth()), (-2, 3));
        let n = Net::from_bytes(b"a").lower(-2);
        assert_eq!((n.height(), n.depth()), (3, -2));
    }

    // AI generated test
    #[test]
    fn lower_is_raise_by_the_negative() {
        let n = Net::from_bytes(b"M\n2");
        for i in [-5, -1, 0, 1, 5] {
            assert_eq!(n.clone().lower(i), n.clone().raise(-i), "for i = {i}");
        }
    }

    // AI generated test
    #[test]
    fn lower_undoes_raise() {
        let n = Net::from_bytes(b"M\n2");
        assert_eq!(n.clone().raise(4).lower(4), n);
    }

    // AI generated test
    #[test]
    fn raise_by_zero_is_unchanged() {
        assert_eq!(Net::from_bytes(b"M2").raise(0), Net::from_bytes(b"M2"));
    }

    // AI generated test helper
    // (height, depth, width, number of rows), the same values M2 reports
    fn shape(n: &Net) -> (i32, i32, usize, usize) {
        (n.height(), n.depth(), n.width(), n.body().len())
    }

    // AI generated test
    #[test]
    fn vertical_join_stacks_rows_in_order() {
        let n = Net::vertical_join(&[Net::from_bytes(b"M"), Net::from_bytes(b"2")]);
        assert_eq!(n.body(), &[b"M".to_vec(), b"2".to_vec()]);
    }

    // AI generated test
    #[test]
    fn vertical_join_width_is_widest() {
        // M2: "a" || "bc"
        let n = Net::vertical_join(&[Net::from_bytes(b"a"), Net::from_bytes(b"bc")]);
        assert_eq!(shape(&n), (1, 1, 2, 2));
    }

    // AI generated test
    #[test]
    fn vertical_join_keeps_first_height() {
        // M2: ("a"^2) || "b"
        let n = Net::vertical_join(&[Net::from_bytes(b"a").raise(2), Net::from_bytes(b"b")]);
        assert_eq!(shape(&n), (3, -1, 1, 2));
    }

    // AI generated test
    #[test]
    fn vertical_join_ignores_later_heights() {
        // M2: "a" || ("b"^5)
        let n = Net::vertical_join(&[Net::from_bytes(b"a"), Net::from_bytes(b"b").raise(5)]);
        assert_eq!(shape(&n), (1, 1, 1, 2));
    }

    // AI generated test
    #[test]
    fn vertical_join_counts_empty_rows() {
        // M2: "ab" || ""
        let n = Net::vertical_join(&[Net::from_bytes(b"ab"), Net::from_bytes(b"")]);
        assert_eq!(shape(&n), (1, 1, 2, 2));
    }

    // AI generated test
    #[test]
    fn vertical_join_of_nothing_is_empty() {
        // M2: stack()
        let n = Net::vertical_join(&[]);
        assert_eq!(shape(&n), (0, 0, 0, 0));
        assert_eq!(n, Net::default());
    }

    // AI generated test helper
    // the net "b" || "c" || "d" raised by 1, so that "c" is on the baseline
    fn bcd_raised() -> Net {
        Net::vertical_join(&[
            Net::from_bytes(b"b"),
            Net::from_bytes(b"c"),
            Net::from_bytes(b"d"),
        ])
        .raise(1)
    }

    // AI generated test helper
    fn rows(rs: &[&[u8]]) -> Vec<Vec<u8>> {
        rs.iter().map(|r| r.to_vec()).collect()
    }

    // AI generated test
    #[test]
    fn horizontal_join_aligns_baselines() {
        // M2: "a" | ("b"||"c"||"d")^1
        let n = Net::horizontal_join(&[Net::from_bytes(b"a"), bcd_raised()]);
        assert_eq!(shape(&n), (2, 1, 2, 3));
        assert_eq!(n.body(), rows(&[b" b", b"ac", b" d"]));
    }

    // AI generated test
    #[test]
    fn horizontal_join_drops_trailing_padding() {
        // M2: ("b"||"c"||"d")^1 | "a"; rows above and below "a" have no padding
        let n = Net::horizontal_join(&[bcd_raised(), Net::from_bytes(b"a")]);
        assert_eq!(shape(&n), (2, 1, 2, 3));
        assert_eq!(n.body(), rows(&[b"b", b"ca", b"d"]));
    }

    // AI generated test
    #[test]
    fn horizontal_join_first_line_of_text_is_baseline() {
        // M2: "x" | ("a"||"b")
        let n = Net::horizontal_join(&[Net::from_bytes(b"x"), Net::from_bytes(b"a\nb")]);
        assert_eq!(shape(&n), (1, 1, 2, 2));
        assert_eq!(n.body(), rows(&[b"xa", b" b"]));
    }

    // AI generated test
    #[test]
    fn horizontal_join_keeps_padding_before_content() {
        // M2: ("ab"||"c") | "d"^-1; "c" is padded to width 2 because "d" follows it,
        // but "ab" gets no padding because nothing follows it
        let n = Net::horizontal_join(&[Net::from_bytes(b"ab\nc"), Net::from_bytes(b"d").lower(1)]);
        assert_eq!(shape(&n), (1, 1, 3, 2));
        assert_eq!(n.body(), rows(&[b"ab", b"c d"]));
    }

    // AI generated test
    #[test]
    fn horizontal_join_of_one_net_is_unchanged() {
        let n = Net::from_bytes(b"M\n2");
        assert_eq!(Net::horizontal_join(std::slice::from_ref(&n)), n);
    }

    // AI generated test
    #[test]
    fn horizontal_join_of_nothing_is_empty() {
        assert_eq!(Net::horizontal_join(&[]), Net::default());
    }

    // AI generated test
    #[test]
    fn horizontal_join_empty_row_is_not_content() {
        // M2: ("a"||"bc") | (""||"y"); the empty row "" must not keep the
        // padding after "a" alive, so the top row is "a", not "a "
        let left = Net::from_bytes(b"a\nbc");
        let right = Net::from_bytes(b"\ny");
        let n = Net::horizontal_join(&[left, right]);
        assert_eq!(shape(&n), (1, 1, 3, 2));
        assert_eq!(n.body(), rows(&[b"a", b"bcy"]));
    }

    // AI generated test helper
    // checks net_cmp(a, b) == expected, and that swapping the arguments reverses it
    fn assert_cmp(a: &Net, b: &Net, expected: Ordering) {
        assert_eq!(net_cmp(a, b), expected, "net_cmp({a:?}, {b:?})");
        assert_eq!(net_cmp(b, a), expected.reverse(), "net_cmp({b:?}, {a:?})");
    }

    // AI generated test
    #[test]
    fn net_cmp_taller_is_greater() {
        // M2: (net "a") ? (net "a")^1 gives <
        let a = Net::from_bytes(b"a");
        assert_cmp(&a, &a.clone().raise(1), Ordering::Less);
    }

    // AI generated test
    #[test]
    fn net_cmp_height_decides_before_rows() {
        // M2: ("a"^1) ? (net "b") gives >, although "a" < "b"
        let a_raised = Net::from_bytes(b"a").raise(1);
        assert_cmp(&a_raised, &Net::from_bytes(b"b"), Ordering::Greater);
    }

    // AI generated test
    #[test]
    fn net_cmp_compares_rows() {
        // M2: (net "b") ? (net "a") gives >
        assert_cmp(
            &Net::from_bytes(b"b"),
            &Net::from_bytes(b"a"),
            Ordering::Greater,
        );
    }

    // AI generated test
    #[test]
    fn net_cmp_first_differing_row_decides() {
        // M2: ("a"||"b") ? ("a"||"c") gives <
        assert_cmp(
            &Net::from_bytes(b"a\nb"),
            &Net::from_bytes(b"a\nc"),
            Ordering::Less,
        );
    }

    // AI generated test
    #[test]
    fn net_cmp_more_rows_is_greater() {
        // M2: ("a"||"b") ? (net "a") gives >, and ("a"||"b") ? ("a"||"b"||"c") gives <
        let ab = Net::from_bytes(b"a\nb");
        assert_cmp(&ab, &Net::from_bytes(b"a"), Ordering::Greater);
        assert_cmp(&ab, &Net::from_bytes(b"a\nb\nc"), Ordering::Less);
    }

    // AI generated test
    #[test]
    fn net_cmp_uses_strnumcmp_for_rows() {
        // M2: (net "x9") ? (net "x10") gives <; plain byte order would say >
        assert_cmp(
            &Net::from_bytes(b"x9"),
            &Net::from_bytes(b"x10"),
            Ordering::Less,
        );
    }

    // AI generated test
    #[test]
    fn net_cmp_equal_nets() {
        let n = Net::from_bytes(b"M\n2");
        assert_cmp(&n, &n.clone(), Ordering::Equal);
    }

    // AI generated test
    #[test]
    fn net_cmp_ignores_width() {
        // the same rows and height, but different widths: equal for net_cmp,
        // even though == says they differ. This is why Net does not implement Ord.
        let narrow = Net::from_bytes(b"a");
        let wide = Net {
            width: 5,
            ..narrow.clone()
        };
        assert_ne!(narrow, wide);
        assert_cmp(&narrow, &wide, Ordering::Equal);
    }

    // AI generated test
    #[test]
    fn hash_matches_m2_for_one_row_nets() {
        // values from M2 1.26.05: hash net "", hash net "a", hash net "ab"
        assert_eq!(Net::from_bytes(b"").hash(), 266_189); // (1*3457 + 0) * 77
        assert_eq!(Net::from_bytes(b"a").hash(), 863_267); // (3457 + 7753) * 77 + 97
        assert_eq!(Net::from_bytes(b"ab").hash(), 1_463_256);
    }

    // AI generated test
    #[test]
    fn hash_matches_m2_for_several_rows() {
        // M2: hash net "a\nbc"
        assert_eq!(Net::from_bytes(b"a\nbc").hash(), 112_442_233);
    }

    // AI generated test
    #[test]
    fn hash_matches_m2_for_raised_and_lowered_nets() {
        // M2: hash (net "a")^2 and hash (net "a")^-3
        assert_eq!(Net::from_bytes(b"a").raise(2).hash(), 1_395_645);
        assert_eq!(Net::from_bytes(b"a").lower(3).hash(), 64_700); // 839 * 77 + 97
    }

    // AI generated test
    #[test]
    fn hash_wraps_a_negative_start_like_m2() {
        // M2: hash (net "a")^-5 is 2^64 - 467678. The starting value
        // -4*3457 + 7753 = -6075 is negative and wraps around mod 2^64.
        assert_eq!(
            Net::from_bytes(b"a").lower(5).hash(),
            18_446_744_073_709_083_938
        );
    }

    // AI generated test
    #[test]
    fn hash_depends_on_height_width_and_rows() {
        let n = Net::from_bytes(b"M\n2");
        assert_ne!(n.hash(), n.clone().raise(1).hash(), "height");
        let wide = Net {
            width: 5,
            ..n.clone()
        };
        assert_ne!(n.hash(), wide.hash(), "width");
        assert_ne!(n.hash(), Net::from_bytes(b"M\n3").hash(), "rows");
    }

    // AI generated test
    #[test]
    fn hash_inherits_string_collisions() {
        // documents a known weakness (see the comment in strings::hash):
        // "Aa" and "BB" collide as strings, so nets of them collide too
        assert_eq!(Net::from_bytes(b"Aa").hash(), Net::from_bytes(b"BB").hash());
    }
}
