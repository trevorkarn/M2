//! Splits M2 source text into tokens.

// This replaces d/lex.d.

use crate::strings::is_continuation_byte;

/// A place in the source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// Starts at 1.
    pub line: u32,
    /// Starts at 0. Counted in characters, not bytes; a tab moves to the next
    /// multiple of 8.
    pub column: u32,
}

/// Moves through the source text one byte at a time, keeping track of the
/// current position.
struct Cursor<'a> {
    source: &'a [u8],
    /// Index into `source` of the next byte to read.
    offset: usize,
    /// Line and column of the next byte to read.
    position: Position,
}

impl<'a> Cursor<'a> {
    /// A cursor at the start of `source`.
    fn new(source: &'a [u8]) -> Self {
        Self {
            source,
            offset: 0,
            position: Position { line: 1, column: 0 },
        }
    }

    /// The byte `ahead` places past the next one, without consuming anything:
    /// `peek(0)` is the next byte, `peek(1)` the one after that. `None` past
    /// the end of the source.
    fn peek(&self, ahead: usize) -> Option<u8> {
        self.source.get(self.offset + ahead).copied()
    }

    /// Consumes the next byte and returns it. At the end of the source, returns
    /// `None` and does not move. This is the only method that moves the cursor.
    ///
    /// The offset counts bytes, but the column counts characters: it goes up
    /// only for bytes that start a character. A tab moves the column to the next
    /// multiple of 8.
    fn advance(&mut self) -> Option<u8> {
        // Same rules as getc(o:PosFile) in d/stdiop.d, except that D counts every
        // byte of a multi-byte character as a column.
        let byte = self.peek(0)?;

        self.offset += 1;

        if byte == b'\n' {
            self.position.line += 1;
            self.position.column = 0;
        } else if byte == b'\t' {
            self.position.column += (8 - self.position.column % 8);
        } else if !is_continuation_byte(byte) {
            self.position.column += 1;
        }

        Some(byte)
    }

    /// Line and column of the next byte to read.
    fn position(&self) -> Position {
        self.position
    }

    /// Byte offset of the next byte to read. Save it at the start of a token to
    /// pass to [`slice_from`](Self::slice_from) at the end.
    fn offset(&self) -> usize {
        self.offset
    }

    /// The source text from byte offset `start` up to the cursor, i.e.
    /// everything consumed since `start`.
    ///
    /// # Panics
    ///
    /// Panics if `start` is past the cursor.
    fn slice_from(&self, start: usize) -> &'a [u8] {
        &self.source[start..self.offset]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peek_ahead_a_few() {
        let c = Cursor::new(b"ab");
        assert_eq!(c.peek(0), Some(b'a'));
        assert_eq!(c.peek(1), Some(b'b'));
        assert_eq!(c.peek(2), None);
        assert_eq!(c.offset(), 0);
    }

    #[test]
    fn advance_ahead_a_few() {
        let mut c = Cursor::new(b"ab");
        assert_eq!(c.advance(), Some(b'a'));
        assert_eq!(c.offset(), 1);
        assert_eq!(c.position(), Position { line: 1, column: 1 });
        assert_eq!(c.advance(), Some(b'b'));
        assert_eq!(c.offset(), 2);
        assert_eq!(c.position(), Position { line: 1, column: 2 });
        assert_eq!(c.advance(), None);
        assert_eq!(c.offset(), 2);
        assert_eq!(c.position(), Position { line: 1, column: 2 });
    }

    #[test]
    fn advance_new_line() {
        let mut c = Cursor::new(b"a\nb");
        c.advance();
        c.advance();
        assert_eq!(c.position(), Position { line: 2, column: 0 });
    }

    #[test]
    fn advance_utf8() {
        let mut c = Cursor::new("éx".as_bytes());
        c.advance();
        c.advance();
        assert_eq!(c.position(), Position { line: 1, column: 1 });
        assert_eq!(c.peek(0), Some(b'x'));
    }

    // AI generated test helper
    // the position after consuming all of `source`
    fn end_position(source: &str) -> Position {
        let mut c = Cursor::new(source.as_bytes());
        while c.advance().is_some() {}
        c.position()
    }

    // AI generated test
    #[test]
    fn starts_at_line_one_column_zero() {
        assert_eq!(end_position(""), Position { line: 1, column: 0 });
    }

    // AI generated test
    #[test]
    fn tab_moves_to_the_next_multiple_of_8() {
        // same columns as M2's error messages after these prefixes
        assert_eq!(end_position("\t").column, 8);
        assert_eq!(end_position("x=1;\t").column, 8);
        // a tab exactly at a tab stop goes on to the next one
        assert_eq!(end_position("x=12345;\t").column, 16);
        // the column after a tab counts on from the tab stop
        assert_eq!(end_position("\tab").column, 10);
    }

    // AI generated test
    #[test]
    fn tab_after_a_multi_byte_character() {
        // é is one column, so this ends at the same tab stop as 7 letters
        // would; counting bytes would give 16
        assert_eq!(end_position("é123456\t").column, 8);
    }

    #[test]
    fn slice_hello() {
        let mut c = Cursor::new(b"hello");
        c.advance();
        let start = c.offset();
        for _ in 0..3 {
            c.advance();
        }
        assert_eq!(c.slice_from(start), b"ell");
    }
}
