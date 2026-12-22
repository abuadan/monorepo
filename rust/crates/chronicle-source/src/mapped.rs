//! Text produced from other text, and the way back to the original (decisions.md D72).

use crate::{FileId, SourceFile, SourceMap, SourceMapError, Span};
use chronicle_lexer::{TextRange, TextSize};
use std::ops::Range;

/// One part of a source to [produce](SourceMap::produce).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Text copied from a source already in the map, which may itself be a produced one.
    Original(Span),
    /// Text that stands in no source, such as a placeholder's value.
    Generated(String),
}

/// Where a span of produced text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappedSpan {
    /// In the original file, or in the produced source where the text was generated.
    pub span: Span,
    pub extent: Extent,
}

/// How much of the span asked for a [`MappedSpan`] covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    /// All of it.
    Whole,
    /// The part inside the first piece it touches: it goes on into text from somewhere else.
    CutAtPieceEnd,
}

/// Text of a produced source that was copied from another. What no copy covers was generated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Copied {
    /// Where the copy starts in the produced text.
    start: TextSize,
    /// Never empty, and where the text was first written: in a file that was added, or generated
    /// for an earlier produced source. Never a copy itself, so one look finds it.
    original: Span,
}

impl Copied {
    fn end(self) -> TextSize {
        self.start + self.original.range.len()
    }

    /// The original of `range`, which lies inside this copy.
    fn original_of(self, range: TextRange) -> Span {
        Span {
            file: self.original.file,
            range: range - self.start + self.original.range.start(),
        }
    }
}

/// Where the text of a file in a [`SourceMap`] came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    /// Given to the map as it is.
    Added,
    /// Put together by [`SourceMap::produce`], with these copies, in order.
    Produced(Vec<Copied>),
}

impl Origin {
    fn copies(&self) -> &[Copied] {
        match self {
            Self::Added => &[],
            Self::Produced(copies) => copies,
        }
    }
}

/// `range` as text of `text`: what lies past the end is moved to the end, and a character that is
/// split is taken whole. An empty range stays empty.
pub fn on_characters(text: &str, range: TextRange) -> TextRange {
    let start = text.floor_char_boundary(usize::from(range.start()));
    let end = if range.is_empty() {
        start
    } else {
        text.ceil_char_boundary(usize::from(range.end()))
    };
    TextRange::new(size(start), size(end))
}

fn size(offset: usize) -> TextSize {
    TextSize::from(crate::to_u32(offset))
}

