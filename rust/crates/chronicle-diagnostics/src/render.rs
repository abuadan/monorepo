//! Printing diagnostics: a source excerpt with every label underlined, then notes and fixes.
//!
//! **Positions.** Every span is shown, whatever it holds. One past the end of the source is moved
//! to the end, because a finding with a wrong span must still reach the reader. One that starts or
//! ends inside a character is widened to all of it.
//!
//! **Columns.** The two answer different questions, so they count different things:
//!
//! - The column in `line:column` counts UTF-8 bytes from the start of the line, one-based, as
//!   spans and `chronicle_source::LineCol` do. A tab is one, a combining accent its own bytes,
//!   and the `\r` of a `\r\n` belongs to the line it ends.
//! - The marker under an excerpt counts terminal cells (`unicode-width`), so that it stands under
//!   the text: `日` is two cells and a combining accent none. A tab, like any other control
//!   character, is drawn as one space. A marker is at least one cell wide: text with no width of
//!   its own is marked at the character it is drawn on, and a line ending just after the line.

use crate::{Diagnostic, Label, Suggestion};
use chronicle_source::{LineCol, LineIndex, SourceFile, SourceText, TextRange, TextSize};
use std::fmt::{self, Write as _};
use unicode_width::UnicodeWidthStr as _;

/// One line per diagnostic, `file:line:column: severity[code]: message`, for scripts and
/// terminals that want no excerpt.
pub fn render_short(diagnostics: &[Diagnostic], name: &str, source: &str) -> String {
    let source = SourceText::start_of(source);
    let lines = LineIndex::new(source);
    let view = View::new(name, source, &lines);
    fmt::from_fn(|f| {
        for diagnostic in diagnostics {
            let location = view.location(diagnostic.primary.span);
            writeln!(f, "{location}: {}", header(diagnostic))?;
        }
        Ok(())
    })
    .to_string()
}

/// A full report for each diagnostic: header, location, the source lines the labels are on with
/// each label underlined (`^` for the primary one, `-` for context), notes, and fixes.
pub fn render(diagnostics: &[Diagnostic], name: &str, source: &str) -> String {
    let source = SourceText::start_of(source);
    let lines = LineIndex::new(source);
    let view = View::new(name, source, &lines);
    fmt::from_fn(|f| {
        for diagnostic in diagnostics {
            render_one(f, diagnostic, view)?;
            f.write_char('\n')?;
        }
        Ok(())
    })
    .to_string()
}

fn render_one(f: &mut fmt::Formatter<'_>, diagnostic: &Diagnostic, view: View<'_>) -> fmt::Result {
    writeln!(f, "{}", header(diagnostic))?;
    let Diagnostic {
        primary, secondary, ..
    } = diagnostic;
    let labels = || std::iter::once(primary).chain(secondary);
    let gutter = gutter_for(labels().map(|label| view.line(label)).max());
    let pad = " ".repeat(gutter);

    writeln!(f, "{pad}--> {}", view.location(primary.span))?;
    excerpt(f, Some(primary), secondary, view, gutter)?;
    for note in &diagnostic.notes {
        writeln!(f, "{pad} = note: {note}")?;
    }
    for suggestion in &diagnostic.suggestions {
        render_suggestion(f, suggestion, view, &pad)?;
    }
    Ok(())
}

/// `severity[code]: message`.
pub(crate) fn header(diagnostic: &Diagnostic) -> impl fmt::Display + '_ {
    fmt::from_fn(|f| {
        let Diagnostic {
            severity,
            code,
            message,
            ..
        } = diagnostic;
        write!(f, "{severity}[{code}]: {message}")
    })
}

/// How wide the line numbers are when the last line shown is `last_line`, zero-based.
pub(crate) fn gutter_for(last_line: Option<u32>) -> usize {
    (last_line.unwrap_or(0).saturating_add(1)).to_string().len()
}

/// One source as the renderer reads it.
#[derive(Clone, Copy)]
pub(crate) struct View<'s> {
    name: &'s str,
    source: SourceText<'s>,
    lines: &'s LineIndex,
}

impl<'s> From<&'s SourceFile> for View<'s> {
    fn from(file: &'s SourceFile) -> Self {
        Self::new(file.name(), file.source_text(), file.line_index())
    }
}

impl<'s> View<'s> {
    fn new(name: &'s str, source: SourceText<'s>, lines: &'s LineIndex) -> Self {
        Self {
            name,
            source,
            lines,
        }
    }

    fn mark<'a>(self, label: &'a Label, marker: &'static str) -> Mark<'a> {
        let range = self.source.on_characters(label.span);
        Mark {
            label,
            marker,
            range,
            at: self.lines.nearest_line_col(range.start()),
        }
    }

