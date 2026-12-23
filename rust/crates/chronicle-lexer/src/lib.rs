//! Shared SQL scanner and context-free lexer classification.
//!
//! The lexer knows exactly the common lexical set (D91). Every other lexical choice is a
//! [`LexicalConfig`] the dialect declares, with no defaults. See `LEXING.md`.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4). The few
// `expect`s that remain guard invariants in this crate's own code and carry an `allow` with the reason.
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub mod config;
mod cursor;
mod names;
mod number;
mod scanner;
mod shape;
mod symbol;

pub use config::{
    BlockComment, CharsetIntroducers, DigitLedRun, DigitSeparators, DollarQuotes, DollarSign,
    Escapes, IdentifierContent, IdentifierPrefix, IdentifierQuote, InvalidStringPrefix,
    LeadingUnderscore, LengthMultipliers, LexicalConfig, LexicalConfigError, LineComment, Names,
    NumberForms, ParameterStyles, PointNumbers, RadixIntegers, Repertoire, StringContent,
    StringContinuation, StringPrefix, StringPrefixConflict, Whitespace, WordPrefixConflict,
};
pub use number::{WholeNumberError, whole_number};
pub use shape::{
    MissingCloser, Multiplier, NumberShape, ParameterStyle, PrefixedWordShape,
    QuotedIdentifierShape, Radix, Shape, StringParts, StringQuoting, StringShape,
};
pub use symbol::{InvalidSymbol, Symbol};

use std::borrow::Cow;
use std::fmt;

pub use rowan::{TextRange, TextSize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexErrorKind {
    UnexpectedCharacter,
    UnterminatedString,
    UnterminatedQuotedIdentifier,
    UnterminatedBlockComment,
    UnterminatedDollarString,
    /// A word that is not a name under the dialect's [`Names`]: `café` where names are ASCII, or
    /// `_x` where a name may not start with `_`. The error covers the whole word.
    InvalidName,
    /// A run that starts like a number but is none, where the dialect reads such a run as an error
    /// ([`DigitLedRun::Error`]): `1abc`, `0x`. The error covers the whole run.
    MalformedNumber,
}

impl fmt::Display for LexErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnexpectedCharacter => "unexpected character",
            Self::UnterminatedString => "unterminated string literal",
            Self::UnterminatedQuotedIdentifier => "unterminated quoted identifier",
            Self::UnterminatedBlockComment => "unterminated block comment",
            Self::UnterminatedDollarString => "unterminated dollar-quoted string",
            Self::InvalidName => "invalid name",
            Self::MalformedNumber => "malformed number",
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexError {
    pub kind: LexErrorKind,
    pub span: TextRange,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at bytes {}..{}",
            self.kind,
            u32::from(self.span.start()),
            u32::from(self.span.end())
        )
    }
}

impl std::error::Error for LexError {}

/// The source text is longer than Rowan's `u32` offsets can address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceTooLarge {
    /// Length of the rejected source in bytes.
    pub len: usize,
}

impl fmt::Display for SourceTooLarge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "source is {} bytes, which exceeds the supported maximum of {} bytes",
            self.len,
            SourceText::MAX_LEN
        )
    }
}

impl std::error::Error for SourceTooLarge {}

/// Source text proven to fit Rowan's `u32` offsets.
///
/// Building one is the only place the size is checked, so every span the lexer produces is
/// representable and `Lexer` needs no fallible offset conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceText<'src>(&'src str);

impl<'src> SourceText<'src> {
    /// Largest source, in bytes, that Chronicle can index.
    pub const MAX_LEN: usize = u32::MAX as usize;

    /// The validated source text.
    pub fn as_str(self) -> &'src str {
        self.0
    }

    fn with_limit(source: &'src str, limit: usize) -> Result<Self, SourceTooLarge> {
        if source.len() > limit {
            return Err(SourceTooLarge { len: source.len() });
        }
        Ok(Self(source))
    }
}

impl<'src> TryFrom<&'src str> for SourceText<'src> {
    type Error = SourceTooLarge;

    fn try_from(source: &'src str) -> Result<Self, SourceTooLarge> {
        Self::with_limit(source, Self::MAX_LEN)
    }
}

/// Raw category produced directly from source, independent of the parser,
/// dialect, and Rowan tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RawKind {
    /// Unclassified source candidate; `Lexer` classifies its exact source slice.
    Candidate,
    Comma,
    Dot,
    Star,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Semicolon,
    Operator,
    /// A parameter, with the style the scanner matched.
    Parameter(ParameterStyle),
    /// A declared word prefix of `prefix_len` bytes and the word directly after it.
    PrefixedWord {
        prefix_len: usize,
    },
    /// A character neither in the common set nor declared: always an unexpected character.
    Unknown,
    Whitespace,
    LineComment,
    BlockComment(CommentEnd),
}

/// Whether a block comment reached its closer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommentEnd {
    Closed,
    Unterminated,
}

/// Token category assigned from a scanner extent without parser context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Word,
    QuotedIdentifier,
    Number,
    String,
    Comma,
    Dot,
    Star,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Semicolon,
    Operator,
    Parameter,
    Whitespace,
    LineComment,
    BlockComment,
    /// A character neither in the common lexical set nor declared, with `UnexpectedCharacter`.
    Unknown,
    /// A declared word prefix directly followed by a word, as one token: `@stage` where `@` is a
    /// word prefix ([`LexicalConfig::word_prefixes`]). [`Token::word_prefix`] gives the prefix.
    PrefixedWord,
}

/// Unclassified source extent emitted by [`Scanner`]. `len` is measured in
/// UTF-8 bytes; a defect is part of the [`RawKind`] that can have it, so scanning can continue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RawToken {
    pub(crate) kind: RawKind,
    pub(crate) len: usize,
}

/// A token classified from a scanner extent. Classification never changes its
/// source text or span. The parser can attach grammar-position meaning later.
#[derive(Debug, Clone, Copy)]
pub struct Token<'src> {
    kind: TokenKind,
    /// The form the lexer matched, computed once as the token was lexed.
    shape: Shape,
    /// A malformed token keeps its lexical category, so a caller can report the error without
    /// losing the token's identity.
    error: Option<LexErrorKind>,
    pub text: &'src str,
    pub span: TextRange,
}

impl<'src> Token<'src> {
    /// A token of `kind` and `shape` covering `text` at `span`, with the lexical error its spelling
    /// has, if any. `text` must be the source slice at `span`. Crate-private: only the lexer makes
    /// tokens.
    pub(crate) fn new(
        kind: TokenKind,
        shape: Shape,
        error: Option<LexErrorKind>,
        text: &'src str,
        span: TextRange,
    ) -> Self {
        Self {
            kind,
            shape,
            error,
            text,
            span,
        }
    }

    pub fn kind(self) -> TokenKind {
        self.kind
    }

    pub fn error(self) -> Option<LexErrorKind> {
        self.error
    }

    /// The form the lexer matched: which number form, which string prefix, content and quoting,
    /// which parameter style. A shape is information; the grammar decides what it means.
    pub fn shape(self) -> Shape {
        self.shape
    }

    /// The declared word prefix a `PrefixedWord` token starts with, as written (`@` in `@stage`).
    /// `None` for every other kind.
    pub fn word_prefix(self) -> Option<&'src str> {
        match self.shape {
            Shape::PrefixedWord(word) => word.prefix(self.text),
            Shape::Plain
            | Shape::Number(_)
            | Shape::String(_)
            | Shape::QuotedIdentifier(_)
            | Shape::Parameter(_)
            | Shape::Unterminated(_) => None,
        }
    }

    pub fn start(self) -> TextSize {
        self.span.start()
    }
    pub fn end(self) -> TextSize {
        self.span.end()
    }
}

/// Reads source extents only: where the next token ends, never what it is. Private so `Lexer` is
/// the one way into the lexical stage (LEXING.md).
struct Scanner<'src> {
    cursor: cursor::Cursor<'src>,
    config: LexicalConfig,
}

impl<'src> Scanner<'src> {
    fn new(source: &'src str, config: LexicalConfig) -> Self {
        Self {
            cursor: cursor::Cursor::new(source),
            config,
        }
    }

    fn next_token(&mut self) -> Option<RawToken> {
        scanner::next_token(&mut self.cursor, &self.config)
    }
}

/// Classifies scanner extents into SQL lexical categories, under the dialect's lexical choices and
/// without grammar position.
pub struct Lexer<'src> {
    source: &'src str,
    scanner: Scanner<'src>,
}

impl<'src> Lexer<'src> {
    /// A lexer for `source` under `config`. There is no lexer without a configuration: every
    /// lexical choice outside the common set is the dialect's (D91).
    pub fn new(source: SourceText<'src>, config: LexicalConfig) -> Self {
        let source = source.as_str();
        Self {
            source,
            scanner: Scanner::new(source, config),
        }
    }

    /// Classify one raw extent while preserving its exact source slice/span.
    pub fn next_token(&mut self) -> Option<Token<'src>> {
        let start = self.scanner.cursor.offset();
        let raw = self.scanner.next_token()?;
        let end = start + raw.len;
        let text = &self.source[start..end];
        let span = text_range(start, end);
        let config = &self.scanner.config;
        // A kind the scanner fixed, with the error that kind has, if any. It has no form beyond
        // its kind.
        let plain = |kind, error| Token::new(kind, Shape::Plain, error, text, span);
        let fixed = |kind| plain(kind, None);
        Some(match raw.kind {
            RawKind::Candidate => {
                let classified = classify_candidate(text, config);
                Token::new(
                    classified.kind,
                    classified.shape,
                    classified.error,
                    text,
                    span,
                )
            }
            RawKind::PrefixedWord { prefix_len } => {
                let word = &text[prefix_len..];
                let error = (!names::is_name(word, config.names, config.dollar_sign))
                    .then_some(LexErrorKind::InvalidName);
                let shape = Shape::PrefixedWord(PrefixedWordShape::new(prefix_len));
                Token::new(TokenKind::PrefixedWord, shape, error, text, span)
            }
            RawKind::Parameter(style) => {
                let shape = Shape::Parameter(style);
                Token::new(TokenKind::Parameter, shape, None, text, span)
            }
            RawKind::Comma => fixed(TokenKind::Comma),
            RawKind::Dot => fixed(TokenKind::Dot),
            RawKind::Star => fixed(TokenKind::Star),
            RawKind::LParen => fixed(TokenKind::LParen),
            RawKind::RParen => fixed(TokenKind::RParen),
            RawKind::LBracket => fixed(TokenKind::LBracket),
            RawKind::RBracket => fixed(TokenKind::RBracket),
            RawKind::Semicolon => fixed(TokenKind::Semicolon),
            RawKind::Operator => fixed(TokenKind::Operator),
            RawKind::Unknown => plain(TokenKind::Unknown, Some(LexErrorKind::UnexpectedCharacter)),
            RawKind::Whitespace => fixed(TokenKind::Whitespace),
            RawKind::LineComment => fixed(TokenKind::LineComment),
            RawKind::BlockComment(CommentEnd::Closed) => fixed(TokenKind::BlockComment),
            RawKind::BlockComment(CommentEnd::Unterminated) => plain(
                TokenKind::BlockComment,
                Some(LexErrorKind::UnterminatedBlockComment),
            ),
        })
    }
}

