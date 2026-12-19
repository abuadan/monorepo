//! The symbols SQL is written with: punctuation and operator spellings, as a type.
//!
//! A [`Symbol`] is one of the named spellings or a validated custom one. A dialect declares the
//! symbols it has beyond the common lexical set by listing them in its
//! [`LexicalConfig`](crate::LexicalConfig), and its grammar names them in operators and rules. A
//! symbol is named for its spelling, never for what it means: what `::` or `->` means is grammar
//! (D91).

use std::fmt;

/// A symbol spelling.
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
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// `^`
    Caret,
    /// `=`
    Eq,
    /// `<>`
    NotEq,
    /// `!=`
    BangEq,
    /// `<`
    Lt,
    /// `<=`
    LtEq,
    /// `>`
    Gt,
    /// `>=`
    GtEq,
    /// `||`
    Concat,
    /// `::`
    DoubleColon,
    /// `..`
    DoublePeriod,
    /// `=>`
    EqualsGreater,
    /// `->`
    Arrow,
    /// `->>`
    LongArrow,
    /// `|>`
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
    /// `@`
    At,
    /// Any other spelling, made with [`Symbol::custom`].
    Custom(Box<str>),
}

/// A custom symbol spelling that is neither a run of operator characters nor a standard token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidSymbol(pub String);

impl fmt::Display for InvalidSymbol {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not a valid symbol spelling (one or more of {}, or one of {})",
            self.0,
            Symbol::CHARACTERS,
            Symbol::STANDARD_TOKENS.join(" ")
        )
    }
}

impl std::error::Error for InvalidSymbol {}

impl Symbol {
    /// The characters an operator spelling is made of.
    pub const CHARACTERS: &'static str = "+ - * / < > = ~ ! @ # % ^ & | ?";

    /// The standard's tokens (ISO/IEC 9075-2 Clause 5) that are not runs of operator characters,
    /// beyond the named variants. [`Symbol::custom`] accepts each of them.
    pub const STANDARD_TOKENS: &'static [&'static str] =
        &[":", "{", "}", "{-", "-}", "{\\", "\\}", "??(", "??)"];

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
            Self::DoubleColon => "::",
            Self::DoublePeriod => "..",
            Self::EqualsGreater => "=>",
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
            Self::At => "@",
            Self::Custom(text) => text,
        }
    }

    /// Whether the symbol is in the common lexical set (D91), so the scanner reads it in every
    /// dialect. Any other symbol is read only where a dialect declares it.
    pub fn is_scanned_by_default(&self) -> bool {
        crate::scanner::is_common_symbol(self.text())
    }

    /// A spelling no other variant names. Fails unless it is a run of operator characters or one
    /// of the [standard tokens](Self::STANDARD_TOKENS).
    pub fn custom(text: &str) -> Result<Self, InvalidSymbol> {
        if let Some(known) = Self::from_text(text) {
            return Ok(known);
        }
        let operator_run =
            !text.is_empty() && text.bytes().all(|byte| b"+-*/<>=~!@#%^&|?".contains(&byte));
        if !operator_run && !Self::STANDARD_TOKENS.contains(&text) {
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
            "::" => Self::DoubleColon,
            ".." => Self::DoublePeriod,
            "=>" => Self::EqualsGreater,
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
            "@" => Self::At,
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

    #[test]
    fn symbols_round_trip_through_their_spelling() {
        for symbol in [
            Symbol::Plus,
            Symbol::Concat,
            Symbol::DoubleColon,
            Symbol::DoublePeriod,
            Symbol::EqualsGreater,
            Symbol::Arrow,
        ] {
            assert_eq!(Symbol::from_text(symbol.text()), Some(symbol.clone()));
            assert_eq!(Symbol::custom(symbol.text()).unwrap(), symbol);
        }
        assert_eq!(Symbol::custom("#>>").unwrap(), Symbol::Custom("#>>".into()));
        assert!(Symbol::custom("a>").is_err());
        assert!(Symbol::custom("").is_err());
        assert!(Symbol::custom("$").is_err());
    }

    /// Every standard token can be declared (M20-22).
    #[test]
    fn every_standard_token_can_be_declared() {
        for text in [
            "..", "{-", "-}", "{\\", "\\}", "??(", "??)", ":", "{", "}", "[", "]", "?",
        ] {
            let symbol = Symbol::custom(text).unwrap();
            assert_eq!(symbol.text(), text);
        }
        assert!(Symbol::custom("{{").is_err());
    }
}