    /// The zero-based line `label` is shown on.
    pub(crate) fn line(self, label: &Label) -> u32 {
        let start = self.source.on_characters(label.span).start();
        self.lines.nearest_line_col(start).line
    }

    /// `file:line:column` of the start of `span`.
    pub(crate) fn location(self, span: TextRange) -> impl fmt::Display + 's {
        let start = self.source.on_characters(span).start();
        let (line, column) = self.lines.nearest_line_col(start).one_based();
        fmt::from_fn(move |f| write!(f, "{}:{line}:{column}", self.name))
    }
}

/// A label and where it is in the source shown.
struct Mark<'a> {
    label: &'a Label,
    /// What underlines it.
    marker: &'static str,
    range: TextRange,
    /// Where `range` starts.
    at: LineCol,
}

impl Mark<'_> {
    /// The offset the line starts at.
    fn line_start(&self) -> TextSize {
        self.range.start() - TextSize::from(self.at.col)
    }
}

/// The first line of `text`, without its ending.
fn first_line(text: &str) -> &str {
    let line = text.split_once('\n').map_or(text, |(line, _)| line);
    line.trim_end_matches('\r')
}

/// A line, or the start of one, as it is drawn: every control character is one space.
fn drawn(text: &str) -> String {
    text.replace(char::is_control, " ")
}

/// The lines of the source that the labels are on, each label underlined below its line: `primary`,
/// if it is in this source, with `^`, and `secondary` with `-`.
pub(crate) fn excerpt(
    f: &mut fmt::Formatter<'_>,
    primary: Option<&Label>,
    secondary: &[Label],
    view: View<'_>,
    gutter: usize,
) -> fmt::Result {
    let pad = " ".repeat(gutter);
    let context = secondary.iter().map(|label| view.mark(label, "-"));
    let mut marks: Vec<Mark<'_>> = primary
        .map(|label| view.mark(label, "^"))
        .into_iter()
        .chain(context)
        .collect();
    marks.sort_by_key(|mark| mark.range.start());
    writeln!(f, "{pad} |")?;
    let mut previous: Option<u32> = None;
    for on_line in marks.chunk_by(|a, b| a.at.line == b.at.line) {
        let Some(first) = on_line.first() else {
            continue;
        };
        let (number, _) = first.at.one_based();
        if previous.is_some_and(|before| number > before.saturating_add(1)) {
            writeln!(f, "{pad}...")?;
        }
        let rest = view.source.as_str().get(usize::from(first.line_start())..);
        let text = first_line(rest.unwrap_or_default());
        writeln!(f, "{number:>gutter$} | {}", drawn(text))?;
        for mark in on_line {
            underline(f, mark, text, &pad)?;
        }
        previous = Some(number);
    }
    Ok(())
}

/// The marker of `mark` under `text`, the line it is on.
fn underline(f: &mut fmt::Formatter<'_>, mark: &Mark<'_>, text: &str, pad: &str) -> fmt::Result {
    let in_line = |offset: TextSize| usize::from(offset - mark.line_start()).min(text.len());
    let (start, end) = (in_line(mark.range.start()), in_line(mark.range.end()));
    // The cells the line takes up to a byte of it.
    let cells = |end: usize| drawn(text.get(..end).unwrap_or(text)).width();
    let (mut column, end_column) = (cells(start), cells(end));
    if start < end {
        // Text with no width is drawn on the character before it.
        column = column.min(end_column.saturating_sub(1));
    }
    let width = end_column.saturating_sub(column).max(1);
    let marker = mark.marker.repeat(width);
    write!(f, "{pad} | {}{marker}", " ".repeat(column))?;
    if let Some(message) = &mark.label.message {
        write!(f, " {message}")?;
    }
    f.write_char('\n')
}

pub(crate) fn render_suggestion(
    f: &mut fmt::Formatter<'_>,
    suggestion: &Suggestion,
    view: View<'_>,
    pad: &str,
) -> fmt::Result {
    writeln!(f, "{pad} = help: {}", suggestion.message)?;
    match first_line_fixed(suggestion, view) {
        Some(line) => writeln!(f, "{pad}   {line}"),
        None => Ok(()),
    }
}

/// The first line the edits of `suggestion` touch as it is once they are made, or `None` if they
/// do not fit the source.
fn first_line_fixed(suggestion: &Suggestion, view: View<'_>) -> Option<String> {
    let spans = || suggestion.edits.iter().map(|edit| edit.span);
    let first = spans().map(TextRange::start).min()?;
    let last = usize::from(spans().map(TextRange::end).max()?);
    // Only the lines the edits touch are fixed: the text before them stays as it is, so the line
    // the first edit starts on starts where it did.
    let source = view.source.as_str();
    let rest = source.get(last..)?;
    let start = first - TextSize::from(view.lines.line_col(first)?.col);
    let end = last + rest.find('\n').map_or(rest.len(), |index| index + 1);
    let fixed = suggestion.apply_within(source, usize::from(start)..end)?;
    #[cfg(test)]
    BYTES_FIXED.set(BYTES_FIXED.get() + fixed.len());
    Some(drawn(first_line(&fixed)))
}

