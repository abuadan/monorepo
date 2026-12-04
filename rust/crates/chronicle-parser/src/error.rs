//! Parse errors: a typed kind plus an exact span, and their `miette` rendering.
//!
//! Rules this module follows (plan-implementation.md R1 to R11):
//!
//! - Fields are private. The span is derived from a token by the constructors, so a diagnostic can
//!   not point somewhere other than the thing it describes.
//! - Literal contents (strings, numbers, quoted identifiers) are never stored, so an error can be
//!   logged without leaking data. Keywords, punctuation and unquoted names may appear: they are
//!   schema, not data.
//! - Messages are built lazily in `Display`; the error stores facts, not text.

use crate::{Input, keywords::Keyword};
use chronicle_dialect::operator_form::{Symbol, Word};
pub use chronicle_dialect::spec::{NamePosition, Terminal};
use chronicle_lexer::{LexError, LexErrorKind, SourceTooLarge, TextRange, TextSize, Token};
use chronicle_syntax::SyntaxKind;
use miette::{Diagnostic, LabeledSpan, Severity, SourceSpan};
use std::{error::Error, fmt};

/// What went wrong, without the location (that is [`ParseError::span`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// The lexer flagged the token itself; the layer below owns the meaning.
    Lexical(LexErrorKind),
    UnexpectedToken {
        found: FoundToken,
        expected: Expectation,
    },
    /// Input ended where the grammar needed more.
    UnexpectedEof {
        expected: Expectation,
    },
    /// A delimiter was opened and input ended before it was closed. The opening one is a related
    /// span of the error.
    UnclosedDelimiter {
        delimiter: Delimiter,
    },
    /// A reserved word where a name was needed. `word` is the keyword spelling in upper case.
    ReservedWordAsName {
        word: Box<str>,
    },
    /// A clause that may appear once appeared again. The first one is the related span.
    DuplicateClause {
        clause: Box<str>,
    },
    /// A clause appeared after one that must come after it. That later clause is the related
    /// span.
    ClauseOutOfOrder {
        clause: Box<str>,
        must_precede: Box<str>,
    },
    /// A non-associative operator was chained (`a < b < c`). The earlier operator is the related
    /// span.
    NonAssociativeOperator {
        operator: Box<str>,
    },
    /// An operator that applies only to a function call followed something else (`1 OVER w`).
    OperatorNeedsCall {
        operator: Box<str>,
    },
    /// Constructs are nested more deeply than the parser will follow, which protects its stack.
    NestingTooDeep {
        limit: usize,
    },
    SourceTooLarge {
        len: usize,
    },
}

/// What the grammar wanted at this point.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Expectation {
    /// A statement: a query, or a form the dialect declares.
    Statement,
    SelectItem,
    TableReference,
    Expression,
    Name(NamePosition),
    Keyword(Keyword),
    /// A word that only some dialect knows (for example `QUALIFY`), spelled as that dialect spells it.
    Word(Word),
    /// A specific symbol: punctuation or an operator.
    Symbol(Symbol),
    /// A literal value: a number or a string.
    Literal,
    /// A size argument of a data type, such as the `10` in `numeric(10)`.
    TypeSize,
    /// Any of these words, symbols or tokens, from the first terminals of the alternatives. Empty
    /// means the alternatives do not begin with a terminal.
    OneOf(Box<[Terminal]>),
    /// Something a dialect describes in its own words, such as "a `@` name".
    Named(Box<str>),
    /// A `;` or the end of input, after a complete statement.
    StatementEnd,
}

/// A paired delimiter. More are added as the grammar grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Delimiter {
    Parenthesis,
}

impl Delimiter {
    pub const fn open(self) -> Symbol {
        match self {
            Self::Parenthesis => Symbol::LParen,
        }
    }

    pub const fn close(self) -> Symbol {
        match self {
            Self::Parenthesis => Symbol::RParen,
        }
    }
}

impl fmt::Display for Delimiter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Parenthesis => "parenthesis",
        })
    }
}

/// Why a second span is attached to an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RelatedKind {
    /// The opening delimiter that the error is about.
    OpeningDelimiter(Delimiter),
    /// The earlier occurrence of a clause that was repeated.
    FirstClause,
    /// The later clause that this one should have come before.
    LaterClause,
    /// The earlier operator that a chained one cannot follow.
    PreviousOperator,
}

