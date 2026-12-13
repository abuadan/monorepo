//! Shared SQL scanner and context-free lexer classification.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4). The few
// `expect`s that remain guard invariants in this crate's own code and carry an `allow` with the reason.
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod cursor;
mod scanner;
mod symbol;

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
}

impl fmt::Display for LexErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnexpectedCharacter => "unexpected character",
            Self::UnterminatedString => "unterminated string literal",
            Self::UnterminatedQuotedIdentifier => "unterminated quoted identifier",
            Self::UnterminatedBlockComment => "unterminated block comment",
            Self::UnterminatedDollarString => "unterminated dollar-quoted string",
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
    Parameter,
    Punctuation,
    Unknown,
    Whitespace,
    LineComment,
    BlockComment,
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
    Punctuation,
    Unknown,
    /// Parser-adapter extension token; the context-free lexer does not emit it.
    Custom,
}

/// Unclassified source extent emitted by [`Scanner`]. `len` is measured in
/// UTF-8 bytes; error facts are retained so scanning can continue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RawToken {
    pub(crate) kind: RawKind,
    pub(crate) len: usize,
    pub(crate) error: Option<LexErrorKind>,
}

/// A token classified from a scanner extent. Classification never changes its
/// source text or span. The parser can attach grammar-position meaning later.
#[derive(Debug, Clone, Copy)]
pub struct Token<'src> {
    kind: TokenKind,
    /// A malformed token keeps its lexical category, so a caller can report the error without
    /// losing the token's identity.
    error: Option<LexErrorKind>,
    pub text: &'src str,
    pub span: TextRange,
}

impl<'src> Token<'src> {
    /// A token of `kind` covering `text` at `span`, with the lexical error its spelling has, if
    /// any. `text` must be the source slice at `span`.
    pub fn new(
        kind: TokenKind,
        error: Option<LexErrorKind>,
        text: &'src str,
        span: TextRange,
    ) -> Self {
        Self {
            kind,
            error,
            text,
            span,
        }
    }

    /// The same text and span, with another category and error fact.
    pub fn reclassified(self, kind: TokenKind, error: Option<LexErrorKind>) -> Self {
        Self {
            kind,
            error,
            ..self
        }
    }

    pub fn kind(self) -> TokenKind {
        self.kind
    }

    pub fn error(self) -> Option<LexErrorKind> {
        self.error
    }

    pub fn start(self) -> TextSize {
        self.span.start()
    }
    pub fn end(self) -> TextSize {
        self.span.end()
    }

    /// Whether this word-shaped token matches Chronicle's current provisional
    /// unquoted-name shape. This is lexical evidence only: it does not decide
    /// whether a name is permitted at a particular grammar position.
    ///
    /// The shape is intentionally conservative and is not yet claimed to
    /// conform to a selected SQL standard edition: Unicode alphabetic or `_`
    /// starts, followed by Unicode alphanumeric, `_`, or `$` characters.
    pub fn has_unquoted_name_shape(self) -> bool {
        let mut chars = self.text.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        (first.is_alphabetic() || first == '_')
            && chars.all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '$')
    }
}

/// A way to quote an identifier. A dialect declares the ones it has, and the scanner reads only
/// those: `"x"` is a quoted identifier only where `DoubleQuote` is declared, and `[` is an opening
/// bracket (array subscripts and types such as `int[]`) unless `Bracket` is declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IdentifierQuote {
    /// `"name"`: standard SQL, PostgreSQL, Snowflake, Oracle, SQLite.
    DoubleQuote,
    /// `` `name` ``: MySQL, BigQuery, Spark, Hive, SQLite.
    Backtick,
    /// `[name]`: SQL Server, SQLite. A dialect with this has no `[` for subscripts.
    Bracket,
}

impl IdentifierQuote {
    pub const fn open(self) -> char {
        match self {
            Self::DoubleQuote => '"',
            Self::Backtick => '`',
            Self::Bracket => '[',
        }
    }

    pub const fn close(self) -> char {
        match self {
            Self::DoubleQuote => '"',
            Self::Backtick => '`',
            Self::Bracket => ']',
        }
    }

    /// `name` quoted this way, with a closing character inside the name doubled.
    pub fn quote(self, name: &str) -> String {
        let close = self.close();
        let escaped = name.replace(close, &format!("{close}{close}"));
        format!("{}{escaped}{close}", self.open())
    }
}