impl Iterator for Scanner<'_> {
    type Item = RawToken;

    fn next(&mut self) -> Option<RawToken> {
        self.next_token()
    }
}

impl std::iter::FusedIterator for Scanner<'_> {}

impl<'src> Iterator for Lexer<'src> {
    type Item = Token<'src>;

    fn next(&mut self) -> Option<Token<'src>> {
        self.next_token()
    }
}

impl std::iter::FusedIterator for Lexer<'_> {}

/// What the lexer decided about one scanner candidate: its category, its error if it is
/// malformed, and its shape. A malformed number has no shape beyond its category; an unterminated
/// quote's shape is what would close it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Classified {
    kind: TokenKind,
    shape: Shape,
    error: Option<LexErrorKind>,
}

impl Classified {
    /// A token of `kind` with no form beyond it.
    fn plain(kind: TokenKind) -> Self {
        Self {
            kind,
            shape: Shape::Plain,
            error: None,
        }
    }

    /// A token of `kind` that carries `error`: a malformed number, or a word that is no name, with
    /// no form beyond its kind.
    fn malformed(kind: TokenKind, error: LexErrorKind) -> Self {
        Self {
            error: Some(error),
            ..Self::plain(kind)
        }
    }
}

/// The category of one scanner candidate, with its shape and its error if it is malformed: a
/// quoted spelling, a number, a digit-led run or a word. A malformed token keeps its full extent
/// (D91).
fn classify_candidate(text: &str, config: &LexicalConfig) -> Classified {
    if let Some(quoted) = Quoted::of(text, config) {
        // An unterminated quoted spelling is still a token: it becomes a `Word` with the error, so
        // the tree keeps its text and the parser can recover.
        return match quoted.closed_shape(config) {
            Some(shape) => Classified {
                kind: quoted.quoting.kind(),
                shape,
                error: None,
            },
            None => Classified {
                kind: TokenKind::Word,
                shape: quoted
                    .missing_closer(config)
                    .map_or(Shape::Plain, Shape::Unterminated),
                error: Some(quoted.quoting.unterminated()),
            },
        };
    }
    if text.starts_with(|ch: char| ch.is_ascii_digit() || ch == '.') {
        if let Some(scan) = number::number_scan(text, config.numbers)
            && scan.len == text.len()
        {
            return Classified {
                shape: Shape::Number(scan.shape),
                ..Classified::plain(TokenKind::Number)
            };
        }
        return match config.numbers.digit_led_run {
            DigitLedRun::Word => Classified::plain(TokenKind::Word),
            // The scanner ends a number where its forms end, so a run reaches here only as one
            // number; anything else is malformed all the same.
            DigitLedRun::Error | DigitLedRun::NumberThenWord => {
                Classified::malformed(TokenKind::Number, LexErrorKind::MalformedNumber)
            }
        };
    }
    if names::is_name(text, config.names, config.dollar_sign) {
        Classified::plain(TokenKind::Word)
    } else {
        Classified::malformed(TokenKind::Word, LexErrorKind::InvalidName)
    }
}

/// The quoted part of a candidate, from its opener to its end, and how it is quoted. One value, so
/// the text is always checked against its own quoting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Quoted<'src> {
    /// The length in bytes of the prefix before the opener (`N`, `U&`, `_utf8`), `0` for none.
    prefix_len: usize,
    text: &'src str,
    quoting: Quoting<'src>,
}

/// How a spelling is quoted. Each quoting knows its opener, what closes it and what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quoting<'src> {
    /// `'text'`, after a prefix the dialect declares, with any parts it continues with. The head
    /// says what the prefix declared: its content and the escapes that close the string.
    String(scanner::StringHead),
    /// `"name"`, `` `name` `` or `[name]`, with the content its prefix declared. A doubled closer
    /// is an escaped one.
    Identifier(IdentifierQuote, IdentifierContent),
    /// `$tag$text$tag$`. There are no escapes: the delimiter's next appearance closes it.
    Dollar { delimiter: &'src str },
}

const IDENTIFIER_QUOTES: [IdentifierQuote; 3] = [
    IdentifierQuote::DoubleQuote,
    IdentifierQuote::Backtick,
    IdentifierQuote::Bracket,
];

impl<'src> Quoted<'src> {
    /// The quoted spelling `text` holds, or `None` for a number or a word. The scanner joins a
    /// prefix to a quote only where the dialect declares it, so any text before the first quote
    /// is a prefix.
    fn of(text: &'src str, config: &LexicalConfig) -> Option<Self> {
        if config.dollar_quotes == DollarQuotes::Strings
            && let Some(delimiter) = dollar_delimiter(text, config)
        {
            return Some(Self {
                prefix_len: 0,
                text,
                quoting: Quoting::Dollar { delimiter },
            });
        }
        let opener = text.find(['\'', '"', '`', '['])?;
        let quoted = &text[opener..];
        let quoting = match IDENTIFIER_QUOTES
            .into_iter()
            .find(|quote| quoted.starts_with(quote.open()))
        {
            Some(quote) => {
                Quoting::Identifier(quote, scanner::identifier_content(&text[..opener], config))
            }
            None => Quoting::String(scanner::string_head(&text[..opener], config)),
        };
        Some(Self {
            prefix_len: opener,
            text: quoted,
            quoting,
        })
    }

    /// The shape of the text if it is one complete spelling, ending at its closer (for a string,
    /// at the closer of its last part), and `None` if it is not closed. A string is scanned once
    /// for its extent, its closing and its part count.
    fn closed_shape(self, config: &LexicalConfig) -> Option<Shape> {
        match self.quoting {
            Quoting::String(head) => {
                let scan = scanner::string_extent(self.text, head.escapes, config);
                if !(scan.closed && scan.len == self.text.len()) {
                    return None;
                }
                let parts = if scan.parts > 1 {
                    StringParts::Continued
                } else {
                    StringParts::One
                };
                let quoting = StringQuoting::Quoted {
                    escapes: head.escapes,
                    parts,
                };
                Some(Shape::String(StringShape::new(
                    self.prefix_len,
                    head.content,
                    quoting,
                )))
            }
            Quoting::Identifier(quote, content) => self
                .text
                .strip_prefix(quote.open())
                .is_some_and(|body| ends_at_first_closer(body, quote.close()))
                .then(|| {
                    Shape::QuotedIdentifier(QuotedIdentifierShape::new(
                        self.prefix_len,
                        content,
                        quote,
                    ))
                }),
            Quoting::Dollar { delimiter } => self
                .text
                .strip_prefix(delimiter)
                .and_then(|body| body.strip_suffix(delimiter))
                .is_some_and(|contents| !contents.contains(delimiter))
                .then(|| {
                    let quoting = StringQuoting::Dollar {
                        tag_len: shape::len_u32(delimiter.len() - 2),
                    };
                    Shape::String(StringShape::new(0, StringContent::Text, quoting))
                }),
        }
    }
}

impl Quoted<'_> {
    /// What would close this spelling, which is not closed. `None` for a string that ends in a
    /// backslash that escapes, which would escape the closer too.
    fn missing_closer(self, config: &LexicalConfig) -> Option<MissingCloser> {
        match self.quoting {
            Quoting::String(head) => {
                let closed = format!("{}'", self.text);
                let scan = scanner::string_extent(&closed, head.escapes, config);
                (scan.closed && scan.len == closed.len()).then_some(MissingCloser::StringQuote)
            }
            Quoting::Identifier(quote, _) => Some(MissingCloser::IdentifierQuote(quote)),
            Quoting::Dollar { delimiter } => {
                let body = self.text.strip_prefix(delimiter)?;
                // The longest start of the delimiter that ends the text is already written.
                let written = (1..delimiter.len()).rev().find(|&len| {
                    delimiter
                        .get(..len)
                        .is_some_and(|start| body.ends_with(start))
                });
                Some(MissingCloser::DollarDelimiter {
                    written: shape::len_u32(written.unwrap_or(0)),
                    len: shape::len_u32(delimiter.len()),
                })
            }
        }
    }
}

impl Quoting<'_> {
    /// The category of a closed spelling.
    fn kind(self) -> TokenKind {
        match self {
            Self::String(_) | Self::Dollar { .. } => TokenKind::String,
            Self::Identifier(..) => TokenKind::QuotedIdentifier,
        }
    }

    /// The error for a spelling that is not closed.
    fn unterminated(self) -> LexErrorKind {
        match self {
            Self::String(_) => LexErrorKind::UnterminatedString,
            Self::Identifier(..) => LexErrorKind::UnterminatedQuotedIdentifier,
            Self::Dollar { .. } => LexErrorKind::UnterminatedDollarString,
        }
    }
}

/// Whether the first undoubled `closer` in `body` (the text after the opener) is its last
/// character.
fn ends_at_first_closer(body: &str, closer: char) -> bool {
    let mut chars = body.chars();
    while let Some(ch) = chars.next() {
        if ch == closer {
            if !chars.as_str().starts_with(closer) {
                return chars.as_str().is_empty();
            }
            chars.next();
        }
    }
    false
}

/// A quoted identifier's quote and its text with the quotes removed and escapes undone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotedIdentifier<'a> {
    /// The quote the identifier was written with.
    pub quote: IdentifierQuote,
    /// The name inside the quotes, with doubled closers collapsed.
    pub value: Cow<'a, str>,
}

