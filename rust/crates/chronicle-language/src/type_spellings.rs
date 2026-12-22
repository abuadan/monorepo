//! The data types a dialect spells, and what each spelling means.
//!
//! A [`TypeSpec`] pairs the words a type is written with (one, or several as in `DOUBLE PRECISION`)
//! with a [`TypeForm`], which says how the logical type is built from what follows: nothing, a size
//! in parentheses, or a type or fields in angle brackets. The parser matches the longest spelling
//! first; a type no spelling names is still read as a (possibly qualified) name, so a user-defined
//! type parses. Views read the same spellings to give a written type its logical type.
//!
//! ```
//! use chronicle_language::{TypeForm, TypeSpec, TypeSpellings, Word};
//! use chronicle_types::{DataType, IntWidth};
//!
//! let bigquery = TypeSpellings::builder()
//!     .spelling(TypeSpec::new([Word::other("INT64")], TypeForm::Fixed(DataType::Int(IntWidth::W64))))
//!     .build()?;
//! assert_eq!(bigquery.iter().count(), 1);
//! # Ok::<(), chronicle_language::TypeSpellingsError>(())
//! ```

use crate::word::Word;
use chronicle_types::DataType;
use std::sync::Arc;
use std::{error::Error, fmt};

/// The most words one spelling may have.
pub const MAX_SPELLING_WORDS: usize = 8;

/// How the logical type of a spelling is built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeForm {
    /// Always this type: `INT`, `BOOLEAN`, `DOUBLE PRECISION`. Parentheses with numbers may follow
    /// and are kept in the tree (`TIMESTAMP(3)`).
    Fixed(DataType),
    /// Exact numeric with optional precision and scale: `NUMERIC(10, 2)`.
    Decimal,
    /// Character data with an optional maximum length: `VARCHAR(255)`.
    Text,
    /// A list of one element type: `ARRAY<INT64>`.
    Array,
    /// A record of named or unnamed members: `STRUCT<a INT64, b STRING>`.
    Struct,
}

/// One spelling of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TypeSpec {
    /// The words, in order.
    pub words: Vec<Word>,
    pub form: TypeForm,
}

impl TypeSpec {
    pub fn new(words: impl IntoIterator<Item = Word>, form: TypeForm) -> Self {
        Self {
            words: words.into_iter().collect(),
            form,
        }
    }

    /// The words, joined by spaces, as messages show them.
    fn spelling(&self) -> String {
        self.words
            .iter()
            .map(Word::text)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// A dialect's type spellings, validated once, in declaration order (a base's first). Cheap to
/// clone (it is reference counted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeSpellings(Arc<[TypeSpec]>);

impl TypeSpellings {
    /// Start with no spellings.
    pub fn builder() -> TypeSpellingsBuilder {
        TypeSpellingsBuilder::default()
    }

    /// Every spelling, in declaration order.
    pub fn iter(&self) -> std::slice::Iter<'_, TypeSpec> {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a TypeSpellings {
    type Item = &'a TypeSpec;
    type IntoIter = std::slice::Iter<'a, TypeSpec>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Builds [`TypeSpellings`] from a base and the spellings a dialect adds.
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct TypeSpellingsBuilder {
    base: Option<TypeSpellings>,
    spellings: Vec<TypeSpec>,
}

impl TypeSpellingsBuilder {
    /// Start from `base`'s spellings.
    pub fn extends(mut self, base: &TypeSpellings) -> Self {
        self.base = Some(base.clone());
        self
    }

    /// Add a type spelling, such as BigQuery's `INT64`.
    pub fn spelling(mut self, spec: TypeSpec) -> Self {
        self.spellings.push(spec);
        self
    }

    /// Validate the spellings: each has 1 to [`MAX_SPELLING_WORDS`] words, and each is declared
    /// once.
    pub fn build(self) -> Result<TypeSpellings, TypeSpellingsError> {
        let mut specs: Vec<TypeSpec> = self
            .base
            .iter()
            .flat_map(|base| base.0.iter().cloned())
            .collect();
        for spec in self.spellings {
            let valid = !spec.words.is_empty()
                && spec.words.len() <= MAX_SPELLING_WORDS
                && spec.words.iter().all(|word| {
                    word.text()
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_alphabetic)
                });
            if !valid {
                return Err(TypeSpellingsError::InvalidSpelling {
                    spelling: spec.spelling(),
                });
            }
            if specs.iter().any(|existing| existing.words == spec.words) {
                return Err(TypeSpellingsError::DuplicateSpelling {
                    spelling: spec.spelling(),
                });
            }
            specs.push(spec);
        }
        Ok(TypeSpellings(specs.into()))
    }
}

/// Why type spellings could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeSpellingsError {
    /// A spelling has no words, too many, or a word that does not start with a letter.
    InvalidSpelling { spelling: String },
    /// The same words were declared as a spelling twice.
    DuplicateSpelling { spelling: String },
}

impl fmt::Display for TypeSpellingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSpelling { spelling } => write!(
                f,
                "`{spelling}` is not a valid type name (1 to {MAX_SPELLING_WORDS} words, each starting with a letter)"
            ),
            Self::DuplicateSpelling { spelling } => {
                write!(f, "the type name `{spelling}` is declared more than once")
            }
        }
    }
}

impl Error for TypeSpellingsError {}
