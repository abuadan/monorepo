//! Turning a [`ParseError`] into a [`Diagnostic`]: labels on the source, notes, and fixes.
//!
//! The fixes are the part a person would otherwise work out by hand:
//!
//! - a misspelt keyword gets "did you mean" with the closest word the grammar expected,
//! - a missing closer is inserted where input ended or where the wrong token stood,
//! - a reserved word used as a name is quoted,
//! - a comma before a clause that needs an expression is removed,
//! - an unterminated string or quoted name is closed.
//!
//! A fix that keeps the meaning for certain is [`Applicability::MachineApplicable`]; a guess is
//! [`Applicability::MaybeIncorrect`].

use super::{Expectation, FoundToken, Help, Misread, ParseError, ParseErrorKind, RelatedKind};
use crate::operator_form::Symbol;
use crate::spec::Terminal;
use chronicle_diagnostics::{
    Applicability, Diagnostic, Edit, Label, Severity, Suggestion, closest_match,
};
use chronicle_lexer::{LexErrorKind, TextRange, TextSize};

impl ParseError {
    /// This error as a diagnostic over `source`, the text it was parsed from.
    pub fn to_diagnostic(&self, source: &str) -> Diagnostic {
        let label = self.label();
        let here = Label {
            span: self.0.span,
            message: (!label.is_empty()).then_some(label),
        };
        let severity = if self.is_not_supported_yet() {
            Severity::Warning
        } else {
            Severity::Error
        };
        let mut diagnostic = Diagnostic::new(self.code(), severity, self.to_string(), here);
        if let Some((span, kind)) = self.0.related {
            let text = match kind {
                RelatedKind::OpeningDelimiter(delimiter) => {
                    format!("this `{}` is not closed", delimiter.open())
                }
                RelatedKind::FirstClause => "first used here".to_owned(),
                RelatedKind::LaterClause => "this comes first".to_owned(),
                RelatedKind::PreviousOperator => "chained after this".to_owned(),
            };
            diagnostic = diagnostic.with_secondary(Label::new(span, text));
        }
        let mut fixed = false;
        for suggestion in self.suggestions(source) {
            fixed = true;
            diagnostic = diagnostic.with_suggestion(suggestion);
        }
        match &self.0.help {
            // These are the fix itself, already offered as an edit.
            Some(Help::QuoteReservedWord(_) | Help::CloseDelimiter(_) | Help::CloseQuote(_))
                if fixed => {}
            Some(help) => diagnostic = diagnostic.with_note(help.to_string()),
            None => {}
        }
        diagnostic
    }

    fn suggestions(&self, source: &str) -> Vec<Suggestion> {
        let mut out = Vec::new();
        match &self.0.kind {
            ParseErrorKind::UnclosedDelimiter { delimiter } => {
                out.push(insert_closer(delimiter.close(), self.0.span.start()));
            }
            ParseErrorKind::UnexpectedEof { expected } => {
                if let Some(closer) = expected_closer(expected) {
                    out.push(insert_closer(closer, self.0.span.start()));
                }
            }
            ParseErrorKind::UnexpectedToken { found, expected } => {
                if let Some(closer) = expected_closer(expected) {
                    // Directly after the last token, not after the whitespace before the stray one.
                    let before = source.get(..usize::from(self.0.span.start())).unwrap_or("");
                    let at =
                        TextSize::try_from(before.trim_end().len()).unwrap_or(self.0.span.start());
                    out.push(insert_closer(closer, at));
                }
                if let Some(suggestion) = self.misread_clause_word(source) {
                    out.push(suggestion);
                }
                if let Some(suggestion) = self.did_you_mean(found, expected, source) {
                    out.push(suggestion);
                }
                if let Some(suggestion) = self.trailing_comma(expected, source) {
                    out.push(suggestion);
                }
            }
            ParseErrorKind::ReservedWordAsName {
                word,
                quote: Some(quote),
            } => {
                if let Some(text) = source.get(self.span_range()) {
                    out.push(Suggestion::new(
                        format!("quote `{word}` as {}", quote.quote(text)),
                        Applicability::MaybeIncorrect,
                        [Edit::replace(self.0.span, quote.quote(text))],
                    ));
                }
            }
            ParseErrorKind::Lexical(kind) => {
                if let Some(Help::CloseQuote(closer)) = &self.0.help {
                    let what = if *kind == LexErrorKind::UnterminatedQuotedIdentifier {
                        "quoted identifier"
                    } else {
                        "string"
                    };
                    // Where the quote was meant to end is not known.
                    out.push(Suggestion::new(
                        format!("close the {what} with `{closer}`"),
                        Applicability::MaybeIncorrect,
                        [Edit::insert(self.0.span.end(), closer.as_ref())],
                    ));
                }
            }
            _ => {}
        }
        out
    }