/// The name inside a quoted identifier token: quotes removed and doubled closers collapsed, so
/// `"a""b"` and `` `a``b` `` give `a"b` and `` a`b ``, together with the quote used. Borrows when
/// nothing is escaped. `None` when `text` is not a closed, unprefixed quoted identifier (a word, a
/// string, an unterminated identifier, or `U&"x"`, which
/// `chronicle_parser::unicode` reads).
///
/// ```
/// use chronicle_lexer::{IdentifierQuote, unquote_identifier};
///
/// let name = unquote_identifier("\"a\"\"b\"").unwrap();
/// assert_eq!(name.quote, IdentifierQuote::DoubleQuote);
/// assert_eq!(name.value, "a\"b");
/// assert_eq!(unquote_identifier("orders"), None);
/// ```
pub fn unquote_identifier(text: &str) -> Option<QuotedIdentifier<'_>> {
    let quote = IDENTIFIER_QUOTES
        .into_iter()
        .find(|quote| text.starts_with(quote.open()))?;
    let close = quote.close();
    let body = &text[quote.open().len_utf8()..];
    if !ends_at_first_closer(body, close) {
        return None;
    }
    let body = &body[..body.len() - close.len_utf8()];
    let value = if body.contains(close) {
        Cow::Owned(body.replace(&format!("{close}{close}"), &close.to_string()))
    } else {
        Cow::Borrowed(body)
    };
    Some(QuotedIdentifier { quote, value })
}

/// The quoted parts of the string token `text`, quotes included, as ranges of `text`: one for
/// `'a'`, two for `'a'`, a newline, then `'b'` where `config` continues strings. Any prefix before
/// the first quote (`N`, `U&`, `_utf8`) is left out. `shape` is the token's own, which says what
/// escapes close a part. `None` unless `text` is one closed `'..'` string under `config`.
pub fn string_parts(
    text: &str,
    shape: StringShape,
    config: &LexicalConfig,
) -> Option<Vec<TextRange>> {
    let StringQuoting::Quoted { escapes, .. } = shape.quoting() else {
        return None;
    };
    let start = text.find('\'')?;
    let parts = scanner::closed_string_parts(&text[start..], escapes, config)?;
    let end = start + parts.last()?.end;
    (end == text.len()).then(|| {
        parts
            .into_iter()
            .map(|part| text_range(start + part.start, start + part.end))
            .collect()
    })
}

fn text_range(start: usize, end: usize) -> TextRange {
    // Invariant, not input validation: `Lexer::new` takes a `SourceText`, which guarantees that
    // every offset into the source fits in `TextSize`.
    let to_size = |offset: usize| {
        TextSize::try_from(offset)
            .unwrap_or_else(|_| unreachable!("SourceText guarantees offsets fit in TextSize"))
    };
    TextRange::new(to_size(start), to_size(end))
}

/// The delimiter (`$tag$`, or `$$`) that `text` starts with, if any. The scanner uses it to start a
/// dollar-quoted candidate and classification to check its end, so both read the same rule.
///
/// The tag is empty or a name under the dialect's [`Names`], without `$`, so identifiers such as
/// `ab$ab$` are never mistaken for dollar-quoted strings.
/// This does not slice by byte index, so it cannot split a multibyte character.
fn dollar_delimiter<'t>(text: &'t str, config: &LexicalConfig) -> Option<&'t str> {
    let (tag, _) = text.strip_prefix('$')?.split_once('$')?;
    if !tag.is_empty() && !names::is_name(tag, config.names, DollarSign::Symbol) {
        return None;
    }
    text.get(..tag.len() + 2)
}

/// The configuration the lexer's own tests run under: every quote form, dollar quoting and every
/// declared choice that widens what is read, so the tests cover each form.
#[cfg(test)]
pub(crate) fn test_config() -> LexicalConfig {
    LexicalConfig {
        symbols: vec![Symbol::LBracket, Symbol::RBracket],
        identifier_quotes: vec![
            IdentifierQuote::DoubleQuote,
            IdentifierQuote::Backtick,
            IdentifierQuote::Bracket,
        ],
        string_escapes: Escapes::Doubled,
        string_continuation: StringContinuation::Absent,
        string_prefixes: Vec::new(),
        identifier_prefixes: Vec::new(),
        charset_introducers: CharsetIntroducers::Absent,
        dollar_quotes: DollarQuotes::Strings,
        block_comments: BlockComment::Flat,
        line_comments: LineComment::AnyFollower,
        whitespace: Whitespace::Ascii,
        dollar_sign: DollarSign::WordCharacter,
        names: Names {
            repertoire: Repertoire::AnyNonAscii,
            leading_underscore: LeadingUnderscore::Allowed,
        },
        numbers: NumberForms {
            leading_point: PointNumbers::Separate,
            trailing_point: PointNumbers::Separate,
            radix_integers: RadixIntegers::Absent,
            digit_separators: DigitSeparators::Absent,
            length_multipliers: LengthMultipliers::Absent,
            digit_led_run: DigitLedRun::Error,
        },
        parameters: ParameterStyles {
            dollar_number: false,
            colon_name: false,
            question_mark: false,
        },
        word_prefixes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        LexError, LexErrorKind, Lexer, RawKind, Scanner, SourceText, SourceTooLarge, TextRange,
        TextSize, TokenKind, test_config,
    };

    /// Single construction point for test lexers, under the named test configuration.
    fn lex(source: &str) -> Lexer<'_> {
        Lexer::new(SourceText::try_from(source).unwrap(), test_config())
    }

    #[test]
    fn source_text_rejects_input_over_the_limit_without_allocating_it() {
        assert!(SourceText::with_limit("abcd", 4).is_ok());
        assert_eq!(
            SourceText::with_limit("abcde", 4),
            Err(SourceTooLarge { len: 5 })
        );
        assert_eq!(
            SourceText::try_from("select 1").unwrap().as_str(),
            "select 1"
        );
    }

    #[test]
    fn lexical_errors_have_display_and_error_impls() {
        let error = LexError {
            kind: LexErrorKind::UnterminatedString,
            span: TextRange::new(TextSize::from(7), TextSize::from(12)),
        };
        assert_eq!(
            error.to_string(),
            "unterminated string literal at bytes 7..12"
        );
        let boxed: Box<dyn std::error::Error + Send + Sync> = Box::new(error);
        assert!(boxed.source().is_none());
        assert!(SourceTooLarge { len: 9 }.to_string().contains("9 bytes"));
    }

    #[test]
    fn words_starting_with_non_ascii_letters_classify_without_panic() {
        for source in ["é", "élan", "ñandú", "日本", "éa$éa$"] {
            let token = lex(source).next_token().unwrap();
            assert_eq!(token.kind(), TokenKind::Word, "{source}");
            assert_eq!(token.error(), None, "{source}");
            assert_eq!(token.text, source);
        }
    }

    #[test]
    fn dollar_suffixed_identifiers_are_not_dollar_quoted_strings() {
        for source in ["ab$ab$", "x$y$x$"] {
            let token = lex(source).next_token().unwrap();
            assert_eq!(token.kind(), TokenKind::Word, "{source}");
            assert_eq!(token.error(), None, "{source}");
            assert_eq!(token.text, source);
        }
    }

    #[test]
    fn unterminated_dollar_quoted_string_reports_an_error() {
        for source in ["$tag$abc", "$tag$tag$tag", "$$abc", "$a$", "$$"] {
            let token = lex(source).next_token().unwrap();
            assert_eq!(token.kind(), TokenKind::Word, "{source}");
            assert_eq!(
                token.error(),
                Some(LexErrorKind::UnterminatedDollarString),
                "{source}"
            );
            assert_eq!(usize::from(token.span.len()), source.len(), "{source}");
        }
    }

    #[test]
    fn terminated_dollar_quoted_strings_have_no_error() {
        for source in ["$tag$hello$tag$", "$$body$$", "$$$$", "$a$ $a$"] {
            let token = lex(source).next_token().unwrap();
            assert_eq!(token.kind(), TokenKind::String, "{source}");
            assert_eq!(token.error(), None, "{source}");
        }
    }

    #[test]
    fn retains_exact_token_slices_and_trivia() {
        let source = "SELECT x, 12.5 FROM t -- note\n";
        let mut lexer = lex(source);
        let mut rebuilt = String::new();
        while let Some(token) = lexer.next_token() {
            let text = token.text;
            assert_eq!(
                token.span.start(),
                TextSize::from(u32::try_from(rebuilt.len()).unwrap())
            );
            assert_eq!(usize::from(token.span.len()), text.len());
            assert_eq!(token.error(), None);
            rebuilt.push_str(text);
        }
        assert_eq!(rebuilt, source);
    }

    #[test]
    fn the_scanner_reads_an_undeclared_character_as_unknown() {
        let mut scanner = Scanner::new("QUALIFY @stage", test_config());
        assert_eq!(scanner.next_token().unwrap().kind, RawKind::Candidate);
        assert_eq!(scanner.next_token().unwrap().kind, RawKind::Whitespace);
        assert_eq!(scanner.next_token().unwrap().kind, RawKind::Unknown);
        assert_eq!(scanner.next_token().unwrap().kind, RawKind::Candidate);
    }

    #[test]
    fn scans_scientific_notation_numbers() {
        let source = "1e10 1.5e-3 2E+4";
        let mut lexer = lex(source);
        let mut numbers = Vec::new();
        while let Some(token) = lexer.next_token() {
            if token.kind() == TokenKind::Number {
                numbers.push(token.text);
            }
        }
        assert_eq!(numbers, vec!["1e10", "1.5e-3", "2E+4"]);
    }

    #[test]
    fn scans_backtick_bracket_and_unicode_identifiers() {
        let source = "`col` [a]]b] café";
        let mut lexer = lex(source);
        assert_eq!(
            lexer.next_token().unwrap().kind(),
            TokenKind::QuotedIdentifier
        );
        assert_eq!(lexer.next_token().unwrap().kind(), TokenKind::Whitespace);
        assert_eq!(
            lexer.next_token().unwrap().kind(),
            TokenKind::QuotedIdentifier
        );
        assert_eq!(lexer.next_token().unwrap().kind(), TokenKind::Whitespace);
        assert_eq!(lexer.next_token().unwrap().kind(), TokenKind::Word);
    }

    #[test]
    fn malformed_number_does_not_swallow_multiple_dots() {
        let mut lexer = lex("1.2.3");
        let number = lexer.next_token().unwrap();
        assert_eq!(number.kind(), TokenKind::Number);
        assert_eq!(usize::from(number.span.len()), 3);
        assert_eq!(lexer.next_token().unwrap().kind(), TokenKind::Dot);
        let number = lexer.next_token().unwrap();
        assert_eq!(number.kind(), TokenKind::Number);
        assert_eq!(usize::from(number.span.len()), 1);
    }

    #[test]
    fn classifies_complete_candidates_without_changing_their_spans() {
        let source =
            "1eg3 1e3 1e+ 1date-1 12.5x $ign Ty Dolla $ign 'closed' \"two words\" [two words]";
        let mut lexer = lex(source);
        let mut classified = Vec::new();
        let mut previous_end = TextSize::from(0);
        while let Some(token) = lexer.next_token() {
            assert_eq!(token.span.start(), previous_end);
            assert_eq!(
                token.text,
                &source[usize::from(token.span.start())..usize::from(token.span.end())],
                "token span must slice its original spelling"
            );
            previous_end = token.span.end();
            if token.kind() != TokenKind::Whitespace {
                classified.push((token.kind(), token.text));
            }
        }

        assert_eq!(usize::from(previous_end), source.len());
        assert_eq!(
            classified,
            [
                (TokenKind::Number, "1eg3"),
                (TokenKind::Number, "1e3"),
                (TokenKind::Number, "1e+"),
                // Only an exponent's `e` takes a sign: `1date` ends before `-`.
                (TokenKind::Number, "1date"),
                (TokenKind::Operator, "-"),
                (TokenKind::Number, "1"),
                (TokenKind::Number, "12.5x"),
                (TokenKind::Word, "$ign"),
                (TokenKind::Word, "Ty"),
                (TokenKind::Word, "Dolla"),
                (TokenKind::Word, "$ign"),
                (TokenKind::String, "'closed'"),
                (TokenKind::QuotedIdentifier, "\"two words\""),
                (TokenKind::QuotedIdentifier, "[two words]"),
            ]
        );

        let mut unterminated = lex("'open");
        let token = unterminated.next_token().unwrap();
        assert_eq!(token.kind(), TokenKind::Word);
        assert_eq!(usize::from(token.span.len()), "'open".len());
        assert_eq!(token.error(), Some(LexErrorKind::UnterminatedString));

        let mut dollar_word = lex("$tag$tag$tag");
        let token = dollar_word.next_token().unwrap();
        assert_eq!(token.kind(), TokenKind::Word);
        assert_eq!(usize::from(token.span.len()), "$tag$tag$tag".len());

        let mut dollar_string = lex("$tag$hello world$tag$");
        let token = dollar_string.next_token().unwrap();
        assert_eq!(token.kind(), TokenKind::String);
        assert_eq!(usize::from(token.span.len()), "$tag$hello world$tag$".len());
    }

    #[test]
    fn a_word_that_is_no_name_is_one_malformed_word_over_its_whole_extent() {
        let mut lexer = lex("name_1 1eg3 $ign café");
        let tokens = std::iter::from_fn(|| lexer.next_token())
            .filter(|token| token.kind() != TokenKind::Whitespace)
            .map(|token| (token.kind(), token.text, token.error()))
            .collect::<Vec<_>>();
        assert_eq!(
            tokens,
            [
                (TokenKind::Word, "name_1", None),
                (
                    TokenKind::Number,
                    "1eg3",
                    Some(LexErrorKind::MalformedNumber)
                ),
                (TokenKind::Word, "$ign", Some(LexErrorKind::InvalidName)),
                (TokenKind::Word, "café", None),
            ]
        );
    }

    #[test]
    fn scans_operators_with_longest_match_and_exact_spans() {
        let source = r"+ - / % ^ = < <= <> > >= || :: & | .. => ??( ??) {\ \}";
        let mut lexer = lex(source);
        let mut operators = Vec::new();
        while let Some(token) = lexer.next_token() {
            if token.kind() == TokenKind::Operator {
                operators.push(token.text);
            }
        }
        assert_eq!(
            operators,
            [
                "+", "-", "/", "%", "^", "=", "<", "<=", "<>", ">", ">=", "||", "::", "&", "|",
                "..", "=>", "??(", "??)", r"{\", r"\}"
            ]
        );
    }

    #[test]
    fn malformed_tokens_carry_error_flags_and_scanning_continues() {
        let source = "1x SELECT 'open";
        let mut lexer = lex(source);
        let invalid = lexer.next_token().unwrap();
        assert_eq!(invalid.kind(), TokenKind::Number);
        assert_eq!(usize::from(invalid.span.len()), "1x".len());
        assert_eq!(invalid.error(), Some(LexErrorKind::MalformedNumber));

        let word = lexer.next_token().unwrap();
        assert_eq!(word.kind(), TokenKind::Whitespace);
        assert_eq!(lexer.next_token().unwrap().kind(), TokenKind::Word);
        let unterminated = lexer.next_token().unwrap();
        assert_eq!(unterminated.kind(), TokenKind::Whitespace);
        let unterminated = lexer.next_token().unwrap();
        assert_eq!(unterminated.kind(), TokenKind::Word);
        assert_eq!(unterminated.error(), Some(LexErrorKind::UnterminatedString));
        assert!(lexer.next_token().is_none());
    }

    #[test]
    fn lexer_and_scanner_are_fused_iterators() {
        let source = "a  b";
        let mut lexer = lex(source);
        assert_eq!(lexer.by_ref().count(), 3);
        assert!(lexer.next().is_none());
        assert!(lexer.next().is_none());

        let mut scanner = Scanner::new(source, test_config());
        assert_eq!(scanner.by_ref().count(), 3);
        assert!(scanner.next().is_none());
        assert!(scanner.next().is_none());
    }
}

