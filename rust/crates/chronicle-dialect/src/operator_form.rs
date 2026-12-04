//! What an operator is written as: a sequence of words and symbols, as types.
//!
//! `IS NOT DISTINCT FROM` is words, `->>` is one symbol. A [`Form`] holds [`Part`]s, each a
//! [`Word`] or a [`Symbol`], so an operator is never a bag of strings to be compared by text. A
//! word is a [`Keyword`] of the SQL standard, or a word a dialect adds (`GLOB`). A symbol is one
//! the scanner already knows, one of the common dialect operators, or a validated custom spelling.

use crate::Keyword;
use std::fmt;

/// A symbolic operator spelling.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Symbol {
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `,`
    Comma,
    /// `.`
    Dot,
    /// `;`
    Semicolon,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    Eq,
    /// `<>`
    NotEq,
    /// `!=`
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    /// `||`
    Concat,
    /// `::`
    Cast,
    /// `->`, JSON member access in PostgreSQL, MySQL and SQLite.
    Arrow,
    /// `->>`
    LongArrow,
    /// `|>`, pipe syntax in BigQuery.
    PipeForward,
    /// `@>`
    Contains,
    /// `<@`
    ContainedBy,
    /// `&&`
    Overlaps,
    /// `&`
    BitAnd,
    /// `|`
    BitOr,
    /// `~`
    BitNot,
    /// `!`
    Bang,
    /// Any other spelling, made with [`Symbol::custom`].
    Custom(Box<str>),
}

/// A custom symbol spelling that is not one or more operator characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidSymbol(pub String);

impl fmt::Display for InvalidSymbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not a valid operator spelling (one or more of {})",
            self.0,
            Symbol::CHARACTERS
        )
    }
}

impl std::error::Error for InvalidSymbol {}

impl Symbol {
    /// The characters an operator spelling is made of.
    pub const CHARACTERS: &'static str = "+ - * / < > = ~ ! @ # % ^ & | ?";

    /// How the symbol is written.
    pub fn text(&self) -> &str {
        match self {
            Self::LParen => "(",
            Self::RParen => ")",
            Self::LBracket => "[",
            Self::RBracket => "]",
            Self::Comma => ",",
            Self::Dot => ".",
            Self::Semicolon => ";",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Star => "*",
            Self::Slash => "/",
            Self::Percent => "%",
            Self::Caret => "^",
            Self::Eq => "=",
            Self::NotEq => "<>",
            Self::BangEq => "!=",
            Self::Lt => "<",
            Self::LtEq => "<=",
            Self::Gt => ">",
            Self::GtEq => ">=",
            Self::Concat => "||",
            Self::Cast => "::",
            Self::Arrow => "->",
            Self::LongArrow => "->>",
            Self::PipeForward => "|>",
            Self::Contains => "@>",
            Self::ContainedBy => "<@",
            Self::Overlaps => "&&",
            Self::BitAnd => "&",
            Self::BitOr => "|",
            Self::BitNot => "~",
            Self::Bang => "!",
            Self::Custom(text) => text,
        }
    }

    /// Whether the scanner reads this spelling as one operator without being told to. The others
    /// are added to the dialect's lexical configuration when the symbol is used in an operator.
    pub fn is_scanned_by_default(&self) -> bool {
        matches!(
            self,
            Self::LParen
                | Self::RParen
                | Self::LBracket
                | Self::RBracket
                | Self::Comma
                | Self::Dot
                | Self::Semicolon
                | Self::Plus
                | Self::Minus
                | Self::Star
                | Self::Slash
                | Self::Percent
                | Self::Caret
                | Self::Eq
                | Self::NotEq
                | Self::BangEq
                | Self::Lt
                | Self::LtEq
                | Self::Gt
                | Self::GtEq
                | Self::Concat
                | Self::Cast
        )
    }

    /// A spelling no other variant names. Fails unless every character is an operator character.
    pub fn custom(text: &str) -> Result<Self, InvalidSymbol> {
        if let Some(known) = Self::from_text(text) {
            return Ok(known);
        }
        let valid =
            !text.is_empty() && text.bytes().all(|byte| b"+-*/<>=~!@#%^&|?".contains(&byte));
        if !valid {
            return Err(InvalidSymbol(text.to_owned()));
        }
        Ok(Self::Custom(text.into()))
    }

    /// The variant spelled `text`, if there is one.
    pub fn from_text(text: &str) -> Option<Self> {
        Some(match text {
            "(" => Self::LParen,
            ")" => Self::RParen,
            "[" => Self::LBracket,
            "]" => Self::RBracket,
            "," => Self::Comma,
            "." => Self::Dot,
            ";" => Self::Semicolon,
            "+" => Self::Plus,
            "-" => Self::Minus,
            "*" => Self::Star,
            "/" => Self::Slash,
            "%" => Self::Percent,
            "^" => Self::Caret,
            "=" => Self::Eq,
            "<>" => Self::NotEq,
            "!=" => Self::BangEq,
            "<" => Self::Lt,
            "<=" => Self::LtEq,
            ">" => Self::Gt,
            ">=" => Self::GtEq,
            "||" => Self::Concat,
            "::" => Self::Cast,
            "->" => Self::Arrow,
            "->>" => Self::LongArrow,
            "|>" => Self::PipeForward,
            "@>" => Self::Contains,
            "<@" => Self::ContainedBy,
            "&&" => Self::Overlaps,
            "&" => Self::BitAnd,
            "|" => Self::BitOr,
            "~" => Self::BitNot,
            "!" => Self::Bang,
            _ => return None,
        })
    }
}