impl Default for LexicalConfig {
    fn default() -> Self {
        Self {
            identifier_quotes: vec![IdentifierQuote::DoubleQuote],
            subscripts: true,
            backslash_escapes: false,
            nested_block_comments: false,
            string_prefixes: Vec::new(),
            parameters: ParameterStyles::default(),
            extra_operators: Vec::new(),
            dollar_quotes: DollarQuotes::Unsupported,
        }
    }
}

impl LexicalConfig {
    pub fn has_quote(&self, quote: IdentifierQuote) -> bool {
        self.identifier_quotes.contains(&quote)
    }
}

/// Letters written directly before a `'` that make it a prefixed string (`E'..'`, `X'..'`).
/// ASCII letters and digits only, kept in the case it was written in and compared without regard
/// to case.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StringPrefix(Box<str>);

/// A string prefix that is empty or has a character other than an ASCII letter or digit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidStringPrefix(pub String);

impl fmt::Display for InvalidStringPrefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not a valid string prefix (ASCII letters and digits only)",
            self.0
        )
    }
}

impl std::error::Error for InvalidStringPrefix {}

impl StringPrefix {
    pub fn new(text: &str) -> Result<Self, InvalidStringPrefix> {
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(InvalidStringPrefix(text.to_owned()));
        }
        Ok(Self(text.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether `word` is this prefix, in any case.
    pub fn is(&self, word: &str) -> bool {
        self.0.eq_ignore_ascii_case(word)
    }
}

/// Which parameter placeholders the dialect has. Each style is off by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ParameterStyles {
    /// `$1`, `$2` (PostgreSQL).
    pub dollar_number: bool,
    /// `:name` (Oracle, SQLite).
    pub colon_name: bool,
    /// `?` (SQLite, MySQL, JDBC).
    pub question_mark: bool,
}

/// The lexical choices a dialect makes: which forms exist, not what they mean. The default is the
/// scanner's behaviour before dialects could choose.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LexicalConfig {
    /// The ways to quote an identifier, in order of preference (the first is what a fix suggests).
    /// Standard SQL has `"` only.
    pub identifier_quotes: Vec<IdentifierQuote>,
    /// `[` and `]` are punctuation, for array subscripts and types such as `int[]`. Independent of
    /// `identifier_quotes`: a dialect may declare both (see the scanner for how `[` is then read).
    pub subscripts: bool,
    /// `\'` and `\n` inside a `'...'` string (MySQL, BigQuery, Hive); otherwise only `''` escapes.
    pub backslash_escapes: bool,
    /// `/* a /* b */ c */` is one comment (PostgreSQL).
    pub nested_block_comments: bool,
    /// Letters that, written directly before a `'`, belong to the string: `E'..'`, `X'..'`.
    /// ASCII letters and digits only, compared without regard to case.
    pub string_prefixes: Vec<StringPrefix>,
    pub parameters: ParameterStyles,
    /// Operators beyond the standard ones, such as `->` or `|>`. The longest match wins.
    pub extra_operators: Vec<Symbol>,
    /// Whether `$tag$...$tag$` is a string.
    pub dollar_quotes: DollarQuotes,
}

/// What `$tag$ ... $tag$` (and `$$ ... $$`) is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DollarQuotes {
    /// Not a string: `$` is only a character of a word, as in standard SQL.
    Unsupported,
    /// A string with no escapes, closed by the next appearance of its delimiter (PostgreSQL,
    /// Snowflake).
    Strings,
}

/// Reads source extents only: where the next token ends, never what it is. Private so `Lexer` is
/// the one way into the lexical stage (LEXING.md).
struct Scanner<'src> {
    cursor: cursor::Cursor<'src>,
    config: LexicalConfig,
}

impl<'src> Scanner<'src> {
    fn with_config(source: &'src str, config: LexicalConfig) -> Self {
        Self {
            cursor: cursor::Cursor::new(source),
            config,
        }
    }

    fn next_token(&mut self) -> Option<RawToken> {
        scanner::next_token(&mut self.cursor, &self.config)
    }
}

/// Classifies scanner extents into SQL lexical categories without grammar
/// position or dialect configuration.
pub struct Lexer<'src> {
    source: &'src str,
    scanner: Scanner<'src>,
}

impl<'src> Lexer<'src> {
    pub fn new(source: SourceText<'src>) -> Self {
        Self::with_config(source, LexicalConfig::default())
    }