/// The lexer's built-in tables hold exactly the common lexical set (D91), listed by item ID.
#[cfg(test)]
mod common_set_tests {
    use super::scanner::COMMON_SYMBOLS;
    use super::{Lexer, SourceText, Symbol, TokenKind, test_config};
    use std::collections::BTreeSet;

    /// The symbols of the common set, by the item IDs of `research-q2-sql-clause-5.md` §4.1.
    const BY_ITEM: &[(&str, &[&str])] = &[
        (
            "S2",
            &["(", ")", ",", ";", "+", "-", "*", "/", ".", "<", "=", ">"],
        ),
        ("S3", &["%"]),
        ("S4", &["&"]),
        ("S8", &["^"]),
        ("S9", &["|"]),
        ("D1", &["<>"]),
        ("D2", &["<=", ">="]),
        ("D3", &["||"]),
        ("D5", &["::"]),
        ("D6", &[".."]),
        ("D7", &["=>"]),
        ("D8", &["??(", "??)"]),
        ("D10", &["{\\", "\\}"]),
    ];

    #[test]
    fn the_built_in_symbols_are_exactly_the_common_set() {
        let listed: BTreeSet<&str> = BY_ITEM
            .iter()
            .flat_map(|(_, s)| s.iter().copied())
            .collect();
        let table: BTreeSet<&str> = COMMON_SYMBOLS.iter().map(|(s, _)| *s).collect();
        assert_eq!(table.len(), COMMON_SYMBOLS.len(), "no spelling twice");
        assert_eq!(table, listed);
    }

    #[test]
    fn each_common_symbol_is_one_token_and_scanned_by_default() {
        for (item, spellings) in BY_ITEM {
            for spelling in *spellings {
                let tokens: Vec<_> =
                    Lexer::new(SourceText::try_from(*spelling).unwrap(), test_config()).collect();
                assert_eq!(tokens.len(), 1, "{item} {spelling}");
                assert_ne!(tokens[0].kind(), TokenKind::Unknown, "{item} {spelling}");
                assert_eq!(tokens[0].error(), None, "{item} {spelling}");
                assert!(
                    Symbol::custom(spelling).unwrap().is_scanned_by_default(),
                    "{item} {spelling}"
                );
            }
        }
    }

    /// Symbols outside the set are scanned only where declared (S5, S6, S7, S10, D4, D9, `!=`).
    #[test]
    fn symbols_outside_the_set_are_not_scanned_by_default() {
        for text in [
            "[", "]", ":", "?", "{", "}", "->", "{-", "-}", "!=", "->>", "@>",
        ] {
            assert!(
                !Symbol::custom(text).unwrap().is_scanned_by_default(),
                "{text}"
            );
        }
    }

    /// The other items of the set (S1, P3, L7, L8, N1, L1, P2) read the same under any
    /// declaration.
    #[test]
    fn the_other_items_of_the_set_lex_the_same_under_opposite_declarations() {
        use super::config::*;
        let opposite = LexicalConfig {
            symbols: Vec::new(),
            identifier_quotes: Vec::new(),
            string_escapes: Escapes::DoubledOrBackslash,
            string_continuation: StringContinuation::AcrossWhitespace,
            whitespace: Whitespace::Unicode,
            dollar_sign: DollarSign::Symbol,
            block_comments: BlockComment::Nested,
            line_comments: LineComment::NeedsSpace,
            names: Names {
                repertoire: Repertoire::Ascii,
                leading_underscore: LeadingUnderscore::Rejected,
            },
            numbers: NumberForms {
                leading_point: PointNumbers::Number,
                trailing_point: PointNumbers::Number,
                radix_integers: RadixIntegers::HexOctalBinary,
                digit_separators: DigitSeparators::Underscore,
                length_multipliers: LengthMultipliers::Present,
                digit_led_run: DigitLedRun::Word,
            },
            ..test_config()
        };
        let source = "a1_b 1 1.5 1.5E3 1e3 'it''s' /* c */ -- note\nx";
        for config in [test_config(), opposite] {
            let tokens: Vec<_> = Lexer::new(SourceText::try_from(source).unwrap(), config)
                .filter(|token| token.kind() != TokenKind::Whitespace)
                .map(|token| (token.kind(), token.text, token.error()))
                .collect();
            assert_eq!(
                tokens,
                [
                    (TokenKind::Word, "a1_b", None),
                    (TokenKind::Number, "1", None),
                    (TokenKind::Number, "1.5", None),
                    (TokenKind::Number, "1.5E3", None),
                    (TokenKind::Number, "1e3", None),
                    (TokenKind::String, "'it''s'", None),
                    (TokenKind::BlockComment, "/* c */", None),
                    (TokenKind::LineComment, "-- note", None),
                    (TokenKind::Word, "x", None),
                ]
            );
        }
    }
}

