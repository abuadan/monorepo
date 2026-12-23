//! Diagnostics: what went wrong, where, and what to do about it.
//!
//! A [`Diagnostic`] is a stable [`Code`], a [`Severity`], a message, any number of [`Label`]s that
//! point at source (one primary, the rest secondary), notes, and [`Suggestion`]s. A suggestion is
//! one or more [`Edit`]s with an [`Applicability`], so an editor or `chronicle check --fix` can
//! apply the ones that are certain and only offer the others.
//!
//! The crate knows nothing about SQL or parsing. The parser turns its errors into diagnostics, a
//! later analysis stage will do the same for its findings, and [`render`] and [`render_short`]
//! print any of them the same way. [`render_mapped`] and [`render_mapped_short`] do so for a source
//! in a `SourceMap`, and show text that was produced from other files where it came from.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod mapped;
mod render;
mod suggest;

pub use mapped::{render_mapped, render_mapped_short};
pub use render::{render, render_short};
pub use suggest::{Spellings, closest_match};

use chronicle_source::{TextRange, TextSize};
use std::fmt;
use std::ops::Range;

/// How serious a diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A stable, documented identifier for a kind of diagnostic, such as
/// `chronicle::parse::unexpected_token`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Code(&'static str);

impl Code {
    pub const fn new(code: &'static str) -> Self {
        Self(code)
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// Whether a label is where the problem is or context for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelRole {
    Primary,
    Secondary,
}

/// A span of source with an optional message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub span: TextRange,
    pub role: LabelRole,
    pub message: Option<String>,
}

impl Label {
    pub fn primary(span: TextRange, message: impl Into<String>) -> Self {
        Self {
            span,
            role: LabelRole::Primary,
            message: Some(message.into()),
        }
    }

    pub fn secondary(span: TextRange, message: impl Into<String>) -> Self {
        Self {
            span,
            role: LabelRole::Secondary,
            message: Some(message.into()),
        }
    }
}

/// How sure a suggestion is to be right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Applicability {
    /// Applying it fixes the problem and keeps the meaning; a tool may apply it unasked.
    MachineApplicable,
    /// It is a good guess; show it and let a person decide.
    MaybeIncorrect,
}

/// Replace the text in `span` with `replacement`. An empty span inserts; an empty replacement
/// deletes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub span: TextRange,
    pub replacement: String,
}

impl Edit {
    pub fn replace(span: TextRange, replacement: impl Into<String>) -> Self {
        Self {
            span,
            replacement: replacement.into(),
        }
    }

    pub fn insert(at: TextSize, text: impl Into<String>) -> Self {
        Self::replace(TextRange::empty(at), text)
    }

    pub fn delete(span: TextRange) -> Self {
        Self::replace(span, "")
    }
}

/// A fix: what to say to the reader and the edits that make it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub message: String,
    pub edits: Vec<Edit>,
    pub applicability: Applicability,
}

impl Suggestion {
    pub fn new(
        message: impl Into<String>,
        applicability: Applicability,
        edits: impl IntoIterator<Item = Edit>,
    ) -> Self {
        Self {
            message: message.into(),
            edits: edits.into_iter().collect(),
            applicability,
        }
    }

    /// `source` with this suggestion's edits made, or `None` if they overlap, fall outside the
    /// source or split a character.
    pub fn apply(&self, source: &str) -> Option<String> {
        self.apply_within(source, 0..source.len())
    }

    /// The text of `window` in `source` with this suggestion's edits made, or `None` as for
    /// [`Suggestion::apply`] or if an edit falls outside the window.
    fn apply_within(&self, source: &str, window: Range<usize>) -> Option<String> {
        let mut edits: Vec<&Edit> = self.edits.iter().collect();
        edits.sort_by_key(|edit| (edit.span.start(), edit.span.end()));
        let mut result = String::with_capacity(window.len());
        let mut cursor = window.start;
        for edit in edits {
            let start = usize::from(edit.span.start());
            let end = usize::from(edit.span.end());
            if start < cursor || end > window.end {
                return None;
            }
            result.push_str(source.get(cursor..start)?);
            result.push_str(&edit.replacement);
            cursor = end;
            source.get(start..end)?;
        }
        result.push_str(source.get(cursor..window.end)?);
        Some(result)
    }
}

/// One finding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: Code,
    pub severity: Severity,
    pub message: String,
    /// The first primary label says where it is; the others add context.
    pub labels: Vec<Label>,
    /// Extra explanation, shown after the source.
    pub notes: Vec<String>,
    pub suggestions: Vec<Suggestion>,
}

impl Diagnostic {
    pub fn new(code: Code, severity: Severity, message: impl Into<String>) -> Self {
        Self {
            code,
            severity,
            message: message.into(),
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
        }
    }

    pub fn error(code: Code, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Error, message)
    }

    pub fn warning(code: Code, message: impl Into<String>) -> Self {
        Self::new(code, Severity::Warning, message)
    }

    pub fn with_label(mut self, label: Label) -> Self {
        self.labels.push(label);
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn with_suggestion(mut self, suggestion: Suggestion) -> Self {
        self.suggestions.push(suggestion);
        self
    }

    /// The span the diagnostic is about: the first primary label, else the first label.
    pub fn primary_span(&self) -> Option<TextRange> {
        self.labels
            .iter()
            .find(|label| label.role == LabelRole::Primary)
            .or_else(|| self.labels.first())
            .map(|label| label.span)
    }

    /// The suggestions a tool may apply without asking.
    pub fn machine_applicable(&self) -> impl Iterator<Item = &Suggestion> {
        self.suggestions
            .iter()
            .filter(|suggestion| suggestion.applicability == Applicability::MachineApplicable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    #[test]
    fn a_suggestion_applies_its_edits_in_any_order() {
        let suggestion = Suggestion::new(
            "close and rename",
            Applicability::MachineApplicable,
            [
                Edit::insert(9.into(), ")"),
                Edit::replace(range(0, 6), "select"),
            ],
        );
        assert_eq!(suggestion.apply("SELECT (1").as_deref(), Some("select (1)"));
    }

    #[test]
    fn overlapping_or_out_of_range_edits_do_not_apply() {
        let overlapping = Suggestion::new(
            "x",
            Applicability::MaybeIncorrect,
            [Edit::delete(range(0, 4)), Edit::delete(range(2, 6))],
        );
        assert_eq!(overlapping.apply("abcdefgh"), None);
        let outside = Suggestion::new(
            "x",
            Applicability::MaybeIncorrect,
            [Edit::delete(range(5, 20))],
        );
        assert_eq!(outside.apply("abcdefgh"), None);
        let split = Suggestion::new(
            "x",
            Applicability::MaybeIncorrect,
            [Edit::delete(range(1, 2))],
        );
        assert_eq!(split.apply("é"), None);
    }

    #[test]
    fn the_primary_span_is_the_first_primary_label() {
        let diagnostic = Diagnostic::error(Code::new("test::a"), "m")
            .with_label(Label::secondary(range(0, 1), "context"))
            .with_label(Label::primary(range(4, 6), "here"));
        assert_eq!(diagnostic.primary_span(), Some(range(4, 6)));
    }
}
