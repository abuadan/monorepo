//! Parse errors: a typed kind plus an exact span, and their conversion to a diagnostic.
//!
//! Rules this module follows (chronicle/conventions.md R1 to R11):
//!
//! - Fields are private. The span is derived from a token by the constructors, so a diagnostic can
//!   not point somewhere other than the thing it describes.
//! - Literal contents (strings, numbers, quoted identifiers) are never stored, so an error can be
//!   logged without leaking data. Keywords, punctuation and unquoted names may appear: they are
//!   schema, not data.
//! - Messages are built lazily in `Display`; the error stores facts, not text.

mod diagnose;

use crate::Input;
pub use crate::expectation::Expectation;
use crate::names::ClauseKey;
use crate::operator_form::{Form, Symbol, Word};
pub use crate::spec::NamePosition;
use crate::unicode::UnicodeEscapeError;
use chronicle_diagnostics::Code;
use chronicle_lexer::{
    IdentifierQuote, LexError, LexErrorKind, NumberShape, Shape, SourceTooLarge, StringContent,
    TextRange, TextSize, Token,
};
use chronicle_syntax::SyntaxKind;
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
        /// How the dialect quotes identifiers (its first declared form), if it has any.
        quote: Option<IdentifierQuote>,
    },
    /// A clause that may appear once appeared again. The first one is the related span.
    DuplicateClause {
        clause: ClauseKey,
    },
    /// A clause appeared after one that must come after it. That later clause is the related
    /// span.
    ClauseOutOfOrder {
        clause: ClauseKey,
        must_precede: ClauseKey,
    },
    /// A non-associative operator was chained (`a < b < c`). The earlier operator is the related
    /// span.
    NonAssociativeOperator {
        operator: Form,
    },
    /// An operator that applies only to a function call followed something else (`1 OVER w`).
    OperatorNeedsCall {
        operator: Form,
    },
    /// Constructs are nested more deeply than the parser will follow, which protects its stack.
    NestingTooDeep {
        limit: usize,
    },
    SourceTooLarge {
        len: usize,
    },
    /// A dialect's syntax hook was chosen by its first words and then consumed nothing. This is a
    /// fault in the dialect, not in the SQL; the parse goes on past the token.
    HookMadeNoProgress {
        /// The hook's type name, such as `PragmaStatement`.
        hook: Box<str>,
    },
    /// An escape in a `U&` string or name, or the escape character its `UESCAPE` clause names, is
    /// invalid. The span is the bad escape, or the `UESCAPE` value.
    InvalidUnicodeEscape {
        error: UnicodeEscapeError,
    },
    /// A string whose prefix declared hex or bit content holds another character. The span is the
    /// whole string.
    InvalidStringContent {
        content: CheckedContent,
    },
}

/// The content kinds the parser checks character by character: `Text` takes any character, and
/// Unicode escapes are checked with the `UESCAPE` clause after them (`unicode`), so only these can
/// be wrong here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckedContent {
    /// Hexadecimal digits.
    Hex,
    /// The digits `0` and `1`.
    Bits,
}

impl CheckedContent {
    /// The checked kind a declared content is, or `None` for text and for Unicode escapes.
    pub fn of(content: StringContent) -> Option<Self> {
        match content {
            StringContent::Text | StringContent::UnicodeEscapes => None,
            StringContent::Hex => Some(Self::Hex),
            StringContent::Bits => Some(Self::Bits),
        }
    }
}

/// A paired delimiter. More are added as the grammar grows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

/// The token the parser found instead. Literal contents are never kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoundToken {
    /// A keyword in the parse's dialect, in upper case.
    Keyword(Word),
    /// An unquoted name, as written.
    Identifier(Box<str>),
    QuotedIdentifier,
    Number,
    /// A large-object length such as `10K`, where a value was expected.
    Length,
    String,
    /// Punctuation or an operator, as written.
    Symbol(Symbol),
    /// A parameter placeholder such as `$1` or `?`.
    Parameter,
    /// A declared word prefix and the word after it, both as written (`@` and `stage`).
    PrefixedWord {
        prefix: Symbol,
        word: Box<str>,
    },
    /// Word-like text that is neither a keyword nor a valid name or number, such as `1eg3`.
    Unrecognized,
}

