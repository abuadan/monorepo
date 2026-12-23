//! Where text comes from: text proven to fit its offsets, source sets, source files, `FileId`s,
//! line/column positions, and the way back from produced text to the original.
//!
//! - [`SourceSet`] is how the base reads text (decisions.md D38): [`DiskSources`] for files,
//!   [`InMemorySources`] for fixtures and generated files.
//! - [`SourceMap`] numbers the files of one analysis and indexes their lines.
//! - [`SourceMap::produce`] registers text made from other files (ordered migrations, SQL inside a
//!   string), and [`SourceMap::resolve`] maps a span of it back to the original (D72).
//!
//! Everything here is total: no function panics on any text or offset. `LineIndex::new` takes a
//! `SourceText`, which already proves the text fits `u32` offsets, so it cannot fail.
//!
//! Positions come in two flavours because two audiences need different columns:
//!
//! - [`LineCol`]: zero-based line and **UTF-8 byte** column, what Chronicle's spans are made of.
//! - [`Utf16LineCol`]: zero-based line and **UTF-16 code unit** column, what the Language Server
//!   Protocol uses.
//!
//! A line ends at `\n`; `\r\n` is one terminator because the `\r` simply belongs to the line it ends.
//! A lone `\r` does not end a line.
//!
//! `SourceText` proves a source fits Rowan's `u32` offsets; an oversized source gives an empty
//! `Root` and one error instead of a panic.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod cause;
mod mapped;
mod set;
mod text;

pub use cause::IoCause;
pub use mapped::{Extent, MappedSpan, Piece};
pub use set::{DiskSources, InMemorySources, Listing, SourceSet, SourceSetError};
pub use text::{SourceText, SourceTooLarge, TextRange, TextSize};

use mapped::Origin;
use std::{collections::BTreeMap, error::Error, fmt};
use text::{OwnedSourceText, to_u32};

/// Identifies one file in a [`SourceMap`].
///
/// Only a map makes one, when a file is added to it:
///
/// ```
/// let mut map = chronicle_source::SourceMap::new();
/// let file = map.add("a.sql", "SELECT 1")?;
/// assert_eq!(map.file(file).map(|file| file.name()), Some("a.sql"));
/// # Ok::<(), chronicle_source::SourceMapError>(())
/// ```
///
/// ```compile_fail
/// let forged = chronicle_source::FileId(0);
/// ```
///
/// It means nothing to another map, which may give the same number to a file of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(u32);

/// A byte range in a particular file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub file: FileId,
    pub range: TextRange,
}

/// Zero-based line and UTF-8 byte column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineCol {
    pub line: u32,
    pub col: u32,
}

impl LineCol {
    /// One-based `(line, column)`, as editors and compilers print them.
    pub fn one_based(self) -> (u32, u32) {
        (self.line.saturating_add(1), self.col.saturating_add(1))
    }
}

/// Zero-based line and UTF-16 code unit column, as the Language Server Protocol counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Utf16LineCol {
    pub line: u32,
    pub col: u32,
}

/// A non-ASCII character, as byte offsets relative to the start of its line. Every non-ASCII
/// character is shorter in UTF-16 than in UTF-8, so these are all a line needs to convert columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WideChar {
    start: u32,
    end: u32,
}

impl WideChar {
    fn len_utf8(self) -> u32 {
        self.end - self.start
    }

    /// Characters outside the Basic Multilingual Plane (4 bytes in UTF-8) are surrogate pairs.
    fn len_utf16(self) -> u32 {
        if self.len_utf8() == 4 { 2 } else { 1 }
    }
}

/// Maps byte offsets to lines and columns for one text.
///
/// The default is the index of an empty text, which has one empty line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineIndex {
    /// Offset of the first byte of each line after the first, which starts at 0.
    later_lines: Vec<TextSize>,
    /// Non-ASCII characters by line, in order.
    wide: BTreeMap<u32, Vec<WideChar>>,
    len: TextSize,
}

impl LineIndex {
    pub fn new(text: SourceText<'_>) -> Self {
        let mut index = Self::default();
        let mut line = 0_u32;
        let mut line_start = TextSize::from(0);
        for ch in text.as_str().chars() {
            let start = index.len;
            index.len += TextSize::of(ch);
            if ch == '\n' {
                line_start = index.len;
                index.later_lines.push(line_start);
                line += 1;
            } else if !ch.is_ascii() {
                index.wide.entry(line).or_default().push(WideChar {
                    start: u32::from(start - line_start),
                    end: u32::from(index.len - line_start),
                });
            }
        }
        index
    }

    /// Number of lines. A text ending in `\n` has an empty last line.
    pub fn line_count(&self) -> usize {
        self.later_lines.len() + 1
    }

