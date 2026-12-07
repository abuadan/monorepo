//! Shared SQL scanner and context-free lexer classification.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4). The few
// `expect`s that remain guard invariants in this crate's own code and carry an `allow` with the reason.
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod cursor;
mod scanner;
mod symbol;

pub use symbol::{InvalidSymbol, Symbol};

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

/// Classification retains the lexical category even when the spelling is
/// malformed, so callers can report an error without losing token identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenClassification {
    Token(TokenKind),
    TokenWithError {
        kind: TokenKind,
        error: LexErrorKind,
    },
}

impl TokenClassification {
    pub fn kind(self) -> TokenKind {
        match self {
            Self::Token(kind) | Self::TokenWithError { kind, .. } => kind,
        }
    }

    pub fn error(self) -> Option<LexErrorKind> {
        match self {
            Self::Token(_) => None,
            Self::TokenWithError { error, .. } => Some(error),
        }
    }
}

/// Raw category produced directly from source, independent of the parser,
/// dialect, and Rowan tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawKind {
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
pub struct RawToken {
    pub kind: RawKind,
    pub len: usize,
    pub error: Option<LexErrorKind>,
}

/// A token classified from a scanner extent. Classification never changes its
/// source text or span. The parser can attach grammar-position meaning later.
#[derive(Debug, Clone, Copy)]
pub struct Token<'src> {
    pub classification: TokenClassification,
    pub text: &'src str,
    pub span: TextRange,
}

impl Token<'_> {
    pub fn kind(self) -> TokenKind {
        self.classification.kind()
    }

    pub fn error(self) -> Option<LexErrorKind> {
        self.classification.error()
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
}

pub struct Scanner<'src> {
    cursor: cursor::Cursor<'src>,
    config: LexicalConfig,
}

impl<'src> Scanner<'src> {
    pub fn new(source: &'src str) -> Self {
        Self::with_config(source, LexicalConfig::default())
    }

    pub fn with_config(source: &'src str, config: LexicalConfig) -> Self {
        Self {
            cursor: cursor::Cursor::new(source),
            config,
        }
    }