    pub fn with_config(source: SourceText<'src>, config: LexicalConfig) -> Self {
        let source = source.as_str();
        Self {
            source,
            scanner: Scanner::with_config(source, config),
        }
    }

    /// Classify one raw extent while preserving its exact source slice/span.
    pub fn next_token(&mut self) -> Option<Token<'src>> {
        let start = self.scanner.cursor.offset();
        let raw = self.scanner.next_token()?;
        let end = start + raw.len;
        let text = &self.source[start..end];
        let (kind, error) = if raw.kind == RawKind::Candidate {
            // An unterminated quoted spelling is still a token: it becomes a `Word` with the
            // error, so the tree keeps its text and the parser can recover.
            let config = &self.scanner.config;
            match classify_candidate(text, Escapes::of(config), config.dollar_quotes) {
                Ok(kind) => (kind, None),
                Err(error) => (TokenKind::Word, Some(error)),
            }
        } else {
            (classify_raw_kind(raw.kind), raw.error)
        };
        Some(Token::new(kind, error, text, text_range(start, end)))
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

/// The category of one scanner candidate: a quoted spelling, a number or a word. A quoted
/// spelling that is not closed is an error, named for its quoting.
fn classify_candidate(
    text: &str,
    escapes: Escapes,
    dollar_quotes: DollarQuotes,
) -> Result<TokenKind, LexErrorKind> {
    match Quoted::of(text, escapes, dollar_quotes) {
        Some(quoted) if quoted.is_closed() => Ok(quoted.quoting.kind()),
        Some(quoted) => Err(quoted.quoting.unterminated()),
        None if is_number(text) => Ok(TokenKind::Number),
        None => Ok(TokenKind::Word),
    }
}

/// The quoted part of a candidate, from its opener to its end (a string prefix such as `E` is not
/// part of it), and how it is quoted. One value, so the text is always checked against its own
/// quoting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Quoted<'src> {
    text: &'src str,
    quoting: Quoting<'src>,
}

/// How a spelling is quoted. Each quoting knows its opener, what closes it and what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quoting<'src> {
    /// `'text'`, or `E'text'` after a prefix the dialect declares.
    String(Escapes),
    /// `"name"`, `` `name` `` or `[name]`. A doubled closer is an escaped one.
    Identifier(IdentifierQuote),
    /// `$tag$text$tag$`. There are no escapes: the delimiter's next appearance closes it.
    Dollar { delimiter: &'src str },
}

/// What escapes a closer inside a quoted spelling, so it does not end it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Escapes {
    /// Only a doubled closer: `'it''s'`, `"a""b"`, `[a]]b]`.
    Doubled,
    /// A doubled closer, or a backslash before any character: `'it\'s'` (dialects with backslash
    /// escapes).
    DoubledOrBackslash,
}

impl Escapes {
    /// The escapes a dialect's strings have.
    fn of(config: &LexicalConfig) -> Self {
        if config.backslash_escapes {
            Self::DoubledOrBackslash
        } else {
            Self::Doubled
        }
    }
}

impl<'src> Quoted<'src> {
    /// The quoted spelling `text` holds, or `None` for a number or a word.
    fn of(text: &'src str, escapes: Escapes, dollar_quotes: DollarQuotes) -> Option<Self> {
        // The scanner joins letters to a `'` only for a prefix the dialect declares.
        if let Some(quote) = text.find('\'')
            && text[..quote]
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric())
        {
            return Some(Self {
                text: &text[quote..],
                quoting: Quoting::String(escapes),
            });
        }
        let identifier_quotes = [
            IdentifierQuote::DoubleQuote,
            IdentifierQuote::Backtick,
            IdentifierQuote::Bracket,
        ];
        let quoting = match identifier_quotes
            .into_iter()
            .find(|quote| text.starts_with(quote.open()))
        {
            Some(quote) => Quoting::Identifier(quote),
            None => match dollar_quotes {
                DollarQuotes::Strings => Quoting::Dollar {
                    delimiter: dollar_delimiter(text)?,
                },
                DollarQuotes::Unsupported => return None,
            },
        };
        Some(Self { text, quoting })
    }

    /// Whether the text is one complete spelling: its first unescaped closer is its last
    /// character.
    fn is_closed(self) -> bool {
        match self.quoting {
            Quoting::String(escapes) => self
                .text
                .strip_prefix('\'')
                .is_some_and(|body| ends_at_first_closer(body, '\'', escapes)),
            Quoting::Identifier(quote) => self
                .text
                .strip_prefix(quote.open())
                .is_some_and(|body| ends_at_first_closer(body, quote.close(), Escapes::Doubled)),
            Quoting::Dollar { delimiter } => self
                .text
                .strip_prefix(delimiter)
                .and_then(|body| body.strip_suffix(delimiter))
                .is_some_and(|contents| !contents.contains(delimiter)),
        }
    }
}

