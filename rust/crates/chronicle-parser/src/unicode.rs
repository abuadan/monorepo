//! Unicode literals: `U&'..'` strings and `U&".."` identifiers (SQL:2023 5.2 SR14–23, 5.3 SR3,
//! SR11; features F392 and F393).
//!
//! The lexer only finds where such a token ends, and gives it the content kind its prefix
//! declared: `U&` is an ordinary prefix whose content is `UnicodeEscapes`, and the parser keys on
//! that kind, never on the prefix's spelling. The lexer never decides what a token means. What its
//! escapes mean depends on an optional `UESCAPE 'c'` clause after the token, which is grammar, so
//! this lives with the parser: the grammar reads the clause and calls [`UnicodeLiteral::decode`]
//! with the escape character it names, or with [`DEFAULT_ESCAPE`], and lowering decodes names the
//! same way.

use chronicle_lexer::{
    IdentifierContent, LexicalConfig, Shape, StringContent, SurrogatePairs, TextRange, TextSize,
    string_parts,
};
use std::fmt;

/// The escape character when no `UESCAPE` clause names one (SQL:2023 5.2 SR17–18).
pub const DEFAULT_ESCAPE: char = '\\';

/// Why the escapes of a Unicode literal, or the escape character a `UESCAPE` clause names, cannot
/// be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnicodeEscapeError {
    /// The escape character is followed by neither four hexits, `+` and six hexits, nor itself
    /// (SR21–23).
    Malformed,
    /// The escape names a value past U+10FFFF or a surrogate, which is no character. Where the
    /// prefix declares surrogate pairs, only a surrogate outside a pair is an error.
    NotACharacter,
    /// The `UESCAPE` value is not one character, or is a hexit, `+`, a quote or whitespace (SR16).
    InvalidEscapeCharacter,
}

impl fmt::Display for UnicodeEscapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Malformed => {
                "the escape character must be followed by four hex digits, `+` and six hex digits, or itself"
            }
            Self::NotACharacter => "the escape names no Unicode character",
            Self::InvalidEscapeCharacter => {
                "the escape character must be one character that is not a hex digit, `+`, a quote or whitespace"
            }
        })
    }
}

impl std::error::Error for UnicodeEscapeError {}

/// A [`UnicodeEscapeError`] at a range of the token's text. The range starts at the escape
/// character and ends on a character boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidUnicodeEscape {
    error: UnicodeEscapeError,
    range: TextRange,
}

impl InvalidUnicodeEscape {
    /// What is wrong with the escape.
    pub fn error(&self) -> UnicodeEscapeError {
        self.error
    }

    /// Where the escape is, relative to the start of the token's text.
    pub fn range(&self) -> TextRange {
        self.range
    }
}

impl fmt::Display for InvalidUnicodeEscape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for InvalidUnicodeEscape {}

/// Which Unicode literal a token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnicodeForm {
    /// `U&'..'`, possibly continued across lines: a character string literal.
    String,
    /// `U&".."`: a delimited identifier.
    Identifier,
}

impl UnicodeForm {
    fn quote(self) -> char {
        match self {
            Self::String => '\'',
            Self::Identifier => '"',
        }
    }
}

/// A closed `U&` token split into its quoted parts, escapes not yet decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnicodeLiteral<'a> {
    form: UnicodeForm,
    /// Each part's body (between its quotes, doubled quotes kept) and the body's byte offset.
    parts: Vec<(usize, &'a str)>,
    /// What the prefix declared a pair of surrogate escapes to be.
    pairs: SurrogatePairs,
}

/// A high surrogate escape that waits for the low one directly after it.
#[derive(Debug, Clone, Copy)]
struct HighSurrogate {
    code: u32,
    range: TextRange,
}

impl HighSurrogate {
    /// The character this and `low` name together, or `None` if `low` is no low surrogate.
    fn with(self, low: u32) -> Option<char> {
        let low = low.checked_sub(0xDC00).filter(|offset| *offset < 0x400)?;
        char::from_u32(0x1_0000 + ((self.code - 0xD800) << 10) + low)
    }