    fn span_range(&self) -> std::ops::Range<usize> {
        usize::from(self.0.span.start())..usize::from(self.0.span.end())
    }

    /// The word that was written is close to one the grammar accepts here.
    fn did_you_mean(
        &self,
        found: &FoundToken,
        expected: &Expectation,
        source: &str,
    ) -> Option<Suggestion> {
        if !matches!(found, FoundToken::Identifier(_) | FoundToken::Keyword(_)) {
            return None;
        }
        let written = source.get(self.span_range())?;
        let candidates = expected_words(expected);
        let best = closest_match(written, candidates.iter().map(String::as_str))?;
        Some(Suggestion::new(
            format!("did you mean `{best}`?"),
            Applicability::MaybeIncorrect,
            [Edit::replace(self.0.span, best)],
        ))
    }

    /// `SELECT x FORM t`: the misspelt clause word was read as an alias, so the error is at the
    /// token after it. If the word before the error is close to a clause word, say so.
    fn misread_clause_word(&self, source: &str) -> Option<Suggestion> {
        let Misread { span, word } = self.0.misread.as_ref()?;
        let written = source.get(usize::from(span.start())..usize::from(span.end()))?;
        Some(Suggestion::new(
            format!("`{written}` was read as a name; if you meant the keyword, write `{word}`"),
            Applicability::MaybeIncorrect,
            [Edit::replace(*span, word.as_ref())],
        ))
    }

    /// `SELECT a, FROM t`: the comma promised another item.
    fn trailing_comma(&self, expected: &Expectation, source: &str) -> Option<Suggestion> {
        if !matches!(
            expected,
            Expectation::SelectItem
                | Expectation::Expression
                | Expectation::TableReference
                | Expectation::Name(_)
        ) {
            return None;
        }
        let before = source.get(..usize::from(self.0.span.start()))?;
        let trimmed = before.trim_end();
        if !trimmed.ends_with(',') {
            return None;
        }
        let comma = TextSize::try_from(trimmed.len() - 1).ok()?;
        Some(Suggestion::new(
            "remove the trailing comma",
            Applicability::MaybeIncorrect,
            [Edit::delete(TextRange::at(comma, 1.into()))],
        ))
    }
}

/// Insert the missing `closer`. Always a guess: that it is missing is known, but the brackets may
/// have been meant to end earlier, or what stands before the closer may be the mistake (`f(*, 1)`).
fn insert_closer(closer: Symbol, at: TextSize) -> Suggestion {
    Suggestion::new(
        format!("insert the missing `{}`", closer.text()),
        Applicability::MaybeIncorrect,
        [Edit::insert(at, closer.text())],
    )
}

/// The closing symbol the grammar wanted, when it wanted exactly a closer.
fn expected_closer(expected: &Expectation) -> Option<Symbol> {
    match expected {
        Expectation::Symbol(symbol @ (Symbol::RParen | Symbol::RBracket | Symbol::Gt)) => {
            Some(symbol.clone())
        }
        _ => None,
    }
}

/// The spellings of the words the grammar accepts at this point.
fn expected_words(expected: &Expectation) -> Vec<String> {
    match expected {
        Expectation::Word(word) => vec![word.text().to_owned()],
        Expectation::OneOf(terminals) | Expectation::Either { or: terminals, .. } => terminals
            .iter()
            .filter_map(|terminal| match terminal {
                Terminal::Word(word) => Some(word.text().to_owned()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}