#[cfg(test)]
thread_local! {
    /// How much text was built to show fixes.
    static BYTES_FIXED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Applicability, Code, Edit, Suggestion};

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    #[test]
    fn a_label_is_underlined_with_its_message() {
        let diagnostic = Diagnostic::error(
            Code::new("t::x"),
            "expected a name",
            Label::new(range(7, 11), "here"),
        );
        let text = render(&[diagnostic], "q.sql", "SELECT FROM t");
        assert!(text.contains("error[t::x]: expected a name"), "{text}");
        assert!(text.contains("--> q.sql:1:8"), "{text}");
        assert!(text.contains("1 | SELECT FROM t"), "{text}");
        assert!(text.contains("  |        ^^^^ here"), "{text}");
    }

    #[test]
    fn labels_on_different_lines_each_show_their_line() {
        let source = "SELECT (1,\n  2\nFROM t";
        let diagnostic = Diagnostic::error(
            Code::new("t::x"),
            "unclosed",
            Label::new(range(15, 19), "missing `)`"),
        )
        .with_secondary(Label::new(range(7, 8), "this is not closed"));
        let text = render(&[diagnostic], "q.sql", source);
        assert!(text.contains("1 | SELECT (1,"), "{text}");
        assert!(text.contains("3 | FROM t"), "{text}");
        assert!(text.contains("-"), "{text}");
        assert!(text.contains("..."), "{text}");
    }

    #[test]
    fn an_empty_span_gets_one_marker_and_a_fix_shows_its_result() {
        let source = "SELECT (1";
        let diagnostic = Diagnostic::error(
            Code::new("t::x"),
            "unclosed",
            Label::new(range(9, 9), "missing `)`"),
        )
        .with_suggestion(Suggestion::new(
            "close it",
            Applicability::MachineApplicable,
            [Edit::insert(9.into(), ")")],
        ));
        let text = render(&[diagnostic], "q.sql", source);
        assert!(text.contains("^ missing `)`"), "{text}");
        assert!(text.contains("= help: close it"), "{text}");
        assert!(text.contains("SELECT (1)"), "{text}");
    }

    /// What `render` shows of a primary label with no other text: the position, then the excerpt.
    fn pointed_at(source: &str, start: u32, end: u32) -> String {
        let label = Label {
            span: range(start, end),
            message: None,
        };
        let found = [Diagnostic::error(Code::new("t::x"), "m", label)];
        let text = render(&found, "q.sql", source);
        let (_, after) = text.split_once("--> q.sql:").unwrap();
        after.trim_end_matches('\n').to_owned()
    }

    #[test]
    fn a_span_inside_a_character_marks_the_whole_character() {
        assert_eq!(pointed_at("日本", 1, 2), "1:1\n  |\n1 | 日本\n  | ^^");
        assert_eq!(pointed_at("日本", 2, 4), "1:1\n  |\n1 | 日本\n  | ^^^^");
        assert_eq!(pointed_at("日本", 4, 4), "1:4\n  |\n1 | 日本\n  |   ^");
    }

    #[test]
    fn a_marker_is_as_wide_as_the_text_is_drawn() {
        // The number counts bytes, the marker cells: `日` is three bytes and two cells.
        assert_eq!(
            pointed_at("SELECT '日本', x", 17, 18),
            "1:18\n  |\n1 | SELECT '日本', x\n  |                ^"
        );
        // `e` and a combining accent are drawn in one cell, whichever of the two is named.
        for (start, end, column) in [(0, 3, 1), (0, 1, 1), (1, 3, 2)] {
            assert_eq!(
                pointed_at("e\u{301} x", start, end),
                format!("1:{column}\n  |\n1 | e\u{301} x\n  | ^")
            );
        }
        assert_eq!(
            pointed_at("e\u{301} x", 4, 5),
            "1:5\n  |\n1 | e\u{301} x\n  |   ^"
        );
    }

    #[test]
    fn a_tab_or_other_control_character_is_drawn_as_one_space() {
        assert_eq!(
            pointed_at("\tx\u{1b}[31m\ry", 9, 10),
            "1:10\n  |\n1 |  x [31m y\n  |          ^"
        );
    }

    #[test]
    fn a_span_in_a_line_ending_is_marked_just_after_the_line() {
        for at in 2..4 {
            assert_eq!(
                pointed_at("ab\r\ncd", at, at + 1),
                format!("1:{}\n  |\n1 | ab\n  |   ^", at + 1)
            );
        }
    }

    #[test]
    fn a_span_past_the_end_is_shown_at_the_end() {
        for (start, end) in [(2, 2), (2, 9), (7, 9), (9, 9)] {
            assert_eq!(pointed_at("ab", start, end), "1:3\n  |\n1 | ab\n  |   ^");
        }
        assert_eq!(pointed_at("ab", 1, 9), "1:2\n  |\n1 | ab\n  |  ^");
    }

    #[test]
    fn every_span_over_any_characters_renders_with_its_marker_under_its_line() {
        for source in [
            "日本\r\n😀",
            "\u{301}e\u{301}\u{302}\n\u{200b}x",
            "👨\u{200d}👩\u{200d}👧 ❤\u{fe0f}❤",
            "\ta\u{1b}\u{85}\rb\r\r\n\n",
            "لا\u{202e}é",
            "",
        ] {
            let length = u32::try_from(source.len()).unwrap();
            for start in 0..=length + 2 {
                for end in start..=length + 2 {
                    let text = pointed_at(source, start, end);
                    let mut rows = text.lines().skip(2);
                    let line = rows.next().unwrap().strip_prefix(['1', '2', '3']).unwrap();
                    let marker = rows.next().unwrap().strip_prefix("  | ").unwrap();
                    // One cell past the line is where something missing at its end is marked.
                    let widest = line.strip_prefix(" | ").unwrap().width() + 1;
                    assert!(marker.ends_with('^'), "{source:?} {start}..{end}\n{text}");
                    assert!(marker.len() <= widest, "{source:?} {start}..{end}\n{text}");
                }
            }
        }
    }

    #[test]
    fn short_form_is_one_line_per_diagnostic() {
        let diagnostics = [
            Diagnostic::error(Code::new("t::a"), "one", Label::new(range(7, 8), "x")),
            Diagnostic::warning(Code::new("t::b"), "two", Label::new(range(9, 13), "y")),
        ];
        let text = render_short(&diagnostics, "q.sql", "SELECT x\nFROM");
        assert_eq!(
            text,
            "q.sql:1:8: error[t::a]: one\nq.sql:2:1: warning[t::b]: two\n"
        );
    }

    fn fix(edits: impl IntoIterator<Item = Edit>) -> Diagnostic {
        Diagnostic::error(Code::new("t::x"), "wrong", Label::new(range(0, 0), "here"))
            .with_suggestion(Suggestion::new(
                "fix it",
                Applicability::MaybeIncorrect,
                edits,
            ))
    }

    #[test]
    fn twice_the_fixes_in_twice_the_lines_is_twice_the_work() {
        let work = |count: u32| {
            let source = "FROM ordrs\n".repeat(count as usize);
            let fixes: Vec<Diagnostic> = (0..count)
                .map(|line| {
                    fix([Edit::replace(
                        range(11 * line + 5, 11 * line + 10),
                        "orders",
                    )])
                })
                .collect();
            let before = BYTES_FIXED.get();
            let text = render(&fixes, "q.sql", &source);
            assert_eq!(text.matches("FROM orders\n").count(), count as usize);
            BYTES_FIXED.get() - before
        };
        let (once, twice) = (work(100), work(200));
        assert!(
            twice <= 2 * once,
            "{once} bytes built for 100 fixes, {twice} for 200"
        );
    }

    #[test]
    fn the_line_shown_is_the_line_of_the_whole_source_fixed() {
        for source in ["ab\ncd\r\n\nef", "ab\ncd\n", "é\nab", ""] {
            let length = u32::try_from(source.len()).unwrap();
            for start in 0..=length + 1 {
                for end in start..=length + 2 {
                    for replacement in ["", "X", "X\nY", "\n"] {
                        for second in [None, Some(end), Some(end + 2)] {
                            let edits = second
                                .map(|at| Edit::replace(range(at, at + 1), "Z"))
                                .into_iter()
                                .chain([Edit::replace(range(start, end), replacement)]);
                            let diagnostic = fix(edits);
                            let line = source.as_bytes()[..source.len().min(start as usize)]
                                .iter()
                                .filter(|&&byte| byte == b'\n')
                                .count();
                            let shown = diagnostic.suggestions[0].apply(source).map(|fixed| {
                                let shown = fixed.split('\n').nth(line).unwrap();
                                format!("    {}\n", drawn(shown.trim_end_matches('\r')))
                            });
                            let text = render(&[diagnostic], "q.sql", source);
                            let (_, after) = text.split_once("help: fix it\n").unwrap();
                            assert_eq!(
                                after.strip_suffix('\n').unwrap(),
                                shown.unwrap_or_default(),
                                "{source:?} {start}..{end} {replacement:?} {second:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}
