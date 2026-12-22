//! Printing diagnostics: a source excerpt with every label underlined, then notes and fixes.

use crate::{Diagnostic, Label, LabelRole, Suggestion};
use chronicle_lexer::TextRange;
use std::fmt::Write as _;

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

/// `line:column`, one-based, the column counting bytes as spans do.
pub(crate) fn position(starts: &[usize], offset: usize) -> (usize, usize) {
    let line = line_of(starts, offset);
    (line + 1, offset - starts[line] + 1)
}

pub(crate) fn clamp(span: TextRange, source: &str) -> usize {
    usize::from(span.start()).min(source.len())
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
        let text = line_text(source, starts, line).replace('\t', " ");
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
    let start = usize::from(label.span.start()).min(source.len());
    let end = usize::from(label.span.end()).min(source.len());
    // Columns are in characters so the marker lines up under the text above it.
    let column = source[line_start..start.max(line_start)].chars().count();
    let end_in_line = end.min(line_start + text.len()).max(start);
    let width = source[start.min(source.len())..end_in_line]
        .chars()
        .count()
        .max(1);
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
    let text = line_text(&fixed, &line_starts(&fixed), 0).replace('\t', " ");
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
                                format!("    {}\n", line_text(&fixed, &starts, line))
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