    /// Line and byte column of `offset`, or `None` if it is past the end of the text.
    pub fn line_col(&self, offset: TextSize) -> Option<LineCol> {
        (offset <= self.len).then(|| self.nearest_line_col(offset))
    }

    /// Line and byte column of `offset`, or of the end of the text if `offset` is past it: for
    /// showing a position that may be wrong.
    pub fn nearest_line_col(&self, offset: TextSize) -> LineCol {
        let offset = offset.min(self.len);
        let line = self.later_lines.partition_point(|&start| start <= offset);
        // When no later line has begun, this is the first line, which starts at 0.
        let start = self.later_lines[..line].last().copied();
        LineCol {
            // One line feed per line, so there are no more of them than bytes.
            line: to_u32(line),
            col: u32::from(offset - start.unwrap_or(TextSize::from(0))),
        }
    }

    /// Where `line` starts, or `None` if there is no such line.
    fn line_start(&self, line: usize) -> Option<TextSize> {
        match line.checked_sub(1) {
            None => Some(TextSize::from(0)),
            Some(later) => self.later_lines.get(later).copied(),
        }
    }

    fn wide_on_line(&self, line: u32) -> &[WideChar] {
        self.wide.get(&line).map_or(&[], Vec::as_slice)
    }

    /// The same position with a UTF-16 column. A column in the middle of a character is moved to
    /// the start of that character.
    pub fn to_utf16(&self, position: LineCol) -> Utf16LineCol {
        let mut col = position.col;
        let mut removed = 0_u32;
        for wide in self.wide_on_line(position.line) {
            if wide.end <= col {
                removed += wide.len_utf8() - wide.len_utf16();
            } else {
                col = col.min(wide.start);
                break;
            }
        }
        Utf16LineCol {
            line: position.line,
            col: col - removed,
        }
    }

    /// The byte offset of an LSP position, or `None` if it is outside the text: a line that does
    /// not exist, a column past the end of its line, or a column in the middle of a surrogate pair.
    pub fn offset(&self, position: Utf16LineCol) -> Option<TextSize> {
        let line = usize::try_from(position.line).ok()?;
        let start = u32::from(self.line_start(line)?);
        let mut added = 0_u32;
        for wide in self.wide_on_line(position.line) {
            let wide_start = wide.start - added;
            if position.col <= wide_start {
                break;
            }
            if position.col < wide_start + wide.len_utf16() {
                return None;
            }
            added += wide.len_utf8() - wide.len_utf16();
        }
        let offset = start.checked_add(position.col.checked_add(added)?)?;
        // A position stays within its own line, terminator included. Only the last line may end at
        // the end of the text; otherwise that offset belongs to the next line.
        let in_line = match self.later_lines.get(line) {
            Some(&next) => offset < u32::from(next),
            None => offset <= u32::from(self.len),
        };
        in_line.then(|| TextSize::from(offset))
    }
}

/// A file registered in a [`SourceMap`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    name: Box<str>,
    text: OwnedSourceText,
    line_index: LineIndex,
    origin: Origin,
}

impl SourceFile {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn text(&self) -> &str {
        self.source_text().as_str()
    }

    /// [`text`](Self::text), with the proof that it fits `u32` offsets.
    pub fn source_text(&self) -> SourceText<'_> {
        self.text.as_source_text()
    }

    pub fn line_index(&self) -> &LineIndex {
        &self.line_index
    }

    /// Whether [`SourceMap::produce`] made this file, rather than [`SourceMap::add`].
    pub fn is_produced(&self) -> bool {
        matches!(self.origin, Origin::Produced(_))
    }
}

/// Why a file could not be added to a [`SourceMap`], or produced from others in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceMapError {
    /// More files than `FileId` can number.
    TooManyFiles,
    /// The text of the file is longer than [`SourceText::MAX_LEN`] (from [`SourceTooLarge`]).
    SourceTooLarge {
        /// Its length in bytes.
        len: usize,
    },
    /// A [`Piece::Original`] names a file the map does not hold.
    UnknownFile(FileId),
    /// A [`Piece::Original`] goes past the end of its file or splits a character.
    PieceOutsideFile(Span),
}

impl fmt::Display for SourceMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyFiles => f.write_str("too many source files"),
            Self::SourceTooLarge { len } => SourceTooLarge { len: *len }.fmt(f),
            Self::UnknownFile(file) => write!(
                f,
                "a piece names a source that is not registered (number {})",
                file.0
            ),
            Self::PieceOutsideFile(span) => write!(
                f,
                "a piece (bytes {}..{} of source number {}) is not text of its source",
                u32::from(span.range.start()),
                u32::from(span.range.end()),
                span.file.0
            ),
        }
    }
}

impl Error for SourceMapError {}

impl From<SourceTooLarge> for SourceMapError {
    fn from(error: SourceTooLarge) -> Self {
        Self::SourceTooLarge { len: error.len }
    }
}