impl SourceMap {
    /// Registers a source made of `pieces`, in order. The map copies the text itself and
    /// remembers where each piece came from, so that [`resolve`](Self::resolve) can go back.
    pub fn produce(
        &mut self,
        name: &str,
        pieces: impl IntoIterator<Item = Piece>,
    ) -> Result<FileId, SourceMapError> {
        let mut text = String::new();
        let mut copies = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Generated(generated) => text.push_str(&generated),
                Piece::Original(piece) => {
                    let mut start = text.len();
                    text.push_str(self.text_of(piece)?);
                    for original in self.written_at(piece) {
                        copies.push(Copied {
                            start: size(start),
                            original,
                        });
                        start += usize::from(original.range.len());
                    }
                }
            }
        }
        self.register(name, text.into_boxed_str(), Origin::Produced(copies))
    }

    /// The places the text of `piece` was first written, in order: the copies its file is made
    /// of, cut to the piece, and what was generated between them. Nothing for an empty piece.
    fn written_at(&self, piece: Span) -> Vec<Span> {
        let Span { file, range } = piece;
        if range.is_empty() {
            return Vec::new();
        }
        let copies = self.file(file).map_or(&[][..], |file| file.origin.copies());
        let first = copies.partition_point(|copy| copy.end() <= range.start());
        let mut places = Vec::new();
        let mut at = range.start();
        for copy in copies.iter().skip(first) {
            if copy.start >= range.end() {
                break;
            }
            if at < copy.start {
                places.push(Span {
                    file,
                    range: TextRange::new(at, copy.start),
                });
                at = copy.start;
            }
            let end = copy.end().min(range.end());
            places.push(copy.original_of(TextRange::new(at, end)));
            at = end;
        }
        if at < range.end() {
            places.push(Span {
                file,
                range: TextRange::new(at, range.end()),
            });
        }
        places
    }

    fn text_of(&self, span: Span) -> Result<&str, SourceMapError> {
        self.file(span.file)
            .ok_or(SourceMapError::UnknownFile(span.file))?
            .text()
            .get(Range::<usize>::from(span.range))
            .ok_or(SourceMapError::PieceOutsideFile(span))
    }

    /// Where `span` comes from: the original file, or `span`'s own file where the text was
    /// generated or the file was not produced. `None` if its file is unknown.
    ///
    /// The result always lies in its file on character boundaries: a span past the end is moved
    /// to the end, and one that splits a character is widened to all of it. A span over several
    /// pieces gives the part in the first, and says so in [`MappedSpan::extent`].
    pub fn resolve(&self, span: Span) -> Option<MappedSpan> {
        let file = self.file(span.file)?;
        let copies = file.origin.copies();
        let range = on_characters(file.text(), span.range);
        if range.is_empty() {
            return Some(MappedSpan {
                span: self
                    .copy_touching(copies, range.start())
                    .map_or(Span { range, ..span }, |copy| copy.original_of(range)),
                extent: Extent::Whole,
            });
        }

        let next = copies.partition_point(|copy| copy.end() <= range.start());
        let (copy, first_piece_end) = match copies.get(next) {
            Some(copy) if copy.start <= range.start() => (Some(copy), copy.end()),
            Some(copy) => (None, copy.start),
            None => (None, range.end()),
        };
        let extent = if range.end() <= first_piece_end {
            Extent::Whole
        } else {
            Extent::CutAtPieceEnd
        };
        let range = TextRange::new(range.start(), range.end().min(first_piece_end));
        Some(MappedSpan {
            span: copy.map_or(Span { range, ..span }, |copy| copy.original_of(range)),
            extent,
        })
    }

    /// The copy an empty span at `at` belongs to. Between two, it is the one that ends there: a
    /// missing token sits at the end of the last one (conventions.md R8). Text of an added file
    /// goes before text generated for an earlier produced source.
    fn copy_touching<'c>(&self, copies: &'c [Copied], at: TextSize) -> Option<&'c Copied> {
        let first = copies.partition_point(|copy| copy.end() < at);
        let touching = || {
            copies
                .iter()
                .skip(first)
                .take_while(|copy| copy.start <= at)
        };
        let is_generated = |copy: &Copied| {
            self.file(copy.original.file)
                .is_some_and(SourceFile::is_produced)
        };
        touching()
            .find(|copy| !is_generated(copy))
            .or_else(|| touching().next())
    }
}

#[cfg(test)]
mod tests {
    use crate::{Extent, FileId, LineCol, MappedSpan, Piece, SourceMap, SourceMapError, Span};
    use chronicle_lexer::TextRange;
    use std::ops::Range;

    fn span(file: FileId, start: u32, end: u32) -> Span {
        Span {
            file,
            range: TextRange::new(start.into(), end.into()),
        }
    }

    fn whole(span: Span) -> Option<MappedSpan> {
        Some(MappedSpan {
            span,
            extent: Extent::Whole,
        })
    }

    fn cut(span: Span) -> Option<MappedSpan> {
        Some(MappedSpan {
            span,
            extent: Extent::CutAtPieceEnd,
        })
    }

    /// `one;\n` from `a.sql`, `--\n` generated, `two\nthree` from `b.sql`:
    /// bytes 0..5, 5..8 and 8..17 of the produced text.
    fn joined() -> (SourceMap, FileId, FileId, FileId) {
        let mut map = SourceMap::new();
        let a = map.add("a.sql", "one;\n").unwrap();
        let b = map.add("b.sql", "two\nthree").unwrap();
        let joined = map
            .produce(
                "joined",
                [
                    Piece::Original(span(a, 0, 5)),
                    Piece::Generated("--\n".to_owned()),
                    Piece::Original(span(b, 0, 9)),
                ],
            )
            .unwrap();
        (map, a, b, joined)
    }

