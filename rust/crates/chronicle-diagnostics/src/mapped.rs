//! Printing diagnostics about a source in a [`SourceMap`], each label where its text came from.

use crate::{
    Diagnostic, Edit, Label, Suggestion,
    render::{View, excerpt, gutter_for, header, render, render_short, render_suggestion},
};
use chronicle_source::TextRange;
use chronicle_source::{Extent, FileId, MappedSpan, SourceFile, SourceMap, Span};
use std::{
    fmt::{self, Write as _},
    ops::Range,
};

/// The name printed for a file the map does not hold.
const UNKNOWN_SOURCE: &str = "<unknown source>";

/// [`render`](crate::render) for diagnostics about `file`, a source in `map`.
///
/// Text copied from another file is shown there: the excerpt, line and column are the original's.
/// Labels in files other than the primary label's follow under `:::`. A label over text from
/// several places shows the part in the first, with a note. A `file` the map does not hold is
/// printed as `<unknown source>`, so that no finding is lost.
pub fn render_mapped(diagnostics: &[Diagnostic], map: &SourceMap, file: FileId) -> String {
    let Some(origins) = Origins::new(map, file) else {
        return render(diagnostics, UNKNOWN_SOURCE, "");
    };
    fmt::from_fn(|f| {
        for diagnostic in diagnostics {
            render_one(f, diagnostic, &origins)?;
            f.write_char('\n')?;
        }
        Ok(())
    })
    .to_string()
}

/// [`render_short`](crate::render_short) for diagnostics about `file`, a source in `map`, each at
/// its place in the original file.
pub fn render_mapped_short(diagnostics: &[Diagnostic], map: &SourceMap, file: FileId) -> String {
    let Some(origins) = Origins::new(map, file) else {
        return render_short(diagnostics, UNKNOWN_SOURCE, "");
    };
    fmt::from_fn(|f| {
        for diagnostic in diagnostics {
            let at = origins.resolve(diagnostic.primary.span).span;
            let location = origins.view(at.file).location(at.range);
            writeln!(f, "{location}: {}", header(diagnostic))?;
        }
        Ok(())
    })
    .to_string()
}

/// The way from spans of one source to the files its text came from.
struct Origins<'m> {
    map: &'m SourceMap,
    file: FileId,
    /// What `file` names.
    source: &'m SourceFile,
}

impl<'m> Origins<'m> {
    /// `None` if `map` does not hold `file`.
    fn new(map: &'m SourceMap, file: FileId) -> Option<Self> {
        let source = map.file(file)?;
        Some(Self { map, file, source })
    }

    fn resolve(&self, range: TextRange) -> MappedSpan {
        let span = Span {
            file: self.file,
            range,
        };
        self.map.resolve(span).unwrap_or(MappedSpan {
            span,
            extent: Extent::Whole,
        })
    }

    /// `file` as the renderer reads it. Every file [`resolve`](Self::resolve) gives is in the map.
    fn view(&self, file: FileId) -> View<'m> {
        self.map.file(file).unwrap_or(self.source).into()
    }

    /// The suggestion as edits of one original file, or `None` if no single copy of a file takes
    /// all of it, or an edit does not fit the source it is about.
    fn fix(&self, suggestion: &Suggestion) -> Option<(FileId, Suggestion)> {
        let text = self.source.text();
        let first = suggestion.edits.first()?.span;
        let target = self.resolve(first).span;
        // Generated text has no original to edit.
        if self.map.file(target.file)?.is_produced() {
            return None;
        }
        // How far a copy moved its text, the same for every span in it. Edits that moved
        // differently are in different copies, and the original is not edited as they are.
        let moved = |from: TextRange, to: TextRange| {
            i64::from(u32::from(to.start())) - i64::from(u32::from(from.start()))
        };
        let edits: Option<Vec<Edit>> = suggestion
            .edits
            .iter()
            .map(|edit| {
                // `resolve` moves a span that does not fit; an edit must be refused instead.
                text.get(Range::<usize>::from(edit.span))?;
                let MappedSpan { span, extent } = self.resolve(edit.span);
                (span.file == target.file
                    && extent == Extent::Whole
                    && moved(edit.span, span.range) == moved(first, target.range))
                .then(|| Edit::replace(span.range, edit.replacement.clone()))
            })
            .collect();
        let fix = Suggestion::new(suggestion.message.clone(), suggestion.applicability, edits?);
        Some((target.file, fix))
    }
}