#[cfg(test)]
mod lexical_config_tests {
    use super::config::*;
    use super::*;

    fn lex(source: &str, config: LexicalConfig) -> Vec<(TokenKind, String, Option<LexErrorKind>)> {
        let text = SourceText::try_from(source).unwrap();
        Lexer::new(text, config)
            .filter(|token| token.kind() != TokenKind::Whitespace)
            .map(|token| (token.kind(), token.text.to_owned(), token.error()))
            .collect()
    }

    fn texts(source: &str, config: LexicalConfig) -> Vec<(TokenKind, String)> {
        lex(source, config)
            .into_iter()
            .map(|t| (t.0, t.1))
            .collect()
    }

    fn kinds(source: &str, config: LexicalConfig) -> Vec<TokenKind> {
        lex(source, config).into_iter().map(|t| t.0).collect()
    }

    fn numbers(numbers: NumberForms) -> LexicalConfig {
        LexicalConfig {
            numbers,
            ..test_config()
        }
    }

    #[test]
    fn backslash_escapes_keep_a_string_open_only_when_the_dialect_has_them() {
        let source = r"'it\'s'";
        let plain = lex(source, test_config());
        assert_ne!(plain.len(), 1, "without escapes the string ends at `\\'`");
        let escaped = lex(
            source,
            LexicalConfig {
                string_escapes: Escapes::DoubledOrBackslash,
                ..test_config()
            },
        );
        assert_eq!(escaped, [(TokenKind::String, source.to_owned(), None)]);
        // `''` escapes either way.
        assert_eq!(kinds("'a''b'", test_config()), [TokenKind::String]);
    }

    #[test]
    fn a_string_continues_across_whitespace_with_a_newline_only() {
        let continued = LexicalConfig {
            string_continuation: StringContinuation::AcrossWhitespace,
            ..test_config()
        };
        assert_eq!(
            lex("'a'\n  'b'\r\n'c' 'd'", continued.clone()),
            [
                (TokenKind::String, "'a'\n  'b'\r\n'c'".to_owned(), None),
                (TokenKind::String, "'d'".to_owned(), None),
            ]
        );
        // A comment ends it. An unclosed part is never joined: it is its own error token.
        assert_eq!(
            kinds("'a' /* c */\n'b'", continued.clone()),
            [
                TokenKind::String,
                TokenKind::BlockComment,
                TokenKind::String
            ]
        );
        assert_eq!(
            lex("'a'\n'b", continued),
            [
                (TokenKind::String, "'a'".to_owned(), None),
                (
                    TokenKind::Word,
                    "'b".to_owned(),
                    Some(LexErrorKind::UnterminatedString)
                ),
            ]
        );
        assert_eq!(kinds("'a'\n'b'", test_config()).len(), 2);
    }

    #[test]
    fn a_string_continues_across_the_comments_its_dialect_declares() {
        let across = |continuation| LexicalConfig {
            string_continuation: continuation,
            ..test_config()
        };
        let line = "'a' -- c\n'b'";
        let block = "'a' /* c */\n'b'";
        let one = |text: &str| vec![(TokenKind::String, text.to_owned(), None)];
        assert_eq!(
            lex(line, across(StringContinuation::AcrossLineComments)),
            one(line)
        );
        assert_eq!(
            kinds(block, across(StringContinuation::AcrossLineComments)),
            [
                TokenKind::String,
                TokenKind::BlockComment,
                TokenKind::String
            ]
        );
        assert_eq!(
            lex(line, across(StringContinuation::AcrossComments)),
            one(line)
        );
        assert_eq!(
            lex(block, across(StringContinuation::AcrossComments)),
            one(block)
        );
        // The separator still needs a newline, and an unterminated comment ends the string.
        assert_eq!(
            kinds(
                "'a' /* c */ 'b'",
                across(StringContinuation::AcrossComments)
            ),
            [
                TokenKind::String,
                TokenKind::BlockComment,
                TokenKind::String
            ]
        );
        assert_eq!(
            kinds("'a'\n/* c", across(StringContinuation::AcrossComments)),
            [TokenKind::String, TokenKind::BlockComment]
        );
    }

    #[test]
    fn string_parts_are_the_quoted_parts_of_one_closed_string_token() {
        let config = LexicalConfig {
            string_continuation: StringContinuation::AcrossComments,
            ..test_config()
        };
        let range = |start: u32, end: u32| TextRange::new(start.into(), end.into());
        let parts = |text: &str| {
            let token = Lexer::new(SourceText::try_from(text).unwrap(), config.clone())
                .next()
                .unwrap();
            match token.shape() {
                Shape::String(shape) => string_parts(token.text, shape, &config),
                _ => None,
            }
        };
        assert_eq!(parts("'a'"), Some(vec![range(0, 3)]));
        assert_eq!(parts("U&'a' -- c\n'b'"), None, "`U&` is not declared here");
        let config = LexicalConfig {
            string_prefixes: vec![
                StringPrefix::new("U&", StringContent::Text, Escapes::Doubled).unwrap(),
            ],
            ..config
        };
        let parts = |text: &str| {
            let token = Lexer::new(SourceText::try_from(text).unwrap(), config.clone())
                .next()
                .unwrap();
            match token.shape() {
                Shape::String(shape) if token.text.len() == text.len() => {
                    string_parts(token.text, shape, &config)
                }
                _ => None,
            }
        };
        assert_eq!(
            parts("U&'a' -- c\n'b'"),
            Some(vec![range(2, 5), range(11, 14)])
        );
        for text in ["'a", "'a' x", "x", "'a'\n'b"] {
            assert_eq!(parts(text), None, "{text:?}");
        }
    }

    #[test]
    fn dollar_quoted_strings_exist_only_where_the_dialect_declares_them() {
        let absent = LexicalConfig {
            dollar_quotes: DollarQuotes::Absent,
            ..test_config()
        };
        for source in ["$a$x$a$", "$$x$$", "$tag$hello world$tag$"] {
            let plain = kinds(source, absent.clone());
            assert!(
                !plain.contains(&TokenKind::String),
                "{source}: no dollar quoting, got {plain:?}"
            );
            assert_eq!(
                lex(source, test_config()),
                [(TokenKind::String, source.to_owned(), None)],
                "{source}"
            );
        }
    }

    #[test]
    fn a_dollar_quote_tag_is_a_name_under_the_dialects_repertoire() {
        let ascii = LexicalConfig {
            names: Names {
                repertoire: Repertoire::Ascii,
                leading_underscore: LeadingUnderscore::Allowed,
            },
            ..test_config()
        };
        assert_eq!(kinds("$é$x$é$", test_config()), [TokenKind::String]);
        assert!(!kinds("$é$x$é$", ascii).contains(&TokenKind::String));
        assert!(!kinds("$1$x$1$", test_config()).contains(&TokenKind::String));
    }

