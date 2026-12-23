//! Literal words: the unquoted words that are a value and not a name (D73).
//!
//! A dialect declares each with its [`LiteralMeaning`]; the grammar gives each meaning a node kind
//! of its own, so nothing after the parser reads the word to know what it is. This is a fact about
//! parsing, that `CURRENT_DATE` calls a function without brackets. It declares no function: a
//! function's name and signatures are a declaration of the dialect (D90, D11).

use super::SyntaxError;
use crate::operator_form::Word;
use chronicle_language::Words;
use chronicle_syntax::SyntaxKind;
use std::fmt;

/// What a literal word stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiteralMeaning {
    /// The null value: `NULL`.
    Null,
    /// The truth value true: `TRUE`.
    True,
    /// The truth value false: `FALSE`.
    False,
    /// A call, written without brackets, of the function the word names: `CURRENT_DATE`.
    Call,
}

impl LiteralMeaning {
    /// The kind of node a word of this meaning is parsed to.
    pub(crate) const fn node_kind(self) -> SyntaxKind {
        match self {
            Self::Null => SyntaxKind::NullLiteral,
            Self::True => SyntaxKind::TrueLiteral,
            Self::False => SyntaxKind::FalseLiteral,
            Self::Call => SyntaxKind::BareCallExpr,
        }
    }
}

impl fmt::Display for LiteralMeaning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Null => "the null value",
            Self::True => "true",
            Self::False => "false",
            Self::Call => "a call without brackets",
        })
    }
}

/// A dialect's literal words, each with its one meaning, sorted by spelling.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LiteralWords(Vec<(Word, LiteralMeaning)>);

impl LiteralWords {
    /// What `word` (ASCII case-insensitive) stands for, if it is one of these. The parser asks this
    /// of every name that begins an operand, so it allocates nothing.
    pub(crate) fn meaning(&self, word: &str) -> Option<LiteralMeaning> {
        let index = self
            .0
            .binary_search_by(|(literal, _)| {
                let upper = word.bytes().map(|byte| byte.to_ascii_uppercase());
                literal.text().bytes().cmp(upper)
            })
            .ok()?;
        self.0.get(index).map(|&(_, meaning)| meaning)
    }

    /// Drop each of `dropped`, then add each of `added`. Every word there is then must be one
    /// `words` declares.
    pub(crate) fn change(
        &mut self,
        dropped: Vec<Word>,
        added: Vec<(Word, LiteralMeaning)>,
        words: &Words,
    ) -> Result<(), SyntaxError> {
        for word in dropped {
            match self.position(&word) {
                Ok(index) => {
                    self.0.remove(index);
                }
                Err(_) => return Err(SyntaxError::UnknownLiteralWord { word }),
            }
        }
        for (word, second) in added {
            match self.position(&word) {
                Ok(index) => {
                    let first = self.0[index].1;
                    if first != second {
                        return Err(SyntaxError::ConflictingLiteralWord {
                            word,
                            first,
                            second,
                        });
                    }
                }
                Err(index) => self.0.insert(index, (word, second)),
            }
        }
        match self
            .0
            .iter()
            .find(|(word, _)| !words.is_declared(word.text()))
        {
            Some((word, _)) => Err(SyntaxError::UndeclaredWord {
                word: word.clone(),
                used_by: "a literal word".to_owned(),
            }),
            None => Ok(()),
        }
    }

    /// Where `word` is, or where it belongs.
    fn position(&self, word: &Word) -> Result<usize, usize> {
        self.0.binary_search_by(|(literal, _)| literal.cmp(word))
    }
}