impl<'src> Quoted<'src> {
    /// The text between the opener and the closer, with escapes resolved: a doubled closer is one
    /// closer and, where a backslash escapes, a backslash drops out and keeps the next character.
    /// Borrows when nothing is escaped. Meant for a closed spelling; an unclosed one yields what
    /// follows its opener.
    fn contents(self) -> Cow<'src, str> {
        let (body, closer, escapes) = match self.quoting {
            Quoting::String(escapes) => (self.text.strip_prefix('\''), '\'', escapes),
            Quoting::Identifier(quote) => (
                self.text.strip_prefix(quote.open()),
                quote.close(),
                Escapes::Doubled,
            ),
            Quoting::Dollar { delimiter } => {
                let body = self.text.strip_prefix(delimiter);
                return Cow::Borrowed(
                    body.and_then(|body| body.strip_suffix(delimiter))
                        .unwrap_or(""),
                );
            }
        };
        let body = body.unwrap_or("");
        let body = body.strip_suffix(closer).unwrap_or(body);
        let escaped =
            |ch: char| ch == closer || (ch == '\\' && escapes == Escapes::DoubledOrBackslash);
        if !body.chars().any(escaped) {
            return Cow::Borrowed(body);
        }
        let mut out = String::with_capacity(body.len());
        let mut chars = body.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' && escapes == Escapes::DoubledOrBackslash {
                out.extend(chars.next());
            } else {
                out.push(ch);
                if ch == closer && chars.as_str().starts_with(closer) {
                    chars.next();
                }
            }
        }
        Cow::Owned(out)
    }
}

impl Quoting<'_> {
    /// The category of a closed spelling.
    fn kind(self) -> TokenKind {
        match self {
            Self::String(_) | Self::Dollar { .. } => TokenKind::String,
            Self::Identifier(_) => TokenKind::QuotedIdentifier,
        }
    }

    /// The error for a spelling that is not closed.
    fn unterminated(self) -> LexErrorKind {
        match self {
            Self::String(_) => LexErrorKind::UnterminatedString,
            Self::Identifier(_) => LexErrorKind::UnterminatedQuotedIdentifier,
            Self::Dollar { .. } => LexErrorKind::UnterminatedDollarString,
        }
    }
}

/// Whether the first unescaped `closer` in `body` (the text after the opener) is its last
/// character.
fn ends_at_first_closer(body: &str, closer: char, escapes: Escapes) -> bool {
    let mut chars = body.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' && escapes == Escapes::DoubledOrBackslash {
            chars.next();
        } else if ch == closer {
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
/// nothing is escaped. `None` when `text` is not a closed quoted identifier (a word, a string, an
/// unterminated identifier).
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
    let quoted = Quoted::of(text, Escapes::Doubled, DollarQuotes::Unsupported)?;
    match quoted.quoting {
        Quoting::Identifier(quote) if quoted.is_closed() => Some(QuotedIdentifier {
            quote,
            value: quoted.contents(),
        }),
        Quoting::Identifier(_) | Quoting::String(_) | Quoting::Dollar { .. } => None,
    }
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

fn classify_raw_kind(kind: RawKind) -> TokenKind {
    match kind {
        RawKind::Comma => TokenKind::Comma,
        RawKind::Dot => TokenKind::Dot,
        RawKind::Star => TokenKind::Star,
        RawKind::LParen => TokenKind::LParen,
        RawKind::RParen => TokenKind::RParen,
        RawKind::LBracket => TokenKind::LBracket,
        RawKind::RBracket => TokenKind::RBracket,
        RawKind::Semicolon => TokenKind::Semicolon,
        RawKind::Operator => TokenKind::Operator,
        RawKind::Parameter => TokenKind::Parameter,
        RawKind::Punctuation => TokenKind::Punctuation,
        RawKind::Unknown => TokenKind::Unknown,
        RawKind::Whitespace => TokenKind::Whitespace,
        RawKind::LineComment => TokenKind::LineComment,
        RawKind::BlockComment => TokenKind::BlockComment,
        RawKind::Candidate => unreachable!("candidate classes are assigned in classify_candidate"),
    }
}

/// The delimiter (`$tag$`, or `$$`) that `text` starts with, if any. The scanner uses it to start a
/// dollar-quoted candidate and classification to check its end, so both read the same rule.
///
/// The tag is letters, digits or `_`, and the text must begin with `$`, so identifiers such as
/// `ab$ab$` are never mistaken for dollar-quoted strings.
/// This does not slice by byte index, so it cannot split a multibyte character.
fn dollar_delimiter(text: &str) -> Option<&str> {
    let (tag, _) = text.strip_prefix('$')?.split_once('$')?;
    if !tag.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
        return None;
    }
    text.get(..tag.len() + 2)
}

