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
    /// A reserved word where a name was needed. `word` is the keyword spelling in upper case.
    ReservedWordAsName {
        word: Box<str>,
    },
    SourceTooLarge {
        len: usize,
    },
}

/// What the grammar wanted at this point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Expectation {
    /// A statement; only query statements are parsed today (plan W8 generalises this).
    QueryStatement,
    SelectItem,
    TableReference,
    Expression,
    Name(NamePosition),
    SetOperator,
    Keyword(Keyword),
    /// A specific punctuation token, spelled as it appears in SQL.
    Token(&'static str),
    EndOfInput,
}

/// The role a name plays, so messages and lints can say more than "a name".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NamePosition {
    Column,
    Table,
    Alias,
    CteName,
    Function,
    Schema,
}

impl fmt::Display for NamePosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Column => "a column name",
            Self::Table => "a table name",
            Self::Alias => "an alias",
            Self::CteName => "a common table expression name",
            Self::Function => "a function name",
            Self::Schema => "a schema name",
        })
    }
}

impl fmt::Display for Expectation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::QueryStatement => {
                f.write_str("a query statement (SELECT, WITH, or parenthesized query)")
            }
            Self::SelectItem => f.write_str("a select item"),
            Self::TableReference => f.write_str("a table reference"),
            Self::Expression => f.write_str("an expression"),
            Self::Name(position) => position.fmt(f),
            Self::SetOperator => f.write_str("a set operator"),
            Self::Keyword(keyword) => write!(f, "keyword `{keyword}`"),
            Self::Token(token) => write!(f, "`{token}`"),
            Self::EndOfInput => f.write_str("end of input"),
        }
    }
}

/// The token the parser found instead. Literal contents are never kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoundToken {
    /// A keyword in the parse's dialect, in upper case.
    Keyword(Box<str>),
    /// An unquoted name, as written.
    Identifier(Box<str>),
    QuotedIdentifier,
    Number,
    String,
    /// Punctuation or an operator, as written.
    Symbol(Box<str>),
    /// A dialect-specific token such as `@stage`.
    Custom,
    /// Word-like text that is neither a keyword nor a valid name or number, such as `1eg3`.
    Unrecognized,
}

impl FoundToken {
    pub(crate) fn describe<'a>(token: Token<'a>, input: &Input<'a>) -> Self {
        match input.syntax_kind(token) {
            SyntaxKind::Keyword => Self::Keyword(token.text.to_ascii_uppercase().into()),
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
            | SyntaxKind::Semicolon
            | SyntaxKind::Operator => Self::Symbol(token.text.into()),
            SyntaxKind::CustomToken => Self::Custom,
            _ => Self::Unrecognized,
        }
    }
}

impl fmt::Display for FoundToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keyword(word) => write!(f, "keyword `{word}`"),
            Self::Identifier(name) => write!(f, "`{name}`"),
            Self::QuotedIdentifier => f.write_str("a quoted identifier"),
            Self::Number => f.write_str("a number"),
            Self::String => f.write_str("a string literal"),
            Self::Symbol(symbol) => write!(f, "`{symbol}`"),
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
        }
    }

    /// `token` is a reserved word used as a name.
    pub(crate) fn reserved_word_as_name(token: Token<'_>) -> Self {
        let word: Box<str> = token.text.to_ascii_uppercase().into();
        Self {
            kind: ParseErrorKind::ReservedWordAsName { word: word.clone() },
            span: token.span,
            help: Some(Help::QuoteReservedWord(word)),
        }
    }

    pub(crate) fn with_help(mut self, help: &'static str) -> Self {
        self.help = Some(Help::Static(help));
        self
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

    /// What the grammar wanted, if this error is about grammar.
    pub fn expected(&self) -> Option<Expectation> {
        match self.kind {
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
            ParseErrorKind::ReservedWordAsName { .. } => "chronicle::parse::reserved_word_as_name",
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
            ParseErrorKind::ReservedWordAsName { .. } => "reserved word".to_owned(),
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
            ParseErrorKind::ReservedWordAsName { word } => {
                write!(
                    f,
                    "`{word}` is a reserved word and cannot be used as a name"
                )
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
        let span = SourceSpan::new(
            usize::from(self.span.start()).into(),
            usize::from(self.span.len()),
        );
        let label = LabeledSpan::new_primary_with_span(Some(self.label()), span);
        Some(Box::new(std::iter::once(label)))
    }
}
