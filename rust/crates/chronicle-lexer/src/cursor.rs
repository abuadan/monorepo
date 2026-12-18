/// Byte-oriented source cursor shared by the raw token-family scanners.
pub(super) struct Cursor<'src> {
    source: &'src str,
    offset: usize,
}

impl<'src> Cursor<'src> {
    pub(super) fn new(source: &'src str) -> Self {
        Self { source, offset: 0 }
    }

    pub(super) fn offset(&self) -> usize {
        self.offset
    }

    /// The character just before the next one, if any.
    pub(super) fn previous_char(&self) -> Option<char> {
        self.source[..self.offset].chars().next_back()
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.offset).copied()
    }

    pub(super) fn starts_with(&self, text: &str) -> bool {
        self.source[self.offset..].starts_with(text)
    }

    /// The byte `n` places after the next one, without consuming anything.
    pub(super) fn peek_nth(&self, n: usize) -> Option<u8> {
        self.source.as_bytes().get(self.offset + n).copied()
    }

    pub(super) fn remaining(&self) -> &'src str {
        &self.source[self.offset..]
    }

    pub(super) fn advance_by(&mut self, bytes: usize) {
        self.offset += bytes;
    }

    pub(super) fn eat_while(&mut self, predicate: impl Fn(u8) -> bool) {
        while let Some(byte) = self.peek() {
            if !predicate(byte) {
                break;
            }
            self.advance_by(1);
        }
    }

    pub(super) fn eat_chars_while(&mut self, predicate: impl Fn(char) -> bool) {
        while let Some(ch) = self.remaining().chars().next() {
            if !predicate(ch) {
                break;
            }
            self.advance_by(ch.len_utf8());
        }
    }

    pub(super) fn current_char_len(&self) -> usize {
        self.remaining().chars().next().map_or(0, char::len_utf8)
    }
}