    #[test]
    fn nested_block_comments_balance() {
        let source = "/* a /* b */ c */ x";
        let flat = kinds(source, test_config());
        assert!(flat.len() > 2, "{flat:?}");
        let nested = LexicalConfig {
            block_comments: BlockComment::Nested,
            ..test_config()
        };
        let tokens = lex(source, nested.clone());
        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens[0].0, TokenKind::BlockComment);
        let open = lex("/* /* */", nested);
        assert_eq!(open[0].2, Some(LexErrorKind::UnterminatedBlockComment));
    }

    #[test]
    fn a_scanner_defect_has_its_kind_token_and_span() {
        let defects = |source: &str, config: LexicalConfig| {
            Lexer::new(SourceText::try_from(source).unwrap(), config)
                .filter_map(|token| Some((token.kind(), token.error()?, token.span)))
                .collect::<Vec<_>>()
        };
        let range = |start: u32, end: u32| TextRange::new(start.into(), end.into());
        let open_comment = |start, end| {
            (
                TokenKind::BlockComment,
                LexErrorKind::UnterminatedBlockComment,
                range(start, end),
            )
        };
        assert_eq!(defects("x /* é", test_config()), [open_comment(2, 7)]);
        let nested = LexicalConfig {
            block_comments: BlockComment::Nested,
            ..test_config()
        };
        assert_eq!(defects("x /* /* */", nested), [open_comment(2, 10)]);
        // A comment a string could have continued across keeps its own error and span.
        let across = LexicalConfig {
            string_continuation: StringContinuation::AcrossComments,
            ..test_config()
        };
        for source in ["'a'\n/* c", "'a' /* c\n'b'"] {
            let end = u32::try_from(source.len()).unwrap();
            assert_eq!(
                defects(source, across.clone()),
                [open_comment(4, end)],
                "{source:?}"
            );
        }
        assert_eq!(
            defects("a @ b", test_config()),
            [(
                TokenKind::Unknown,
                LexErrorKind::UnexpectedCharacter,
                range(2, 3)
            )]
        );
    }

    #[test]
    fn string_parts_gives_nothing_for_text_that_is_not_one_closed_string() {
        let config = LexicalConfig {
            string_continuation: StringContinuation::AcrossWhitespace,
            ..test_config()
        };
        let token = Lexer::new(SourceText::try_from("'a'").unwrap(), config.clone())
            .next()
            .unwrap();
        let Shape::String(shape) = token.shape() else {
            panic!("{:?}", token.shape());
        };
        for text in ["'", "'a", "'a''", "'a' ", "'a'\n'b", "a"] {
            assert_eq!(string_parts(text, shape, &config), None, "{text:?}");
        }
    }

    #[test]
    fn a_line_comment_that_needs_a_space_leaves_other_dashes_as_minus_signs() {
        let needs_space = LexicalConfig {
            line_comments: LineComment::NeedsSpace,
            ..test_config()
        };
        assert_eq!(
            texts("5--3", needs_space.clone()),
            [
                (TokenKind::Number, "5".to_owned()),
                (TokenKind::Operator, "-".to_owned()),
                (TokenKind::Operator, "-".to_owned()),
                (TokenKind::Number, "3".to_owned()),
            ]
        );
        for source in ["5-- 3", "5--\t3", "5--"] {
            assert!(
                kinds(source, needs_space.clone()).contains(&TokenKind::LineComment),
                "{source:?}"
            );
        }
        assert_eq!(
            kinds("5--3", test_config()),
            [TokenKind::Number, TokenKind::LineComment]
        );
    }

    #[test]
    fn unicode_whitespace_separates_only_where_declared() {
        let unicode = LexicalConfig {
            whitespace: Whitespace::Unicode,
            ..test_config()
        };
        for space in ['\u{A0}', '\u{3000}', '\u{2003}'] {
            let source = format!("a{space}b");
            assert_eq!(
                kinds(&source, unicode.clone()),
                [TokenKind::Word, TokenKind::Word]
            );
            assert_eq!(
                kinds(&source, test_config()),
                [TokenKind::Word],
                "{space:?}"
            );
        }
    }

    #[test]
    fn dollar_is_a_word_character_or_a_token_of_its_own() {
        let symbol = LexicalConfig {
            dollar_sign: DollarSign::Symbol,
            dollar_quotes: DollarQuotes::Absent,
            ..test_config()
        };
        assert_eq!(
            texts("a$b", symbol),
            [
                (TokenKind::Word, "a".to_owned()),
                (TokenKind::Operator, "$".to_owned()),
                (TokenKind::Word, "b".to_owned()),
            ]
        );
        assert_eq!(
            texts("a$b", test_config()),
            [(TokenKind::Word, "a$b".to_owned())]
        );
    }

    #[test]
    fn names_are_checked_against_the_repertoire_once_over_the_whole_word() {
        let ascii = LexicalConfig {
            names: Names {
                repertoire: Repertoire::Ascii,
                leading_underscore: LeadingUnderscore::Rejected,
            },
            ..test_config()
        };
        assert_eq!(
            lex("café _x ok", ascii),
            [
                (
                    TokenKind::Word,
                    "café".to_owned(),
                    Some(LexErrorKind::InvalidName)
                ),
                (
                    TokenKind::Word,
                    "_x".to_owned(),
                    Some(LexErrorKind::InvalidName)
                ),
                (TokenKind::Word, "ok".to_owned(), None),
            ]
        );
    }

    #[test]
    fn a_digit_led_run_is_an_error_a_word_or_a_number_then_a_word() {
        let forms = |digit_led_run| NumberForms {
            digit_led_run,
            ..test_config().numbers
        };
        assert_eq!(
            lex("1abc", numbers(forms(DigitLedRun::Error))),
            [(
                TokenKind::Number,
                "1abc".to_owned(),
                Some(LexErrorKind::MalformedNumber)
            )]
        );
        assert_eq!(
            lex("1abc", numbers(forms(DigitLedRun::Word))),
            [(TokenKind::Word, "1abc".to_owned(), None)]
        );
        assert_eq!(
            texts(
                "1abc 1e3x 1.5e",
                numbers(forms(DigitLedRun::NumberThenWord))
            ),
            [
                (TokenKind::Number, "1".to_owned()),
                (TokenKind::Word, "abc".to_owned()),
                (TokenKind::Number, "1e3".to_owned()),
                (TokenKind::Word, "x".to_owned()),
                (TokenKind::Number, "1.5".to_owned()),
                (TokenKind::Word, "e".to_owned()),
            ]
        );
    }

    #[test]
    fn declared_number_forms_are_one_number() {
        let every = numbers(NumberForms {
            leading_point: PointNumbers::Number,
            trailing_point: PointNumbers::Number,
            radix_integers: RadixIntegers::HexOctalBinary,
            digit_separators: DigitSeparators::Underscore,
            length_multipliers: LengthMultipliers::Present,
            digit_led_run: DigitLedRun::Error,
        });
        for source in [".5", "5.", "5.e3", "0x1F", "0o17", "0b101", "1_000", "10K"] {
            assert_eq!(
                lex(source, every.clone()),
                [(TokenKind::Number, source.to_owned(), None)],
                "{source}"
            );
            let common = lex(source, test_config());
            assert!(
                common.len() > 1 || common[0].2.is_some(),
                "{source} is no number without its declaration: {common:?}"
            );
        }
    }

    /// The dot rule (D91): a number never takes the point of `..`, and a `.` after an operand is
    /// a qualifier.
    #[test]
    fn the_dot_rule_keeps_ranges_and_qualified_names_apart() {
        let points = numbers(NumberForms {
            leading_point: PointNumbers::Number,
            trailing_point: PointNumbers::Number,
            ..test_config().numbers
        });
        let cases: [(&str, &[(TokenKind, &str)]); 6] = [
            (
                "1..2",
                &[
                    (TokenKind::Number, "1"),
                    (TokenKind::Operator, ".."),
                    (TokenKind::Number, "2"),
                ],
            ),
            (
                "t.5",
                &[
                    (TokenKind::Word, "t"),
                    (TokenKind::Dot, "."),
                    (TokenKind::Number, "5"),
                ],
            ),
            (
                "\"t\".5",
                &[
                    (TokenKind::QuotedIdentifier, "\"t\""),
                    (TokenKind::Dot, "."),
                    (TokenKind::Number, "5"),
                ],
            ),
            (
                "f(x).5",
                &[
                    (TokenKind::Word, "f"),
                    (TokenKind::LParen, "("),
                    (TokenKind::Word, "x"),
                    (TokenKind::RParen, ")"),
                    (TokenKind::Dot, "."),
                    (TokenKind::Number, "5"),
                ],
            ),
            (
                "(.5)",
                &[
                    (TokenKind::LParen, "("),
                    (TokenKind::Number, ".5"),
                    (TokenKind::RParen, ")"),
                ],
            ),
            (
                "1.2.3",
                &[
                    (TokenKind::Number, "1.2"),
                    (TokenKind::Dot, "."),
                    (TokenKind::Number, "3"),
                ],
            ),
        ];
        for (source, expected) in cases {
            let actual = texts(source, points.clone());
            let expected: Vec<_> = expected
                .iter()
                .map(|(k, t)| (*k, (*t).to_owned()))
                .collect();
            assert_eq!(actual, expected, "{source}");
        }
    }

    #[test]
    fn declared_prefixes_join_the_literal_after_them() {
        let config = LexicalConfig {
            string_prefixes: vec![
                StringPrefix::new("N", StringContent::Text, Escapes::Doubled).unwrap(),
                StringPrefix::new("x", StringContent::Hex, Escapes::Doubled).unwrap(),
                StringPrefix::new("U&", StringContent::UnicodeEscapes, Escapes::Doubled).unwrap(),
            ],
            identifier_prefixes: vec![
                IdentifierPrefix::new("U&", IdentifierContent::UnicodeEscapes).unwrap(),
            ],
            charset_introducers: CharsetIntroducers::Present,
            ..test_config()
        };
        assert_eq!(
            texts("n'a' X'ff' u&'z' U&\"q\" _utf8'c' E'e' U&x", config.clone()),
            [
                (TokenKind::String, "n'a'".to_owned()),
                (TokenKind::String, "X'ff'".to_owned()),
                (TokenKind::String, "u&'z'".to_owned()),
                (TokenKind::QuotedIdentifier, "U&\"q\"".to_owned()),
                (TokenKind::String, "_utf8'c'".to_owned()),
                (TokenKind::Word, "E".to_owned()),
                (TokenKind::String, "'e'".to_owned()),
                (TokenKind::Word, "U".to_owned()),
                (TokenKind::Operator, "&".to_owned()),
                (TokenKind::Word, "x".to_owned()),
            ]
        );
        let unclosed = lex("N'abc", config);
        assert_eq!(unclosed[0].2, Some(LexErrorKind::UnterminatedString));
    }

    #[test]
    fn parameters_are_tokens_only_in_the_styles_a_dialect_enables() {
        let all = LexicalConfig {
            parameters: ParameterStyles {
                dollar_number: true,
                colon_name: true,
                question_mark: true,
            },
            ..test_config()
        };
        assert_eq!(
            texts("$1 :name ? ?2 a::b", all),
            [
                (TokenKind::Parameter, "$1".to_owned()),
                (TokenKind::Parameter, ":name".to_owned()),
                (TokenKind::Parameter, "?".to_owned()),
                (TokenKind::Parameter, "?2".to_owned()),
                (TokenKind::Word, "a".to_owned()),
                (TokenKind::Operator, "::".to_owned()),
                (TokenKind::Word, "b".to_owned()),
            ]
        );
        assert!(!kinds("$1 :name", test_config()).contains(&TokenKind::Parameter));
    }

    #[test]
    fn declared_symbols_match_longest_first() {
        let config = LexicalConfig {
            symbols: vec![
                Symbol::Arrow,
                Symbol::LongArrow,
                Symbol::PipeForward,
                Symbol::custom("{-").unwrap(),
            ],
            ..test_config()
        };
        let tokens = lex("a ->> b -> c |> d - e {- f", config);
        let operators: Vec<_> = tokens
            .iter()
            .filter(|t| t.0 == TokenKind::Operator)
            .map(|t| t.1.as_str())
            .collect();
        assert_eq!(operators, ["->>", "->", "|>", "-", "{-"]);
    }

    #[test]
    fn brackets_are_symbols_quotes_or_both_as_declared() {
        let symbols_only = LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::DoubleQuote],
            ..test_config()
        };
        let quotes_only = LexicalConfig {
            symbols: Vec::new(),
            ..test_config()
        };
        assert_eq!(
            kinds("a[1]", symbols_only),
            [
                TokenKind::Word,
                TokenKind::LBracket,
                TokenKind::Number,
                TokenKind::RBracket
            ]
        );
        assert_eq!(
            kinds("a[1]", quotes_only),
            [TokenKind::Word, TokenKind::QuotedIdentifier]
        );
        // Both: a subscript after an operand, a quote elsewhere.
        assert_eq!(
            kinds("a[1] [b]", test_config()),
            [
                TokenKind::Word,
                TokenKind::LBracket,
                TokenKind::Number,
                TokenKind::RBracket,
                TokenKind::QuotedIdentifier
            ]
        );
    }

    fn with_prefixes(prefixes: Vec<Symbol>) -> LexicalConfig {
        LexicalConfig {
            word_prefixes: prefixes,
            ..test_config()
        }
    }

    #[test]
    fn a_declared_word_prefix_directly_before_a_word_is_one_prefixed_word_token() {
        let source = SourceText::try_from("@stage").unwrap();
        let tokens: Vec<_> = Lexer::new(source, with_prefixes(vec![Symbol::At])).collect();
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].kind(), TokenKind::PrefixedWord);
        assert_eq!(tokens[0].span, TextRange::new(0.into(), 6.into()));
        assert_eq!(tokens[0].word_prefix(), Some("@"));
        assert_eq!(tokens[0].error(), None);
        // Any word: a keyword spelling too. What it means is the grammar's.
        assert_eq!(
            texts("@select", with_prefixes(vec![Symbol::At])),
            [(TokenKind::PrefixedWord, "@select".to_owned())]
        );
    }

    #[test]
    fn a_word_prefix_glues_only_to_a_word_that_starts_where_it_ends() {
        let unexpected = |text: &str| {
            (
                TokenKind::Unknown,
                text.to_owned(),
                Some(LexErrorKind::UnexpectedCharacter),
            )
        };
        let word = |text: &str| (TokenKind::Word, text.to_owned(), None);
        let at = || with_prefixes(vec![Symbol::At]);
        assert_eq!(lex("@ stage", at()), [unexpected("@"), word("stage")]);
        assert_eq!(
            lex("@/*x*/stage", at()),
            [
                unexpected("@"),
                (TokenKind::BlockComment, "/*x*/".to_owned(), None),
                word("stage")
            ]
        );
        // Not a word: a number, a quoted name or the end of the text.
        assert_eq!(
            lex("@1", at()),
            [unexpected("@"), (TokenKind::Number, "1".to_owned(), None)]
        );
        assert_eq!(
            lex("@\"x\"", at()),
            [
                unexpected("@"),
                (TokenKind::QuotedIdentifier, "\"x\"".to_owned(), None)
            ]
        );
        assert_eq!(lex("@", at()), [unexpected("@")]);
        // A prefix with no word after it is a symbol only where the dialect declares it.
        let also_symbol = LexicalConfig {
            symbols: vec![Symbol::At],
            ..at()
        };
        assert_eq!(
            texts("@ x @x", also_symbol),
            [
                (TokenKind::Operator, "@".to_owned()),
                (TokenKind::Word, "x".to_owned()),
                (TokenKind::PrefixedWord, "@x".to_owned()),
            ]
        );
    }

    #[test]
    fn a_prefixed_word_whose_word_is_no_name_keeps_its_extent_and_the_error() {
        let ascii = LexicalConfig {
            names: Names {
                repertoire: Repertoire::Ascii,
                leading_underscore: LeadingUnderscore::Allowed,
            },
            ..with_prefixes(vec![Symbol::At])
        };
        assert_eq!(
            lex("@café", ascii),
            [(
                TokenKind::PrefixedWord,
                "@café".to_owned(),
                Some(LexErrorKind::InvalidName)
            )]
        );
    }

    #[test]
    fn the_longest_declared_word_prefix_wins() {
        let prefixes = vec![Symbol::At, Symbol::custom("@%").unwrap()];
        let source = SourceText::try_from("@%t @t").unwrap();
        let prefixes_found: Vec<_> = Lexer::new(source, with_prefixes(prefixes))
            .filter(|token| token.kind() == TokenKind::PrefixedWord)
            .map(|token| token.word_prefix())
            .collect();
        assert_eq!(prefixes_found, [Some("@%"), Some("@")]);
    }

    #[test]
    fn an_undeclared_ascii_character_is_an_unexpected_character_error() {
        for text in ["@", "#", "{", "!", "\\"] {
            assert_eq!(
                lex(text, test_config()),
                [(
                    TokenKind::Unknown,
                    text.to_owned(),
                    Some(LexErrorKind::UnexpectedCharacter)
                )],
                "{text}"
            );
        }
    }

    #[test]
    fn a_word_prefix_glues_to_a_word_even_where_that_word_could_prefix_a_string() {
        let config = LexicalConfig {
            string_prefixes: vec![
                StringPrefix::new("X", StringContent::Hex, Escapes::Doubled).unwrap(),
            ],
            ..with_prefixes(vec![Symbol::At])
        };
        assert_eq!(
            texts("@X'01'", config),
            [
                (TokenKind::PrefixedWord, "@X".to_owned()),
                (TokenKind::String, "'01'".to_owned()),
            ]
        );
    }

    #[test]
    fn a_word_prefix_that_is_read_another_way_first_is_refused() {
        let check = |config: &LexicalConfig, text: &str| {
            let prefix = Symbol::custom(text).unwrap_or_else(|_| Symbol::Custom(text.into()));
            let declaring = LexicalConfig {
                word_prefixes: vec![prefix],
                ..config.clone()
            };
            declaring.check().map_err(|error| match error {
                LexicalConfigError::InvalidWordPrefix { conflict, .. } => conflict,
                other => panic!("not a word prefix error: {other:?}"),
            })
        };
        let plain = test_config();
        for fine in ["@", "#", "@%", "<@", "?", ":"] {
            assert_eq!(check(&plain, fine), Ok(()), "{fine}");
        }
        // The common set is fixed: no dialect may read `t.col` or `a -b` differently (D91).
        for common in [".", "-", "::", "||", "%", "<>"] {
            assert_eq!(
                check(&plain, common),
                Err(WordPrefixConflict::CommonSymbol),
                "{common}"
            );
        }
        for comment in ["--@", "/*"] {
            assert_eq!(
                check(&plain, comment),
                Err(WordPrefixConflict::Comment),
                "{comment}"
            );
        }
        assert_eq!(check(&plain, "$"), Err(WordPrefixConflict::NotASymbol));
        let parameters = LexicalConfig {
            parameters: ParameterStyles {
                dollar_number: true,
                colon_name: true,
                question_mark: true,
            },
            ..test_config()
        };
        for shadowed in ["?", "?@", ":"] {
            assert_eq!(
                check(&parameters, shadowed),
                Err(WordPrefixConflict::Parameter),
                "{shadowed}"
            );
        }
        // `@` stays free under every parameter style.
        assert_eq!(check(&parameters, "@"), Ok(()));
        // `test_config` quotes names with `[ ]`; without that quote, `[` is free.
        assert_eq!(check(&plain, "["), Err(WordPrefixConflict::IdentifierQuote));
        let no_brackets = LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::DoubleQuote],
            ..test_config()
        };
        assert_eq!(check(&no_brackets, "["), Ok(()));
    }

    #[test]
    fn unicode_escapes_never_pair_with_backslash_escaped_quotes() {
        use StringContent::{Bits, Hex, Text, UnicodeEscapes};
        let check = |content, escapes| StringPrefix::new("UE", content, escapes).unwrap().check();
        // A backslash would be both a quote escape and the default Unicode escape character, a
        // pair neither the standard nor a counted dialect defines (SQL:2023 5.3 SR3, SR11).
        assert_eq!(
            check(UnicodeEscapes, Escapes::DoubledOrBackslash),
            Err(StringPrefixConflict::UnicodeEscapesWithBackslashQuotes)
        );
        assert_eq!(check(UnicodeEscapes, Escapes::Doubled), Ok(()));
        for content in [Text, Hex, Bits] {
            for escapes in [Escapes::Doubled, Escapes::DoubledOrBackslash] {
                assert_eq!(check(content, escapes), Ok(()), "{content:?} {escapes:?}");
            }
        }
    }

    #[test]
    fn only_a_prefixed_word_has_a_word_prefix() {
        for token in Lexer::new(
            SourceText::try_from("a 'b' 1 \"c\" @ ?").unwrap(),
            with_prefixes(vec![Symbol::At]),
        ) {
            assert_eq!(token.word_prefix(), None, "{}", token.text);
        }
    }
}

