//! Turning a [`ParseError`] into a [`Diagnostic`]: labels on the source, notes, and fixes.
//!
//! The fixes are the part a person would otherwise work out by hand:
//!
//! - a misspelt keyword gets "did you mean" with the closest word the grammar expected,
//! - a missing closer is inserted where input ended or where the wrong token stood,
//! - a reserved word used as a name is quoted,
//! - a comma before a clause that needs an expression is removed,
//! - an unterminated string is closed.
//!
//! A fix that keeps the meaning for certain is [`Applicability::MachineApplicable`]; a guess is
//! [`Applicability::MaybeIncorrect`].

use super::{Expectation, FoundToken, Help, ParseError, ParseErrorKind, RelatedKind};
use chronicle_diagnostics::{closest_match, Applicability, Diagnostic, Edit, Label, Suggestion};
use chronicle_dialect::operator_form::Symbol;
use chronicle_dialect::spec::Terminal;
use chronicle_lexer::{LexErrorKind, TextRange, TextSize};

impl ParseError {
    /// This error as a diagnostic over `source`, the text it was parsed from.
    pub fn to_diagnostic(&self, source: &str) -> Diagnostic {
        let mut diagnostic = Diagnostic::error(self.code(), self.to_string())
            .with_label(Label::primary(self.span, self.label()));
        if let Some((span, kind)) = self.related {
            let text = match kind {
                RelatedKind::OpeningDelimiter(delimiter) => {
                    format!("this `{}` is not closed", delimiter.open())
                }
                RelatedKind::FirstClause => "first used here".to_owned(),
                RelatedKind::LaterClause => "this comes first".to_owned(),
                RelatedKind::PreviousOperator => "chained after this".to_owned(),
            };
            diagnostic = diagnostic.with_label(Label::secondary(span, text));
        }
        let mut fixed = false;
        for suggestion in self.suggestions(source) {
            fixed = true;
            diagnostic = diagnostic.with_suggestion(suggestion);
        }
        match &self.help {
            // These two are the fix itself, already offered as an edit.
            Some(Help::QuoteReservedWord(_) | Help::CloseDelimiter(_)) if fixed => {}
            Some(help) => diagnostic = diagnostic.with_note(help.to_string()),
            None => {}
        }
        diagnostic
    }

    fn suggestions(&self, source: &str) -> Vec<Suggestion> {
        let mut out = Vec::new();
        match &self.kind {
            ParseErrorKind::UnclosedDelimiter { delimiter } => {
                out.push(insert_closer(delimiter.close(), self.span.start()));
            }
            ParseErrorKind::UnexpectedEof { expected } => {
                if let Some(closer) = expected_closer(expected) {
                    out.push(insert_closer(closer, self.span.start()));
                }
            }
            ParseErrorKind::UnexpectedToken { found, expected } => {
                if let Some(closer) = expected_closer(expected) {
                    // Directly after the last token, not after the whitespace before the stray one.
                    let before = source.get(..usize::from(self.span.start())).unwrap_or("");
                    let at =
                        TextSize::try_from(before.trim_end().len()).unwrap_or(self.span.start());
                    out.push(insert_closer(closer, at));
                }
                if let Some(suggestion) = self.misread_clause_word(expected, source) {
                    out.push(suggestion);
                }
                if let Some(suggestion) = self.did_you_mean(found, expected, source) {
                    out.push(suggestion);
                }
                if let Some(suggestion) = self.trailing_comma(expected, source) {
                    out.push(suggestion);
                }
            }
            ParseErrorKind::ReservedWordAsName { word } => {
                if let Some(text) = source.get(self.span_range()) {
                    out.push(Suggestion::new(
                        format!(
                            "`{word}` is a reserved word; quote it to use it as a name \
                             (the quote character depends on the dialect)"
                        ),
                        Applicability::MaybeIncorrect,
                        [Edit::replace(self.span, format!("\"{text}\""))],
                    ));
                }
            }
            ParseErrorKind::Lexical(LexErrorKind::UnterminatedString) => {
                if let Some(quote) = source.get(self.span_range()).and_then(|t| t.chars().next()) {
                    out.push(Suggestion::new(
                        format!("close the string with `{quote}`"),
                        Applicability::MaybeIncorrect,
                        [Edit::insert(self.span.end(), quote.to_string())],
                    ));
                }
            }
            _ => {}
        }
        out
    }

    fn span_range(&self) -> std::ops::Range<usize> {
        usize::from(self.span.start())..usize::from(self.span.end())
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
            [Edit::replace(self.span, best)],
        ))
    }

    /// `SELECT x FORM t`: the misspelt clause word was read as an alias, so the error is at the
    /// token after it. If the word before the error is close to a clause word, say so.
    fn misread_clause_word(&self, expected: &Expectation, source: &str) -> Option<Suggestion> {
        if !matches!(expected, Expectation::StatementEnd | Expectation::OneOf(_)) {
            return None;
        }
        let before = source.get(..usize::from(self.span.start()))?.trim_end();
        let start = before
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |index| index + 1);
        let written = &before[start..];
        if written.is_empty() {
            return None;
        }
        let best = closest_match(written, CLAUSE_WORDS.iter().copied())?;
        let span = TextRange::new(
            TextSize::try_from(start).ok()?,
            TextSize::try_from(before.len()).ok()?,
        );
        Some(Suggestion::new(
            format!("`{written}` was read as a name; if you meant the keyword, write `{best}`"),
            Applicability::MaybeIncorrect,
            [Edit::replace(span, best)],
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
        let before = source.get(..usize::from(self.span.start()))?;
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

/// Words that begin the clauses of a query, for spotting a misspelling the grammar read as a name.
const CLAUSE_WORDS: &[&str] = &[
    "FROM",
    "WHERE",
    "GROUP",
    "HAVING",
    "ORDER",
    "LIMIT",
    "OFFSET",
    "UNION",
    "EXCEPT",
    "INTERSECT",
    "WINDOW",
    "JOIN",
    "INNER",
    "LEFT",
    "RIGHT",
    "FULL",
    "CROSS",
    "ON",
    "USING",
];

fn insert_closer(closer: Symbol, at: TextSize) -> Suggestion {
    Suggestion::new(
        format!("insert the missing `{}`", closer.text()),
        Applicability::MachineApplicable,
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
        Expectation::Keyword(keyword) => vec![keyword.to_string()],
        Expectation::Word(word) => vec![word.text().to_owned()],
        Expectation::OneOf(terminals) => terminals
            .iter()
            .filter_map(|terminal| match terminal {
                Terminal::Word(word) => Some(word.text().to_owned()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}