/// The files of one analysis, numbered by [`FileId`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a file and index its lines.
    pub fn add(&mut self, name: &str, text: impl Into<Box<str>>) -> Result<FileId, SourceMapError> {
        let text = OwnedSourceText::try_from(text.into())?;
        self.register(name, text, Origin::Added)
    }

    fn register(
        &mut self,
        name: &str,
        text: OwnedSourceText,
        origin: Origin,
    ) -> Result<FileId, SourceMapError> {
        let id = FileId(u32::try_from(self.files.len()).map_err(|_| SourceMapError::TooManyFiles)?);
        let line_index = LineIndex::new(text.as_source_text());
        self.files.push(SourceFile {
            name: name.into(),
            text,
            line_index,
            origin,
        });
        Ok(id)
    }

    pub fn file(&self, id: FileId) -> Option<&SourceFile> {
        self.files.get(usize::try_from(id.0).ok()?)
    }

    /// The position of the start of `span`, or `None` if its file is unknown or `span` starts
    /// past the end of it.
    pub fn line_col(&self, span: Span) -> Option<LineCol> {
        self.file(span.file)?
            .line_index
            .line_col(span.range.start())
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(text: &str) -> LineIndex {
        LineIndex::new(SourceText::try_from(text).unwrap())
    }

    fn at(offset: u32) -> TextSize {
        TextSize::from(offset)
    }

    fn lc(line: u32, col: u32) -> LineCol {
        LineCol { line, col }
    }

    fn u16lc(line: u32, col: u32) -> Utf16LineCol {
        Utf16LineCol { line, col }
    }

    #[test]
    fn lines_end_at_line_feed_and_the_last_line_may_be_empty() {
        let index = index("ab\ncd\n");
        assert_eq!(index.line_count(), 3);
        assert_eq!(index.line_col(at(0)), Some(lc(0, 0)));
        assert_eq!(index.line_col(at(2)), Some(lc(0, 2)));
        assert_eq!(index.line_col(at(3)), Some(lc(1, 0)));
        assert_eq!(index.line_col(at(5)), Some(lc(1, 2)));
        assert_eq!(index.line_col(at(6)), Some(lc(2, 0)));
    }

    #[test]
    fn carriage_return_line_feed_is_one_terminator() {
        let index = index("ab\r\ncd");
        assert_eq!(index.line_count(), 2);
        // The `\r` belongs to the line it ends.
        assert_eq!(index.line_col(at(2)), Some(lc(0, 2)));
        assert_eq!(index.line_col(at(3)), Some(lc(0, 3)));
        assert_eq!(index.line_col(at(4)), Some(lc(1, 0)));
    }

    #[test]
    fn a_lone_carriage_return_does_not_end_a_line() {
        let index = index("a\rb");
        assert_eq!(index.line_count(), 1);
        assert_eq!(index.line_col(at(2)), Some(lc(0, 2)));
    }

    #[test]
    fn an_empty_text_has_one_empty_line() {
        let empty = index("");
        assert_eq!(empty.line_count(), 1);
        assert_eq!(empty, LineIndex::default());
        assert_eq!(empty.line_col(at(0)), Some(lc(0, 0)));
        assert_eq!(empty.offset(u16lc(0, 0)), Some(at(0)));
        assert_eq!(empty.offset(u16lc(0, 1)), None);
    }

    #[test]
    fn an_offset_past_the_end_has_no_position_and_the_end_is_nearest_to_it() {
        let index = index("ab\ncd");
        assert_eq!(index.line_col(at(5)), Some(lc(1, 2)));
        for past in [6, 1_000, u32::MAX] {
            assert_eq!(index.line_col(at(past)), None, "{past}");
            assert_eq!(index.nearest_line_col(at(past)), lc(1, 2), "{past}");
        }
        for inside in 0..=5 {
            let position = index.nearest_line_col(at(inside));
            assert_eq!(index.line_col(at(inside)), Some(position), "{inside}");
        }
        assert_eq!(LineIndex::default().line_col(at(1)), None);
    }

    #[test]
    fn utf8_and_utf16_columns_differ_after_a_multibyte_character() {
        // `é` is 2 bytes in UTF-8 and 1 unit in UTF-16.
        let text = "SELECT 'é', x";
        let index = index(text);
        let x = at(u32::try_from(text.find('x').unwrap()).unwrap());
        assert_eq!(index.line_col(x), Some(lc(0, 13)));
        assert_eq!(index.to_utf16(lc(0, 13)), u16lc(0, 12));
        assert_eq!(index.offset(u16lc(0, 12)), Some(x));
    }

    #[test]
    fn a_character_outside_the_bmp_is_two_utf16_units() {
        let text = "a😀b";
        let index = index(text);
        // `😀` occupies bytes 1..5 and UTF-16 units 1..3.
        assert_eq!(index.line_col(at(5)), Some(lc(0, 5)));
        assert_eq!(index.to_utf16(lc(0, 5)), u16lc(0, 3));
        assert_eq!(index.offset(u16lc(0, 3)), Some(at(5)));
        assert_eq!(index.offset(u16lc(0, 1)), Some(at(1)));
        // The middle of a surrogate pair is not a position.
        assert_eq!(index.offset(u16lc(0, 2)), None);
    }

    #[test]
    fn a_column_in_the_middle_of_a_character_moves_to_its_start() {
        let index = index("éx");
        assert_eq!(index.to_utf16(lc(0, 1)), u16lc(0, 0));
        assert_eq!(index.to_utf16(lc(0, 2)), u16lc(0, 1));
    }

    #[test]
    fn positions_outside_the_text_have_no_offset() {
        let index = index("ab\ncd");
        assert_eq!(index.offset(u16lc(0, 2)), Some(at(2)));
        assert_eq!(index.offset(u16lc(0, 3)), None); // offset 3 is the start of line 1
        assert_eq!(index.offset(u16lc(0, 4)), None);
        assert_eq!(index.offset(u16lc(1, 2)), Some(at(5))); // end of text
        assert_eq!(index.offset(u16lc(1, 3)), None);
        assert_eq!(index.offset(u16lc(2, 0)), None);
        assert_eq!(index.offset(u16lc(u32::MAX, u32::MAX)), None);
    }

    #[test]
    fn every_character_boundary_round_trips_through_utf16() {
        let text = "SELECT 'é', 😀\r\nλ x\n\n😀\u{7ff}\u{800}\u{ffff}z";
        let index = index(text);
        for offset in (0..=text.len()).filter(|&o| text.is_char_boundary(o)) {
            let offset = at(u32::try_from(offset).unwrap());
            let utf8 = index.line_col(offset).unwrap();
            let utf16 = index.to_utf16(utf8);
            assert_eq!(
                index.offset(utf16),
                Some(offset),
                "offset {offset:?}: {utf8:?} {utf16:?}"
            );
        }
    }

    #[test]
    fn one_based_positions_match_what_editors_print() {
        assert_eq!(lc(0, 0).one_based(), (1, 1));
        assert_eq!(lc(2, 13).one_based(), (3, 14));
        assert_eq!(lc(u32::MAX, u32::MAX).one_based(), (u32::MAX, u32::MAX));
    }

    #[test]
    fn a_source_map_numbers_files_and_reports_positions() {
        let mut map = SourceMap::new();
        assert!(map.is_empty());
        let a = map.add("a.sql", "SELECT 1\nFROM t").unwrap();
        let b = map.add("b.sql", "x").unwrap();
        assert_ne!(a, b);
        assert_eq!(map.len(), 2);
        assert_eq!(map.file(a).unwrap().name(), "a.sql");
        assert_eq!(map.file(b).unwrap().text(), "x");
        assert!(map.file(FileId(9)).is_none());

        let span = Span {
            file: a,
            range: TextRange::new(at(9), at(13)),
        };
        assert_eq!(map.line_col(span), Some(lc(1, 0)));
        assert_eq!(
            map.line_col(Span {
                file: FileId(9),
                ..span
            }),
            None
        );
        let past_the_end = Span {
            file: a,
            range: TextRange::empty(at(16)),
        };
        assert_eq!(map.line_col(past_the_end), None);
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<LineIndex>();
        assert_send_sync::<SourceMap>();
        assert_send_sync::<SourceMapError>();
    }

    /// What an error says. Exhaustive, so that a new variant does not compile until it is handled
    /// here (conventions.md R11).
    fn message(error: &SourceMapError) -> &'static str {
        match error {
            SourceMapError::TooManyFiles => "too many source files",
            SourceMapError::SourceTooLarge { .. } => {
                "source is 5000000000 bytes, which exceeds the supported maximum of 4294967295 bytes"
            }
            SourceMapError::UnknownFile(_) => {
                "a piece names a source that is not registered (number 4)"
            }
            SourceMapError::PieceOutsideFile(_) => {
                "a piece (bytes 2..9 of source number 4) is not text of its source"
            }
        }
    }

    #[test]
    fn a_source_map_error_says_all_there_is_and_hides_no_cause() {
        let file = FileId(4);
        let range = TextRange::new(at(2), at(9));
        for error in [
            SourceMapError::TooManyFiles,
            SourceMapError::from(SourceTooLarge { len: 5_000_000_000 }),
            SourceMapError::UnknownFile(file),
            SourceMapError::PieceOutsideFile(Span { file, range }),
        ] {
            assert_eq!(error.to_string(), message(&error));
            assert!(error.source().is_none());
        }
    }
}