impl FoundToken {
    pub(crate) fn describe<'a>(token: Token<'a>, input: &Input<'a>) -> Self {
        if token.error().is_none()
            && let Some(prefix) = token.word_prefix()
        {
            return Self::PrefixedWord {
                prefix: symbol_of(prefix),
                word: token.text[prefix.len()..].into(),
            };
        }
        match input.syntax_kind(token) {
            SyntaxKind::Keyword => Self::Keyword(Word::other(token.text)),
            SyntaxKind::Identifier if input.is_identifier(token) => {
                Self::Identifier(token.text.into())
            }
            SyntaxKind::QuotedIdentifier => Self::QuotedIdentifier,
            SyntaxKind::Number
                if matches!(token.shape(), Shape::Number(NumberShape::Length(_))) =>
            {
                Self::Length
            }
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
            Self::Length => f.write_str("a large-object length"),
            Self::String => f.write_str("a string literal"),
            Self::Symbol(symbol) => write!(f, "`{}`", symbol.text()),
            Self::Parameter => f.write_str("a parameter"),
            Self::PrefixedWord { prefix, word } => write!(f, "`{}{word}`", prefix.text()),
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
                    "`{word}` is a reserved word; quote it to use it as a name"
                )
            }
            Self::AddMissing => f.write_str("add the missing syntax here"),
            Self::CloseDelimiter(delimiter) => write!(f, "close it with `{}`", delimiter.close()),
            Self::Static(text) => f.write_str(text),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    kind: ParseErrorKind,
    span: TextRange,
    help: Option<Help>,
    related: Option<(TextRange, RelatedKind)>,
    /// For an unexpected token, the clean word directly before it (`FORM` in `SELECT x FORM t`),
    /// so a suggestion can name it without reading the source's characters again (D91).
    previous_word: Option<TextRange>,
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
            previous_word: input.previous_word(token).map(|word| word.span),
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
            previous_word: None,
        }
    }

    /// `token` is a reserved word used as a name.
    pub(crate) fn reserved_word_as_name(token: Token<'_>, quote: Option<IdentifierQuote>) -> Self {
        let word: Box<str> = token.text.to_ascii_uppercase().into();
        Self {
            kind: ParseErrorKind::ReservedWordAsName {
                word: word.clone(),
                quote,
            },
            span: token.span,
            help: Some(match quote {
                Some(_) => Help::QuoteReservedWord(word),
                None => Help::Static(
                    "this dialect has no way to quote an identifier, so choose another name",
                ),
            }),
            related: None,
            previous_word: None,
        }
    }

    pub(crate) fn with_help(mut self, help: &'static str) -> Self {
        self.help = Some(Help::Static(help));
        self
    }

    /// `token` begins a second `clause` where one is allowed; `first` is where it began before.
    pub(crate) fn duplicate_clause(token: Token<'_>, clause: &ClauseKey, first: TextRange) -> Self {
        Self {
            kind: ParseErrorKind::DuplicateClause {
                clause: clause.clone(),
            },
            span: token.span,
            help: Some(Help::Static("remove one of the two clauses")),
            related: Some((first, RelatedKind::FirstClause)),
            previous_word: None,
        }
    }

    /// `token` begins `clause`, which must come before `must_precede`, already seen at `later`.
    pub(crate) fn clause_out_of_order(
        token: Token<'_>,
        clause: &ClauseKey,
        must_precede: &ClauseKey,
        later: TextRange,
    ) -> Self {
        Self {
            kind: ParseErrorKind::ClauseOutOfOrder {
                clause: clause.clone(),
                must_precede: must_precede.clone(),
            },
            span: token.span,
            help: Some(Help::Static(
                "move the clause to where the grammar expects it",
            )),
            related: Some((later, RelatedKind::LaterClause)),
            previous_word: None,
        }
    }

    /// `operator`, at `span`, chains after another operator of the same non-associative level,
    /// which began at `previous`.
    pub(crate) fn non_associative(operator: &Form, span: TextRange, previous: TextRange) -> Self {
        Self {
            kind: ParseErrorKind::NonAssociativeOperator {
                operator: operator.clone(),
            },
            span,
            help: Some(Help::Static(
                "add parentheses to say which comparison goes first",
            )),
            related: Some((previous, RelatedKind::PreviousOperator)),
            previous_word: None,
        }
    }

    /// `operator`, at `span`, needs a function call on its left.
    pub(crate) fn needs_call(operator: &Form, span: TextRange) -> Self {
        Self {
            kind: ParseErrorKind::OperatorNeedsCall {
                operator: operator.clone(),
            },
            span,
            help: Some(Help::Static("write a function call before this operator")),
            related: None,
            previous_word: None,
        }
    }

    /// The escape at `span` (or the `UESCAPE` value there) cannot be read.
    pub(crate) fn invalid_unicode_escape(error: UnicodeEscapeError, span: TextRange) -> Self {
        Self {
            kind: ParseErrorKind::InvalidUnicodeEscape { error },
            span,
            help: Some(Help::Static(match error {
                UnicodeEscapeError::InvalidEscapeCharacter => {
                    "name one character that is not a hex digit, `+`, a quote or whitespace"
                }
                UnicodeEscapeError::Malformed | UnicodeEscapeError::NotACharacter => {
                    "write the escape character, then four hex digits, or `+` and six hex digits, or the escape character again"
                }
            })),
            related: None,
            previous_word: None,
        }
    }

    /// The string at `span` holds a character its prefix's declared `content` cannot hold.
    pub(crate) fn invalid_string_content(content: CheckedContent, span: TextRange) -> Self {
        Self {
            kind: ParseErrorKind::InvalidStringContent { content },
            span,
            help: Some(Help::Static(match content {
                CheckedContent::Hex => {
                    "write only the hex digits 0 to 9 and A to F between the quotes"
                }
                CheckedContent::Bits => "write only the digits 0 and 1 between the quotes",
            })),
            related: None,
            previous_word: None,
        }
    }

    /// The hook `hook` accepted its first words at `token` and consumed nothing.
    pub(crate) fn hook_made_no_progress(hook: &str, token: Token<'_>) -> Self {
        Self {
            kind: ParseErrorKind::HookMadeNoProgress { hook: hook.into() },
            span: token.span,
            help: Some(Help::Static(
                "this is a fault in the dialect: its hook must consume the words it was chosen by",
            )),
            related: None,
            previous_word: None,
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
            previous_word: None,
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
            previous_word: None,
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

    pub fn code(&self) -> Code {
        Code::new(match &self.kind {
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
            ParseErrorKind::Lexical(LexErrorKind::InvalidName) => "chronicle::lex::invalid_name",
            ParseErrorKind::Lexical(LexErrorKind::MalformedNumber) => {
                "chronicle::lex::malformed_number"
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
            ParseErrorKind::HookMadeNoProgress { .. } => {
                "chronicle::dialect::hook_made_no_progress"
            }
            ParseErrorKind::InvalidUnicodeEscape { .. } => {
                "chronicle::parse::invalid_unicode_escape"
            }
            ParseErrorKind::InvalidStringContent { .. } => {
                "chronicle::parse::invalid_string_content"
            }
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
            ParseErrorKind::Lexical(LexErrorKind::InvalidName) => {
                "not a name in this dialect".to_owned()
            }
            ParseErrorKind::Lexical(LexErrorKind::MalformedNumber) => {
                "not a number in this dialect".to_owned()
            }
            ParseErrorKind::Lexical(
                LexErrorKind::UnterminatedString | LexErrorKind::UnterminatedDollarString,
            ) => "string starts here but is not closed".to_owned(),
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
            ParseErrorKind::HookMadeNoProgress { .. } => {
                "chosen here, then nothing parsed".to_owned()
            }
            ParseErrorKind::InvalidUnicodeEscape { error } => match error {
                UnicodeEscapeError::InvalidEscapeCharacter => "not a valid escape character",
                UnicodeEscapeError::Malformed => "not a valid escape",
                UnicodeEscapeError::NotACharacter => "no Unicode character",
            }
            .to_owned(),
            ParseErrorKind::InvalidStringContent { content } => match content {
                CheckedContent::Hex => "not a hex string",
                CheckedContent::Bits => "not a bit string",
            }
            .to_owned(),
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
            previous_word: None,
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
            previous_word: None,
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
            ParseErrorKind::ReservedWordAsName { word, .. } => {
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
            ParseErrorKind::HookMadeNoProgress { hook } => {
                write!(f, "the dialect's `{hook}` hook consumed no input")
            }
            ParseErrorKind::InvalidUnicodeEscape { error } => {
                write!(f, "invalid Unicode escape: {error}")
            }
            ParseErrorKind::InvalidStringContent { content } => match content {
                CheckedContent::Hex => f.write_str("a hex string holds only hex digits"),
                CheckedContent::Bits => f.write_str("a bit string holds only the digits 0 and 1"),
            },
        }
    }
}

impl Error for ParseError {}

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

#[cfg(test)]
mod wording_tests {
    //! The words these errors show a person, pinned: M20-10 moved the code and promised the text
    //! stays as it was.

    use super::{Help, ParseError, ParseErrorKind};
    use crate::ansi;
    use chronicle_lexer::{LexErrorKind, Lexer, SourceText, TextRange, Token};

    fn token(source: &str) -> Token<'_> {
        let source = SourceText::try_from(source).expect("small source");
        Lexer::new(source, ansi::lexical())
            .next()
            .expect("one token")
    }

    fn lexical(kind: LexErrorKind) -> ParseError {
        ParseError {
            kind: ParseErrorKind::Lexical(kind),
            span: TextRange::default(),
            help: None,
            related: None,
            previous_word: None,
        }
    }

    #[test]
    fn a_hook_that_consumed_nothing_keeps_its_code_and_wording() {
        let error = ParseError::hook_made_no_progress("pragma", token("PRAGMA"));
        assert_eq!(
            error.code().as_str(),
            "chronicle::dialect::hook_made_no_progress"
        );
        assert_eq!(
            error.to_string(),
            "the dialect's `pragma` hook consumed no input"
        );
        assert_eq!(
            error.help().map(Help::to_string).as_deref(),
            Some(
                "this is a fault in the dialect: its hook must consume the words it was chosen by"
            )
        );
    }

    #[test]
    fn a_reserved_word_with_no_quote_keeps_its_help() {
        let error = ParseError::reserved_word_as_name(token("select"), None);
        assert_eq!(
            error.help().map(Help::to_string).as_deref(),
            Some("this dialect has no way to quote an identifier, so choose another name")
        );
    }

    #[test]
    fn lexical_labels_keep_their_wording() {
        assert_eq!(
            lexical(LexErrorKind::InvalidName).label(),
            "not a name in this dialect"
        );
        assert_eq!(
            lexical(LexErrorKind::MalformedNumber).label(),
            "not a number in this dialect"
        );
    }
}
