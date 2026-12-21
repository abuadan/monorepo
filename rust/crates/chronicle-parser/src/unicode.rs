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
    IdentifierContent, LexicalConfig, Shape, StringContent, TextRange, TextSize, string_parts,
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
    /// The escape names a surrogate or a value past U+10FFFF, which is no character.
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
}

impl<'a> UnicodeLiteral<'a> {
    /// The quoted-identifier token `text`, with its `shape` (from [`Parse::shape`](crate::Parse::shape)),
    /// read as a Unicode name: a prefix that declared `UnicodeEscapes` (`U&` in `ansi`), then one
    /// closed `".."`. `None` for any other token.
    ///
    /// ```
    /// use chronicle_parser::unicode::{DEFAULT_ESCAPE, UnicodeForm, UnicodeLiteral};
    /// use chronicle_parser::{Dialect, parse};
    ///
    /// let parsed = parse(r#"SELECT 1 FROM U&"d\0061t\+000061""#, &Dialect::ansi());
    /// let token = parsed
    ///     .syntax()
    ///     .descendants_with_tokens()
    ///     .filter_map(|element| element.into_token())
    ///     .find(|token| token.text().starts_with("U&"))
    ///     .unwrap();
    /// let name = UnicodeLiteral::identifier(token.text(), parsed.shape(&token).unwrap()).unwrap();
    /// assert_eq!(name.form(), UnicodeForm::Identifier);
    /// assert_eq!(name.decode(DEFAULT_ESCAPE).unwrap(), "data");
    /// ```
    pub fn identifier(text: &'a str, shape: Shape) -> Option<Self> {
        let rest = unicode_rest(text, shape)?.strip_prefix('"')?;
        let body = rest.strip_suffix('"')?;
        let offset = text.len() - rest.len();
        (closed_body_len(rest, '"')? == body.len()).then(|| Self {
            form: UnicodeForm::Identifier,
            parts: vec![(offset, body)],
        })
    }

    /// The string token `text`, with its `shape`, read as a Unicode string: a prefix that
    /// declared `UnicodeEscapes`, then the closed parts the dialect's lexing joined into the token
    /// (continued strings, with any comments between the parts). `None` for any other token.
    pub fn string(text: &'a str, shape: Shape, lexical: &LexicalConfig) -> Option<Self> {
        let Shape::String(string) = shape else {
            return None;
        };
        let rest = unicode_rest(text, shape)?;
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
        })
    }

    /// Whether this is a string or an identifier.
    pub fn form(&self) -> UnicodeForm {
        self.form
    }

    /// The value: doubled quotes collapsed and every escape decoded, the parts of a continued
    /// string joined. The error's range points at the first bad escape.
    pub fn decode(&self, escape: char) -> Result<String, InvalidUnicodeEscape> {
        let quote = self.form.quote();
        let mut value = String::new();
        for &(offset, body) in &self.parts {
            let mut chars = body.char_indices().peekable();
            while let Some((index, ch)) = chars.next() {
                if ch == quote {
                    chars.next();
                    value.push(quote);
                } else if ch == escape {
                    let at = |len: usize| text_range(offset + index, offset + index + len);
                    let rest = &body[index + ch.len_utf8()..];
                    let (digits, len) = if rest.starts_with(escape) {
                        chars.next();
                        value.push(escape);
                        continue;
                    } else if let Some(six) = rest.strip_prefix('+') {
                        (hexits(six, 6), 2 + 6)
                    } else {
                        (hexits(rest, 4), 1 + 4)
                    };
                    let Some(digits) = digits else {
                        // The escape character and what it was meant to cover, in whole
                        // characters, so the range never ends inside one.
                        let covered: usize = rest.chars().take(len - 1).map(char::len_utf8).sum();
                        return Err(InvalidUnicodeEscape {
                            error: UnicodeEscapeError::Malformed,
                            range: at(ch.len_utf8() + covered),
                        });
                    };
                    let Some(decoded) = u32::from_str_radix(digits, 16)
                        .ok()
                        .and_then(char::from_u32)
                    else {
                        return Err(InvalidUnicodeEscape {
                            error: UnicodeEscapeError::NotACharacter,
                            range: at(ch.len_utf8() + len - 1),
                        });
                    };
                    value.push(decoded);
                    for _ in 1..len {
                        chars.next();
                    }
                } else {
                    value.push(ch);
                }
            }
        }
        Ok(value)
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

/// `text` after its prefix, where the token's shape says the prefix declared Unicode escapes. The
/// content kind is read from the shape, never the prefix's spelling, so a dialect may spell the
/// prefix as it likes, and a `U&` it declares as plain text is no Unicode literal.
fn unicode_rest(text: &str, shape: Shape) -> Option<&str> {
    let prefix = match shape {
        Shape::String(string) if string.content() == StringContent::UnicodeEscapes => {
            string.prefix(text)?
        }
        Shape::QuotedIdentifier(name) if name.content() == IdentifierContent::UnicodeEscapes => {
            name.prefix(text)?
        }
        Shape::String(_)
        | Shape::QuotedIdentifier(_)
        | Shape::Plain
        | Shape::Number(_)
        | Shape::Parameter(_)
        | Shape::PrefixedWord(_) => return None,
    };
    Some(&text[prefix.len()..])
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

/// The first `count` characters of `text`, when they are all hexits.
fn hexits(text: &str, count: usize) -> Option<&str> {
    let digits = text.get(..count)?;
    digits
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit())
        .then_some(digits)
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

    /// `text` as a Unicode name or string, strings lexed as `ansi` lexes them.
    fn parse(text: &str) -> Option<UnicodeLiteral<'_>> {
        let ansi = crate::Dialect::ansi();
        let shape = chronicle_lexer::Lexer::new(
            chronicle_lexer::SourceText::try_from(text).unwrap(),
            ansi.lexical().clone(),
        )
        .next()
        .unwrap()
        .shape();
        match shape {
            Shape::QuotedIdentifier(_) => UnicodeLiteral::identifier(text, shape),
            _ => UnicodeLiteral::string(text, shape, ansi.lexical()),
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
        // A surrogate is no character, alone or in a pair.
        assert_eq!(
            error_at(r"U&'\D83D\DE00'", '\\'),
            (UnicodeEscapeError::NotACharacter, r"\D83D")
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