/// The labels of one diagnostic whose text came from one file, not the primary label's.
struct Place<'m> {
    file: FileId,
    view: View<'m>,
    /// Where the location line points: the first label in the file.
    at: TextRange,
    labels: Vec<Label>,
}

fn render_one(
    f: &mut fmt::Formatter<'_>,
    diagnostic: &Diagnostic,
    origins: &Origins<'_>,
) -> fmt::Result {
    writeln!(f, "{}", header(diagnostic))?;

    let mut cut = false;
    let mut original = |label: &Label| {
        let MappedSpan { span, extent } = origins.resolve(label.span);
        cut |= extent == Extent::CutAtPieceEnd;
        let label = Label {
            span: span.range,
            message: label.message.clone(),
        };
        (span.file, label)
    };
    let (home, primary) = original(&diagnostic.primary);
    let home_view = origins.view(home);
    // The secondary labels in the primary label's file, then those in each other file.
    let mut beside: Vec<Label> = Vec::new();
    let mut places: Vec<Place<'_>> = Vec::new();
    for (file, label) in diagnostic.secondary.iter().map(original) {
        if file == home {
            beside.push(label);
        } else if let Some(place) = places.iter_mut().find(|place| place.file == file) {
            place.labels.push(label);
        } else {
            places.push(Place {
                file,
                view: origins.view(file),
                at: label.span,
                labels: vec![label],
            });
        }
    }

    let at_home = std::iter::once(&primary).chain(&beside);
    let elsewhere = places
        .iter()
        .flat_map(|place| place.labels.iter().map(|label| place.view.line(label)));
    let last_line = at_home
        .map(|label| home_view.line(label))
        .chain(elsewhere)
        .max();
    let gutter = gutter_for(last_line);
    let pad = " ".repeat(gutter);

    writeln!(f, "{pad}--> {}", home_view.location(primary.span))?;
    excerpt(f, Some(&primary), &beside, home_view, gutter)?;
    for place in &places {
        writeln!(f, "{pad}::: {}", place.view.location(place.at))?;
        excerpt(f, None, &place.labels, place.view, gutter)?;
    }
    for note in &diagnostic.notes {
        writeln!(f, "{pad} = note: {note}")?;
    }
    if cut {
        writeln!(
            f,
            "{pad} = note: the marked text goes on into the next part of `{}`, which was put \
             together from several sources",
            origins.source.name()
        )?;
    }
    for suggestion in &diagnostic.suggestions {
        match origins.fix(suggestion) {
            Some((file, fix)) => render_suggestion(f, &fix, origins.view(file), &pad)?,
            None => writeln!(f, "{pad} = help: {}", suggestion.message)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{
        Applicability, Code, Diagnostic, Edit, Label, Suggestion, render, render_mapped,
        render_mapped_short, render_short,
    };
    use chronicle_source::TextRange;
    use chronicle_source::{FileId, Piece, SourceMap, Span};

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    fn error(message: &str, primary: Label) -> Diagnostic {
        Diagnostic::error(Code::new("t::x"), message, primary)
    }

    /// `a.sql` is `SELECT (1` (bytes 0..9 of the joined text), then a generated `;\n` (9..11),
    /// then `b.sql`, `SELECT x\nFORM t` (11..26).
    fn joined() -> (SourceMap, FileId) {
        let mut map = SourceMap::new();
        let a = map.add("a.sql", "SELECT (1").unwrap();
        let b = map.add("b.sql", "SELECT x\nFORM t").unwrap();
        let whole = |file, end| {
            Piece::Original(Span {
                file,
                range: range(0, end),
            })
        };
        let pieces = [
            whole(a, 9),
            Piece::Generated(";\n".to_owned()),
            whole(b, 15),
        ];
        let joined = map.produce("joined", pieces).unwrap();
        (map, joined)
    }

    #[test]
    fn a_label_shows_the_original_file_its_position_and_its_line() {
        let (map, joined) = joined();
        let found = [error("misspelt", Label::new(range(20, 24), "here"))];
        assert_eq!(
            render_mapped(&found, &map, joined),
            "error[t::x]: misspelt\n \
             --> b.sql:2:1\n  |\n2 | FORM t\n  | ^^^^ here\n\n"
        );
        assert_eq!(
            render_mapped_short(&found, &map, joined),
            "b.sql:2:1: error[t::x]: misspelt\n"
        );
    }

    #[test]
    fn labels_in_two_files_each_show_their_own_file_the_primary_first() {
        let (map, joined) = joined();
        let found = [error("unclosed", Label::new(range(25, 26), "missing `)`"))
            .with_secondary(Label::new(range(7, 8), "opened here"))];
        assert_eq!(
            render_mapped(&found, &map, joined),
            "error[t::x]: unclosed\n \
             --> b.sql:2:6\n  |\n2 | FORM t\n  |      ^ missing `)`\n \
             ::: a.sql:1:8\n  |\n1 | SELECT (1\n  |        - opened here\n\n"
        );
    }

    #[test]
    fn a_label_that_crosses_files_is_cut_and_a_note_says_so() {
        let (map, joined) = joined();
        let found = [error("wide", Label::new(range(8, 17), "all this")).with_note("first")];
        assert_eq!(
            render_mapped(&found, &map, joined),
            "error[t::x]: wide\n \
             --> a.sql:1:9\n  |\n1 | SELECT (1\n  |         ^ all this\n  \
             = note: first\n  \
             = note: the marked text goes on into the next part of `joined`, \
             which was put together from several sources\n\n"
        );
    }

    #[test]
    fn a_label_in_generated_text_shows_the_produced_source() {
        let (map, joined) = joined();
        let found = [error("odd", Label::new(range(9, 10), "here"))];
        let text = render_mapped(&found, &map, joined);
        assert!(text.contains("--> joined:1:10\n"), "{text}");
        assert!(text.contains("1 | SELECT (1;\n"), "{text}");
    }

    #[test]
    fn a_fix_shows_its_line_only_when_one_original_file_takes_all_of_it() {
        let (map, joined) = joined();
        let fix = |edits: Vec<Edit>| {
            let found = [
                error("fixable", Label::new(range(20, 24), "here")).with_suggestion(
                    Suggestion::new("do this", Applicability::MachineApplicable, edits),
                ),
            ];
            render_mapped(&found, &map, joined)
        };
        let rename = Edit::replace(range(20, 24), "FROM");
        let close = Edit::insert(9.into(), ")");

        let text = fix(vec![rename.clone()]);
        assert!(
            text.ends_with("  = help: do this\n    FROM t\n\n"),
            "{text}"
        );
        // In a file other than the label's.
        let text = fix(vec![close.clone()]);
        assert!(
            text.ends_with("  = help: do this\n    SELECT (1)\n\n"),
            "{text}"
        );
        // Two files; text of two pieces; generated text.
        for edits in [
            vec![rename, close],
            vec![Edit::delete(range(8, 12))],
            vec![Edit::delete(range(9, 10))],
        ] {
            let text = fix(edits);
            assert!(text.ends_with("  = help: do this\n\n"), "{text}");
        }
    }

    #[test]
    fn an_edit_that_does_not_fit_shows_no_line_as_without_a_map() {
        for (source, edit) in [
            // Inside a character, and past the end.
            ("é", Edit::delete(range(1, 2))),
            ("abcdefgh", Edit::delete(range(5, 20))),
        ] {
            let found =
                [
                    error("fixable", Label::new(range(0, 2), "here")).with_suggestion(
                        Suggestion::new("do this", Applicability::MaybeIncorrect, [edit]),
                    ),
                ];
            let mut map = SourceMap::new();
            let file = map.add("q.sql", source).unwrap();
            let end = u32::try_from(source.len()).unwrap();
            let whole = Piece::Original(Span {
                file,
                range: range(0, end),
            });
            let copy = map.produce("copy", [whole]).unwrap();
            let expected = render(&found, "q.sql", source);
            assert!(expected.ends_with("  = help: do this\n\n"), "{expected}");
            assert_eq!(render_mapped(&found, &map, file), expected);
            assert_eq!(render_mapped(&found, &map, copy), expected);
        }
    }

    #[test]
    fn a_fix_over_two_copies_of_one_file_shows_no_line() {
        let mut map = SourceMap::new();
        let a = map.add("a.sql", "one two").unwrap();
        let whole = Piece::Original(Span {
            file: a,
            range: range(0, 7),
        });
        let twice = map.produce("twice", [whole.clone(), whole]).unwrap();
        let shown = |edits: Vec<Edit>| {
            let found =
                [
                    error("fixable", Label::new(range(0, 3), "here")).with_suggestion(
                        Suggestion::new("do this", Applicability::MaybeIncorrect, edits),
                    ),
                ];
            render_mapped(&found, &map, twice)
        };
        let one = Edit::replace(range(0, 3), "1");
        let text = shown(vec![one.clone(), Edit::replace(range(4, 7), "2")]);
        assert!(text.ends_with("  = help: do this\n    1 2\n\n"), "{text}");
        // `two` of the second copy.
        let text = shown(vec![one, Edit::replace(range(11, 14), "2")]);
        assert!(text.ends_with("  = help: do this\n\n"), "{text}");
    }

    #[test]
    fn a_file_that_was_not_produced_reads_as_it_does_without_a_map() {
        let source = "SELECT (é,\n  2\r\n\tFORM t";
        let mut map = SourceMap::new();
        map.add("other.sql", "x").unwrap();
        let file = map.add("q.sql", source).unwrap();
        let found = [
            error("two lines", Label::new(range(18, 22), "here"))
                .with_secondary(Label::new(range(7, 8), "opened"))
                .with_secondary(Label::new(range(8, 10), "same line"))
                .with_note("a note")
                .with_suggestion(Suggestion::new(
                    "rename",
                    Applicability::MaybeIncorrect,
                    [Edit::replace(range(18, 22), "FROM")],
                )),
            Diagnostic::warning(
                Code::new("t::y"),
                "no text",
                Label {
                    span: range(8, 10),
                    message: None,
                },
            )
            .with_note("alone"),
            error("at the end", Label::new(range(24, 24), "missing")),
            error("past the end", Label::new(range(90, 99), "gone")),
        ];
        assert_eq!(
            render_mapped(&found, &map, file),
            render(&found, "q.sql", source)
        );
        assert_eq!(
            render_mapped_short(&found, &map, file),
            render_short(&found, "q.sql", source)
        );
    }

    #[test]
    fn every_span_renders_whatever_characters_it_splits() {
        let mut map = SourceMap::new();
        let a = map.add("a.sql", "日本\r\n😀").unwrap();
        let whole = Piece::Original(Span {
            file: a,
            range: range(0, 12),
        });
        let produced = map.produce("p", [whole.clone(), whole]).unwrap();
        for file in [a, produced] {
            for start in 0..27 {
                for end in start..27 {
                    let found = [error("m", Label::new(range(start, end), "x"))];
                    assert!(render_mapped(&found, &map, file).contains("--> a.sql:"));
                    assert!(render_mapped_short(&found, &map, file).starts_with("a.sql:"));
                    let source = map.file(a).unwrap().text();
                    if file == a {
                        assert_eq!(
                            render_mapped(&found, &map, file),
                            render(&found, "a.sql", source)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_unknown_file_still_prints_the_finding() {
        let found = [error("lost", Label::new(range(3, 4), "here"))];
        // The map holds nothing, so an id from another one is unknown to it.
        let (_, unknown) = joined();
        let map = SourceMap::new();
        let text = render_mapped(&found, &map, unknown);
        assert!(text.starts_with("error[t::x]: lost\n"), "{text}");
        assert_eq!(
            render_mapped_short(&found, &map, unknown),
            "<unknown source>:1:1: error[t::x]: lost\n"
        );
    }
}
