//! Shared SQL scanner and context-free lexer classification.

mod cursor;
mod scanner;

pub use rowan::{TextRange, TextSize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexErrorKind {
    UnexpectedCharacter,
    UnterminatedString,
    UnterminatedQuotedIdentifier,
    UnterminatedBlockComment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexError {
    pub kind: LexErrorKind,
    pub span: TextRange,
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
    Semicolon,
    Operator,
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
    Semicolon,
    Operator,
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

pub struct Scanner<'src> {
    cursor: cursor::Cursor<'src>,
}

impl<'src> Scanner<'src> {
    pub fn new(source: &'src str) -> Self {
        Self {
            cursor: cursor::Cursor::new(source),
        }
    }

    pub fn next_token(&mut self) -> Option<RawToken> {
        scanner::next_token(&mut self.cursor)
    }
}

/// Classifies scanner extents into SQL lexical categories without grammar
/// position or dialect configuration.
pub struct Lexer<'src> {
    source: &'src str,
    scanner: Scanner<'src>,
}

impl<'src> Lexer<'src> {
    pub fn new(source: &'src str) -> Self {
        Self {
            source,
            scanner: Scanner::new(source),
        }
    }

    /// Classify one raw extent while preserving its exact source slice/span.
    pub fn next_token(&mut self) -> Option<Token<'src>> {
        let start = self.scanner.cursor.offset();
        let raw = self.scanner.next_token()?;
        let end = start + raw.len;
        let text = &self.source[start..end];
        let classification = if raw.kind == RawKind::Candidate {
            classify_candidate(text)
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

fn classify_candidate(text: &str) -> TokenClassification {
    if text.starts_with('\'') {
        return match is_closed_quoted(text, '\'') {
            true => TokenClassification::Token(TokenKind::String),
            false => TokenClassification::TokenWithError {
                kind: TokenKind::Word,
                error: LexErrorKind::UnterminatedString,
            },
        };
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
    if is_dollar_quoted(text) {
        return TokenClassification::Token(TokenKind::String);
    }
    if is_number(text) {
        return TokenClassification::Token(TokenKind::Number);
    }
    TokenClassification::Token(TokenKind::Word)
}

fn text_range(start: usize, end: usize) -> TextRange {
    let start = TextSize::from(u32::try_from(start).expect("source exceeds Rowan TextSize range"));
    let end = TextSize::from(u32::try_from(end).expect("source exceeds Rowan TextSize range"));
    TextRange::new(start, end)
}

fn classify_raw_kind(kind: RawKind) -> TokenKind {
    match kind {
        RawKind::Comma => TokenKind::Comma,
        RawKind::Dot => TokenKind::Dot,
        RawKind::Star => TokenKind::Star,
        RawKind::LParen => TokenKind::LParen,
        RawKind::RParen => TokenKind::RParen,
        RawKind::Semicolon => TokenKind::Semicolon,
        RawKind::Operator => TokenKind::Operator,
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

fn is_dollar_quoted(text: &str) -> bool {
    let Some(first_end) = text[1..].find('$').map(|offset| offset + 1) else {
        return false;
    };
    let delimiter = &text[..=first_end];
    text.len() >= delimiter.len() * 2 && text.ends_with(delimiter)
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
    use super::{LexErrorKind, Lexer, RawKind, Scanner, TextSize, TokenKind};

    #[test]
    fn retains_exact_token_slices_and_trivia() {
        let source = "SELECT x, 12.5 FROM t -- note\n";
        let mut lexer = Lexer::new(source);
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
        let mut lexer = Lexer::new(source);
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
        let mut lexer = Lexer::new(source);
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
        let mut lexer = Lexer::new("1.2.3");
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
        let mut lexer = Lexer::new(source);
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

        let mut unterminated = Lexer::new("'open");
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

        let mut dollar_word = Lexer::new("$tag$tag$tag");
        let token = dollar_word.next_token().unwrap();
        assert_eq!(token.kind(), TokenKind::Word);
        assert_eq!(usize::from(token.span.len()), "$tag$tag$tag".len());

        let mut dollar_string = Lexer::new("$tag$hello world$tag$");
        let token = dollar_string.next_token().unwrap();
        assert_eq!(token.kind(), TokenKind::String);
        assert_eq!(usize::from(token.span.len()), "$tag$hello world$tag$".len());
    }

    #[test]
    fn reports_name_shape_separately_from_word_classification() {
        let mut lexer = Lexer::new("name_1 1eg3 $ign café");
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
        let mut lexer = Lexer::new(source);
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
        let mut lexer = Lexer::new(source);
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
}