    /// The error of a high surrogate with no low one directly after it.
    fn unpaired(self) -> InvalidUnicodeEscape {
        InvalidUnicodeEscape {
            error: UnicodeEscapeError::NotACharacter,
            range: self.range,
        }
    }
}

impl<'a> UnicodeLiteral<'a> {
    /// The quoted-identifier token `text`, with its `shape` (from [`Parse::shape`](crate::Parse::shape)),
    /// read as a Unicode name: a prefix that declared `UnicodeEscapes` (`U&` in `ansi`), then one
    /// closed `".."`. `None` for any other token.
    pub fn identifier(text: &'a str, shape: Shape) -> Option<Self> {
        let (rest, pairs) = unicode_rest(text, shape)?;
        let rest = rest.strip_prefix('"')?;
        let body = rest.strip_suffix('"')?;
        let offset = text.len() - rest.len();
        (closed_body_len(rest, '"')? == body.len()).then(|| Self {
            form: UnicodeForm::Identifier,
            parts: vec![(offset, body)],
            pairs,
        })
    }

    /// The string token `text`, with its `shape`, read as a Unicode string: a prefix that
    /// declared `UnicodeEscapes`, then the closed parts the dialect's lexing joined into the token
    /// (continued strings, with any comments between the parts). `None` for any other token.
    pub fn string(text: &'a str, shape: Shape, lexical: &LexicalConfig) -> Option<Self> {
        let Shape::String(string) = shape else {
            return None;
        };
        let (rest, pairs) = unicode_rest(text, shape)?;
        if !rest.starts_with('\'') {
            return None;
        }
        let parts = string_parts(text, string, lexical)?
            .into_iter()
            .map(|part| {
                let body = TextRange::new(
                    part.start() + TextSize::from(1),
                    part.end() - TextSize::from(1),
                );
                (usize::from(body.start()), &text[body])
            })
            .collect();
        Some(Self {
            form: UnicodeForm::String,
            parts,
            pairs,
        })
    }

    /// Whether this is a string or an identifier.
    pub fn form(&self) -> UnicodeForm {
        self.form
    }

    /// The value: doubled quotes collapsed and every escape decoded, the parts of a continued
    /// string joined. Where the prefix declares it, a high and a low surrogate escape with nothing
    /// between them are one character. The error's range points at the first bad escape.
    pub fn decode(&self, escape: char) -> Result<String, InvalidUnicodeEscape> {
        let quote = self.form.quote();
        let mut value = String::new();
        let mut high: Option<HighSurrogate> = None;
        for &(offset, body) in &self.parts {
            let mut chars = body.char_indices();
            while let Some((index, ch)) = chars.next() {
                let rest = &body[index + ch.len_utf8()..];
                let doubled = ch == quote || (ch == escape && rest.starts_with(escape));
                if doubled || ch != escape {
                    if let Some(high) = high {
                        return Err(high.unpaired());
                    }
                    if doubled {
                        chars.next();
                    }
                    value.push(ch);
                    continue;
                }
                let (code, len) = match rest.strip_prefix('+') {
                    Some(six) => (hexits(six, 6), 1 + 6),
                    None => (hexits(rest, 4), 4),
                };
                // The escape character and what it was meant to cover, in whole characters, so
                // the range never ends inside one.
                let covered: usize = rest.chars().take(len).map(char::len_utf8).sum();
                let start = offset + index;
                let range = text_range(start, start + ch.len_utf8() + covered);
                let decoded = match (high.take(), code) {
                    (Some(high), code) => code
                        .and_then(|low| high.with(low))
                        .ok_or_else(|| high.unpaired())?,
                    (None, None) => {
                        return Err(InvalidUnicodeEscape {
                            error: UnicodeEscapeError::Malformed,
                            range,
                        });
                    }
                    (None, Some(code @ 0xD800..=0xDBFF))
                        if self.pairs == SurrogatePairs::OneCharacter =>
                    {
                        high = Some(HighSurrogate { code, range });
                        chars.nth(len - 1);
                        continue;
                    }
                    (None, Some(code)) => char::from_u32(code).ok_or(InvalidUnicodeEscape {
                        error: UnicodeEscapeError::NotACharacter,
                        range,
                    })?,
                };
                value.push(decoded);
                chars.nth(len - 1);
            }
        }
        match high {
            Some(high) => Err(high.unpaired()),
            None => Ok(value),
        }
    }
}