impl fmt::Display for Expectation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Statement => f.write_str("a statement (such as SELECT, WITH or CREATE)"),
            Self::SelectItem => f.write_str("a select item"),
            Self::TableReference => f.write_str("a table reference"),
            Self::Expression => f.write_str("an expression"),
            Self::Name(position) => position.fmt(f),
            Self::Keyword(keyword) => write!(f, "keyword `{keyword}`"),
            Self::Word(word) => write!(f, "keyword `{}`", word.text()),
            Self::Symbol(symbol) => write!(f, "`{}`", symbol.text()),
            Self::Literal => f.write_str("a literal"),
            Self::TypeSize => f.write_str("a size"),
            Self::OneOf(terminals) if terminals.is_empty() => f.write_str("a valid alternative"),
            Self::OneOf(terminals) => {
                f.write_str("one of ")?;
                for (index, terminal) in terminals.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    match terminal {
                        Terminal::Word(word) => write!(f, "`{}`", word.text())?,
                        Terminal::Symbol(symbol) => write!(f, "`{}`", symbol.text())?,
                        Terminal::Token(name) => write!(f, "a `{name}` token")?,
                    }
                }
                Ok(())
            }
            Self::Named(description) => f.write_str(description),
            Self::StatementEnd => f.write_str("`;` or end of input"),
        }
    }
}

/// The token the parser found instead. Literal contents are never kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoundToken {
    /// A keyword in the parse's dialect, in upper case.
    Keyword(Word),
    /// An unquoted name, as written.
    Identifier(Box<str>),
    QuotedIdentifier,
    Number,
    String,
    /// Punctuation or an operator, as written.
    Symbol(Symbol),
    /// A parameter placeholder such as `$1` or `?`.
    Parameter,
    /// A dialect-specific token such as `@stage`.
    Custom,
    /// Word-like text that is neither a keyword nor a valid name or number, such as `1eg3`.
    Unrecognized,
}

impl FoundToken {
    pub(crate) fn describe<'a>(token: Token<'a>, input: &Input<'a>) -> Self {
        if token.kind() == chronicle_lexer::TokenKind::Custom && token.error().is_none() {
            return Self::Custom;
        }
        match input.syntax_kind(token) {
            SyntaxKind::Keyword => Self::Keyword(Word::other(token.text)),
            SyntaxKind::Identifier if input.is_identifier(token) => {
                Self::Identifier(token.text.into())
            }
            SyntaxKind::QuotedIdentifier => Self::QuotedIdentifier,
            SyntaxKind::Number => Self::Number,
            SyntaxKind::String => Self::String,
            SyntaxKind::Comma
            | SyntaxKind::Dot
            | SyntaxKind::Star
            | SyntaxKind::LParen
            | SyntaxKind::RParen
            | SyntaxKind::LBracket
            | SyntaxKind::RBracket
            | SyntaxKind::Semicolon
            | SyntaxKind::Operator => Self::Symbol(symbol_of(token.text)),
            SyntaxKind::Parameter => Self::Parameter,
            _ => Self::Unrecognized,
        }
    }
}

impl fmt::Display for FoundToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keyword(word) => write!(f, "keyword `{}`", word.text()),
            Self::Identifier(name) => write!(f, "`{name}`"),
            Self::QuotedIdentifier => f.write_str("a quoted identifier"),
            Self::Number => f.write_str("a number"),
            Self::String => f.write_str("a string literal"),
            Self::Symbol(symbol) => write!(f, "`{}`", symbol.text()),
            Self::Parameter => f.write_str("a parameter"),
            Self::Custom => f.write_str("a dialect-specific token"),
            Self::Unrecognized => f.write_str("unrecognized text"),
        }
    }
}

/// A suggestion shown under the error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Help {
    /// Quote the reserved word to use it as a name.
    QuoteReservedWord(Box<str>),
    /// Syntax is missing at the error position.
    AddMissing,
    /// Close the delimiter that was opened earlier.
    CloseDelimiter(Delimiter),
    Static(&'static str),
}