    pub fn next_token(&mut self) -> Option<RawToken> {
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
        let classification = if raw.kind == RawKind::Candidate {
            classify_candidate(text, self.scanner.config.backslash_escapes)
        } else {
            match raw.error {
                Some(error) => TokenClassification::TokenWithError {
                    kind: classify_raw_kind(raw.kind),
                    error,
                },
                None => TokenClassification::Token(classify_raw_kind(raw.kind)),
            }
        };
        Some(Token {
            classification,
            text,
            span: text_range(start, end),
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

fn classify_candidate(text: &str, backslash: bool) -> TokenClassification {
    // A prefixed string (`E'x'`): the scanner only joins a prefix to a quote when the dialect has it.
    if let Some(quote) = text.find('\'')
        && quote > 0
        && text[..quote].bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return string_class(&text[quote..], backslash);
    }
    if text.starts_with('\'') {
        return string_class(text, backslash);
    }
    if text.starts_with('"') || text.starts_with('`') || text.starts_with('[') {
        return match is_closed_quoted(text, '"')
            || is_closed_quoted(text, '`')
            || is_closed_bracketed(text)
        {
            true => TokenClassification::Token(TokenKind::QuotedIdentifier),
            false => TokenClassification::TokenWithError {
                kind: TokenKind::Word,
                error: LexErrorKind::UnterminatedQuotedIdentifier,
            },
        };
    }
    if let Some(delimiter) = dollar_delimiter(text) {
        return if text.len() >= delimiter.len() * 2 && text.ends_with(delimiter) {
            TokenClassification::Token(TokenKind::String)
        } else {
            TokenClassification::TokenWithError {
                kind: TokenKind::Word,
                error: LexErrorKind::UnterminatedDollarString,
            }
        };
    }
    if is_number(text) {
        return TokenClassification::Token(TokenKind::Number);
    }
    TokenClassification::Token(TokenKind::Word)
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

fn is_closed_quoted(text: &str, quote: char) -> bool {
    is_closed_delimited(text, quote, quote)
}

fn is_closed_bracketed(text: &str) -> bool {
    is_closed_delimited(text, '[', ']')
}

fn is_closed_delimited(text: &str, opening: char, closing: char) -> bool {
    let mut chars = text.chars();
    if chars.next() != Some(opening) || chars.next_back() != Some(closing) {
        return false;
    }
    let interior = &text[opening.len_utf8()..text.len() - closing.len_utf8()];
    let mut remaining = interior;
    while !remaining.is_empty() {
        let Some(ch) = remaining.chars().next() else {
            return false;
        };
        if ch == closing {
            let doubled = closing.len_utf8() * 2;
            if remaining.as_bytes().get(..doubled) != Some(&[closing as u8, closing as u8][..]) {
                return false;
            }
            remaining = &remaining[doubled..];
        } else {
            remaining = &remaining[ch.len_utf8()..];
        }
    }
    true
}

/// The opening delimiter (`$tag$`) of a dollar-quoted candidate, if `text` starts with one.
///
/// The tag must match what the scanner accepted (alphanumeric or `_`), and the text must begin
/// with `$`, so identifiers such as `ab$ab$` are never mistaken for dollar-quoted strings.
/// This does not slice by byte index, so it cannot split a multibyte character.
fn dollar_delimiter(text: &str) -> Option<&str> {
    let (tag, _) = text.strip_prefix('$')?.split_once('$')?;
    if !tag.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
        return None;
    }
    text.get(..tag.len() + 2)
}

fn is_number(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = usize::from(bytes.first() == Some(&b'.'));
    let integer_start = index;
    while bytes.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
    }
    if index == integer_start && integer_start == 0 {
        return false;
    }
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let fraction_start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == fraction_start {
            return false;
        }
    }
    if bytes
        .get(index)
        .is_some_and(|byte| matches!(byte, b'e' | b'E'))
    {
        index += 1;
        if bytes
            .get(index)
            .is_some_and(|byte| matches!(byte, b'+' | b'-'))
        {
            index += 1;
        }
        let exponent_start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == exponent_start {
            return false;
        }
    }
    index == bytes.len()
}

#[cfg(test)]
mod tests {
    use super::{
        IdentifierQuote, LexError, LexErrorKind, Lexer, LexicalConfig, RawKind, Scanner,
        SourceText, SourceTooLarge, TextRange, TextSize, TokenKind,
    };

    /// Single construction point for test lexers.
    /// Every quote form and subscripts together, so the tests cover each form and the rule for `[`.
    fn lex(source: &str) -> Lexer<'_> {
        let config = LexicalConfig {
            identifier_quotes: vec![
                IdentifierQuote::DoubleQuote,
                IdentifierQuote::Backtick,
                IdentifierQuote::Bracket,
            ],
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
        let mut scanner = Scanner::new("QUALIFY @stage");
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
        assert!(matches!(
            token.classification,
            super::TokenClassification::TokenWithError {
                kind: TokenKind::Word,
                error: LexErrorKind::UnterminatedString,
            }
        ));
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

        let mut scanner = Scanner::new(source);
        assert_eq!(scanner.by_ref().count(), 3);
        assert!(scanner.next().is_none());
        assert!(scanner.next().is_none());
    }
}

fn string_class(text: &str, backslash: bool) -> TokenClassification {
    if is_closed_string(text, backslash) {
        TokenClassification::Token(TokenKind::String)
    } else {
        TokenClassification::TokenWithError {
            kind: TokenKind::Word,
            error: LexErrorKind::UnterminatedString,
        }
    }
}

/// Whether `text`, which starts with `'`, is one complete string: closed by an unescaped `'`
/// with nothing after it. `''` always escapes; `\x` does when the dialect has backslash escapes.
fn is_closed_string(text: &str, backslash: bool) -> bool {
    let mut chars = text.chars().skip(1).peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' if backslash => {
                chars.next();
            }
            '\'' => {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                } else {
                    return chars.next().is_none();
                }
            }
            _ => {}
        }
    }
    false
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