/// A word in an operator form.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Word {
    /// A word of the SQL standard.
    Keyword(Keyword),
    /// A word a dialect adds, such as `GLOB`, stored upper-case.
    Other(Box<str>),
}

impl Word {
    /// A dialect's own word. A word that is a standard keyword is read as that keyword, so
    /// `Word::other("is")` and `Keyword::Is` are the same word.
    pub fn other(text: &str) -> Self {
        text.parse::<Keyword>().map_or_else(
            |_| Self::Other(text.to_ascii_uppercase().into()),
            Self::Keyword,
        )
    }

    /// The word as written, upper-case.
    pub fn text(&self) -> &str {
        match self {
            Self::Keyword(keyword) => keyword.as_str(),
            Self::Other(text) => text,
        }
    }
}

impl From<Keyword> for Word {
    fn from(keyword: Keyword) -> Self {
        Self::Keyword(keyword)
    }
}

/// One element of an operator form.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Word(Word),
    Symbol(Symbol),
}

impl Part {
    /// Whether the source token `text` is this part: a word without regard to case, a symbol
    /// exactly.
    pub fn matches(&self, text: &str) -> bool {
        match self {
            Self::Word(word) => word.text().eq_ignore_ascii_case(text),
            Self::Symbol(symbol) => symbol.text() == text,
        }
    }

    /// How the part is written.
    pub fn text(&self) -> &str {
        match self {
            Self::Word(word) => word.text(),
            Self::Symbol(symbol) => symbol.text(),
        }
    }
}

/// What an operator is written as: one or more parts, in order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Form(Vec<Part>);

impl Form {
    /// A form of words: `Form::words([Keyword::Is, Keyword::Not, Keyword::Null])`.
    pub fn words<W: Into<Word>>(words: impl IntoIterator<Item = W>) -> Self {
        Self(
            words
                .into_iter()
                .map(|word| Part::Word(word.into()))
                .collect(),
        )
    }

    pub fn parts(&self) -> &[Part] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the source tokens begin with this form.
    pub fn matches(&self, tokens: &[&str]) -> bool {
        self.0.len() <= tokens.len()
            && self
                .0
                .iter()
                .zip(tokens)
                .all(|(part, token)| part.matches(token))
    }

    /// The symbols in this form.
    pub fn symbols(&self) -> impl Iterator<Item = &Symbol> {
        self.0.iter().filter_map(|part| match part {
            Part::Symbol(symbol) => Some(symbol),
            Part::Word(_) => None,
        })
    }
}

impl From<Keyword> for Form {
    fn from(keyword: Keyword) -> Self {
        Self(vec![Part::Word(keyword.into())])
    }
}

impl From<Word> for Form {
    fn from(word: Word) -> Self {
        Self(vec![Part::Word(word)])
    }
}

impl From<Symbol> for Form {
    fn from(symbol: Symbol) -> Self {
        Self(vec![Part::Symbol(symbol)])
    }
}

impl From<Vec<Part>> for Form {
    fn from(parts: Vec<Part>) -> Self {
        Self(parts)
    }
}

impl fmt::Display for Form {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, part) in self.0.iter().enumerate() {
            if index > 0 {
                f.write_str(" ")?;
            }
            f.write_str(part.text())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_round_trip_through_their_spelling() {
        for symbol in [
            Symbol::Plus,
            Symbol::Concat,
            Symbol::Cast,
            Symbol::Arrow,
            Symbol::PipeForward,
        ] {
            assert_eq!(Symbol::from_text(symbol.text()), Some(symbol.clone()));
            assert_eq!(Symbol::custom(symbol.text()).unwrap(), symbol);
        }
        assert_eq!(Symbol::custom("#>>").unwrap(), Symbol::Custom("#>>".into()));
        assert!(Symbol::custom("a>").is_err());
        assert!(Symbol::custom("").is_err());
    }

    #[test]
    fn a_standard_word_is_the_same_whichever_way_it_is_made() {
        assert_eq!(Word::other("is"), Word::Keyword(Keyword::Is));
        assert_eq!(Word::other("glob"), Word::Other("GLOB".into()));
    }

    #[test]
    fn a_form_matches_tokens_by_part() {
        let form = Form::words([Keyword::Is, Keyword::Not, Keyword::Null]);
        assert!(form.matches(&["is", "NOT", "null", "x"]));
        assert!(!form.matches(&["is", "not"]));
        assert_eq!(form.to_string(), "IS NOT NULL");
        assert!(Form::from(Symbol::Arrow).matches(&["->"]));
        assert!(!Form::from(Symbol::Arrow).matches(&["->>"]));
    }
}

impl PartialOrd for Word {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Word {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.text().cmp(other.text())
    }
}
