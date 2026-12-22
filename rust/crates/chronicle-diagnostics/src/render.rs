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

use crate::{Diagnostic, Label, LabelRole, Suggestion};
use chronicle_lexer::{TextRange, TextSize};
use chronicle_source::on_characters;
use std::fmt::Write as _;
use unicode_width::UnicodeWidthStr as _;

/// The start of each line of `source`, as byte offsets.
pub(crate) fn line_starts(source: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(source.match_indices('\n').map(|(index, _)| index + 1))
        .collect()
}

/// Zero-based line of a byte offset.
pub(crate) fn line_of(starts: &[usize], offset: usize) -> usize {
    starts.partition_point(|&start| start <= offset) - 1
}

fn line_text<'s>(source: &'s str, starts: &[usize], line: usize) -> &'s str {
    let start = starts[line];
    let end = starts.get(line + 1).map_or(source.len(), |next| *next);
    source[start..end].trim_end_matches(['\n', '\r'])
}

/// A line, or the start of one, as it is drawn: every control character is one space.
fn drawn(text: &str) -> String {
    text.replace(char::is_control, " ")
}

/// `line:column`, one-based, the column counting bytes as spans do.
pub(crate) fn position(starts: &[usize], offset: usize) -> (usize, usize) {
    let line = line_of(starts, offset);
    (line + 1, offset - starts[line] + 1)
}

pub(crate) fn clamp(span: TextRange, source: &str) -> usize {
    usize::from(on_characters(source, span).start())
}

/// One line per diagnostic, `file:line:column: severity[code]: message`, for scripts and
/// terminals that want no excerpt. A diagnostic with no label is placed at the start of the file.
pub fn render_short(diagnostics: &[Diagnostic], name: &str, source: &str) -> String {
    let starts = line_starts(source);
    let mut out = String::new();
    for diagnostic in diagnostics {
        let offset = diagnostic
            .primary_span()
            .map_or(0, |span| clamp(span, source));
        let (line, column) = position(&starts, offset);
        let _ = writeln!(
            out,
            "{name}:{line}:{column}: {}[{}]: {}",
            diagnostic.severity, diagnostic.code, diagnostic.message
        );
    }
    out
}

/// A full report for each diagnostic: header, location, the source lines the labels are on with
/// each label underlined (`^` for the primary one, `-` for context), notes, and fixes.
pub fn render(diagnostics: &[Diagnostic], name: &str, source: &str) -> String {
    let starts = line_starts(source);
    let mut out = String::new();
    for diagnostic in diagnostics {
        render_one(&mut out, diagnostic, name, source, &starts);
        out.push('\n');
    }
    out
}

fn render_one(
    out: &mut String,
    diagnostic: &Diagnostic,
    name: &str,
    source: &str,
    starts: &[usize],
) {
    let _ = writeln!(
        out,
        "{}[{}]: {}",
        diagnostic.severity, diagnostic.code, diagnostic.message
    );
    let last_line = diagnostic
        .labels
        .iter()
        .map(|label| line_of(starts, clamp(label.span, source)))
        .max()
        .unwrap_or(0);
    let gutter = (last_line + 1).to_string().len();
    let pad = " ".repeat(gutter);

    if let Some(span) = diagnostic.primary_span() {
        let (line, column) = position(starts, clamp(span, source));
        let _ = writeln!(out, "{pad}--> {name}:{line}:{column}");
    }
    if !diagnostic.labels.is_empty() {
        excerpt(out, &diagnostic.labels, source, starts, gutter);
    }
    for note in &diagnostic.notes {
        let _ = writeln!(out, "{pad} = note: {note}");
    }
    for suggestion in &diagnostic.suggestions {
        render_suggestion(out, suggestion, source, starts, &pad);
    }
}

/// The lines of `source` that `labels` are on, each label underlined below its line.
pub(crate) fn excerpt(
    out: &mut String,
    labels: &[Label],
    source: &str,
    starts: &[usize],
    gutter: usize,
) {
    let pad = " ".repeat(gutter);
    let mut by_line: Vec<(usize, &Label)> = labels
        .iter()
        .map(|label| (line_of(starts, clamp(label.span, source)), label))
        .collect();
    by_line.sort_by_key(|(line, label)| (*line, label.span.start()));
    let _ = writeln!(out, "{pad} |");
    let mut previous: Option<usize> = None;
    let mut index = 0;
    while index < by_line.len() {
        let line = by_line[index].0;
        if previous.is_some_and(|before| line > before + 1) {
            let _ = writeln!(out, "{pad}...");
        }
        let text = drawn(line_text(source, starts, line));
        let _ = writeln!(out, "{:>gutter$} | {text}", line + 1);
        while index < by_line.len() && by_line[index].0 == line {
            underline(out, by_line[index].1, starts, source, line, &pad);
            index += 1;
        }
        previous = Some(line);
    }
}

