//! Parse errors and their `miette` diagnostic rendering.

use chronicle_lexer::{LexError, SourceTooLarge, TextRange, TextSize};
use miette::{Diagnostic, LabeledSpan, Severity, SourceSpan};
use std::{error::Error, fmt};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub span: TextRange,
    pub expected: Option<&'static str>,
    pub found: Option<String>,
    pub message: String,
    pub(crate) label: String,
    pub(crate) help: Option<String>,
}

impl ParseError {
    pub(crate) fn expected(expected: &'static str, span: TextRange, found: Option<&str>) -> Self {
        let message = match found {
            Some(found) => format!("expected {expected}, found `{found}`"),
            None => format!("expected {expected}, found end of input"),
        };
        Self {
            span,
            expected: Some(expected),
            found: found.map(str::to_owned),
            message,
            label: format!("expected {expected}"),
            help: found
                .is_none()
                .then(|| "add the missing syntax here".to_owned()),
        }
    }

    pub(crate) fn expected_with_help(
        expected: &'static str,
        span: TextRange,
        found: Option<&str>,
        help: &'static str,
    ) -> Self {
        let mut error = Self::expected(expected, span, found);
        error.help = Some(help.to_owned());
        error
    }

    /// The source cannot be indexed with Rowan's `u32` offsets, so nothing was parsed.
    pub(crate) fn source_too_large(error: SourceTooLarge) -> Self {
        Self {
            span: TextRange::empty(TextSize::from(0)),
            expected: None,
            found: None,
            message: error.to_string(),
            label: "source is too large to index".to_owned(),
            help: None,
        }
    }

    pub(crate) fn lexical(error: LexError) -> Self {
        let (message, label) = match error.kind {
            chronicle_lexer::LexErrorKind::UnexpectedCharacter => {
                ("unexpected character", "not a recognized SQL token")
            }
            chronicle_lexer::LexErrorKind::UnterminatedString => (
                "unterminated string literal",
                "string starts here but is not closed",
            ),
            chronicle_lexer::LexErrorKind::UnterminatedQuotedIdentifier => (
                "unterminated quoted identifier",
                "quoted identifier starts here but is not closed",
            ),
            chronicle_lexer::LexErrorKind::UnterminatedBlockComment => (
                "unterminated block comment",
                "comment starts here but is not closed",
            ),
            chronicle_lexer::LexErrorKind::UnterminatedDollarString => (
                "unterminated dollar-quoted string",
                "string starts here but is not closed",
            ),
        };
        Self {
            span: error.span,
            expected: None,
            found: None,
            message: message.to_owned(),
            label: label.to_owned(),
            help: None,
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for ParseError {}

impl Diagnostic for ParseError {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(String::from("chronicle::parse::syntax")))
    }

    fn severity(&self) -> Option<Severity> {
        Some(Severity::Error)
    }

    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        self.help.as_ref().map(|help| {
            let help: Box<dyn fmt::Display + 'a> = Box::new(help.clone());
            help
        })
    }

    fn labels(&self) -> Option<Box<dyn Iterator<Item = LabeledSpan> + '_>> {
        let span = SourceSpan::new(
            usize::from(self.span.start()).into(),
            usize::from(self.span.len()),
        );
        let label = LabeledSpan::new_primary_with_span(Some(self.label.clone()), span);
        let labels: Box<dyn Iterator<Item = LabeledSpan> + '_> = Box::new(vec![label].into_iter());
        Some(labels)
    }
}
