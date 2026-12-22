//! A token's shape: which declared form the lexer matched, beside its kind (M20-24).
//!
//! A shape is information, not a rule. The grammar decides what a shape means and where it may
//! appear. A token's shape is read only by the lexer; everyone else asks it: the lexer computes the
//! shape when it lexes the token and stores it on the [`Token`](crate::Token), and a syntax token
//! is asked through `Parse::shape`, which runs the lexer again on that one token. Every shape is
//! `Copy`, with lengths into the token's own text instead of owned strings, so reading one never
//! allocates or scans. No function takes text and a [`LexicalConfig`](crate::LexicalConfig) and
//! gives a shape back: with the wrong configuration it would answer wrongly and say nothing.
//!
//! The lexer names no dialect and no specific prefix. A prefix is the dialect's declared data,
//! passed through as written, with the content kind and the escape rule the dialect gave it.

use crate::config::{Escapes, IdentifierContent, IdentifierQuote, StringContent};

/// The shape a token has: the form the lexer matched beyond its [`TokenKind`](crate::TokenKind).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shape {
    /// A token with no form beyond its kind: a word, punctuation, an operator, trivia, a malformed
    /// number, and an unterminated string that no closer alone would end (it ends in a backslash
    /// that escapes). A prefixed word keeps its [`Shape::PrefixedWord`] shape beside its
    /// `InvalidName` error, because its prefix is still known.
    Plain,
    Number(NumberShape),
    String(StringShape),
    QuotedIdentifier(QuotedIdentifierShape),
    Parameter(ParameterStyle),
    PrefixedWord(PrefixedWordShape),
    /// A quoted spelling that is not closed, with what would close it.
    Unterminated(MissingCloser),
}

/// Which form a clean number token has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumberShape {
    /// `1`, `1.5`, `.5`, `5.`, `1.5E3`, `1_000`.
    Decimal,
    /// `0x1F`, `0o17`, `0b101`.
    Radix(Radix),
    /// A large-object length: `10K`.
    Length(Multiplier),
}

/// The base of an integer with a radix prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Radix {
    Binary,
    Octal,
    Hex,
}

/// The letter of a large-object length: `K`, `M`, `G`, `T` or `P`, in either case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Multiplier {
    Kilo,
    Mega,
    Giga,
    Tera,
    Peta,
}

impl Multiplier {
    /// The multiplier a letter names, in either case.
    pub(crate) fn from_letter(letter: u8) -> Option<Self> {
        match letter.to_ascii_uppercase() {
            b'K' => Some(Self::Kilo),
            b'M' => Some(Self::Mega),
            b'G' => Some(Self::Giga),
            b'T' => Some(Self::Tera),
            b'P' => Some(Self::Peta),
            _ => None,
        }
    }
}

/// How a string token is written: its declared prefix, what its content is, and its quoting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StringShape {
    /// The length in bytes of the prefix as written, `0` for none.
    prefix_len: u32,
    content: StringContent,
    quoting: StringQuoting,
}

impl StringShape {
    pub(crate) fn new(prefix_len: usize, content: StringContent, quoting: StringQuoting) -> Self {
        Self {
            prefix_len: len_u32(prefix_len),
            content,
            quoting,
        }
    }

    /// The prefix as written in `text`, the token's own text, or `None` for an unprefixed string.
    pub fn prefix(self, text: &str) -> Option<&str> {
        text.get(..to_usize(self.prefix_len))
            .filter(|prefix| !prefix.is_empty())
    }

    /// What the string holds, as its prefix declared (`Text` where it has no prefix).
    pub fn content(self) -> StringContent {
        self.content
    }

    pub fn quoting(self) -> StringQuoting {
        self.quoting
    }
}

/// How a string is quoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StringQuoting {
    /// `'..'`, with the escape rule of its prefix, or the dialect's for an unprefixed string.
    Quoted {
        escapes: Escapes,
        parts: StringParts,
    },
    /// `$tag$..$tag$`, with no escapes. `tag_len` is the length of the tag between the dollars.
    Dollar { tag_len: u32 },
}

/// Whether a quoted string is one `'..'` or continues across a newline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StringParts {
    One,
    /// `'a'`, a newline, then `'b'` as one token.
    Continued,
}

/// How a quoted-identifier token is written: its declared prefix, what its content is, and its
/// quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QuotedIdentifierShape {
    prefix_len: u32,
    content: IdentifierContent,
    quote: IdentifierQuote,
}

impl QuotedIdentifierShape {
    pub(crate) fn new(
        prefix_len: usize,
        content: IdentifierContent,
        quote: IdentifierQuote,
    ) -> Self {
        Self {
            prefix_len: len_u32(prefix_len),
            content,
            quote,
        }
    }

    /// What the name holds, as its prefix declared (`Text` where it has no prefix).
    pub fn content(self) -> IdentifierContent {
        self.content
    }

    /// The prefix as written in `text`, the token's own text: `U&` in `U&"x"`.
    pub fn prefix(self, text: &str) -> Option<&str> {
        text.get(..to_usize(self.prefix_len))
            .filter(|prefix| !prefix.is_empty())
    }

    pub fn quote(self) -> IdentifierQuote {
        self.quote
    }
}

/// Which placeholder a parameter token is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParameterStyle {
    /// `$1`.
    DollarNumber,
    /// `?`.
    Question,
    /// `?2`.
    QuestionNumber,
    /// `:name`.
    ColonName,
}

/// How a prefixed word is written: the declared word prefix, then the word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PrefixedWordShape {
    prefix_len: u32,
}

impl PrefixedWordShape {
    pub(crate) fn new(prefix_len: usize) -> Self {
        Self {
            prefix_len: len_u32(prefix_len),
        }
    }

    /// The word prefix as written in `text`, the token's own text: `@` in `@stage`. `None` when
    /// `text` is not the token's text.
    pub fn prefix(self, text: &str) -> Option<&str> {
        text.get(..to_usize(self.prefix_len))
    }
}

/// What, written directly after an unterminated quoted token, would close it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MissingCloser {
    /// The `'` of a string, whatever its prefix.
    StringQuote,
    IdentifierQuote(IdentifierQuote),
    /// The delimiter of a dollar-quoted string: the first `len` bytes of the token's own text, of
    /// which the first `written` already end the token (`$tag$text$ta`).
    DollarDelimiter {
        written: u32,
        len: u32,
    },
}

impl MissingCloser {
    /// The closing text, given `text`, the token's own text. `None` when `text` is not the token's
    /// text.
    pub fn text(self, text: &str) -> Option<&str> {
        match self {
            Self::StringQuote => Some("'"),
            Self::IdentifierQuote(IdentifierQuote::DoubleQuote) => Some("\""),
            Self::IdentifierQuote(IdentifierQuote::Backtick) => Some("`"),
            Self::IdentifierQuote(IdentifierQuote::Bracket) => Some("]"),
            Self::DollarDelimiter { written, len } => text.get(to_usize(written)..to_usize(len)),
        }
    }
}

/// A length in bytes of a token's text. Invariant, not input validation: `Lexer::new` takes a
/// `SourceText`, which guarantees that every offset into the source fits in `u32`.
pub(crate) fn len_u32(len: usize) -> u32 {
    u32::try_from(len).unwrap_or_else(|_| unreachable!("SourceText guarantees lengths fit in u32"))
}

fn to_usize(len: u32) -> usize {
    usize::try_from(len).unwrap_or_else(|_| unreachable!("a u32 length fits in usize"))
}