    #[test]
    fn a_span_inside_a_piece_maps_to_its_original_file() {
        let (map, a, b, joined) = joined();
        assert_eq!(map.file(joined).unwrap().text(), "one;\n--\ntwo\nthree");
        assert_eq!(map.resolve(span(joined, 0, 3)), whole(span(a, 0, 3)));
        let three = map.resolve(span(joined, 12, 17)).unwrap();
        assert_eq!(Some(three), whole(span(b, 4, 9)));
        assert_eq!(map.line_col(three.span), Some(LineCol { line: 1, col: 0 }));
    }

    #[test]
    fn a_span_in_a_file_that_was_not_produced_is_its_own_location() {
        let (map, a, _, _) = joined();
        assert_eq!(map.resolve(span(a, 1, 4)), whole(span(a, 1, 4)));
        assert_eq!(map.resolve(span(FileId(9), 0, 1)), None);
    }

    #[test]
    fn a_span_in_generated_text_stays_in_the_produced_source() {
        let (map, _, _, joined) = joined();
        assert_eq!(map.resolve(span(joined, 5, 7)), whole(span(joined, 5, 7)));
        assert_eq!(map.resolve(span(joined, 6, 6)), whole(span(joined, 6, 6)));
    }

    #[test]
    fn a_span_that_crosses_pieces_keeps_the_part_in_its_first_piece() {
        let (map, a, _, joined) = joined();
        assert_eq!(map.resolve(span(joined, 3, 10)), cut(span(a, 3, 5)));
        assert_eq!(map.resolve(span(joined, 6, 10)), cut(span(joined, 6, 8)));
    }

    #[test]
    fn an_empty_span_on_a_boundary_belongs_to_the_original_that_ends_there() {
        let mut map = SourceMap::new();
        let a = map.add("a.sql", "ab").unwrap();
        let b = map.add("b.sql", "cd").unwrap();
        let joined = map
            .produce(
                "joined",
                [
                    Piece::Original(span(a, 0, 2)),
                    Piece::Original(span(b, 0, 2)),
                    Piece::Generated("-".to_owned()),
                    Piece::Original(span(a, 1, 2)),
                ],
            )
            .unwrap();
        for (at, expected) in [
            (0, span(a, 0, 0)),
            (2, span(a, 2, 2)),
            (4, span(b, 2, 2)),
            // Generated text ends here, so the original that starts here has it.
            (5, span(a, 1, 1)),
            (6, span(a, 2, 2)),
        ] {
            assert_eq!(map.resolve(span(joined, at, at)), whole(expected), "{at}");
        }
    }

    #[test]
    fn a_piece_of_a_produced_source_maps_all_the_way_down() {
        let (mut map, a, b, joined) = joined();
        let outer = map
            .produce(
                "outer",
                [
                    Piece::Generated("x".to_owned()),
                    Piece::Original(span(joined, 3, 12)),
                ],
            )
            .unwrap();
        assert_eq!(map.file(outer).unwrap().text(), "x;\n--\ntwo\n");
        assert_eq!(map.resolve(span(outer, 1, 2)), whole(span(a, 3, 4)));
        assert_eq!(map.resolve(span(outer, 6, 9)), whole(span(b, 0, 3)));
        assert_eq!(map.resolve(span(outer, 3, 5)), whole(span(joined, 5, 7)));
        // One piece of `outer`, but two of `joined`.
        assert_eq!(map.resolve(span(outer, 1, 7)), cut(span(a, 3, 5)));
        // Between text generated for `joined` and `b.sql`, as in `joined` itself.
        assert_eq!(map.resolve(span(outer, 6, 6)), whole(span(b, 0, 0)));
    }

    #[test]
    fn an_empty_span_at_the_edge_of_a_piece_never_leaves_what_was_copied() {
        let (mut map, a, b, joined) = joined();
        let plain = map
            .produce(
                "plain",
                [
                    Piece::Original(span(a, 0, 5)),
                    Piece::Original(span(b, 0, 9)),
                ],
            )
            .unwrap();
        // An empty piece copies nothing, wherever it is taken from.
        let nothing = map
            .produce("nothing", [Piece::Original(span(joined, 2, 2))])
            .unwrap();
        assert_eq!(map.resolve(span(nothing, 0, 0)), whole(span(nothing, 0, 0)));
        for (piece, at, expected) in [
            // Only `b.sql`, though `a.sql` ends where it starts.
            (span(plain, 5, 14), 0, span(b, 0, 0)),
            // Only `a.sql`, up to where `b.sql` starts.
            (span(plain, 0, 5), 5, span(a, 5, 5)),
            // Starts with text generated for `joined`, right after `a.sql`.
            (span(joined, 5, 17), 0, span(joined, 5, 5)),
            // Nothing but that generated text, right before `b.sql`.
            (span(joined, 5, 8), 0, span(joined, 5, 5)),
            (span(joined, 5, 8), 3, span(joined, 8, 8)),
        ] {
            let outer = map.produce("outer", [Piece::Original(piece)]).unwrap();
            assert_eq!(
                map.resolve(span(outer, at, at)),
                whole(expected),
                "{at} in {piece:?}"
            );
        }
    }

