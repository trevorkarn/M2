// this replaces d/nets.d

//! Nets: two-dimensional blocks of text with a baseline, used to print
//! expressions such as fractions, matrices, and subscripts.

use crate::arithmetic::HashCode;
use crate::char_class::is_identifier_continue;
use crate::strings::{char_count, char_slice, hash as string_hash, natural_cmp, utf8_characters};
use std::cmp::Ordering;

/// When wrapping a net, a nicer cut (at a blank column, or between "words")
/// is only used if the strip stays at least `1 / WRAP_MIN_FRACTION` of the
/// wrap width; otherwise the net is cut at the full width.
const WRAP_MIN_FRACTION: usize = 3;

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

/// Where `wrap` ends one strip and starts the next.
#[derive(Debug, PartialEq, Eq)]
struct Cut {
    /// the current strip ends before this column
    strip_end: usize,
    /// the next strip starts at this column
    next_start: usize,
}

/// Finds the blank column closest to `max_end`, searching back no further
/// than `strip_start + min_strip_len - 1`, and cuts there, skipping the
/// blank column itself. `None` if there is no such column.
fn cut_at_blank_column(
    row_chars: &[Vec<&[u8]>],
    strip_start: usize,
    max_end: usize,
    min_strip_len: usize,
) -> Option<Cut> {
    (strip_start + min_strip_len - 1..=max_end)
        .rev()
        .find(|&i| is_blank_column(row_chars, i))
        .map(|i| Cut {
            strip_end: i,
            next_start: i + 1,
        })
}

/// Finds the column closest to `max_end` where the net can be cut without
/// splitting an identifier, a number, an operator, or a decimal (see
/// [`can_split_at`]), searching back no further than `strip_start +
/// min_strip_len`. The cut falls between two columns, so nothing is skipped:
/// the next strip starts where this one ends. `None` if there is no such column.
fn cut_between_words(
    row_chars: &[Vec<&[u8]>],
    strip_start: usize,
    max_end: usize,
    min_strip_len: usize,
) -> Option<Cut> {
    (strip_start + min_strip_len..=max_end)
        .rev()
        .find(|&i| can_split_at(row_chars, i))
        .map(|i| Cut {
            strip_end: i,
            next_start: i,
        })
}

/// Whether column `i` is blank in every row: each row either has a space there
/// or is too short to reach it. `rows` holds each row split into characters.
fn is_blank_column(rows: &[Vec<&[u8]>], i: usize) -> bool {
    rows.iter().all(|row| row.get(i).is_none_or(|&c| c == b" "))
}

/// Whether cutting between two characters, given by their first bytes `c1`
/// and `c2`, would split an identifier, a number, an operator, or a decimal.
fn splits_something(c1: u8, c2: u8) -> bool {
    let is_symbol = |c: u8| !is_identifier_continue(c) && c != b' ';

    (is_identifier_continue(c1) && is_identifier_continue(c2)) || // word | word
    (is_symbol(c1) && is_symbol(c2)) || // symbol | symbol
    (c1.is_ascii_digit() && c2 == b'.') || // digit next to .
    (c2.is_ascii_digit() && c1 == b'.') // . next to digit
}

/// Whether a net may be cut between columns `i - 1` and `i` without splitting
/// an identifier, a number, an operator, or a decimal like `3.14`.
/// `rows` holds each row split into characters.
fn can_split_at(rows: &[Vec<&[u8]>], i: usize) -> bool {
    // Characters are classified by their first byte, so multi-byte math operators
    // like × count as word characters here (bytes >= 128 are identifier
    // characters for is_identifier_continue), as in M2: "a×b" is never split.
    // Treating them as symbols, with char_class::is_math_operator, would be a
    // deliberate change from M2's output.
    if i == 0 {
        return false;
    }

    rows.iter().all(|row| match row.get(i - 1..=i) {
        Some(&[[c1, ..], [c2, ..]]) => !splits_something(*c1, *c2),
        _ => true,
    })
}