impl fmt::Display for Help {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QuoteReservedWord(word) => {
                write!(
                    f,
                    "`{word}` is a reserved word; quote it as \"{word}\" to use it as a name"
                )
            }
            Self::AddMissing => f.write_str("add the missing syntax here"),
            Self::CloseDelimiter(delimiter) => write!(f, "close it with `{}`", delimiter.close()),
            Self::Static(text) => f.write_str(text),
        }
    }
}

/// A stable, documented identifier for a kind of error, such as `chronicle::parse::unexpected_token`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ErrorCode(&'static str);

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    kind: ParseErrorKind,
    span: TextRange,
    help: Option<Help>,
    related: Option<(TextRange, RelatedKind)>,
    /// What to underline when `span` is zero-width: the last token before the gap. Rendering only.
    draw: Option<TextRange>,
}

impl ParseError {
    /// The parser found `token` where `expected` was needed. The span is the token.
    pub(crate) fn unexpected_token<'a>(
        token: Token<'a>,
        expected: Expectation,
        input: &Input<'a>,
    ) -> Self {
        Self {
            kind: ParseErrorKind::UnexpectedToken {
                found: FoundToken::describe(token, input),
                expected,
            },
            span: token.span,
            help: None,
            related: None,
            draw: None,
        }
    }

    /// Input ended where `expected` was needed. `after` is the last significant token consumed;
    /// the span is zero-width at its end, so it points at where syntax is missing, not after
    /// trailing whitespace or comments.
    pub(crate) fn unexpected_eof(after: Option<Token<'_>>, expected: Expectation) -> Self {
        let at = after.map_or(TextSize::from(0), |token| token.end());
        Self {
            kind: ParseErrorKind::UnexpectedEof { expected },
            span: TextRange::empty(at),
            help: Some(Help::AddMissing),
            related: None,
            draw: after.map(|token| token.span),
        }
    }

    /// `token` is a reserved word used as a name.
    pub(crate) fn reserved_word_as_name(token: Token<'_>) -> Self {
        let word: Box<str> = token.text.to_ascii_uppercase().into();
        Self {
            kind: ParseErrorKind::ReservedWordAsName { word: word.clone() },
            span: token.span,
            help: Some(Help::QuoteReservedWord(word)),
            related: None,
            draw: None,
        }
    }

    pub(crate) fn with_help(mut self, help: &'static str) -> Self {
        self.help = Some(Help::Static(help));
        self
    }

    /// `token` begins a second `clause` where one is allowed; `first` is where it began before.
    pub(crate) fn duplicate_clause(token: Token<'_>, clause: &str, first: TextRange) -> Self {
        Self {
            kind: ParseErrorKind::DuplicateClause {
                clause: clause.into(),
            },
            span: token.span,
            help: Some(Help::Static("remove one of the two clauses")),
            related: Some((first, RelatedKind::FirstClause)),
            draw: None,
        }
    }

    /// `token` begins `clause`, which must come before `must_precede`, already seen at `later`.
    pub(crate) fn clause_out_of_order(
        token: Token<'_>,
        clause: &str,
        must_precede: &str,
        later: TextRange,
    ) -> Self {
        Self {
            kind: ParseErrorKind::ClauseOutOfOrder {
                clause: clause.into(),
                must_precede: must_precede.into(),
            },
            span: token.span,
            help: Some(Help::Static(
                "move the clause to where the grammar expects it",
            )),
            related: Some((later, RelatedKind::LaterClause)),
            draw: None,
        }
    }

    /// `operator`, at `span`, chains after another operator of the same non-associative level,
    /// which began at `previous`.
    pub(crate) fn non_associative(operator: &str, span: TextRange, previous: TextRange) -> Self {
        Self {
            kind: ParseErrorKind::NonAssociativeOperator {
                operator: operator.into(),
            },
            span,
            help: Some(Help::Static(
                "add parentheses to say which comparison goes first",
            )),
            related: Some((previous, RelatedKind::PreviousOperator)),
            draw: None,
        }
    }

    /// `operator`, at `span`, needs a function call on its left.
    pub(crate) fn needs_call(operator: &str, span: TextRange) -> Self {
        Self {
            kind: ParseErrorKind::OperatorNeedsCall {
                operator: operator.into(),
            },
            span,
            help: Some(Help::Static("write a function call before this operator")),
            related: None,
            draw: None,
        }
    }

    /// Nesting passed `limit` at `span`.
    pub(crate) fn nesting_too_deep(limit: usize, span: TextRange) -> Self {
        Self {
            kind: ParseErrorKind::NestingTooDeep { limit },
            span,
            help: Some(Help::Static(
                "simplify the query, for example by splitting a deeply nested part into a CTE",
            )),
            related: None,
            draw: None,
        }
    }

    /// Attach the opening delimiter that this error is about as a second span.
    pub(crate) fn with_open_delimiter(mut self, open: TextRange, delimiter: Delimiter) -> Self {
        self.related = Some((open, RelatedKind::OpeningDelimiter(delimiter)));
        self
    }

    /// Input ended while `delimiter`, opened at `open`, was still open. `after` is the last
    /// significant token consumed; the span is zero-width at its end.
    pub(crate) fn unclosed_delimiter(
        delimiter: Delimiter,
        open: TextRange,
        after: Option<Token<'_>>,
    ) -> Self {
        let at = after.map_or(TextSize::from(0), |token| token.end());
        Self {
            kind: ParseErrorKind::UnclosedDelimiter { delimiter },
            span: TextRange::empty(at),
            help: Some(Help::CloseDelimiter(delimiter)),
            related: Some((open, RelatedKind::OpeningDelimiter(delimiter))),
            draw: after.map(|token| token.span),
        }
    }

    pub fn kind(&self) -> &ParseErrorKind {
        &self.kind
    }

    /// Half-open UTF-8 byte range in the original source.
    pub fn span(&self) -> TextRange {
        self.span
    }

    pub fn help(&self) -> Option<&Help> {
        self.help.as_ref()
    }

    /// Other places in the source this error is about, such as the unclosed `(`.
    pub fn related_spans(&self) -> impl Iterator<Item = TextRange> + '_ {
        self.related.iter().map(|(span, _)| *span)
    }

    /// Why the related span is attached, if there is one.
    pub fn related_kind(&self) -> Option<RelatedKind> {
        self.related.map(|(_, kind)| kind)
    }

    /// What the grammar wanted, if this error is about grammar.
    pub fn expected(&self) -> Option<&Expectation> {
        match &self.kind {
            ParseErrorKind::UnexpectedToken { expected, .. }
            | ParseErrorKind::UnexpectedEof { expected } => Some(expected),
            _ => None,
        }
    }

    /// The token that was found instead; `None` at end of input and for non-grammar errors.
    pub fn found(&self) -> Option<&FoundToken> {
        match &self.kind {
            ParseErrorKind::UnexpectedToken { found, .. } => Some(found),
            _ => None,
        }
    }

    pub fn code(&self) -> ErrorCode {
        ErrorCode(match &self.kind {
            ParseErrorKind::Lexical(LexErrorKind::UnexpectedCharacter) => {
                "chronicle::lex::unexpected_character"
            }
            ParseErrorKind::Lexical(LexErrorKind::UnterminatedString) => {
                "chronicle::lex::unterminated_string"
            }
            ParseErrorKind::Lexical(LexErrorKind::UnterminatedQuotedIdentifier) => {
                "chronicle::lex::unterminated_quoted_identifier"
            }
            ParseErrorKind::Lexical(LexErrorKind::UnterminatedBlockComment) => {
                "chronicle::lex::unterminated_block_comment"
            }
            ParseErrorKind::Lexical(LexErrorKind::UnterminatedDollarString) => {
                "chronicle::lex::unterminated_dollar_string"
            }
            ParseErrorKind::UnexpectedToken { .. } => "chronicle::parse::unexpected_token",
            ParseErrorKind::UnexpectedEof { .. } => "chronicle::parse::unexpected_eof",
            ParseErrorKind::UnclosedDelimiter { .. } => "chronicle::parse::unclosed_delimiter",
            ParseErrorKind::ReservedWordAsName { .. } => "chronicle::parse::reserved_word_as_name",
            ParseErrorKind::DuplicateClause { .. } => "chronicle::parse::duplicate_clause",
            ParseErrorKind::ClauseOutOfOrder { .. } => "chronicle::parse::clause_out_of_order",
            ParseErrorKind::NonAssociativeOperator { .. } => {
                "chronicle::parse::non_associative_operator"
            }
            ParseErrorKind::OperatorNeedsCall { .. } => "chronicle::parse::operator_needs_call",
            ParseErrorKind::NestingTooDeep { .. } => "chronicle::parse::nesting_too_deep",
            ParseErrorKind::SourceTooLarge { .. } => "chronicle::source::too_large",
        })
    }

    /// The short text under the primary span.
    fn label(&self) -> String {
        match &self.kind {
            ParseErrorKind::Lexical(LexErrorKind::UnexpectedCharacter) => {
                "not a recognized SQL token".to_owned()
            }
            ParseErrorKind::Lexical(LexErrorKind::UnterminatedBlockComment) => {
                "comment starts here but is not closed".to_owned()
            }
            ParseErrorKind::Lexical(LexErrorKind::UnterminatedQuotedIdentifier) => {
                "quoted identifier starts here but is not closed".to_owned()
            }
            ParseErrorKind::Lexical(_) => "string starts here but is not closed".to_owned(),
            ParseErrorKind::UnexpectedToken { expected, .. }
            | ParseErrorKind::UnexpectedEof { expected } => format!("expected {expected}"),
            ParseErrorKind::UnclosedDelimiter { delimiter } => {
                format!("missing `{}`", delimiter.close())
            }
            ParseErrorKind::ReservedWordAsName { .. } => "reserved word".to_owned(),
            ParseErrorKind::DuplicateClause { .. } => {
                "this clause appears more than once".to_owned()
            }
            ParseErrorKind::NonAssociativeOperator { .. } => {
                "this operator cannot be chained".to_owned()
            }
            ParseErrorKind::ClauseOutOfOrder { must_precede, .. } => {
                format!("this clause must come before `{must_precede}`")
            }
            ParseErrorKind::OperatorNeedsCall { .. } => {
                "needs a function call before it".to_owned()
            }
            ParseErrorKind::NestingTooDeep { .. } => "nested too deeply".to_owned(),
            ParseErrorKind::SourceTooLarge { .. } => "source is too large to index".to_owned(),
        }
    }
}

