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
use crate::input::TreeKind;
use crate::names::ClauseKey;
use crate::operator_form::{Form, Symbol, Word};
pub use crate::spec::NamePosition;
use crate::spec::UnsupportedConstruct;
use crate::unicode::UnicodeEscapeError;
use chronicle_diagnostics::{Code, closest_match};
use chronicle_language::DialectLabel;
use chronicle_lexer::{
    IdentifierQuote, LexError, LexErrorKind, NumberShape, Shape, SourceTooLarge, StringContent,
    TextRange, TextSize, Token,
};
use chronicle_syntax::SyntaxKind;
use std::num::NonZeroU8;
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
    /// A reserved word where a name was needed: one that is a name nowhere, or not in this place
    /// (SQLite's `LEFT` for a type). `word` is the keyword spelling in upper case.
    ReservedWordAsName {
        word: Box<str>,
        /// How the dialect quotes identifiers (its first declared form), if it has any.
        quote: Option<IdentifierQuote>,
    },
    /// A name has more parts than the dialect gives what it names: `a.b.c` for a table where there is
    /// no catalog. The span is the whole name.
    TooManyNameParts {
        position: NamePosition,
        /// The most parts it may have.
        most: NonZeroU8,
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
    /// A construct the dialect's database has and the dialect does not read yet (D93): a gap of
    /// Chronicle's, not a mistake, so its diagnostic is a warning. The span is the words it begins
    /// with. Nothing after it in the statement was parsed.
    NotSupportedYet {
        /// What the construct begins with, and what a message calls it, as the dialect lists it.
        construct: UnsupportedConstruct,
        /// The dialect's name, for the message.
        dialect: Box<str>,
    },
    /// Constructs are nested more deeply than the parser follows. A limit of Chronicle's, not of any
    /// database: the SQL may be valid.
    NestingTooDeep {
        /// [`MAX_DEPTH`](crate::MAX_DEPTH), in the parser's steps, not in levels of SQL.
        limit: usize,
    },
    SourceTooLarge {
        len: usize,
    },
    /// A dialect's syntax hook made no progress: it was chosen by its first words and consumed
    /// nothing, or it kept calling the parser without consuming. This is a fault in the dialect,
    /// not in the SQL; the parse goes on past the token.
    HookMadeNoProgress {
        /// The hook's type name, such as `PragmaStatement`.
        hook: Box<str>,
        /// Which of the two it did.
        cause: NoProgress,
    },
    /// A dialect's syntax hook asked for the node kind of a hook type the dialect does not
    /// register. This is a fault in the dialect, not in the SQL.
    HookNodeNotRegistered {
        /// The type name of the hook that asked, such as `PragmaStatement`.
        hook: Box<str>,
        /// The type name it asked for.
        node: Box<str>,
    },
    /// A dialect's hook left something it consumed outside the one node it must open itself, so
    /// neither the typed views nor lowering would see it. This is a fault in the dialect, not in
    /// the SQL. The span is the hook's first word.
    HookMadeNoNode {
        /// The hook's type name.
        hook: Box<str>,
    },
    /// A dialect's hook or extension consumed a word without saying whether it is a keyword or a
    /// name, which only the grammar decides (D91). This is a fault in the dialect, not in the SQL.
    WordWithoutKind {
        /// The hook's type name, or the extension's registered name.
        construct: Box<str>,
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
    /// A hex string with an odd number of digits, in a dialect where two stand for each byte. The
    /// span is the whole string.
    OddHexDigits,
}

impl ParseErrorKind {
    /// Whether the error is that the next token, or the end of input, is not what the grammar needs
    /// there. The others are about something the parser did read, or about the dialect itself.
    pub(crate) fn rejects_what_comes_next(&self) -> bool {
        match self {
            Self::Lexical(_)
            | Self::UnexpectedToken { .. }
            | Self::UnexpectedEof { .. }
            | Self::UnclosedDelimiter { .. }
            | Self::ReservedWordAsName { .. } => true,
            Self::TooManyNameParts { .. }
            | Self::DuplicateClause { .. }
            | Self::ClauseOutOfOrder { .. }
            | Self::NonAssociativeOperator { .. }
            | Self::OperatorNeedsCall { .. }
            | Self::NotSupportedYet { .. }
            | Self::NestingTooDeep { .. }
            | Self::SourceTooLarge { .. }
            | Self::HookMadeNoProgress { .. }
            | Self::HookNodeNotRegistered { .. }
            | Self::HookMadeNoNode { .. }
            | Self::WordWithoutKind { .. }
            | Self::InvalidUnicodeEscape { .. }
            | Self::InvalidStringContent { .. }
            | Self::OddHexDigits => false,
        }
    }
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
            StringContent::Text | StringContent::UnicodeEscapes(_) => None,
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
                word: token.text()[prefix.len()..].into(),
            };
        }
        let kind = match input.tree_kind(token) {
            // A found word is described by the dialect's word data: no grammar position consumed
            // it, so it has no tree kind (D91).
            TreeKind::Word if input.is_keyword(token, token.text()) => {
                return Self::Keyword(Word::other(token.text()));
            }
            TreeKind::Word => return Self::Identifier(token.text().into()),
            TreeKind::Fixed(kind) => kind,
        };
        match kind {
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
            | SyntaxKind::Operator => Self::Symbol(symbol_of(token.text())),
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
    /// Close the string or quoted name with this text, written at its end.
    CloseQuote(Box<str>),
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
            Self::CloseQuote(closer) => write!(f, "close it with `{closer}`"),
            Self::Static(text) => f.write_str(text),
        }
    }
}

