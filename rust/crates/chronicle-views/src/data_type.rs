//! From the syntax of a data type to its logical type.

use crate::{AstNode, DataType, Name, children, is_trivia};
use chronicle_language::{TypeForm, TypeSpellings};
use chronicle_lexer::{TextRange, WholeNumberError, whole_number};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxToken, with_room};
use chronicle_types as logical;
use std::{error::Error, fmt};

/// Why a data type has no logical type: what is wrong ([`kind`](Self::kind)) and where
/// ([`span`](Self::span)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataTypeError {
    kind: DataTypeErrorKind,
    span: TextRange,
}

/// What is wrong with a data type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataTypeErrorKind {
    /// A size is not a whole number: `NUMERIC(1.5)`, `VARCHAR(10K)`.
    SizeNotWhole,
    /// A size is a whole number with a minus: `VARCHAR(-5)`.
    SizeBelowZero,
    /// A size is larger than Chronicle holds for this type.
    SizeTooLarge { max: u64 },
    /// A size after the last one this type has: the `2` of `VARCHAR(10, 2)`.
    TooManySizes { max: usize },
    /// An array that does not say what it holds: `ARRAY`.
    MissingElementType,
    /// A struct that does not say what it holds: `STRUCT`.
    MissingFields,
}

impl DataTypeError {
    pub fn kind(&self) -> DataTypeErrorKind {
        self.kind
    }

    /// The size that is wrong, or where the missing part belongs.
    pub fn span(&self) -> TextRange {
        self.span
    }
}

impl fmt::Display for DataTypeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            DataTypeErrorKind::SizeNotWhole => f.write_str("a type size must be a whole number"),
            DataTypeErrorKind::SizeBelowZero => f.write_str("a type size cannot be below zero"),
            DataTypeErrorKind::SizeTooLarge { max } => {
                write!(f, "a type size is too large: the limit is {max}")
            }
            DataTypeErrorKind::TooManySizes { max: 1 } => f.write_str("this type takes one size"),
            DataTypeErrorKind::TooManySizes { max } => {
                write!(f, "this type takes at most {max} sizes")
            }
            DataTypeErrorKind::MissingElementType => {
                f.write_str("this array does not say what type it holds")
            }
            DataTypeErrorKind::MissingFields => {
                f.write_str("this struct does not say what fields it has")
            }
        }
    }
}

impl Error for DataTypeError {}

impl DataType {
    /// What this type means under `spellings`, a dialect's type spellings: the logical type its
    /// spelling names there. A type the spellings do not name (a user-defined one) is
    /// [`logical::DataType::Other`] with the name as written, upper-cased.
    ///
    /// # Errors
    ///
    /// The first part of the type, as written, that a logical type cannot hold or that is missing.
    pub fn logical(&self, spellings: &TypeSpellings) -> Result<logical::DataType, DataTypeError> {
        with_room(|| self.logical_here(spellings))
    }

    fn logical_here(&self, spellings: &TypeSpellings) -> Result<logical::DataType, DataTypeError> {
        let words: Vec<String> = self
            .tokens()
            .filter(|token| token.kind() == SyntaxKind::Keyword)
            .map(|token| token.text().to_ascii_uppercase())
            .collect();
        // `T[]` is a type wrapping `T`: no words of its own, an inner type and a bracket.
        if words.is_empty()
            && let Some(element) = children::<DataType>(&self.0).next()
        {
            return Ok(logical::DataType::array_of(element.logical(spellings)?));
        }
        let spec = spellings.iter().find(|spec| {
            !words.is_empty()
                && spec
                    .words
                    .iter()
                    .map(|word| word.text())
                    .eq(words.iter().map(String::as_str))
        });
        let Some(spec) = spec else {
            return Ok(logical::DataType::Other(self.spelling()));
        };
        match &spec.form {
            TypeForm::Fixed(data_type) => Ok(data_type.clone()),
            TypeForm::Decimal => {
                let mut sizes = self.sizes(2)?.into_iter();
                Ok(logical::DataType::Decimal(sizes.next().map(|precision| {
                    logical::DecimalSize {
                        precision,
                        scale: sizes.next(),
                    }
                })))
            }
            TypeForm::Text => {
                let max_len = self.sizes(1)?.into_iter().next();
                Ok(logical::DataType::String { max_len })
            }
            TypeForm::Array => {
                let element = children::<DataType>(&self.0)
                    .next()
                    .ok_or_else(|| self.missing(DataTypeErrorKind::MissingElementType))?;
                Ok(logical::DataType::array_of(element.logical(spellings)?))
            }
            TypeForm::Struct => {
                let mut fields = Vec::new();
                let mut pending: Option<String> = None;
                for child in self.0.children() {
                    if let Some(name) = Name::cast(child.clone()) {
                        pending = name.text();
                    } else if let Some(member) = DataType::cast(child) {
                        fields.push(logical::Field {
                            name: pending.take(),
                            data_type: member.logical(spellings)?,
                        });
                    }
                }
                if fields.is_empty() {
                    return Err(self.missing(DataTypeErrorKind::MissingFields));
                }
                Ok(logical::DataType::Struct(fields))
            }
        }
    }

    /// The sizes written in parentheses, such as `10` and `2` in `NUMERIC(10, 2)`, for a type that
    /// has at most `max`.
    fn sizes<T: Size>(&self, max: usize) -> Result<Vec<T>, DataTypeError> {
        let mut sizes = Vec::new();
        let mut minus = None;
        for token in self.tokens() {
            match token.kind() {
                SyntaxKind::Number | SyntaxKind::String | SyntaxKind::Parameter => {}
                SyntaxKind::Operator if token.text() == "-" => {
                    minus = Some(token.text_range());
                    continue;
                }
                _ => continue,
            }
            let sign = minus.take();
            let error = |kind| DataTypeError {
                kind,
                span: sign.map_or(token.text_range(), |sign| sign.cover(token.text_range())),
            };
            let too_large = || error(DataTypeErrorKind::SizeTooLarge { max: T::MAX });
            if sizes.len() == max {
                return Err(error(DataTypeErrorKind::TooManySizes { max }));
            }
            let value = match whole_number(token.text()) {
                Err(WholeNumberError::NotWhole) => {
                    return Err(error(DataTypeErrorKind::SizeNotWhole));
                }
                _ if sign.is_some() => return Err(error(DataTypeErrorKind::SizeBelowZero)),
                Err(WholeNumberError::TooLarge) => return Err(too_large()),
                Ok(value) => value,
            };
            sizes.push(T::try_from(value).map_err(|_| too_large())?);
        }
        Ok(sizes)
    }

    /// An error where something belongs that is not there: after the last token.
    fn missing(&self, kind: DataTypeErrorKind) -> DataTypeError {
        let end = self
            .tokens()
            .filter(|token| !is_trivia(token.kind()))
            .last()
            .map_or(self.0.text_range().start(), |token| {
                token.text_range().end()
            });
        DataTypeError {
            kind,
            span: TextRange::empty(end),
        }
    }

    fn tokens(&self) -> impl Iterator<Item = SyntaxToken> + use<> {
        self.0
            .children_with_tokens()
            .filter_map(SyntaxElement::into_token)
    }

    /// The type name as written, for a type the catalog does not spell.
    fn spelling(&self) -> String {
        self.0.text().to_string().trim().to_ascii_uppercase()
    }
}

/// An integer that holds a size.
trait Size: TryFrom<u64> {
    const MAX: u64;
}

impl Size for u32 {
    const MAX: u64 = u32::MAX as u64;
}

impl Size for u64 {
    const MAX: u64 = u64::MAX;
}