#[cfg(test)]
mod classification_tests {
    use super::{LexErrorKind, TokenKind, test_config};
    use crate::config::{DollarQuotes, Escapes, LexicalConfig};

    fn classify_candidate(text: &str, config: &LexicalConfig) -> (TokenKind, Option<LexErrorKind>) {
        let classified = super::classify_candidate(text, config);
        (classified.kind, classified.error)
    }

    #[test]
    fn a_quoted_candidate_is_closed_only_by_its_first_unescaped_closer_at_the_end() {
        let unterminated_string = (TokenKind::Word, Some(LexErrorKind::UnterminatedString));
        let unterminated_identifier = (
            TokenKind::Word,
            Some(LexErrorKind::UnterminatedQuotedIdentifier),
        );
        let unterminated_dollar = (
            TokenKind::Word,
            Some(LexErrorKind::UnterminatedDollarString),
        );
        let string = (TokenKind::String, None);
        let identifier = (TokenKind::QuotedIdentifier, None);
        let doubled = test_config();
        let backslash = LexicalConfig {
            string_escapes: Escapes::DoubledOrBackslash,
            ..test_config()
        };
        let cases = [
            ("'a'", &doubled, string),
            ("'a''b'", &doubled, string),
            ("''", &doubled, string),
            ("'", &doubled, unterminated_string),
            ("'a''", &doubled, unterminated_string),
            ("'a'b", &doubled, unterminated_string),
            (r"'it\'s'", &doubled, unterminated_string),
            (r"'it\'s'", &backslash, string),
            ("E'x'", &doubled, string),
            ("\"a\"", &doubled, identifier),
            ("\"\"\"\"", &doubled, identifier),
            ("\"", &doubled, unterminated_identifier),
            ("\"a\"\"", &doubled, unterminated_identifier),
            ("`a`", &doubled, identifier),
            ("[a]]b]", &doubled, identifier),
            ("[]", &doubled, identifier),
            ("[a]]", &doubled, unterminated_identifier),
            ("$$x$$", &doubled, string),
            ("$t$x$t$", &doubled, string),
            ("$t$x$t", &doubled, unterminated_dollar),
            ("$$", &doubled, unterminated_dollar),
            ("$tag$tag$tag", &doubled, unterminated_dollar),
        ];
        for (text, config, expected) in cases {
            assert_eq!(classify_candidate(text, config), expected, "{text:?}");
        }
        // Without dollar quoting, a `$` spelling is a word, closed or not; one that starts with
        // `$` is no name.
        let absent = LexicalConfig {
            dollar_quotes: DollarQuotes::Absent,
            ..test_config()
        };
        for text in ["$$x$$", "$t$x$t$", "$t$x$t", "$$"] {
            assert_eq!(
                classify_candidate(text, &absent),
                (TokenKind::Word, Some(LexErrorKind::InvalidName)),
                "{text:?}"
            );
        }
    }
}