/// Whether `text` is exactly one unsigned numeric literal: `digits [. digits] [e [+|-] digits]`,
/// with `e` in either case.
///
/// `.5` and `1.` are not numbers here: the scanner starts a number only at a digit and takes a
/// `.` only when a digit follows it, so neither spelling reaches the classifier.
fn is_number(text: &str) -> bool {
    after_number(text).is_some_and(str::is_empty)
}

/// The text after the numeric literal that `text` starts with, or `None` if it starts with none.
fn after_number(text: &str) -> Option<&str> {
    let mut rest = after_digits(text)?;
    if let Some(fraction) = rest.strip_prefix('.') {
        rest = after_digits(fraction)?;
    }
    if let Some(exponent) = rest.strip_prefix(['e', 'E']) {
        rest = after_digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent))?;
    }
    Some(rest)
}

/// The text after the ASCII digits `text` starts with, or `None` if it starts with no digit.
fn after_digits(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches(|ch: char| ch.is_ascii_digit());
    (rest.len() < text.len()).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::{
        DollarQuotes, IdentifierQuote, LexError, LexErrorKind, Lexer, LexicalConfig, RawKind,
        Scanner, SourceText, SourceTooLarge, TextRange, TextSize, TokenKind,
    };

    /// Single construction point for test lexers.
    /// Every quote form (dollar quoting included) and subscripts together, so the tests cover each
    /// form and the rule for `[`.
    fn lex(source: &str) -> Lexer<'_> {
        let config = LexicalConfig {
            identifier_quotes: vec![
                IdentifierQuote::DoubleQuote,
                IdentifierQuote::Backtick,
                IdentifierQuote::Bracket,
            ],
            dollar_quotes: DollarQuotes::Strings,
            ..LexicalConfig::default()
        };
        Lexer::with_config(SourceText::try_from(source).unwrap(), config)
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
    fn raw_lexer_leaves_dialect_punctuation_uninterpreted() {
        let mut scanner = Scanner::with_config("QUALIFY @stage", LexicalConfig::default());
        assert_eq!(scanner.next_token().unwrap().kind, RawKind::Candidate);
        assert_eq!(scanner.next_token().unwrap().kind, RawKind::Whitespace);
        assert_eq!(scanner.next_token().unwrap().kind, RawKind::Punctuation);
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
        let source = "1eg3 1e3 1e+ 12.5x $ign Ty Dolla $ign 'closed' \"two words\" [two words]";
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
                (TokenKind::Word, "1eg3"),
                (TokenKind::Number, "1e3"),
                (TokenKind::Word, "1e+"),
                (TokenKind::Word, "12.5x"),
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
    fn reports_name_shape_separately_from_word_classification() {
        let mut lexer = lex("name_1 1eg3 $ign café");
        let tokens = std::iter::from_fn(|| lexer.next_token())
            .filter(|token| token.kind() != TokenKind::Whitespace)
            .collect::<Vec<_>>();

        assert_eq!(
            tokens.iter().map(|t| t.text).collect::<Vec<_>>(),
            ["name_1", "1eg3", "$ign", "café"]
        );
        assert!(tokens.iter().all(|token| token.kind() == TokenKind::Word));
        assert_eq!(
            tokens
                .iter()
                .map(|token| token.has_unquoted_name_shape())
                .collect::<Vec<_>>(),
            [true, false, false, true]
        );
    }

    #[test]
    fn scans_operators_with_longest_match_and_exact_spans() {
        let source = "+ - / % ^ = < <= <> > >= != || ::";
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
                "+", "-", "/", "%", "^", "=", "<", "<=", "<>", ">", ">=", "!=", "||", "::"
            ]
        );
    }

    #[test]
    fn malformed_tokens_carry_error_flags_and_scanning_continues() {
        let source = "€ SELECT 'open";
        let mut lexer = lex(source);
        let invalid = lexer.next_token().unwrap();
        assert_eq!(invalid.kind(), TokenKind::Unknown);
        assert_eq!(usize::from(invalid.span.len()), "€".len());
        assert_eq!(invalid.error(), Some(LexErrorKind::UnexpectedCharacter));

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

        let mut scanner = Scanner::with_config(source, LexicalConfig::default());
        assert_eq!(scanner.by_ref().count(), 3);
        assert!(scanner.next().is_none());
        assert!(scanner.next().is_none());
    }
}

