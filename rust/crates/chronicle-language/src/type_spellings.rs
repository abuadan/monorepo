//! The data types a dialect spells, and what each spelling means.
//!
//! A [`TypeSpec`] pairs the words a type is written with (one, or several as in `DOUBLE PRECISION`)
//! with a [`TypeForm`], which says how the logical type is built from what follows: nothing, a size
//! in parentheses, or a type or fields in angle brackets. The parser matches the longest spelling
//! first; a type no spelling names is still read as a (possibly qualified) name, so a user-defined
//! type parses. Whether such a name may be qualified ([`TypeNames`]) and what the brackets after a
//! type hold ([`TypeArguments`]) the dialect states too. Views read the same spellings to give a written type its logical type.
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

/// How a type that no spelling names may be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeNames {
    /// A name, or names joined by dots: `public.mood`. This is what a dialect that states nothing
    /// has; Postgres and Snowflake state theirs in M20-30.
    Qualified,
    /// One name.
    Unqualified,
}

/// What the brackets after a type hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeArguments {
    /// One or two numbers, with no sign, after a type the dialect spells. After any other, which only
    /// its database knows, any literals: `geometry('POINT', 4326)`. This is what a dialect that
    /// states nothing has; Postgres and Snowflake state theirs in M20-30.
    BySpelling,
    /// One or two numbers after any type, each with an optional sign and no digit separator.
    SignedNumbers,
}

#[derive(Debug, PartialEq, Eq)]
struct Types {
    specs: Vec<TypeSpec>,
    names: TypeNames,
    arguments: TypeArguments,
}

/// A dialect's type spellings, validated once, in declaration order (a base's first), and what a
/// type's name and brackets may hold. Cheap to clone (it is reference counted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeSpellings(Arc<Types>);

impl TypeSpellings {
    /// Start with no spellings.
    pub fn builder() -> TypeSpellingsBuilder {
        TypeSpellingsBuilder::default()
    }

    /// Every spelling, in declaration order.
    pub fn iter(&self) -> std::slice::Iter<'_, TypeSpec> {
        self.0.specs.iter()
    }

    /// How a type that no spelling names may be written.
    pub fn names(&self) -> TypeNames {
        self.0.names
    }

    /// What the brackets after a type hold.
    pub fn arguments(&self) -> TypeArguments {
        self.0.arguments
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
    names: Option<TypeNames>,
    arguments: Option<TypeArguments>,
}

impl TypeSpellingsBuilder {
    /// Start from `base`'s spellings, and what it states of names and brackets.
    pub fn extends(mut self, base: &TypeSpellings) -> Self {
        self.base = Some(base.clone());
        self
    }

    /// Add a type spelling, such as BigQuery's `INT64`.
    pub fn spelling(mut self, spec: TypeSpec) -> Self {
        self.spellings.push(spec);
        self
    }

    /// How a type that no spelling names may be written ([`TypeNames::Qualified`] if neither this
    /// nor a base states it).
    pub fn names(mut self, names: TypeNames) -> Self {
        self.names = Some(names);
        self
    }

    /// What the brackets after a type hold ([`TypeArguments::BySpelling`] if neither this nor a
    /// base states it).
    pub fn arguments(mut self, arguments: TypeArguments) -> Self {
        self.arguments = Some(arguments);
        self
    }

    /// Validate the spellings: each has 1 to [`MAX_SPELLING_WORDS`] words, and each is declared
    /// once.
    pub fn build(self) -> Result<TypeSpellings, TypeSpellingsError> {
        let mut specs: Vec<TypeSpec> = self
            .base
            .iter()
            .flat_map(|base| base.iter().cloned())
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
        let base = self.base.as_ref();
        Ok(TypeSpellings(Arc::new(Types {
            specs,
            names: self
                .names
                .or(base.map(TypeSpellings::names))
                .unwrap_or(TypeNames::Qualified),
            arguments: self
                .arguments
                .or(base.map(TypeSpellings::arguments))
                .unwrap_or(TypeArguments::BySpelling),
        })))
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