    #[test]
    fn a_span_past_the_end_or_inside_a_character_is_moved_not_a_panic() {
        let mut map = SourceMap::new();
        let a = map.add("a.sql", "é😀").unwrap();
        let copy = map
            .produce("copy", [Piece::Original(span(a, 0, 6))])
            .unwrap();
        for file in [a, copy] {
            assert_eq!(map.resolve(span(file, 1, 3)), whole(span(a, 0, 6)));
            assert_eq!(map.resolve(span(file, 4, 4)), whole(span(a, 2, 2)));
            assert_eq!(map.resolve(span(file, 2, 99)), whole(span(a, 2, 6)));
            assert_eq!(map.resolve(span(file, 50, 99)), whole(span(a, 6, 6)));
        }
    }

    #[test]
    fn a_source_produced_from_nothing_is_its_own_location() {
        let mut map = SourceMap::new();
        let a = map.add("a.sql", "").unwrap();
        for pieces in [Vec::new(), vec![Piece::Original(span(a, 0, 0))]] {
            let empty = map.produce("empty", pieces).unwrap();
            assert_eq!(map.resolve(span(empty, 0, 3)), whole(span(empty, 0, 0)));
        }
    }

    #[test]
    fn a_piece_that_is_not_text_of_a_known_file_is_refused() {
        let mut map = SourceMap::new();
        let a = map.add("a.sql", "é").unwrap();
        // The source being produced has no text yet, so it cannot be its own origin.
        let itself = FileId(1);
        assert_eq!(
            map.produce("p", [Piece::Original(span(itself, 0, 0))]),
            Err(SourceMapError::UnknownFile(itself))
        );
        for outside in [span(a, 0, 3), span(a, 0, 1), span(a, 1, 2)] {
            assert_eq!(
                map.produce("p", [Piece::Original(outside)]),
                Err(SourceMapError::PieceOutsideFile(outside))
            );
        }
        assert_eq!(map.len(), 1, "a refused source is not added");
    }

    /// A small deterministic generator (xorshift), so a failure repeats.
    struct Random(u64);

    impl Random {
        /// A number in `0..=max`.
        fn up_to(&mut self, max: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % (u64::try_from(max).unwrap() + 1)).unwrap()
        }

        fn text(&mut self, max: usize) -> String {
            const CHARS: [char; 7] = ['a', ' ', '\n', 'é', '日', '😀', '\u{301}'];
            (0..self.up_to(max))
                .map(|_| CHARS[self.up_to(CHARS.len() - 1)])
                .collect()
        }