#[cfg(test)]
mod lexical_config_tests {
    use super::*;

    fn lex(source: &str, config: LexicalConfig) -> Vec<(TokenKind, String, Option<LexErrorKind>)> {
        let text = SourceText::try_from(source).unwrap();
        Lexer::with_config(text, config)
            .filter(|token| token.kind() != TokenKind::Whitespace)
            .map(|token| (token.kind(), token.text.to_owned(), token.error()))
            .collect()
    }

    fn kinds(source: &str, config: LexicalConfig) -> Vec<TokenKind> {
        lex(source, config).into_iter().map(|t| t.0).collect()
    }

    #[test]
    fn backslash_escapes_keep_a_string_open_only_when_the_dialect_has_them() {
        let source = r"'it\'s'";
        let plain = lex(source, LexicalConfig::default());
        assert_ne!(plain.len(), 1, "without escapes the string ends at `\\'`");
        let escaped = lex(
            source,
            LexicalConfig {
                backslash_escapes: true,
                ..Default::default()
            },
        );
        assert_eq!(escaped, [(TokenKind::String, source.to_owned(), None)]);
        // `''` escapes either way.
        assert_eq!(
            kinds("'a''b'", LexicalConfig::default()),
            [TokenKind::String]
        );
    }

    #[test]
    fn dollar_quoted_strings_exist_only_where_the_dialect_declares_them() {
        for source in ["$a$x$a$", "$$x$$", "$tag$hello world$tag$"] {
            let plain = kinds(source, LexicalConfig::default());
            assert!(
                !plain.contains(&TokenKind::String),
                "{source}: standard SQL has no dollar quoting, got {plain:?}"
            );
            let quoted = lex(
                source,
                LexicalConfig {
                    dollar_quotes: DollarQuotes::Strings,
                    ..Default::default()
                },
            );
            assert_eq!(
                quoted,
                [(TokenKind::String, source.to_owned(), None)],
                "{source}"
            );
        }
        // Without dollar quoting, an unclosed delimiter is not an unterminated string either.
        assert_eq!(
            lex("$a$x", LexicalConfig::default())
                .iter()
                .filter_map(|token| token.2)
                .collect::<Vec<_>>(),
            []
        );
    }

    #[test]
    fn nested_block_comments_balance() {
        let source = "/* a /* b */ c */ x";
        let flat = kinds(source, LexicalConfig::default());
        assert!(flat.len() > 2, "{flat:?}");
        let nested = lex(
            source,
            LexicalConfig {
                nested_block_comments: true,
                ..Default::default()
            },
        );
        assert_eq!(nested.len(), 2);
        assert_eq!(nested[0].0, TokenKind::BlockComment);
        let open = lex(
            "/* /* */",
            LexicalConfig {
                nested_block_comments: true,
                ..Default::default()
            },
        );
        assert_eq!(open[0].2, Some(LexErrorKind::UnterminatedBlockComment));
    }