impl From<LexError> for ParseError {
    fn from(error: LexError) -> Self {
        Self {
            kind: ParseErrorKind::Lexical(error.kind),
            span: error.span,
            help: None,
            related: None,
            draw: None,
        }
    }
}

/// The source cannot be indexed with Rowan's `u32` offsets, so nothing was parsed.
impl From<SourceTooLarge> for ParseError {
    fn from(error: SourceTooLarge) -> Self {
        Self {
            kind: ParseErrorKind::SourceTooLarge { len: error.len },
            span: TextRange::empty(TextSize::from(0)),
            help: None,
            related: None,
            draw: None,
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ParseErrorKind::Lexical(kind) => kind.fmt(f),
            ParseErrorKind::UnexpectedToken { found, expected } => {
                write!(f, "expected {expected}, found {found}")
            }
            ParseErrorKind::UnexpectedEof { expected } => {
                write!(f, "expected {expected}, found end of input")
            }
            ParseErrorKind::UnclosedDelimiter { delimiter } => write!(f, "unclosed {delimiter}"),
            ParseErrorKind::ReservedWordAsName { word } => {
                write!(
                    f,
                    "`{word}` is a reserved word and cannot be used as a name"
                )
            }
            ParseErrorKind::DuplicateClause { clause } => {
                write!(f, "the `{clause}` clause appears more than once")
            }
            ParseErrorKind::NonAssociativeOperator { operator } => {
                write!(
                    f,
                    "`{operator}` cannot be chained with another operator of its kind"
                )
            }
            ParseErrorKind::OperatorNeedsCall { operator } => {
                write!(f, "`{operator}` applies only to a function call")
            }
            ParseErrorKind::ClauseOutOfOrder {
                clause,
                must_precede,
            } => write!(f, "the `{clause}` clause must come before `{must_precede}`"),
            ParseErrorKind::NestingTooDeep { limit } => {
                write!(f, "nesting is deeper than the supported limit of {limit}")
            }
            ParseErrorKind::SourceTooLarge { len } => {
                write!(
                    f,
                    "source is {len} bytes, which exceeds the supported maximum"
                )
            }
        }
    }
}

