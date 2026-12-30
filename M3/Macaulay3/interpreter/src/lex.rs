//! This splits M2 source text into tokens.

// This replaces d/lex.d.

/// A place in the source: line and column, both are 1-indexed
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: u32,
    pub column: u32,
}

/// Moves through the source text one byte at a time, keeping track of the
/// current position.
struct Cursor<'a> {
    source: &'a [u8],
    offset: usize, //index into `source` of the next byte to read
    position: Position,
}

impl<'a> Cursor<'a> {
    fn new(source: &'a [u8]) -> Self {
        todo!()
    }

    /// Take a look at the byte `ahead` spaces forward without
    /// consuming anything. `self.peek(0)` is the next byte and
    /// `self.peek(1)` is the one after that. At the end of file,
    /// this will return None.
    fn peek(&self, ahead: usize) -> Option<u8> {
        // From the bot: A neat one-liner: self.source.get(self.offset + ahead).copied().
        todo!()
    }

    /// This is the only method that moves the cursor
    fn advance(&mut self) -> Option<u8> {
        // This is the only method that moves the cursor, so it's where the line/column rules live (your "characters, not bytes" decision):
        // a newline \n: line + 1, and the column goes back to 1
        // a byte that starts a character, i.e. any byte that isn't 10xxxxxx: column + 1
        // a continuation byte: no change, since it belongs to the character already counted
        // Here's a nice first use of ? on an Option: let byte = self.peek(0)?; means "get the next byte, or, if there is none, return None from advance right away." That's the whole end-of-input case in one character.
        todo!()

        // Reuse the continuation-byte test. advance needs the same check as utf8_characters (b & 0xC0 == 0x80). Give it a name in strings.rs, e.g. pub fn is_continuation_byte(b: u8) -> bool, and use it in both places, so there's one definition of what a continuation byte is.
    }

    fn position(&self) -> Position {
        todo!()
    }

    fn offset(&self) -> usize {
        todo!()
    }

    fn slice_from(&self, start: usize) -> &'a [u8] {
        todo!()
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
        assert_eq!(c.position(), Position { line: 1, column: 2 });
        assert_eq!(c.advance(), Some(b'b'));
        assert_eq!(c.offset(), 2);
        assert_eq!(c.position(), Position { line: 1, column: 3 });
        assert_eq!(c.advance(), None);
        assert_eq!(c.offset(), 2);
        assert_eq!(c.position(), Position { line: 1, column: 3 });
    }

    #[test]
    fn advance_new_line() {
        let mut c = Cursor::new(b"a\nb");
        c.advance();
        c.advance();
        assert_eq!(c.position(), Position { line: 2, column: 1 });
    }

    #[test]
    fn advance_utf8() {
        let mut c = Cursor::new("éx".as_bytes());
        c.advance();
        c.advance();
        assert_eq!(c.position(), Position { line: 1, column: 2 });
        assert_eq!(c.peek(0), Some(b'x'));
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
