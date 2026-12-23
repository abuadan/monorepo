//! What the grammar wanted where it stopped: the typed expectation a parse error carries. It lives
//! here, not in the parser, because a syntax hook builds one (D73) and this crate does not depend
//! on the parser.

use crate::operator_form::{Symbol, Word};
use crate::spec::{NamePosition, Separator, Terminal};
use std::fmt;

/// What the grammar wanted at this point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expectation {
    /// A statement, with the first words of a few the dialect has as examples.
    Statement(Box<[Word]>),
    SelectItem,
    TableReference,
    Expression,
    Name(NamePosition),
    /// The name a `.` promised: `SELECT a. FROM t`.
    NameAfterDot,
    /// A word of the dialect, such as `BY` after `GROUP`.
    Word(Word),
    /// A specific symbol: punctuation or an operator.
    Symbol(Symbol),
    /// A literal value: a number or a string.
    Literal,
    /// A size argument of a data type, such as the `10` in `numeric(10)`.
    TypeSize,
    /// Any of these words, symbols or tokens, from the first terminals of the alternatives. Empty
    /// means the alternatives do not begin with a terminal.
    OneOf(Box<[Terminal]>),
    /// Something that is no terminal, or any of these: an expression or `DEFAULT`.
    Either {
        what: Box<Expectation>,
        or: Box<[Terminal]>,
    },
    /// A number, such as the one a sign must be followed by.
    Number,
    /// A literal or a bare word, such as a `PRAGMA` value (`1`, `'x'`, `ON`, `WAL`).
    LiteralOrWord,
    /// Something a dialect describes in its own words, such as "a `@` name".
    Named(Box<str>),
    /// One of the dialect's statement separators or the end of input, after a complete statement.
    StatementEnd(Box<[Separator]>),
    /// Any token: what a hook that consumes the next token, whatever it is, needed when input
    /// ended.
    AnyToken,
    /// Any word: what a hook or an extension that consumes a word as a keyword needed.
    AnyWord,
    /// Any word, or a quoted name: what a hook that consumes a name needed.
    AnyName,
}

impl fmt::Display for Expectation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Statement(examples) => {
                f.write_str("a statement")?;
                let Some((last, others)) = examples.split_last() else {
                    return Ok(());
                };
                f.write_str(" (such as ")?;
                for (index, word) in others.iter().enumerate() {
                    let before = if index > 0 { ", " } else { "" };
                    write!(f, "{before}{}", word.text())?;
                }
                let before = if others.is_empty() { "" } else { " or " };
                write!(f, "{before}{})", last.text())
            }
            Self::SelectItem => f.write_str("a select item"),
            Self::TableReference => f.write_str("a table reference"),
            Self::Expression => f.write_str("an expression"),
            Self::Name(position) => position.fmt(f),
            Self::NameAfterDot => f.write_str("a name after `.`"),
            Self::Word(word) => write!(f, "keyword `{}`", word.text()),
            Self::Symbol(symbol) => write!(f, "`{}`", symbol.text()),
            Self::Literal => f.write_str("a literal"),
            Self::Number => f.write_str("a number"),
            Self::LiteralOrWord => f.write_str("a literal or a word"),
            Self::TypeSize => f.write_str("a size"),
            Self::OneOf(terminals) if terminals.is_empty() => f.write_str("a valid alternative"),
            Self::OneOf(terminals) => {
                f.write_str("one of ")?;
                for (index, terminal) in terminals.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write_terminal(f, terminal)?;
                }
                Ok(())
            }
            Self::Either { what, or } => {
                what.fmt(f)?;
                for (index, terminal) in or.iter().enumerate() {
                    let last = index + 1 == or.len();
                    f.write_str(if last { " or " } else { ", " })?;
                    write_terminal(f, terminal)?;
                }
                Ok(())
            }
            Self::Named(description) => f.write_str(description),
            Self::StatementEnd(separators) => {
                for (index, separator) in separators.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    separator.fmt(f)?;
                }
                f.write_str(if separators.is_empty() {
                    "end of input"
                } else {
                    " or end of input"
                })
            }
            Self::AnyToken => f.write_str("more input"),
            Self::AnyWord => f.write_str("a word"),
            Self::AnyName => f.write_str("a word or a quoted name"),
        }
    }
}

fn write_terminal(f: &mut fmt::Formatter<'_>, terminal: &Terminal) -> fmt::Result {
    match terminal {
        Terminal::Word(word) => write!(f, "`{}`", word.text()),
        Terminal::Symbol(symbol) => write!(f, "`{}`", symbol.text()),
        Terminal::Token(name) => write!(f, "a `{name}` token"),
        Terminal::Literal => f.write_str("a literal"),
    }
}