impl Error for ParseError {}

impl Diagnostic for ParseError {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(self.code()))
    }

    fn severity(&self) -> Option<Severity> {
        Some(Severity::Error)
    }

    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        self.help
            .as_ref()
            .map(|help| Box::new(help) as Box<dyn fmt::Display + 'a>)
    }

    fn labels(&self) -> Option<Box<dyn Iterator<Item = LabeledSpan> + '_>> {
        fn source_span(range: TextRange) -> SourceSpan {
            SourceSpan::new(usize::from(range.start()).into(), usize::from(range.len()))
        }
        let mut labels = Vec::with_capacity(3);
        match self.draw.filter(|_| self.span.is_empty()) {
            // miette draws nothing for a zero-width label, but takes the reported location from the
            // primary one. Keep the exact position there and put the text under the token before it.
            Some(drawn) => {
                labels.push(LabeledSpan::new_primary_with_span(
                    None,
                    source_span(self.span),
                ));
                labels.push(LabeledSpan::new_with_span(
                    Some(self.label()),
                    source_span(drawn),
                ));
            }
            None => labels.push(LabeledSpan::new_primary_with_span(
                Some(self.label()),
                source_span(self.span),
            )),
        }
        if let Some((span, kind)) = self.related {
            let text = match kind {
                RelatedKind::OpeningDelimiter(delimiter) => {
                    format!("this `{}` is not closed", delimiter.open())
                }
                RelatedKind::FirstClause => "first used here".to_owned(),
                RelatedKind::LaterClause => "this comes first".to_owned(),
                RelatedKind::PreviousOperator => "chained after this".to_owned(),
            };
            labels.push(LabeledSpan::new_with_span(Some(text), source_span(span)));
        }
        Some(Box::new(labels.into_iter()))
    }
}