    #[test]
    fn declared_prefixes_join_the_string_after_them() {
        let config = LexicalConfig {
            string_prefixes: vec![
                StringPrefix::new("E").unwrap(),
                StringPrefix::new("x").unwrap(),
            ],
            ..Default::default()
        };
        assert_eq!(
            lex("E'a' X'ff' N'z'", config.clone())
                .iter()
                .map(|t| (t.0, t.1.as_str()))
                .collect::<Vec<_>>(),
            [
                (TokenKind::String, "E'a'"),
                (TokenKind::String, "X'ff'"),
                (TokenKind::Word, "N"),
                (TokenKind::String, "'z'"),
            ]
        );
        let unclosed = lex("E'abc", config);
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
            ..Default::default()
        };
        assert_eq!(
            lex("$1 :name ? ?2 a::b", all)
                .iter()
                .map(|t| (t.0, t.1.as_str()))
                .collect::<Vec<_>>(),
            [
                (TokenKind::Parameter, "$1"),
                (TokenKind::Parameter, ":name"),
                (TokenKind::Parameter, "?"),
                (TokenKind::Parameter, "?2"),
                (TokenKind::Word, "a"),
                (TokenKind::Operator, "::"),
                (TokenKind::Word, "b"),
            ]
        );
        assert!(!kinds("$1 :name", LexicalConfig::default()).contains(&TokenKind::Parameter));
    }

    #[test]
    fn extra_operators_match_longest_first() {
        let config = LexicalConfig {
            extra_operators: vec![Symbol::Arrow, Symbol::LongArrow, Symbol::PipeForward],
            ..Default::default()
        };
        let tokens = lex("a ->> b -> c |> d - e", config);
        let operators: Vec<_> = tokens
            .iter()
            .filter(|t| t.0 == TokenKind::Operator)
            .map(|t| t.1.as_str())
            .collect();
        assert_eq!(operators, ["->>", "->", "|>", "-"]);
    }
}

#[cfg(test)]
mod classification_tests {
    use super::{DollarQuotes, Escapes, LexErrorKind, TokenKind, classify_candidate, is_number};

    #[test]
    fn a_number_is_digits_then_an_optional_fraction_and_exponent() {
        let cases = [
            ("1", true),
            ("12.5", true),
            ("1e10", true),
            ("1.5e-3", true),
            ("2E+4", true),
            ("", false),
            (".", false),
            (".5", false),
            (".e5", false),
            ("1.", false),
            ("1.e5", false),
            ("1e", false),
            ("1e+", false),
            ("1eg3", false),
            ("12.5x", false),
            ("1.2.3", false),
        ];
        for (text, expected) in cases {
            assert_eq!(is_number(text), expected, "{text:?}");
        }
    }

    #[test]
    fn a_quoted_candidate_is_closed_only_by_its_first_unescaped_closer_at_the_end() {
        let unterminated_string = Err(LexErrorKind::UnterminatedString);
        let unterminated_identifier = Err(LexErrorKind::UnterminatedQuotedIdentifier);
        let unterminated_dollar = Err(LexErrorKind::UnterminatedDollarString);
        let string = Ok(TokenKind::String);
        let identifier = Ok(TokenKind::QuotedIdentifier);
        let cases = [
            ("'a'", Escapes::Doubled, string),
            ("'a''b'", Escapes::Doubled, string),
            ("''", Escapes::Doubled, string),
            ("'", Escapes::Doubled, unterminated_string),
            ("'a''", Escapes::Doubled, unterminated_string),
            ("'a'b", Escapes::Doubled, unterminated_string),
            (r"'it\'s'", Escapes::Doubled, unterminated_string),
            (r"'it\'s'", Escapes::DoubledOrBackslash, string),
            ("E'x'", Escapes::Doubled, string),
            ("\"a\"", Escapes::Doubled, identifier),
            ("\"\"\"\"", Escapes::Doubled, identifier),
            ("\"", Escapes::Doubled, unterminated_identifier),
            ("\"a\"\"", Escapes::Doubled, unterminated_identifier),
            ("`a`", Escapes::Doubled, identifier),
            ("[a]]b]", Escapes::Doubled, identifier),
            ("[]", Escapes::Doubled, identifier),
            ("[a]]", Escapes::Doubled, unterminated_identifier),
            ("$$x$$", Escapes::Doubled, string),
            ("$t$x$t$", Escapes::Doubled, string),
            ("$t$x$t", Escapes::Doubled, unterminated_dollar),
            ("$$", Escapes::Doubled, unterminated_dollar),
            ("$tag$tag$tag", Escapes::Doubled, unterminated_dollar),
        ];
        for (text, escapes, expected) in cases {
            assert_eq!(
                classify_candidate(text, escapes, DollarQuotes::Strings),
                expected,
                "{text:?}"
            );
        }
        // Without dollar quoting, a `$` spelling is a word, closed or not.
        for text in ["$$x$$", "$t$x$t$", "$t$x$t", "$$"] {
            assert_eq!(
                classify_candidate(text, Escapes::Doubled, DollarQuotes::Unsupported),
                Ok(TokenKind::Word),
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