/// The escape character a `UESCAPE` clause names, from the text of its string token (`'!'`).
///
/// ```
/// use chronicle_parser::unicode::{UnicodeEscapeError, unicode_escape_character};
///
/// assert_eq!(unicode_escape_character("'!'"), Ok('!'));
/// assert_eq!(unicode_escape_character("'+'"), Err(UnicodeEscapeError::InvalidEscapeCharacter));
/// ```
pub fn unicode_escape_character(literal: &str) -> Result<char, UnicodeEscapeError> {
    let body = literal
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .ok_or(UnicodeEscapeError::InvalidEscapeCharacter)?;
    let mut chars = body.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None)
            if !ch.is_ascii_hexdigit()
                && !matches!(ch, '+' | '\'' | '"')
                && !ch.is_whitespace() =>
        {
            Ok(ch)
        }
        _ => Err(UnicodeEscapeError::InvalidEscapeCharacter),
    }
}

/// `text` after its prefix, where the token's shape says the prefix declared Unicode escapes, and
/// what it declared a pair of surrogate escapes to be. The content kind is read from the shape,
/// never the prefix's spelling, so a dialect may spell the prefix as it likes, and a `U&` it
/// declares as plain text is no Unicode literal.
fn unicode_rest(text: &str, shape: Shape) -> Option<(&str, SurrogatePairs)> {
    let (prefix, pairs) = match shape {
        Shape::String(string) if let StringContent::UnicodeEscapes(pairs) = string.content() => {
            (string.prefix(text)?, pairs)
        }
        Shape::QuotedIdentifier(name)
            if let IdentifierContent::UnicodeEscapes(pairs) = name.content() =>
        {
            (name.prefix(text)?, pairs)
        }
        Shape::String(_)
        | Shape::QuotedIdentifier(_)
        | Shape::Plain
        | Shape::Number(_)
        | Shape::Parameter(_)
        | Shape::PrefixedWord(_)
        | Shape::Unterminated(_) => return None,
    };
    Some((&text[prefix.len()..], pairs))
}

/// The length of a quoted body up to its closing quote, a doubled quote being an escaped one.
fn closed_body_len(text: &str, quote: char) -> Option<usize> {
    let mut chars = text.char_indices();
    while let Some((index, ch)) = chars.next() {
        if ch == quote {
            if text[index + 1..].starts_with(quote) {
                chars.next();
            } else {
                return Some(index);
            }
        }
    }
    None
}

