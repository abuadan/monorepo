//! The words and rules of a SQL language that every layer reads (D90): language data as separate
//! validated types, the SQL vocabulary, and a dialect's display-only label.
//!
//! - [`Words`]: which words are keywords, of which class, and where each may be a bare name
//!   ([`NamePlaces`], over the parser's [`NamePosition`]s). There is no built-in fallback: a dialect
//!   has exactly the words it declares (D82).
//! - [`NameRules`]: how names fold, how many parts a name has, how quoted text is read (D75).
//! - [`TypeSpellings`]: the data types a dialect spells, and what a type's name and brackets hold.
//! - The vocabulary: [`Word`], [`Keyword`] and the SQL:2023 reserved word list
//!   (`KEYWORDS.md`), and [`Name`] with [`name!`]. `Symbol` stays in the lexer.
//! - [`DialectLabel`]: a dialect's name, shown in messages but never compared (D21).
//!
//! Each type is built and validated on its own, with its own error (conventions.md R5). This
//! crate holds no grammar and names no dialect: the parts are assembled into a dialect in
//! `chronicle-authoring`, and each layer takes only the ones it reads.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

#[macro_use]
mod keyword_macros {
    include!(concat!(env!("OUT_DIR"), "/keywords.rs"));
}
pub mod keywords;
mod label;
mod name;
mod name_places;
mod name_rules;
mod type_spellings;
mod word;
mod words;

/// The logical types a type spelling stands for.
pub use chronicle_types::{DataType, DecimalSize, FloatWidth, IntWidth, TimeZone};
pub use keywords::{Keyword, KeywordClass};
pub use label::DialectLabel;
pub use name::{InvalidName, Name};
pub use name_places::{NamePlaces, NamePosition};
pub use name_rules::{Fold, NameDepth, NameRules, NameRulesBuilder, NameRulesError, QuotedName};
pub use type_spellings::{
    MAX_SPELLING_WORDS, TypeArguments, TypeForm, TypeNames, TypeSpec, TypeSpellings,
    TypeSpellingsBuilder, TypeSpellingsError,
};
pub use word::Word;
pub use words::{Words, WordsBuilder, WordsError};

#[cfg(test)]
mod tests;