/// How a hook made no progress ([`ParseErrorKind::HookMadeNoProgress`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoProgress {
    /// The hook was chosen by its first words and returned having consumed nothing.
    ConsumedNothing,
    /// The hook called its parser [`NO_PROGRESS_BUDGET`](crate::hook::NO_PROGRESS_BUDGET) times at
    /// one position without consuming a token, so every call failed from then on.
    LoopedInPlace,
}

impl NoProgress {
    /// What the dialect's author does about it.
    fn help(self) -> &'static str {
        match self {
            Self::ConsumedNothing => {
                "this is a fault in the dialect: its hook must consume the words it was chosen by"
            }
            Self::LoopedInPlace => {
                "this is a fault in the dialect: its hook must consume a token on every pass of a loop, or leave the loop"
            }
        }
    }
}

/// A parse error: what went wrong ([`ParseError::kind`]) and exactly where ([`ParseError::span`]).
///
/// The details are boxed, so a `Result<_, ParseError>` is one pointer wide. Every recursive
/// production returns one, and an unoptimised build gives each such value its own stack slot, so
/// a wide error would multiply the stack each nesting level takes (M20-15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(Box<Details>);

// The box keeps every `Result<_, ParseError>` one pointer wide; a wider error would bring back the
// stack cost per nesting level that the box removed (M20-15).
const _: () = assert!(size_of::<Result<(), ParseError>>() == size_of::<usize>());

/// What a [`ParseError`] holds.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Details {
    kind: ParseErrorKind,
    span: TextRange,
    help: Option<Help>,
    related: Option<(TextRange, RelatedKind)>,
    /// For an unexpected token, a word directly before it that was read as a name but is close to
    /// one of the dialect's clause words (`FORM` in `SELECT x FORM t`).
    misread: Option<Misread>,
}

/// A word read as a name that may be a misspelt keyword.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Misread {
    span: TextRange,
    /// The keyword it is close to.
    word: Box<str>,
}

impl Misread {
    /// The word before `token`, if what was expected there says a clause was cut short and the word
    /// is close to one the dialect names (`SyntaxBuilder::clause_words`).
    fn before(token: Token<'_>, expected: &Expectation, input: &Input<'_>) -> Option<Self> {
        if !matches!(
            expected,
            Expectation::StatementEnd(_) | Expectation::OneOf(_)
        ) {
            return None;
        }
        let written = input.previous_word(token)?;
        let words = input.syntax().structure().clause_words.iter();
        let best = closest_match(written.text(), words.map(Word::text))?;
        Some(Self {
            span: written.span(),
            word: best.into(),
        })
    }
}

impl From<Details> for ParseError {
    fn from(details: Details) -> Self {
        Self(Box::new(details))
    }
}