/// The number the first `count` characters of `text` spell, when they are all hexits.
fn hexits(text: &str, count: usize) -> Option<u32> {
    let digits = text.get(..count)?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

fn text_range(start: usize, end: usize) -> TextRange {
    // Invariant: the text is one token of a `SourceText`, whose offsets fit in `TextSize`.
    let to_size = |offset: usize| {
        TextSize::try_from(offset).unwrap_or_else(|_| unreachable!("token offsets fit in TextSize"))
    };
    TextRange::new(to_size(start), to_size(end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chronicle_lexer::{CheckedLexicalConfig, Escapes, IdentifierPrefix, StringPrefix};

    /// `text` as a Unicode name or string, lexed as `test_sql` lexes them.
    fn parse(text: &str) -> Option<UnicodeLiteral<'_>> {
        let syntax = crate::test_sql::syntax();
        let shape = chronicle_lexer::Lexer::new(
            chronicle_lexer::SourceText::try_from(text).unwrap(),
            syntax.checked_lexical(),
        )
        .next()
        .unwrap()
        .shape();
        match shape {
            Shape::QuotedIdentifier(_) => UnicodeLiteral::identifier(text, shape),
            _ => UnicodeLiteral::string(text, shape, syntax.lexical()),
        }
    }

    fn decoded(text: &str, escape: char) -> Result<String, InvalidUnicodeEscape> {
        parse(text).unwrap().decode(escape)
    }

    fn error_at(text: &str, escape: char) -> (UnicodeEscapeError, &str) {
        let error = decoded(text, escape).unwrap_err();
        // `get`, not indexing: a range that ends inside a character is itself the failure.
        let at = text
            .get(std::ops::Range::<usize>::from(error.range()))
            .unwrap_or_else(|| panic!("{:?} is not on character boundaries", error.range()));
        (error.error(), at)
    }

    #[test]
    fn four_and_six_digit_escapes_and_a_doubled_escape_decode() {
        assert_eq!(decoded(r#"U&"d\0061t\+000061""#, '\\').unwrap(), "data");
        assert_eq!(decoded(r"u&'a\\b'", '\\').unwrap(), r"a\b");
        assert_eq!(decoded("U&'\\+01F600'", '\\').unwrap(), "😀");
        assert_eq!(decoded("U&'d!0061t!+000061 !!'", '!').unwrap(), "data !");
        // With another escape character, a backslash is an ordinary character.
        assert_eq!(decoded(r"U&'a\b'", '!').unwrap(), r"a\b");
    }

    #[test]
    fn doubled_quotes_collapse_and_continued_parts_join() {
        assert_eq!(decoded(r#"U&"a""b""#, '\\').unwrap(), "a\"b");
        assert_eq!(decoded("U&'it''s'", '\\').unwrap(), "it's");
        assert_eq!(decoded("U&'a\\0062'\n  'c\\0064'", '\\').unwrap(), "abcd");
    }

    #[test]
    fn a_bad_escape_is_reported_at_its_own_span() {
        assert_eq!(
            error_at(r"U&'ok\00ZZ'", '\\'),
            (UnicodeEscapeError::Malformed, r"\00ZZ")
        );
        assert_eq!(
            error_at(r"U&'x\'", '\\'),
            (UnicodeEscapeError::Malformed, r"\")
        );
        assert_eq!(
            error_at(r"U&'\+11FFFF'", '\\'),
            (UnicodeEscapeError::NotACharacter, r"\+11FFFF")
        );
        assert_eq!(
            error_at("U&'a'\n'!0'", '!'),
            (UnicodeEscapeError::Malformed, "!0")
        );
        // Non-ASCII text after a short escape: the range still ends on a character boundary.
        assert_eq!(
            error_at("U&'\\0éé'", '\\'),
            (UnicodeEscapeError::Malformed, "\\0éé")
        );
        assert_eq!(
            error_at("U&'\\00€'", '\\'),
            (UnicodeEscapeError::Malformed, "\\00€")
        );
    }

    /// `text` decoded where `U&` declares `pairs`; for an error, what it is and what it covers.
    fn decoded_with(
        text: &str,
        escape: char,
        pairs: SurrogatePairs,
    ) -> Result<String, (UnicodeEscapeError, &str)> {
        let string = StringContent::UnicodeEscapes(pairs);
        let name = IdentifierContent::UnicodeEscapes(pairs);
        let config = CheckedLexicalConfig::try_from(LexicalConfig {
            string_prefixes: vec![StringPrefix::new("U&", string, Escapes::Doubled).unwrap()],
            identifier_prefixes: vec![IdentifierPrefix::new("U&", name).unwrap()],
            ..crate::test_sql::lexical()
        })
        .unwrap();
        let source = chronicle_lexer::SourceText::try_from(text).unwrap();
        let token = chronicle_lexer::Lexer::new(source, &config).next().unwrap();
        let literal = UnicodeLiteral::identifier(text, token.shape())
            .or_else(|| UnicodeLiteral::string(text, token.shape(), config.declared()))
            .unwrap();
        literal
            .decode(escape)
            .map_err(|error| (error.error(), &text[error.range()]))
    }

    #[test]
    fn a_surrogate_pair_is_one_character_where_declared() {
        for (text, escape, value) in [
            (r"U&'\D83D\DE00'", '\\', "😀"),
            (r#"U&"a\D83D\DE00b""#, '\\', "a😀b"),
            (r"U&'\D83D\+00DE00'", '\\', "😀"),
            ("U&'!d83d!de00'", '!', "😀"),
            // The first and the last character a pair can name.
            (r"U&'\D800\DC00\DBFF\DFFF'", '\\', "\u{10000}\u{10FFFF}"),
            // The parts of a continued string are one string.
            ("U&'\\D83D'\n'\\DE00'", '\\', "😀"),
        ] {
            assert_eq!(
                decoded_with(text, escape, SurrogatePairs::OneCharacter),
                Ok(value.to_owned()),
                "{text}"
            );
        }
    }

    #[test]
    fn a_surrogate_pair_is_an_error_at_its_first_escape_where_rejected() {
        for text in [r"U&'\D83D\DE00'", r#"U&"\D83D\DE00""#] {
            assert_eq!(
                decoded_with(text, '\\', SurrogatePairs::Rejected),
                Err((UnicodeEscapeError::NotACharacter, r"\D83D")),
                "{text}"
            );
        }
    }

    #[test]
    fn a_surrogate_outside_a_pair_is_an_error_in_every_dialect() {
        for (text, at) in [
            (r"U&'\D83D'", r"\D83D"),
            (r"U&'\DE00'", r"\DE00"),
            (r"U&'\DE00\D83D'", r"\DE00"),
            (r"U&'\D83Dx\DE00'", r"\D83D"),
            (r"U&'\D83D\0061'", r"\D83D"),
            (r"U&'\D83D\\\DE00'", r"\D83D"),
            (r"U&'\D83D''\DE00'", r"\D83D"),
            (r"U&'\D83D\D83D\DE00'", r"\D83D"),
            // The high surrogate comes first, so it is the first bad escape.
            (r"U&'\D83D\00ZZ'", r"\D83D"),
            ("U&'\\+00D83D'\n'x'", r"\+00D83D"),
        ] {
            for pairs in [SurrogatePairs::Rejected, SurrogatePairs::OneCharacter] {
                assert_eq!(
                    decoded_with(text, '\\', pairs),
                    Err((UnicodeEscapeError::NotACharacter, at)),
                    "{text} {pairs:?}"
                );
            }
        }
    }

    #[test]
    fn only_closed_u_ampersand_tokens_are_unicode_literals() {
        for text in [
            "'x'",
            "\"x\"",
            "U&",
            "U&'x",
            "U&x",
            "U&'a' x",
            "U&\"a\" \"b\"",
            "U&'a''",
        ] {
            assert_eq!(parse(text), None, "{text:?}");
        }
        assert_eq!(
            parse("U&'a'").map(|literal| literal.form()),
            Some(UnicodeForm::String)
        );
    }

    #[test]
    fn the_escape_character_is_one_character_outside_the_reserved_ones() {
        assert_eq!(unicode_escape_character("'!'"), Ok('!'));
        assert_eq!(unicode_escape_character("'é'"), Ok('é'));
        for literal in [
            "''", "'!!'", "'a'", "'F'", "'0'", "'+'", "'\"'", "''''", "' '", "x",
        ] {
            assert_eq!(
                unicode_escape_character(literal),
                Err(UnicodeEscapeError::InvalidEscapeCharacter),
                "{literal}"
            );
        }
    }
}