#[cfg(test)]
mod unquoting_tests {
    use super::{IdentifierQuote, unquote_identifier};
    use std::borrow::Cow;

    #[test]
    fn unquoting_removes_quotes_and_collapses_doubled_closers() {
        let cases = [
            ("\"a\"\"b\"", IdentifierQuote::DoubleQuote, "a\"b"),
            ("`a``b`", IdentifierQuote::Backtick, "a`b"),
            ("[a]]b]", IdentifierQuote::Bracket, "a]b"),
        ];
        for (text, quote, value) in cases {
            let name = unquote_identifier(text).unwrap();
            assert_eq!(name.quote, quote, "{text}");
            assert_eq!(name.value, value, "{text}");
        }
        assert!(matches!(
            unquote_identifier("\"Orders\"").map(|name| name.value),
            Some(Cow::Borrowed("Orders"))
        ));
        assert_eq!(unquote_identifier("orders"), None);
        assert_eq!(unquote_identifier("\"open"), None);
        assert_eq!(unquote_identifier("'s'"), None);
    }
}

#[cfg(test)]
mod shape_tests {
    use super::*;
    use crate::config::*;

    fn is_copy<T: Copy>() {}

    /// Every declared number form, two prefixes with different escape rules, bit strings, and every
    /// parameter style.
    fn shaped_config() -> LexicalConfig {
        LexicalConfig {
            string_prefixes: vec![
                StringPrefix::new("E", StringContent::Text, Escapes::DoubledOrBackslash).unwrap(),
                StringPrefix::new("B", StringContent::Bits, Escapes::Doubled).unwrap(),
                StringPrefix::new("X", StringContent::Hex, Escapes::Doubled).unwrap(),
            ],
            identifier_prefixes: vec![
                IdentifierPrefix::new("U&", IdentifierContent::UnicodeEscapes).unwrap(),
            ],
            numbers: NumberForms {
                leading_point: PointNumbers::Number,
                trailing_point: PointNumbers::Number,
                radix_integers: RadixIntegers::HexOctalBinary,
                digit_separators: DigitSeparators::Underscore,
                length_multipliers: LengthMultipliers::Present,
                digit_led_run: DigitLedRun::Error,
            },
            parameters: ParameterStyles {
                dollar_number: true,
                colon_name: true,
                question_mark: true,
            },
            ..test_config()
        }
    }

    fn only(source: &str, config: &LexicalConfig) -> Token<'static> {
        let source: &'static str = Box::leak(source.to_owned().into_boxed_str());
        let tokens: Vec<_> =
            Lexer::new(SourceText::try_from(source).unwrap(), config.clone()).collect();
        assert_eq!(tokens.len(), 1, "{source:?}: {tokens:?}");
        tokens[0]
    }

    #[test]
    fn a_shape_is_copy_data_stored_on_the_token() {
        is_copy::<Shape>();
        is_copy::<Token<'_>>();
    }

    #[test]
    fn number_shapes() {
        let config = shaped_config();
        let radix = |radix| Shape::Number(NumberShape::Radix(radix));
        let length = |multiplier| Shape::Number(NumberShape::Length(multiplier));
        for (text, shape) in [
            ("1", Shape::Number(NumberShape::Decimal)),
            ("1.5", Shape::Number(NumberShape::Decimal)),
            (".5", Shape::Number(NumberShape::Decimal)),
            ("5.", Shape::Number(NumberShape::Decimal)),
            ("1.5E3", Shape::Number(NumberShape::Decimal)),
            ("1_000", Shape::Number(NumberShape::Decimal)),
            ("0x1F", radix(Radix::Hex)),
            ("0O17", radix(Radix::Octal)),
            ("0b101", radix(Radix::Binary)),
            ("10K", length(Multiplier::Kilo)),
            ("10m", length(Multiplier::Mega)),
            ("10G", length(Multiplier::Giga)),
            ("10T", length(Multiplier::Tera)),
            ("10p", length(Multiplier::Peta)),
            ("1abc", Shape::Plain),
        ] {
            assert_eq!(only(text, &config).shape(), shape, "{text}");
        }
        // Without the declaration, `10K` is no length.
        assert_eq!(only("10K", &test_config()).shape(), Shape::Plain);
    }

    #[test]
    fn string_shapes_carry_prefix_content_escapes_and_quoting() {
        let config = shaped_config();
        let string = |text: &str| match only(text, &config).shape() {
            Shape::String(shape) => {
                let prefix = shape.prefix(text).map(str::to_owned);
                (prefix, shape.content(), shape.quoting())
            }
            other => panic!("{text}: {other:?}"),
        };
        let quoted = |escapes, parts| StringQuoting::Quoted { escapes, parts };
        assert_eq!(
            string("'a'"),
            (
                None,
                StringContent::Text,
                quoted(Escapes::Doubled, StringParts::One)
            )
        );
        assert_eq!(
            string("e'a'"),
            (
                Some("e".to_owned()),
                StringContent::Text,
                quoted(Escapes::DoubledOrBackslash, StringParts::One)
            )
        );
        assert_eq!(
            string("B'01'"),
            (
                Some("B".to_owned()),
                StringContent::Bits,
                quoted(Escapes::Doubled, StringParts::One)
            )
        );
        assert_eq!(
            string("$t$a$t$"),
            (
                None,
                StringContent::Text,
                StringQuoting::Dollar { tag_len: 1 }
            )
        );
    }

    #[test]
    fn a_prefix_brings_its_own_escape_rule_and_the_unprefixed_string_keeps_the_dialects() {
        let config = shaped_config();
        // `E` escapes a quote with a backslash; the plain string (`Doubled` here) does not.
        let escaped = only(r"E'it\'s'", &config);
        assert_eq!((escaped.kind(), escaped.error()), (TokenKind::String, None));
        let plain: Vec<_> = Lexer::new(SourceText::try_from(r"'it\'s'").unwrap(), config.clone())
            .map(|token| (token.kind(), token.text))
            .collect();
        assert_eq!(plain[0], (TokenKind::String, r"'it\'"));
        // And where the dialect's own rule is backslash, `'a\'b'` is one string, and a `B` string
        // is still `Doubled`.
        let backslash = LexicalConfig {
            string_escapes: Escapes::DoubledOrBackslash,
            ..config
        };
        assert_eq!(only(r"'it\'s'", &backslash).kind(), TokenKind::String);
        let bits: Vec<_> = Lexer::new(SourceText::try_from(r"B'a\'b'").unwrap(), backslash)
            .map(|token| token.text)
            .collect();
        assert_eq!(bits[0], r"B'a\'");
    }

    #[test]
    fn identifier_parameter_and_prefixed_word_shapes() {
        let config = LexicalConfig {
            word_prefixes: vec![Symbol::At],
            ..shaped_config()
        };
        match only("u&\"a\"", &config).shape() {
            Shape::QuotedIdentifier(shape) => {
                assert_eq!(shape.prefix("u&\"a\""), Some("u&"));
                assert_eq!(shape.quote(), IdentifierQuote::DoubleQuote);
            }
            other => panic!("{other:?}"),
        }
        match only("[a]", &config).shape() {
            Shape::QuotedIdentifier(shape) => {
                assert_eq!(
                    (shape.prefix("[a]"), shape.quote()),
                    (None, IdentifierQuote::Bracket)
                );
            }
            other => panic!("{other:?}"),
        }
        for (text, style) in [
            ("$1", ParameterStyle::DollarNumber),
            ("?", ParameterStyle::Question),
            ("?2", ParameterStyle::QuestionNumber),
            (":name", ParameterStyle::ColonName),
        ] {
            assert_eq!(
                only(text, &config).shape(),
                Shape::Parameter(style),
                "{text}"
            );
        }
        let word = only("@stage", &config);
        match word.shape() {
            Shape::PrefixedWord(shape) => assert_eq!(shape.prefix(word.text), Some("@")),
            other => panic!("{other:?}"),
        }
        assert_eq!(word.word_prefix(), Some("@"));
        assert_eq!(only("word", &config).shape(), Shape::Plain);
        // An errored prefixed word keeps its prefix beside the error; a malformed number is plain.
        let ascii = LexicalConfig {
            names: Names {
                repertoire: Repertoire::Ascii,
                leading_underscore: LeadingUnderscore::Allowed,
            },
            ..config.clone()
        };
        let errored = only("@é", &ascii);
        assert_eq!(errored.error(), Some(LexErrorKind::InvalidName));
        assert!(matches!(errored.shape(), Shape::PrefixedWord(_)));
        assert_eq!(only("1abc", &config).shape(), Shape::Plain);
    }

    #[test]
    fn an_unterminated_quote_carries_what_would_close_it() {
        let config = shaped_config();
        for (text, closer) in [
            ("'open", "'"),
            ("e'open", "'"),
            ("e'open\\\\", "'"),
            ("U&\"open", "\""),
            ("`open", "`"),
            ("[open", "]"),
            ("$$open", "$$"),
            ("$t$open", "$t$"),
            ("$t$open$t", "$"),
            ("$$open$", "$"),
            ("$$$", "$"),
        ] {
            let token = only(text, &config);
            assert!(token.error().is_some(), "{text}");
            match token.shape() {
                Shape::Unterminated(missing) => {
                    assert_eq!(missing.text(text), Some(closer), "{text}");
                }
                other => panic!("{text}: {other:?}"),
            }
            let closed = format!("{text}{closer}");
            assert_eq!(only(&closed, &config).error(), None, "{closed}");
        }
        // The backslash escapes any quote written after it.
        let token = only("e'open\\", &config);
        assert_eq!(token.error(), Some(LexErrorKind::UnterminatedString));
        assert_eq!(token.shape(), Shape::Plain);
    }
}