impl ParseError {
    /// The parser found `token` where `expected` was needed. The span is the token.
    pub(crate) fn unexpected_token<'a>(
        token: Token<'a>,
        expected: Expectation,
        input: &Input<'a>,
    ) -> Self {
        Details {
            misread: Misread::before(token, &expected, input),
            kind: ParseErrorKind::UnexpectedToken {
                found: FoundToken::describe(token, input),
                expected,
            },
            span: token.span(),
            help: None,
            related: None,
        }
        .into()
    }

    /// Input ended where `expected` was needed. `after` is the last significant token consumed;
    /// the span is zero-width at its end, so it points at where syntax is missing, not after
    /// trailing whitespace or comments.
    pub(crate) fn unexpected_eof(after: Option<Token<'_>>, expected: Expectation) -> Self {
        let at = after.map_or(TextSize::from(0), |token| token.end());
        Details {
            kind: ParseErrorKind::UnexpectedEof { expected },
            span: TextRange::empty(at),
            help: Some(Help::AddMissing),
            related: None,
            misread: None,
        }
        .into()
    }

    /// `token` is a reserved word used as a name.
    pub(crate) fn reserved_word_as_name(token: Token<'_>, quote: Option<IdentifierQuote>) -> Self {
        let word: Box<str> = token.text().to_ascii_uppercase().into();
        Details {
            kind: ParseErrorKind::ReservedWordAsName {
                word: word.clone(),
                quote,
            },
            span: token.span(),
            help: Some(match quote {
                Some(_) => Help::QuoteReservedWord(word),
                None => Help::Static(
                    "this dialect has no way to quote an identifier, so choose another name",
                ),
            }),
            related: None,
            misread: None,
        }
        .into()
    }

    /// The name at `span` has more than the `most` parts of what stands at `position`.
    pub(crate) fn too_many_name_parts(
        position: NamePosition,
        most: NonZeroU8,
        span: TextRange,
    ) -> Self {
        Details {
            kind: ParseErrorKind::TooManyNameParts { position, most },
            span,
            help: Some(Help::Static(
                "leave out parts at its start, or quote the name if a dot belongs to it",
            )),
            related: None,
            misread: None,
        }
        .into()
    }

    /// Add `help`, which is about the construct being parsed. A lexical error does not take it:
    /// what is wrong is the token, whatever construct it stands in.
    pub(crate) fn with_help(mut self, help: &'static str) -> Self {
        if !matches!(self.0.kind, ParseErrorKind::Lexical(_)) {
            self.0.help = Some(Help::Static(help));
        }
        self
    }

    /// Say that `closer`, written at the end of the unterminated token, would close it.
    pub(crate) fn with_missing_closer(mut self, closer: &str) -> Self {
        self.0.help = Some(Help::CloseQuote(closer.into()));
        self
    }

    /// `token` begins a second `clause` where one is allowed; `first` is where it began before.
    pub(crate) fn duplicate_clause(token: Token<'_>, clause: &ClauseKey, first: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::DuplicateClause {
                clause: clause.clone(),
            },
            span: token.span(),
            help: Some(Help::Static("remove one of the two clauses")),
            related: Some((first, RelatedKind::FirstClause)),
            misread: None,
        }
        .into()
    }

    /// `token` begins `clause`, which must come before `must_precede`, already seen at `later`.
    pub(crate) fn clause_out_of_order(
        token: Token<'_>,
        clause: &ClauseKey,
        must_precede: &ClauseKey,
        later: TextRange,
    ) -> Self {
        Details {
            kind: ParseErrorKind::ClauseOutOfOrder {
                clause: clause.clone(),
                must_precede: must_precede.clone(),
            },
            span: token.span(),
            help: Some(Help::Static(
                "move the clause to where the grammar expects it",
            )),
            related: Some((later, RelatedKind::LaterClause)),
            misread: None,
        }
        .into()
    }

    /// `operator`, at `span`, chains after another operator of the same non-associative level,
    /// which began at `previous`.
    pub(crate) fn non_associative(operator: &Form, span: TextRange, previous: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::NonAssociativeOperator {
                operator: operator.clone(),
            },
            span,
            help: Some(Help::Static(
                "add parentheses to say which comparison goes first",
            )),
            related: Some((previous, RelatedKind::PreviousOperator)),
            misread: None,
        }
        .into()
    }

    /// `operator`, at `span`, needs a function call on its left.
    pub(crate) fn needs_call(operator: &Form, span: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::OperatorNeedsCall {
                operator: operator.clone(),
            },
            span,
            help: Some(Help::Static("write a function call before this operator")),
            related: None,
            misread: None,
        }
        .into()
    }

    /// The escape at `span` (or the `UESCAPE` value there) cannot be read.
    pub(crate) fn invalid_unicode_escape(error: UnicodeEscapeError, span: TextRange) -> Self {
        Details {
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
            misread: None,
        }
        .into()
    }

    /// The string at `span` holds a character its prefix's declared `content` cannot hold.
    pub(crate) fn invalid_string_content(content: CheckedContent, span: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::InvalidStringContent { content },
            span,
            help: Some(Help::Static(match content {
                CheckedContent::Hex => {
                    "write only the hex digits 0 to 9 and A to F between the quotes"
                }
                CheckedContent::Bits => "write only the digits 0 and 1 between the quotes",
            })),
            related: None,
            misread: None,
        }
        .into()
    }

    /// The hex string at `span` has an odd number of digits.
    pub(crate) fn odd_hex_digits(span: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::OddHexDigits,
            span,
            help: Some(Help::Static("write a `0` before a digit that stands alone")),
            related: None,
            misread: None,
        }
        .into()
    }

    /// The hook `hook` made no progress at `span`, for `cause`: it accepted its first words and
    /// consumed nothing, or called the parser too many times without consuming a token. `span` is
    /// the next token, or zero-width after the last significant token at the end of input (R8).
    pub(crate) fn hook_made_no_progress(hook: &str, cause: NoProgress, span: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::HookMadeNoProgress {
                hook: hook.into(),
                cause,
            },
            span,
            help: Some(Help::Static(cause.help())),
            related: None,
            misread: None,
        }
        .into()
    }

    /// The hook `hook` asked, at `span`, for the node kind of `node`, a hook type the dialect does
    /// not register.
    pub(crate) fn hook_node_not_registered(hook: &str, node: &str, span: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::HookNodeNotRegistered {
                hook: hook.into(),
                node: node.into(),
            },
            span,
            help: Some(Help::Static(
                "this is a fault in the dialect: register the hook type whose node it builds",
            )),
            related: None,
            misread: None,
        }
        .into()
    }

    /// The hook `hook`, chosen by the word at `span`, left something it consumed outside its node.
    pub(crate) fn hook_made_no_node(hook: &str, span: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::HookMadeNoNode { hook: hook.into() },
            span,
            help: Some(Help::Static(
                "this is a fault in the dialect: its hook must wrap everything it consumes in the first node it opens",
            )),
            related: None,
            misread: None,
        }
        .into()
    }

    /// The hook or extension `construct` consumed the word at `span` without saying whether it is
    /// a keyword or a name.
    pub(crate) fn word_without_kind(construct: &str, span: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::WordWithoutKind {
                construct: construct.into(),
            },
            span,
            help: Some(Help::Static(
                "this is a fault in the dialect: consume a word as a keyword or as a name",
            )),
            related: None,
            misread: None,
        }
        .into()
    }

    /// The dialect named `dialect` lists `construct`, whose words are at `span`, as not supported yet.
    pub(crate) fn not_supported_yet(
        construct: impl Into<UnsupportedConstruct>,
        dialect: &DialectLabel,
        span: TextRange,
    ) -> Self {
        Details {
            kind: ParseErrorKind::NotSupportedYet {
                construct: construct.into(),
                dialect: dialect.to_string().into(),
            },
            span,
            help: Some(Help::Static(
                "the rest of this statement was not checked; the SQL may be valid",
            )),
            related: None,
            misread: None,
        }
        .into()
    }

    /// Nesting passed `limit` at `span`.
    pub(crate) fn nesting_too_deep(limit: usize, span: TextRange) -> Self {
        Details {
            kind: ParseErrorKind::NestingTooDeep { limit },
            span,
            help: Some(Help::Static(
                "this is a limit of Chronicle, not of the database; to check this SQL, move its inner \
                 levels into a view or a CTE",
            )),
            related: None,
            misread: None,
        }
        .into()
    }

    /// Attach the opening delimiter that this error is about as a second span.
    pub(crate) fn with_open_delimiter(mut self, open: TextRange, delimiter: Delimiter) -> Self {
        self.0.related = Some((open, RelatedKind::OpeningDelimiter(delimiter)));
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
        Details {
            kind: ParseErrorKind::UnclosedDelimiter { delimiter },
            span: TextRange::empty(at),
            help: Some(Help::CloseDelimiter(delimiter)),
            related: Some((open, RelatedKind::OpeningDelimiter(delimiter))),
            misread: None,
        }
        .into()
    }

    pub fn kind(&self) -> &ParseErrorKind {
        &self.0.kind
    }

    /// Whether this says that Chronicle does not read the SQL yet, and not that the SQL is wrong
    /// ([`ParseErrorKind::NotSupportedYet`]).
    pub fn is_not_supported_yet(&self) -> bool {
        matches!(self.0.kind, ParseErrorKind::NotSupportedYet { .. })
    }

    /// Half-open UTF-8 byte range in the original source.
    pub fn span(&self) -> TextRange {
        self.0.span
    }

    pub fn help(&self) -> Option<&Help> {
        self.0.help.as_ref()
    }

    /// Other places in the source this error is about, such as the unclosed `(`.
    pub fn related_spans(&self) -> impl Iterator<Item = TextRange> + '_ {
        self.0.related.iter().map(|(span, _)| *span)
    }

    /// Why the related span is attached, if there is one.
    pub fn related_kind(&self) -> Option<RelatedKind> {
        self.0.related.map(|(_, kind)| kind)
    }

    /// What the grammar wanted, if this error is about grammar.
    pub fn expected(&self) -> Option<&Expectation> {
        match &self.0.kind {
            ParseErrorKind::UnexpectedToken { expected, .. }
            | ParseErrorKind::UnexpectedEof { expected } => Some(expected),
            _ => None,
        }
    }

    /// The token that was found instead; `None` at end of input and for non-grammar errors.
    pub fn found(&self) -> Option<&FoundToken> {
        match &self.0.kind {
            ParseErrorKind::UnexpectedToken { found, .. } => Some(found),
            _ => None,
        }
    }

    pub fn code(&self) -> Code {
        Code::new(match &self.0.kind {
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
            ParseErrorKind::TooManyNameParts { .. } => "chronicle::parse::too_many_name_parts",
            ParseErrorKind::DuplicateClause { .. } => "chronicle::parse::duplicate_clause",
            ParseErrorKind::ClauseOutOfOrder { .. } => "chronicle::parse::clause_out_of_order",
            ParseErrorKind::NonAssociativeOperator { .. } => {
                "chronicle::parse::non_associative_operator"
            }
            ParseErrorKind::OperatorNeedsCall { .. } => "chronicle::parse::operator_needs_call",
            ParseErrorKind::NotSupportedYet { .. } => "chronicle::parse::not_supported_yet",
            ParseErrorKind::NestingTooDeep { .. } => "chronicle::parse::nesting_too_deep",
            ParseErrorKind::SourceTooLarge { .. } => "chronicle::source::too_large",
            ParseErrorKind::HookMadeNoProgress { .. } => {
                "chronicle::dialect::hook_made_no_progress"
            }
            ParseErrorKind::HookNodeNotRegistered { .. } => {
                "chronicle::dialect::hook_node_not_registered"
            }
            ParseErrorKind::HookMadeNoNode { .. } => "chronicle::dialect::hook_made_no_node",
            ParseErrorKind::WordWithoutKind { .. } => "chronicle::dialect::word_without_kind",
            ParseErrorKind::InvalidUnicodeEscape { .. } => {
                "chronicle::parse::invalid_unicode_escape"
            }
            ParseErrorKind::InvalidStringContent { .. } => {
                "chronicle::parse::invalid_string_content"
            }
            ParseErrorKind::OddHexDigits => "chronicle::parse::odd_hex_digits",
        })
    }

    /// The short text under the primary span. Empty where the message says it all.
    fn label(&self) -> String {
        match &self.0.kind {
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
            ParseErrorKind::TooManyNameParts { .. } => "too many parts".to_owned(),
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
            ParseErrorKind::NotSupportedYet { .. } => String::new(),
            ParseErrorKind::NestingTooDeep { .. } => "nested too deeply".to_owned(),
            ParseErrorKind::SourceTooLarge { .. } => "source is too large to index".to_owned(),
            ParseErrorKind::HookMadeNoProgress { cause, .. } => match cause {
                NoProgress::ConsumedNothing => "chosen here, then nothing parsed",
                NoProgress::LoopedInPlace => "stuck here, consuming nothing",
            }
            .to_owned(),
            ParseErrorKind::HookNodeNotRegistered { node, .. } => {
                format!("`{node}` is not registered")
            }
            ParseErrorKind::HookMadeNoNode { .. } => {
                "parsed here, but not all in one node".to_owned()
            }
            ParseErrorKind::WordWithoutKind { .. } => {
                "neither a keyword nor a name was chosen".to_owned()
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
            ParseErrorKind::OddHexDigits => "an odd number of digits".to_owned(),
        }
    }
}