fn underline(
    out: &mut String,
    label: &Label,
    starts: &[usize],
    source: &str,
    line: usize,
    pad: &str,
) {
    let line_start = starts[line];
    let text = line_text(source, starts, line);
    let span = on_characters(source, label.span);
    let in_line = |offset: TextSize| (usize::from(offset) - line_start).min(text.len());
    let (start, end) = (in_line(span.start()), in_line(span.end()));
    // The cells the line takes up to a byte of it.
    let cells = |end: usize| drawn(text.get(..end).unwrap_or(text)).width();
    let (mut column, end_column) = (cells(start), cells(end));
    if start < end {
        // Text with no width is drawn on the character before it.
        column = column.min(end_column.saturating_sub(1));
    }
    let width = end_column.saturating_sub(column).max(1);
    let marker = match label.role {
        LabelRole::Primary => '^',
        LabelRole::Secondary => '-',
    };
    let mut row = format!(
        "{pad} | {}{}",
        " ".repeat(column),
        marker.to_string().repeat(width)
    );
    if let Some(message) = &label.message {
        row.push(' ');
        row.push_str(message);
    }
    out.push_str(&row);
    out.push('\n');
}

pub(crate) fn render_suggestion(
    out: &mut String,
    suggestion: &Suggestion,
    source: &str,
    starts: &[usize],
    pad: &str,
) {
    let _ = writeln!(out, "{pad} = help: {}", suggestion.message);
    // Show the line the fix produces, when it touches one line only.
    let spans = || suggestion.edits.iter().map(|edit| edit.span);
    let (Some(first), Some(last)) = (
        spans().map(|span| usize::from(span.start())).min(),
        spans().map(|span| usize::from(span.end())).max(),
    ) else {
        return;
    };
    // Only the lines the edits touch are fixed: the text before them stays as it is, so the line
    // the first edit starts on starts where it did.
    let start = starts[line_of(starts, first.min(source.len()))];
    let end = starts
        .get(line_of(starts, last.min(source.len())) + 1)
        .map_or(source.len(), |next| *next);
    let Some(fixed) = suggestion.apply_within(source, start..end) else {
        return;
    };
    #[cfg(test)]
    BYTES_FIXED.set(BYTES_FIXED.get() + fixed.len());
    let text = drawn(line_text(&fixed, &line_starts(&fixed), 0));
    let _ = writeln!(out, "{pad}   {text}");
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
        let diagnostic = Diagnostic::error(Code::new("t::x"), "expected a name")
            .with_label(Label::primary(range(7, 11), "here"));
        let text = render(&[diagnostic], "q.sql", "SELECT FROM t");
        assert!(text.contains("error[t::x]: expected a name"), "{text}");
        assert!(text.contains("--> q.sql:1:8"), "{text}");
        assert!(text.contains("1 | SELECT FROM t"), "{text}");
        assert!(text.contains("  |        ^^^^ here"), "{text}");
    }

    #[test]
    fn labels_on_different_lines_each_show_their_line() {
        let source = "SELECT (1,\n  2\nFROM t";
        let diagnostic = Diagnostic::error(Code::new("t::x"), "unclosed")
            .with_label(Label::primary(range(15, 19), "missing `)`"))
            .with_label(Label::secondary(range(7, 8), "this is not closed"));
        let text = render(&[diagnostic], "q.sql", source);
        assert!(text.contains("1 | SELECT (1,"), "{text}");
        assert!(text.contains("3 | FROM t"), "{text}");
        assert!(text.contains("-"), "{text}");
        assert!(text.contains("..."), "{text}");
    }

    #[test]
    fn an_empty_span_gets_one_marker_and_a_fix_shows_its_result() {
        let source = "SELECT (1";
        let diagnostic = Diagnostic::error(Code::new("t::x"), "unclosed")
            .with_label(Label::primary(range(9, 9), "missing `)`"))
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
            message: None,
            ..Label::primary(range(start, end), "")
        };
        let found = [Diagnostic::error(Code::new("t::x"), "m").with_label(label)];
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
            Diagnostic::error(Code::new("t::a"), "one")
                .with_label(Label::primary(range(7, 8), "x")),
            Diagnostic::warning(Code::new("t::b"), "two"),
        ];
        let text = render_short(&diagnostics, "q.sql", "SELECT x\nFROM");
        assert_eq!(
            text,
            "q.sql:1:8: error[t::a]: one\nq.sql:1:1: warning[t::b]: two\n"
        );
    }

    fn fix(edits: impl IntoIterator<Item = Edit>) -> Diagnostic {
        Diagnostic::error(Code::new("t::x"), "wrong").with_suggestion(Suggestion::new(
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
                                let starts = line_starts(&fixed);
                                format!("    {}\n", drawn(line_text(&fixed, &starts, line)))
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
