//! The symbols SQL is written with: punctuation and operator spellings, as a type.
//!
//! A [`Symbol`] is one of the common spellings or a validated custom one, so a dialect declares an
//! operator by naming it, and the scanner reads the same list. The lexer owns the type because it is
//! what the scanner recognises.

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

impl fmt::Display for Symbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Lexer, SourceText, TokenKind};

    #[test]
    fn symbols_round_trip_through_their_spelling() {
        for symbol in [Symbol::Plus, Symbol::Concat, Symbol::Cast, Symbol::Arrow] {
            assert_eq!(Symbol::from_text(symbol.text()), Some(symbol.clone()));
            assert_eq!(Symbol::custom(symbol.text()).unwrap(), symbol);
        }
        assert_eq!(Symbol::custom("#>>").unwrap(), Symbol::Custom("#>>".into()));
        assert!(Symbol::custom("a>").is_err());
    }

    /// The scanner and the type agree on which spellings need no configuration.
    #[test]
    fn the_scanner_reads_every_default_symbol_as_one_token() {
        for symbol in [
            Symbol::Plus,
            Symbol::Minus,
            Symbol::Slash,
            Symbol::Percent,
            Symbol::Caret,
            Symbol::Eq,
            Symbol::NotEq,
            Symbol::BangEq,
            Symbol::Lt,
            Symbol::LtEq,
            Symbol::Gt,
            Symbol::GtEq,
            Symbol::Concat,
            Symbol::Cast,
        ] {
            assert!(symbol.is_scanned_by_default(), "{symbol:?}");
            let tokens: Vec<_> = Lexer::new(SourceText::try_from(symbol.text()).unwrap()).collect();
            assert_eq!(tokens.len(), 1, "{symbol:?}");
            assert_eq!(tokens[0].kind(), TokenKind::Operator, "{symbol:?}");
        }
        assert!(!Symbol::Arrow.is_scanned_by_default());
    }
}