impl From<LexError> for ParseError {
    fn from(error: LexError) -> Self {
        Details {
            kind: ParseErrorKind::Lexical(error.kind),
            span: error.span,
            help: None,
            related: None,
            misread: None,
        }
        .into()
    }
}

/// The source cannot be indexed with Rowan's `u32` offsets, so nothing was parsed.
impl From<SourceTooLarge> for ParseError {
    fn from(error: SourceTooLarge) -> Self {
        Details {
            kind: ParseErrorKind::SourceTooLarge { len: error.len },
            span: TextRange::empty(TextSize::from(0)),
            help: None,
            related: None,
            misread: None,
        }
        .into()
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0.kind {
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
            ParseErrorKind::TooManyNameParts { position, most } => match most.get() {
                1 => write!(f, "{position} cannot be qualified"),
                most => write!(f, "{position} has at most {most} parts"),
            },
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
            ParseErrorKind::NotSupportedYet { construct, dialect } => write!(
                f,
                "{} is not supported yet in the `{dialect}` dialect",
                construct.in_message()
            ),
            ParseErrorKind::NestingTooDeep { .. } => {
                f.write_str("this SQL is nested more deeply than Chronicle can follow")
            }
            ParseErrorKind::SourceTooLarge { len } => {
                write!(
                    f,
                    "source is {len} bytes, which exceeds the supported maximum"
                )
            }
            ParseErrorKind::HookMadeNoProgress { hook, cause } => match cause {
                NoProgress::ConsumedNothing => {
                    write!(f, "the dialect's `{hook}` hook consumed no input")
                }
                NoProgress::LoopedInPlace => write!(
                    f,
                    "the dialect's `{hook}` hook called the parser {} times without consuming input",
                    crate::hook::NO_PROGRESS_BUDGET
                ),
            },
            ParseErrorKind::HookNodeNotRegistered { hook, node } => write!(
                f,
                "the dialect's `{hook}` hook asked for the node of `{node}`, which the dialect does not register"
            ),
            ParseErrorKind::HookMadeNoNode { hook } => {
                write!(f, "the dialect's `{hook}` hook left SQL outside its node")
            }
            ParseErrorKind::WordWithoutKind { construct } => write!(
                f,
                "the dialect's `{construct}` consumed a word without choosing keyword or name"
            ),
            ParseErrorKind::InvalidUnicodeEscape { error } => {
                write!(f, "invalid Unicode escape: {error}")
            }
            ParseErrorKind::InvalidStringContent { content } => match content {
                CheckedContent::Hex => f.write_str("a hex string holds only hex digits"),
                CheckedContent::Bits => f.write_str("a bit string holds only the digits 0 and 1"),
            },
            ParseErrorKind::OddHexDigits => {
                f.write_str("a hex string holds two digits for each byte")
            }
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

    use super::{Help, NamePosition, NoProgress, ParseError, ParseErrorKind};
    use crate::operator_form::Word;
    use crate::test_sql as sql;
    use chronicle_diagnostics::Severity;
    use chronicle_lexer::{LexErrorKind, Lexer, SourceText, TextRange, Token};
    use std::num::NonZeroU8;

    fn token(source: &str) -> Token<'_> {
        let source = SourceText::try_from(source).expect("small source");
        Lexer::new(source, sql::syntax().checked_lexical())
            .next()
            .expect("one token")
    }

    fn lexical(kind: LexErrorKind) -> ParseError {
        super::Details {
            kind: ParseErrorKind::Lexical(kind),
            span: TextRange::default(),
            help: None,
            related: None,
            misread: None,
        }
        .into()
    }

    #[test]
    fn a_hook_that_consumed_nothing_keeps_its_code_and_wording() {
        let error = ParseError::hook_made_no_progress(
            "pragma",
            NoProgress::ConsumedNothing,
            token("PRAGMA").span(),
        );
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
    fn a_hook_that_consumed_nothing_keeps_its_label() {
        let error = ParseError::hook_made_no_progress(
            "pragma",
            NoProgress::ConsumedNothing,
            token("PRAGMA").span(),
        );
        assert_eq!(error.label(), "chosen here, then nothing parsed");
    }

    #[test]
    fn a_hook_that_looped_in_place_says_so_with_the_same_code() {
        let error = ParseError::hook_made_no_progress(
            "pragma",
            NoProgress::LoopedInPlace,
            token("x").span(),
        );
        assert_eq!(
            error.kind(),
            &ParseErrorKind::HookMadeNoProgress {
                hook: "pragma".into(),
                cause: NoProgress::LoopedInPlace,
            }
        );
        assert_eq!(
            error.code().as_str(),
            "chronicle::dialect::hook_made_no_progress"
        );
        assert_eq!(
            error.to_string(),
            "the dialect's `pragma` hook called the parser 1024 times without consuming input"
        );
        assert_eq!(error.label(), "stuck here, consuming nothing");
        assert_eq!(
            error.help().map(Help::to_string).as_deref(),
            Some(
                "this is a fault in the dialect: its hook must consume a token on every pass of a loop, or leave the loop"
            )
        );
    }

    #[test]
    fn a_construct_not_supported_yet_is_a_warning_with_no_label() {
        let construct = crate::operator_form::Form::words(["FOR", "UPDATE"].map(Word::other));
        let source = "FOR UPDATE";
        let error = ParseError::not_supported_yet(
            &construct,
            &chronicle_language::DialectLabel::new("acme"),
            TextRange::up_to(chronicle_lexer::TextSize::of(source)),
        );
        assert!(error.is_not_supported_yet());
        let diagnostic = error.to_diagnostic(source);
        assert_eq!(diagnostic.severity, Severity::Warning);
        assert_eq!(
            diagnostic.code.as_str(),
            "chronicle::parse::not_supported_yet"
        );
        assert_eq!(
            diagnostic.message,
            "`FOR UPDATE` is not supported yet in the `acme` dialect"
        );
        assert_eq!(diagnostic.primary.message, None);
        assert_eq!(
            diagnostic.notes,
            ["the rest of this statement was not checked; the SQL may be valid"]
        );
        assert_eq!(diagnostic.suggestions, []);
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
    fn a_name_with_too_many_parts_says_how_many_it_may_have() {
        let error = |most| {
            ParseError::too_many_name_parts(
                NamePosition::Table,
                NonZeroU8::new(most).expect("not zero"),
                token("a").span(),
            )
        };
        assert_eq!(error(2).to_string(), "a table name has at most 2 parts");
        assert_eq!(error(1).to_string(), "a table name cannot be qualified");
        assert_eq!(
            error(2).code().as_str(),
            "chronicle::parse::too_many_name_parts"
        );
        assert_eq!(error(2).label(), "too many parts");
        assert_eq!(
            error(2).help().map(Help::to_string).as_deref(),
            Some("leave out parts at its start, or quote the name if a dot belongs to it")
        );
    }

    #[test]
    fn a_hex_string_with_an_odd_digit_says_what_to_write() {
        let error = ParseError::odd_hex_digits(token("a").span());
        assert_eq!(error.code().as_str(), "chronicle::parse::odd_hex_digits");
        assert_eq!(error.label(), "an odd number of digits");
        assert_eq!(
            error.help().map(Help::to_string).as_deref(),
            Some("write a `0` before a digit that stands alone")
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