impl Net {
    /// Turns a byte string into a net, one row per line, with the baseline on
    /// the first row. Tabs are expanded to the next multiple of 8 columns.
    ///
    /// Lines end at `\n` or `\r\n`. A `\r` that is not followed by `\n` is kept.
    #[must_use]
    pub fn from_bytes(s: &[u8]) -> Self {
        let mut lines: Vec<&[u8]> = s.split(|&b| b == b'\n').collect();

        // Only rows followed by \n can end in \r\n, so strip \r from every row
        // but the last. `split` always yields at least one piece, so `len() - 1`
        // cannot underflow.
        let last = lines.len() - 1;
        for line in &mut lines[..last] {
            *line = line.strip_suffix(b"\r").unwrap_or(line);
        }

        let body: Vec<Vec<u8>> = lines.into_iter().map(untabify).collect();

        let width = body.iter().map(|row| char_count(row)).max().unwrap_or(0);

        Self {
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
    pub fn hash_code(&self) -> HashCode {
        // Built on strings::hash; see the comment there for its known
        // weaknesses. The values must match M2's (they are user-visible), so
        // the formula follows hash(n:Net) in d/nets.d exactly.
        let height = i64::from(self.height).cast_unsigned();
        let width = self.width as HashCode;

        let mut h = height
            .wrapping_mul(3457)
            .wrapping_add(width.wrapping_mul(7753));

        for s in &self.body {
            h = h.wrapping_mul(77).wrapping_add(string_hash(s));
        }
        h
    }

    /// Shifts the net up by `i` rows relative to the baseline.
    /// Negative values of `i` shift it down.
    #[must_use]
    pub fn raise(self, i: i32) -> Self {
        Self {
            height: self.height + i,
            ..self
        }
    }

    /// Shifts the net down by `i` rows relative to the baseline.
    /// Negative values of `i` shift it up.
    #[must_use]
    pub fn lower(self, i: i32) -> Self {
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
    pub fn vertical_join(nets: &[Self]) -> Self {
        let Some(first) = nets.first() else {
            return Self::default();
        };
        Self {
            height: first.height,
            width: nets.iter().map(|n| n.width).max().unwrap_or(0),
            body: nets.iter().flat_map(|n| n.body.iter().cloned()).collect(),
        }
    }

    /// Places the nets side by side, left to right, with their baselines lined
    /// up. The result is as wide as the sum of the widths, and reaches as high
    /// and as low as the tallest and deepest net. An empty list gives an empty net.
    #[must_use]
    pub fn horizontal_join(nets: &[Self]) -> Self {
        if nets.is_empty() {
            return Self::default();
        }

        let mut body = Vec::new();

        let height = nets.iter().map(|n| n.height).max().unwrap_or(0);
        let depth = nets.iter().map(Self::depth).max().unwrap_or(0);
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
                        let pad = n.width - char_count(line);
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

        Self {
            height,
            width: nets.iter().map(|n| n.width).sum(),
            body,
        }
    }

    /// The part of the net in columns `start..start + len`, as a new net with
    /// the same height. Columns are characters, not bytes. If fewer than `len`
    /// columns are left after `start`, the result stops at the right edge; rows
    /// that do not reach `start` become empty rows.
    ///
    /// # Panics
    ///
    /// Panics if `start` is past the net's width.
    fn columns(&self, start: usize, len: usize) -> Self {
        assert!(
            start <= self.width,
            "columns: start {start} is past the net's width {}",
            self.width
        );

        let width = len.min(self.width - start);

        Self {
            height: self.height,
            width,
            body: self
                .body
                .iter()
                .map(|row| char_slice(row, start, width).to_vec())
                .collect(),
        }
    }

    /// Removes empty rows from the top and bottom of the net; empty rows in
    /// between are kept. The width is unchanged, and the height goes down by the
    /// number of rows removed from the top, but never below 1. If every row is
    /// empty, one empty row is kept and the height is unchanged.
    fn trim_vertical(mut self) -> Self {
        let Some(first_nonempty) = self.body.iter().position(|row| !row.is_empty()) else {
            return Self {
                body: vec![Vec::new()],
                ..self
            };
        };

        let last_nonempty = self
            .body
            .iter()
            .rposition(|row| !row.is_empty())
            .expect("position found a non-empty row");

        let removed = i32::try_from(first_nonempty).expect("net has too many rows");
        self.height = (self.height - removed).max(1);

        self.body.truncate(last_nonempty + 1);
        self.body.drain(..first_nonempty);
        self
    }

    /// Splits the net into strips at most `max_width` columns wide and stacks them,
    /// preferring to cut at blank columns, then between words. If `sep` is given,
    /// a line of that byte separates the strips. A net that already fits, or a
    /// `max_width` of 0, is returned unchanged.
    #[must_use]
    pub fn wrap(self, max_width: usize, sep: Option<u8>) -> Self {
        // TODO: M2 limits the separator to one byte; a one-character (multi-byte)
        // separator would need display widths, see char_count.
        if max_width == 0 || self.width <= max_width {
            return self;
        }

        let row_chars: Vec<Vec<&[u8]>> = self
            .body
            .iter()
            .map(|row| utf8_characters(row).collect())
            .collect();

        let min_strip_len = (max_width / WRAP_MIN_FRACTION).max(1);

        let mut strip_ranges = vec![];

        let mut strip_start = 0;

        loop {
            let max_end = strip_start + max_width;

            let cut = if max_end >= self.width {
                Cut {
                    strip_end: self.width,
                    next_start: self.width,
                }
            } else {
                cut_at_blank_column(&row_chars, strip_start, max_end, min_strip_len)
                    .or_else(|| cut_between_words(&row_chars, strip_start, max_end, min_strip_len))
                    .unwrap_or(Cut {
                        strip_end: max_end,
                        next_start: max_end,
                    })
            };

            // Drop blank columns at the end of each strip
            let mut strip_end = cut.strip_end;
            while strip_end > strip_start && is_blank_column(&row_chars, strip_end - 1) {
                strip_end -= 1;
            }
            strip_ranges.push(strip_start..strip_end);

            // Drop blank columns at the beginning of the next strip
            strip_start = cut.next_start;

            while strip_start < self.width && is_blank_column(&row_chars, strip_start) {
                strip_start += 1;
            }
            if strip_start >= self.width {
                break;
            }
        }

        // Now these are the actual strips
        let strips: Vec<Self> = strip_ranges
            .into_iter()
            .map(|range| self.columns(range.start, range.len()).trim_vertical())
            .collect();

        // We vertically join them depending on whether or not we have a separator
        match sep {
            None => Self::vertical_join(&strips),
            Some(c) => {
                let separator = Self::from_bytes(&vec![c; max_width]);
                let mut separated_strips = vec![];

                // TODO: When Iterator::intersperse_with is stable (rust-lang/rust#79524),
                // this loop can use it.
                for strip in strips {
                    separated_strips.push(strip);
                    separated_strips.push(separator.clone());
                }

                // drop the trailing separator
                separated_strips.pop();

                Self::vertical_join(&separated_strips)
            }
        }
    }
}

/// Compares the rows of `a` and `b` pairwise with `natural_cmp` and returns the
/// first difference, or `Equal` if one net's rows are a prefix of the other's.
fn rows_cmp(a: &Net, b: &Net) -> Ordering {
    for (s, t) in a.body.iter().zip(&b.body) {
        let o = natural_cmp(s, t);
        if o.is_ne() {
            return o;
        }
    }
    Ordering::Equal
}

/// Compares two nets: by height first (taller is greater), then row by row
/// in the order of [`natural_cmp`], then by number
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
        assert_eq!(char_count(&untabify(b"M\t2")), 9);
        // the old D version of the next test would give 8.
        assert_eq!(char_count(&untabify("é\t2".as_bytes())), 9);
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
    fn net_cmp_uses_natural_cmp_for_rows() {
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
        assert_eq!(Net::from_bytes(b"").hash_code(), 266_189); // (1*3457 + 0) * 77
        assert_eq!(Net::from_bytes(b"a").hash_code(), 863_267); // (3457 + 7753) * 77 + 97
        assert_eq!(Net::from_bytes(b"ab").hash_code(), 1_463_256);
    }

    // AI generated test
    #[test]
    fn hash_matches_m2_for_several_rows() {
        // M2: hash net "a\nbc"
        assert_eq!(Net::from_bytes(b"a\nbc").hash_code(), 112_442_233);
    }

    // AI generated test
    #[test]
    fn hash_matches_m2_for_raised_and_lowered_nets() {
        // M2: hash (net "a")^2 and hash (net "a")^-3
        assert_eq!(Net::from_bytes(b"a").raise(2).hash_code(), 1_395_645);
        assert_eq!(Net::from_bytes(b"a").lower(3).hash_code(), 64_700); // 839 * 77 + 97
    }

    // AI generated test
    #[test]
    fn hash_wraps_a_negative_start_like_m2() {
        // M2: hash (net "a")^-5 is 2^64 - 467678. The starting value
        // -4*3457 + 7753 = -6075 is negative and wraps around mod 2^64.
        assert_eq!(
            Net::from_bytes(b"a").lower(5).hash_code(),
            18_446_744_073_709_083_938
        );
    }

    // AI generated test
    #[test]
    fn hash_depends_on_height_width_and_rows() {
        let n = Net::from_bytes(b"M\n2");
        assert_ne!(n.hash_code(), n.clone().raise(1).hash_code(), "height");
        let wide = Net {
            width: 5,
            ..n.clone()
        };
        assert_ne!(n.hash_code(), wide.hash_code(), "width");
        assert_ne!(n.hash_code(), Net::from_bytes(b"M\n3").hash_code(), "rows");
    }

    // AI generated test
    #[test]
    fn hash_inherits_string_collisions() {
        // documents a known weakness (see the comment in strings::hash):
        // "Aa" and "BB" collide as strings, so nets of them collide too
        assert_eq!(
            Net::from_bytes(b"Aa").hash_code(),
            Net::from_bytes(b"BB").hash_code()
        );
    }

    // AI generated test helper
    // splits each row into characters, the input that the wrap helpers take
    fn chars<'a>(rows: &[&'a str]) -> Vec<Vec<&'a [u8]>> {
        rows.iter()
            .map(|r| utf8_characters(r.as_bytes()).collect())
            .collect()
    }

    // AI generated test
    #[test]
    fn blank_column_in_one_row() {
        let rows = chars(&["ab cd"]);
        assert!(is_blank_column(&rows, 2));
        assert!(!is_blank_column(&rows, 1));
    }

    // AI generated test
    #[test]
    fn blank_column_must_be_blank_in_every_row() {
        assert!(!is_blank_column(&chars(&["a b", "abc"]), 1));
        assert!(is_blank_column(&chars(&["a b", "c d"]), 1));
    }

    // AI generated test
    #[test]
    fn blank_column_short_rows_count_as_blank() {
        // a row that does not reach column i is padding there
        assert!(is_blank_column(&chars(&["ab d", "a"]), 2));
        assert!(!is_blank_column(&chars(&["abcd", "a"]), 2));
        // past the end of every row
        assert!(is_blank_column(&chars(&["ab", "a"]), 5));
        assert!(is_blank_column(&chars(&[]), 0));
    }

    // AI generated test
    #[test]
    fn blank_column_counts_characters_not_bytes() {
        // é is two bytes but one column, so the space is column 1
        let rows = chars(&["é b"]);
        assert!(!is_blank_column(&rows, 0));
        assert!(is_blank_column(&rows, 1));
    }

    // AI generated test
    #[test]
    fn split_never_at_column_zero() {
        assert!(!can_split_at(&chars(&["a+b"]), 0));
    }

    // AI generated test
    #[test]
    fn split_not_inside_identifiers_or_numbers() {
        assert!(!can_split_at(&chars(&["ab"]), 1));
        assert!(!can_split_at(&chars(&["12"]), 1));
        assert!(!can_split_at(&chars(&["a1"]), 1));
    }

    // AI generated test
    #[test]
    fn split_uses_m2_identifier_characters() {
        // ' and bytes >= 128 are part of identifiers (char_class::is_identifier_continue)
        assert!(!can_split_at(&chars(&["x'"]), 1));
        assert!(!can_split_at(&chars(&["αβ"]), 1));
    }

    // AI generated test
    #[test]
    fn split_treats_math_operators_as_word_characters() {
        // × starts with a byte >= 128, which is_identifier_continue counts as a letter, so
        // "a×b" behaves like one identifier and is never split (as in M2)
        let rows = chars(&["a×b"]);
        assert!(!can_split_at(&rows, 1));
        assert!(!can_split_at(&rows, 2));
        // next to an ASCII symbol it can still be split
        assert!(can_split_at(&chars(&["+×"]), 1));
    }

    // AI generated test
    #[test]
    fn split_not_inside_operators() {
        // two symbols next to each other may form one operator
        assert!(!can_split_at(&chars(&["=>"]), 1));
        assert!(!can_split_at(&chars(&["**"]), 1));
    }

    // AI generated test
    #[test]
    fn split_between_letter_and_symbol() {
        assert!(can_split_at(&chars(&["a+"]), 1));
        assert!(can_split_at(&chars(&["+b"]), 1));
        // a dot next to a letter is fine
        assert!(can_split_at(&chars(&["x.y"]), 1));
    }

    // AI generated test
    #[test]
    fn split_next_to_a_space() {
        assert!(can_split_at(&chars(&["a b"]), 1));
        assert!(can_split_at(&chars(&["a b"]), 2));
        assert!(can_split_at(&chars(&["+ +"]), 1));
    }

    // AI generated test
    #[test]
    fn split_not_inside_decimals() {
        // neither between a digit and a dot, nor between a dot and a digit
        assert!(!can_split_at(&chars(&["3.14"]), 1));
        assert!(!can_split_at(&chars(&["3.14"]), 2));
    }

    // AI generated test
    #[test]
    fn split_must_be_allowed_in_every_row() {
        assert!(!can_split_at(&chars(&["a+", "bc"]), 1));
        assert!(can_split_at(&chars(&["a+", "b-"]), 1));
    }

    // AI generated test
    #[test]
    fn split_ignores_rows_that_end_before_the_cut() {
        // the second row has no character at column 1, so it cannot be split
        assert!(can_split_at(&chars(&["a+", "a"]), 1));
        // cutting right after the end of a row is always fine
        assert!(can_split_at(&chars(&["ab"]), 2));
    }

    // AI generated test helper
    // builds the expected result of the cut functions, so it returns an Option
    #[allow(clippy::unnecessary_wraps)]
    fn cut(strip_end: usize, next_start: usize) -> Option<Cut> {
        Some(Cut {
            strip_end,
            next_start,
        })
    }

    // In the tests below, columns are numbered like this:
    //   0         1         2
    //   0123456789012345678901
    //   alpha beta gamma delta

    // AI generated test
    #[test]
    fn blank_cut_right_at_the_limit() {
        // column 10 is blank: the strip is 0..10 and the blank column is skipped
        let rows = chars(&["alpha beta gamma delta"]);
        assert_eq!(cut_at_blank_column(&rows, 0, 10, 3), cut(10, 11));
    }

    // AI generated test
    #[test]
    fn blank_cut_found_by_searching_back() {
        // the second strip of wrap(10, ..): from 11, limit 21, blank at column 16
        let rows = chars(&["alpha beta gamma delta"]);
        assert_eq!(cut_at_blank_column(&rows, 11, 21, 3), cut(16, 17));
    }

    // AI generated test
    #[test]
    fn blank_cut_prefers_the_column_closest_to_the_limit() {
        // blanks at columns 2 and 5; searching back from the limit finds 5 first
        let rows = chars(&["ab cd efgh"]);
        assert_eq!(cut_at_blank_column(&rows, 0, 8, 2), cut(5, 6));
    }

    // AI generated test
    #[test]
    fn blank_cut_none_without_blank_columns() {
        let rows = chars(&["abcdefghijkl"]);
        assert_eq!(cut_at_blank_column(&rows, 0, 10, 3), None);
    }

    // AI generated test
    #[test]
    fn blank_cut_ignores_blanks_too_far_back() {
        // M2: wrap(10, net "a bcdefghijklmnopq") hard-cuts, because the blank at
        // column 1 is further back than the search may go
        let rows = chars(&["a bcdefghijklmnopq"]);
        assert_eq!(cut_at_blank_column(&rows, 0, 10, 3), None);
    }

    // AI generated test
    #[test]
    fn blank_cut_search_boundary() {
        // M2: wrap(10, net "ab cdefghijklmnopq") gives "ab" first; the lowest
        // blank column accepted is strip_start + min_strip_len - 1 = 2
        let rows = chars(&["ab cdefghijklmnopq"]);
        assert_eq!(cut_at_blank_column(&rows, 0, 10, 3), cut(2, 3));
    }

    // AI generated test
    #[test]
    fn blank_cut_column_must_be_blank_in_every_row() {
        // column 2 is blank in the first row only
        let rows = chars(&["ab cdefghijkl", "abcdefghijkl"]);
        assert_eq!(cut_at_blank_column(&rows, 0, 10, 2), None);
        // a row too short to reach column 2 counts as blank there
        let rows = chars(&["ab cdefghijkl", "ab"]);
        assert_eq!(cut_at_blank_column(&rows, 0, 10, 2), cut(2, 3));
    }

    // AI generated test
    #[test]
    fn blank_cut_counts_characters_not_bytes() {
        // é is two bytes but one column, so the blank is column 1
        let rows = chars(&["é bcdefghijk"]);
        assert_eq!(cut_at_blank_column(&rows, 0, 10, 1), cut(1, 2));
    }

    // In the tests below, columns are numbered like this:
    //   0         1
    //   01234567890123456
    //   x+y+z+w+x+y+z+w+x

    // AI generated test
    #[test]
    fn word_cut_between_symbol_and_letter() {
        // M2: wrap(10, net "x+y+z+w+x+y+z+w+x") cuts between "+" (9) and "y" (10).
        // Nothing is skipped, so the next strip starts where this one ends.
        let rows = chars(&["x+y+z+w+x+y+z+w+x"]);
        assert_eq!(cut_between_words(&rows, 0, 10, 3), cut(10, 10));
    }

    // AI generated test
    #[test]
    fn word_cut_respects_strip_start() {
        // a later strip: from 4, limit 14, between "+" (13) and "w" (14)
        let rows = chars(&["x+y+z+w+x+y+z+w+x"]);
        assert_eq!(cut_between_words(&rows, 4, 14, 3), cut(14, 14));
    }

    // AI generated test
    #[test]
    fn word_cut_prefers_the_column_closest_to_the_limit() {
        // "abc+def+gh": columns 3, 4, 7 and 8 are safe; 8 is closest to the limit 9
        let rows = chars(&["abc+def+gh"]);
        assert_eq!(cut_between_words(&rows, 0, 9, 2), cut(8, 8));
    }

    // AI generated test
    #[test]
    fn word_cut_none_inside_one_long_word() {
        let rows = chars(&["abcdefghijkl"]);
        assert_eq!(cut_between_words(&rows, 0, 10, 3), None);
    }

    // AI generated test
    #[test]
    fn word_cut_search_boundary() {
        // "ab+cdefghijkl": the only safe columns are 2 (b|+) and 3 (+|c).
        // The lowest column searched is strip_start + min_strip_len.
        let rows = chars(&["ab+cdefghijkl"]);
        assert_eq!(cut_between_words(&rows, 0, 10, 3), cut(3, 3));
        assert_eq!(cut_between_words(&rows, 0, 10, 4), None);
    }

    // AI generated test
    #[test]
    fn word_cut_does_not_split_operators() {
        // "a=>bcdefgh": not between "=" and ">", so it backs up to between "a" and "="
        let rows = chars(&["a=>bcdefgh"]);
        assert_eq!(cut_between_words(&rows, 0, 2, 1), cut(1, 1));
    }

    // AI generated test
    #[test]
    fn word_cut_does_not_split_decimals() {
        // "x=3.14159": not inside 3.14159 (columns 3, 4 and 5 are all inside
        // the number), so it backs up to between "=" and "3"
        let rows = chars(&["x=3.14159"]);
        assert_eq!(cut_between_words(&rows, 0, 5, 1), cut(2, 2));
    }

    // AI generated test
    #[test]
    fn word_cut_must_be_safe_in_every_row() {
        // column 3 is safe in the first row (+|c) but not in the second (c|d)
        let rows = chars(&["ab+cd", "abcde"]);
        assert_eq!(cut_between_words(&rows, 0, 4, 1), None);
    }

    // AI generated test
    #[test]
    fn columns_takes_a_range_of_columns() {
        let n = Net::from_bytes(b"alpha beta gamma").columns(6, 4);
        assert_eq!(n.body(), rows(&[b"beta"]));
        assert_eq!(n.width(), 4);
        assert_eq!(n.height(), 1);
    }

    // AI generated test
    #[test]
    fn columns_stops_at_the_right_edge() {
        // asking for more columns than are left gives only the rest
        let n = Net::from_bytes(b"abcdef").columns(4, 10);
        assert_eq!(n.body(), rows(&[b"ef"]));
        assert_eq!(n.width(), 2);
    }

    // AI generated test
    #[test]
    fn columns_of_everything_is_unchanged() {
        let n = Net::from_bytes(b"M\n22").raise(2);
        assert_eq!(n.columns(0, n.width()), n);
    }

    // AI generated test
    #[test]
    fn columns_keeps_the_height() {
        let n = Net::from_bytes(b"abcdef").raise(2).columns(1, 3);
        assert_eq!(n.height(), 3);
        assert_eq!(n.body(), rows(&[b"bcd"]));
    }

    // AI generated test
    #[test]
    fn columns_of_short_rows() {
        // the second row does not reach column 3, so its part is empty
        let n = Net::from_bytes(b"abcdef\nab").columns(3, 2);
        assert_eq!(n.body(), rows(&[b"de", b""]));
        assert_eq!(n.width(), 2);
    }

    // AI generated test
    #[test]
    fn columns_counts_characters_not_bytes() {
        // columns 1 and 2 are é and →, five bytes in total
        let n = Net::from_bytes("aé→bc".as_bytes()).columns(1, 2);
        assert_eq!(n.body(), vec!["é→".as_bytes().to_vec()]);
        assert_eq!(n.width(), 2);
    }

    // AI generated test
    #[test]
    fn trim_vertical_without_empty_rows_is_unchanged() {
        let n = Net::from_bytes(b"a\nb");
        assert_eq!(n.clone().trim_vertical(), n);
    }

    // AI generated test
    #[test]
    fn trim_vertical_drops_empty_rows_at_the_top() {
        // two rows above the baseline, the first of them empty: removing it
        // leaves one row above the baseline
        let n = Net {
            height: 2,
            width: 1,
            body: rows(&[b"", b"x", b"y"]),
        };
        let t = n.trim_vertical();
        assert_eq!(t.body(), rows(&[b"x", b"y"]));
        assert_eq!(t.height(), 1);
        assert_eq!(t.width(), 1);
    }

    // AI generated test
    #[test]
    fn trim_vertical_drops_empty_rows_at_the_bottom() {
        let t = Net::from_bytes(b"x\n\n").trim_vertical();
        assert_eq!(t.body(), rows(&[b"x"]));
        assert_eq!(t.height(), 1);
    }

    // AI generated test
    #[test]
    fn trim_vertical_keeps_empty_rows_in_the_middle() {
        let t = Net::from_bytes(b"\na\n\nb\n").trim_vertical();
        assert_eq!(t.body(), rows(&[b"a", b"", b"b"]));
    }

    // AI generated test
    #[test]
    fn trim_vertical_height_is_at_least_one() {
        // the baseline is on the first row, which is removed: height 1 - 2 is
        // clamped to 1, as in M2
        let t = Net::from_bytes(b"\n\nx").trim_vertical();
        assert_eq!(t.body(), rows(&[b"x"]));
        assert_eq!(t.height(), 1);
    }

    // AI generated test
    #[test]
    fn trim_vertical_keeps_one_row_when_all_are_empty() {
        let t = Net::from_bytes(b"\n\n").trim_vertical();
        assert_eq!(t.body(), rows(&[b""]));
        assert_eq!(t.height(), 1);
    }

    // AI generated test
    #[test]
    fn trim_vertical_keeps_the_width_when_all_rows_are_empty() {
        // a blank strip cut out of a wider net: every row is empty, but the
        // strip is still 3 columns wide, and trimming must not change that
        let n = Net {
            height: 1,
            width: 3,
            body: rows(&[b"", b""]),
        };
        let t = n.trim_vertical();
        assert_eq!(t.width(), 3);
        assert_eq!(t.body(), rows(&[b""]));
    }

    // AI generated test
    #[test]
    fn wrap_finishes_and_matches_m2() {
        // Guards against an infinite loop in wrap (e.g. `let strip_start = ...`
        // inside the loop shadowing the outer variable, so it never advances).
        // The test harness has no timeouts, so wrap runs on its own thread and
        // the test fails if no result arrives within 2 seconds.
        use std::sync::mpsc;
        use std::time::Duration;

        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(Net::from_bytes(b"alpha beta gamma delta").wrap(10, None));
        });
        let n = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("wrap did not finish within 2 seconds (infinite loop?)");

        // M2: wrap(10, net "alpha beta gamma delta")
        assert_eq!(n.body(), rows(&[b"alpha beta", b"gamma", b"delta"]));
    }

    // In the wrap tests below, the expected values come from M2 1.26.05;
    // shape() gives (height, depth, width, number of rows).

    // AI generated test
    #[test]
    fn wrap_with_separator() {
        // M2: wrap(10, "-", net "alpha beta gamma delta")
        let n = Net::from_bytes(b"alpha beta gamma delta").wrap(10, Some(b'-'));
        assert_eq!(
            n.body(),
            rows(&[
                b"alpha beta",
                b"----------",
                b"gamma",
                b"----------",
                b"delta"
            ])
        );
        // the separator is as wide as the wrap width, not the original net
        assert_eq!(shape(&n), (1, 4, 10, 5));
    }

    // AI generated test
    #[test]
    fn wrap_at_blank_columns() {
        // M2: wrap(10, net "alpha beta gamma delta")
        let n = Net::from_bytes(b"alpha beta gamma delta").wrap(10, None);
        assert_eq!(n.body(), rows(&[b"alpha beta", b"gamma", b"delta"]));
        assert_eq!(shape(&n), (1, 2, 10, 3));
    }

    // AI generated test
    #[test]
    fn wrap_between_words_when_there_are_no_blanks() {
        // M2: wrap(10, net "x+y+z+w+x+y+z+w+x")
        let n = Net::from_bytes(b"x+y+z+w+x+y+z+w+x").wrap(10, None);
        assert_eq!(n.body(), rows(&[b"x+y+z+w+x+", b"y+z+w+x"]));
        assert_eq!(shape(&n), (1, 1, 10, 2));
    }

    // AI generated test
    #[test]
    fn wrap_hard_cut_when_nothing_else_works() {
        // M2: wrap(8, net "abcdefghijklmnopqrstuv")
        let n = Net::from_bytes(b"abcdefghijklmnopqrstuv").wrap(8, None);
        assert_eq!(n.body(), rows(&[b"abcdefgh", b"ijklmnop", b"qrstuv"]));
        assert_eq!(shape(&n), (1, 2, 8, 3));
    }

    // AI generated test
    #[test]
    fn wrap_ignores_a_blank_too_far_back() {
        // M2: wrap(10, net "a bcdefghijklmnopq"); the blank at column 1 would
        // make the first strip too short, so wrap cuts hard at column 10
        let n = Net::from_bytes(b"a bcdefghijklmnopq").wrap(10, None);
        assert_eq!(n.body(), rows(&[b"a bcdefghi", b"jklmnopq"]));
    }

    // AI generated test
    #[test]
    fn wrap_uses_a_blank_just_within_reach() {
        // M2: wrap(10, net "ab cdefghijklmnopq"); the blank at column 2 is the
        // lowest one the search accepts
        let n = Net::from_bytes(b"ab cdefghijklmnopq").wrap(10, None);
        assert_eq!(n.body(), rows(&[b"ab", b"cdefghijkl", b"mnopq"]));
    }

    // AI generated test
    #[test]
    fn wrap_does_not_split_decimals() {
        // M2: wrap(6, net "x=3.14159+y"); there is no safe cut inside the
        // number, so the second strip is a hard cut
        let n = Net::from_bytes(b"x=3.14159+y").wrap(6, None);
        assert_eq!(n.body(), rows(&[b"x=", b"3.1415", b"9+y"]));
    }

    // AI generated test
    #[test]
    fn wrap_multi_row_net_trims_each_strip() {
        // M2: wrap(5, net "aaaa bbbb\ncc"); the second strip's bottom row is
        // empty, so trim_vertical removes it
        let n = Net::from_bytes(b"aaaa bbbb\ncc").wrap(5, None);
        assert_eq!(n.body(), rows(&[b"aaaa", b"cc", b"bbbb"]));
        assert_eq!(shape(&n), (1, 2, 4, 3));
    }

    // AI generated test
    #[test]
    fn wrap_keeps_the_first_strips_height() {
        // M2: wrap(5, (net "aaaa bbbb")^2)
        let n = Net::from_bytes(b"aaaa bbbb").raise(2).wrap(5, None);
        assert_eq!(n.body(), rows(&[b"aaaa", b"bbbb"]));
        assert_eq!(shape(&n), (3, -1, 4, 2));
    }

    // AI generated test
    #[test]
    fn wrap_leaves_a_net_that_fits_unchanged() {
        // M2: wrap(30, net "alpha beta")
        let n = Net::from_bytes(b"alpha beta");
        assert_eq!(n.clone().wrap(30, Some(b'-')), n);
        // a width of 0 means "do not wrap"
        assert_eq!(n.clone().wrap(0, None), n);
    }
}