/// One or more parse errors as a single error value. Never empty.
///
/// `parse` returns this so a caller that wants only the first error calls [`ParseErrors::first`],
/// and a caller that wants all of them iterates.
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseErrors(Vec<ParseError>);

/// A [`ParseErrors`] cannot be built from no errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmptyErrorList;

impl fmt::Display for EmptyErrorList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of parse errors cannot be empty")
    }
}

impl Error for EmptyErrorList {}

impl ParseErrors {
    pub fn first(&self) -> &ParseError {
        // Invariant: the list is never empty (it is only built by `TryFrom` and `From<ParseError>`).
        &self.0[0]
    }

    pub fn iter(&self) -> std::slice::Iter<'_, ParseError> {
        self.0.iter()
    }

    pub fn into_vec(self) -> Vec<ParseError> {
        self.0
    }
}

impl TryFrom<Vec<ParseError>> for ParseErrors {
    type Error = EmptyErrorList;

    fn try_from(errors: Vec<ParseError>) -> Result<Self, EmptyErrorList> {
        if errors.is_empty() {
            Err(EmptyErrorList)
        } else {
            Ok(Self(errors))
        }
    }
}

impl From<ParseError> for ParseErrors {
    fn from(error: ParseError) -> Self {
        Self(vec![error])
    }
}

impl IntoIterator for ParseErrors {
    type Item = ParseError;
    type IntoIter = std::vec::IntoIter<ParseError>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a ParseErrors {
    type Item = &'a ParseError;
    type IntoIter = std::slice::Iter<'a, ParseError>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl fmt::Display for ParseErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.len() - 1 {
            0 => self.first().fmt(f),
            more => write!(f, "{} (and {more} more)", self.first()),
        }
    }
}

impl Error for ParseErrors {}

/// The symbol a token is spelled as. The scanner only produces spellings a [`Symbol`] can name,
/// so the fallback is for a token it could not have made.
fn symbol_of(text: &str) -> Symbol {
    Symbol::from_text(text).unwrap_or_else(|| Symbol::Custom(text.into()))
}