        /// A random piece of `file`, on character boundaries.
        fn piece(&mut self, map: &SourceMap, file: FileId) -> Piece {
            let text = map.file(file).unwrap().text();
            let boundaries: Vec<u32> = (0..=text.len())
                .filter(|&at| text.is_char_boundary(at))
                .map(|at| u32::try_from(at).unwrap())
                .collect();
            let one = boundaries[self.up_to(boundaries.len() - 1)];
            let two = boundaries[self.up_to(boundaries.len() - 1)];
            Piece::Original(span(file, one.min(two), one.max(two)))
        }
    }

    #[test]
    fn every_span_of_generated_sources_lands_on_characters_of_its_file() {
        let mut random = Random(0x9e37_79b9_7f4a_7c15);
        let (mut mapped_away, mut cuts) = (0, 0);
        for _ in 0..300 {
            let mut map = SourceMap::new();
            // For every source, where each of its bytes was first written. Worked out from the
            // pieces alone, byte by byte, so that it can judge what `resolve` says.
            let mut written: Vec<Vec<(FileId, usize)>> = Vec::new();
            for name in ["a.sql", "b.sql", "c.sql"] {
                let text = random.text(8);
                let bytes = text.len();
                let file = map.add(name, text).unwrap();
                written.push((0..bytes).map(|at| (file, at)).collect());
            }
            // The later sources may be made from the earlier produced ones.
            for name in ["first", "second", "third"] {
                let pieces: Vec<Piece> = (0..random.up_to(5))
                    .map(|_| {
                        if random.up_to(3) == 0 {
                            Piece::Generated(random.text(3))
                        } else {
                            let file = FileId(u32::try_from(random.up_to(map.len() - 1)).unwrap());
                            random.piece(&map, file)
                        }
                    })
                    .collect();
                let file = FileId(u32::try_from(map.len()).unwrap());
                let mut bytes = Vec::new();
                for piece in &pieces {
                    match piece {
                        Piece::Generated(text) => {
                            let start = bytes.len();
                            bytes.extend((0..text.len()).map(|at| (file, start + at)));
                        }
                        Piece::Original(Span { file, range }) => {
                            let source = &written[usize::try_from(file.0).unwrap()];
                            bytes.extend(&source[Range::<usize>::from(*range)]);
                        }
                    }
                }
                written.push(bytes);
                assert_eq!(map.produce(name, pieces), Ok(file));
            }
            for id in 0..u32::try_from(map.len()).unwrap() {
                let text = map.file(FileId(id)).unwrap().text();
                let past = u32::try_from(text.len()).unwrap() + 2;
                for start in 0..=past {
                    for end in start..=past {
                        let from = span(FileId(id), start, end);
                        let to = map.resolve(from).unwrap();
                        let landed = map.file(to.span.file).unwrap().text();
                        let slice = landed.get(Range::<usize>::from(to.span.range));
                        let slice = slice.unwrap_or_else(|| panic!("{from:?} to {to:?}"));
                        mapped_away += usize::from(to.span.file != from.file);
                        cuts += usize::from(to.extent == Extent::CutAtPieceEnd);
                        let bytes = &written[usize::try_from(id).unwrap()];
                        let from_byte = usize::try_from(start).unwrap().min(text.len());
                        let to_file = to.span.file;
                        let to_byte = usize::from(to.span.range.start());
                        if slice.is_empty() {
                            // At the end of the byte before it or the start of the one after.
                            let after = from_byte
                                .checked_sub(1)
                                .map(|at| (bytes[at].0, bytes[at].1 + 1));
                            let before = bytes.get(from_byte).copied();
                            let nothing = bytes.is_empty().then_some((FileId(id), 0));
                            let split = !text.is_char_boundary(from_byte);
                            assert!(
                                split
                                    || [after, before, nothing].contains(&Some((to_file, to_byte))),
                                "{from:?} to {to:?}"
                            );
                        } else if text.is_char_boundary(from_byte) {
                            for at in 0..slice.len() {
                                assert_eq!(
                                    bytes[from_byte + at],
                                    (to_file, to_byte + at),
                                    "{from:?} to {to:?}"
                                );
                            }
                        }
                        // Text that was asked for exactly comes back exactly, or as its start.
                        if let Some(asked) = text.get(Range::<usize>::from(from.range)) {
                            match to.extent {
                                Extent::Whole => assert_eq!(asked, slice, "{from:?} to {to:?}"),
                                Extent::CutAtPieceEnd => assert!(
                                    !slice.is_empty() && asked.starts_with(slice) && asked != slice,
                                    "{from:?} to {to:?}"
                                ),
                            }
                        }
                    }
                }
            }
        }
        assert!(mapped_away > 1_000 && cuts > 1_000, "{mapped_away} {cuts}");
    }

    #[test]
    fn errors_say_which_piece_was_refused() {
        assert_eq!(
            SourceMapError::UnknownFile(FileId(4)).to_string(),
            "a piece names a source that is not registered (number 4)"
        );
        assert_eq!(
            SourceMapError::PieceOutsideFile(span(FileId(4), 2, 9)).to_string(),
            "a piece (bytes 2..9 of source number 4) is not text of its source"
        );
    }
}
