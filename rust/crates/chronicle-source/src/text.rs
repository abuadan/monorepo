//! Source text proven to fit `u32` offsets.

pub use rowan::{TextRange, TextSize};

use std::fmt;

/// The source text is longer than Rowan's `u32` offsets can address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceTooLarge {
    /// Length of the rejected source in bytes.
    pub len: usize,
}

impl fmt::Display for SourceTooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "source is {} bytes, which exceeds the supported maximum of {} bytes",
            self.len,
            SourceText::MAX_LEN
        )
    }
}

impl std::error::Error for SourceTooLarge {}

/// Source text proven to fit Rowan's `u32` offsets.
///
/// Building one is the only place the size is checked, so every span the lexer produces is
/// representable and `Lexer` needs no fallible offset conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceText<'src>(&'src str);

impl<'src> SourceText<'src> {
    /// Largest source, in bytes, that Chronicle can index.
    pub const MAX_LEN: usize = u32::MAX as usize;

    /// The validated source text.
    pub fn as_str(self) -> &'src str {
        self.0
    }

    /// `source`, or of one too large to index the part that spans can point into.
    pub fn start_of(source: &'src str) -> Self {
        Self::start_within(source, Self::MAX_LEN)
    }

    /// `range` as text of this source: what lies past the end is moved to the end, and a
    /// character that is split is taken whole. An empty range stays empty.
    pub fn on_characters(self, range: TextRange) -> TextRange {
        let start = self.0.floor_char_boundary(usize::from(range.start()));
        let end = if range.is_empty() {
            start
        } else {
            self.0.ceil_char_boundary(usize::from(range.end()))
        };
        TextRange::new(offset(start), offset(end))
    }

    fn with_limit(source: &'src str, limit: usize) -> Result<Self, SourceTooLarge> {
        if source.len() > limit {
            return Err(SourceTooLarge { len: source.len() });
        }
        Ok(Self(source))
    }

    fn start_within(source: &'src str, limit: usize) -> Self {
        Self(&source[..source.floor_char_boundary(limit)])
    }
}

impl<'src> TryFrom<&'src str> for SourceText<'src> {
    type Error = SourceTooLarge;

    fn try_from(source: &'src str) -> Result<Self, SourceTooLarge> {
        Self::with_limit(source, Self::MAX_LEN)
    }
}

/// A [`SourceText`] that owns its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnedSourceText(Box<str>);

impl OwnedSourceText {
    pub(crate) fn as_source_text(&self) -> SourceText<'_> {
        SourceText(&self.0)
    }
}

impl TryFrom<Box<str>> for OwnedSourceText {
    type Error = SourceTooLarge;

    fn try_from(source: Box<str>) -> Result<Self, SourceTooLarge> {
        SourceText::try_from(&*source)?;
        Ok(Self(source))
    }
}

/// An offset, or a count of characters, in a [`SourceText`]. Invariant, not input validation:
/// neither is more than the length of the text, which was proven to fit.
pub(crate) fn to_u32(offset: usize) -> u32 {
    u32::try_from(offset).unwrap_or_else(|_| unreachable!("SourceText guarantees offsets fit"))
}

pub(crate) fn offset(offset: usize) -> TextSize {
    TextSize::from(to_u32(offset))
}

#[cfg(test)]
mod tests {
    use crate::{SourceText, SourceTooLarge, TextRange};

    #[test]
    fn source_text_rejects_input_over_the_limit_without_allocating_it() {
        assert!(SourceText::with_limit("abcd", 4).is_ok());
        assert_eq!(
            SourceText::with_limit("abcde", 4),
            Err(SourceTooLarge { len: 5 })
        );
        assert_eq!(
            SourceText::try_from("select 1").unwrap().as_str(),
            "select 1"
        );
        assert!(SourceTooLarge { len: 9 }.to_string().contains("9 bytes"));
    }

    #[test]
    fn the_start_of_a_text_that_is_too_large_ends_on_a_character() {
        for (limit, kept) in [(0, ""), (1, "a"), (2, "a"), (3, "aé"), (9, "aéb")] {
            assert_eq!(
                SourceText::start_within("aéb", limit).as_str(),
                kept,
                "{limit}"
            );
        }
        assert_eq!(SourceText::start_of("aéb").as_str(), "aéb");
    }

    #[test]
    fn a_range_is_widened_to_characters_and_kept_in_the_text() {
        let text = SourceText::try_from("é😀").unwrap();
        for ((start, end), (from, to)) in [
            ((0, 2), (0, 2)),
            ((1, 3), (0, 6)),
            ((4, 4), (2, 2)),
            ((2, 99), (2, 6)),
            ((u32::MAX, u32::MAX), (6, 6)),
        ] {
            assert_eq!(
                text.on_characters(TextRange::new(start.into(), end.into())),
                TextRange::new(from.into(), to.into()),
                "{start}..{end}"
            );
        }
    }
}
