//! How a dialect reads and writes names (D75): how unquoted names fold, how many parts a relation
//! name may have, how the text inside each identifier quote is read, and, until M21-03 removes
//! it, the schema an unqualified name belongs to.
//!
//! ```
//! use chronicle_language::{Fold, NameRules};
//!
//! let postgres = NameRules::builder().fold(Fold::Lower).default_schema("public").build()?;
//! assert_eq!(postgres.fold(), Fold::Lower);
//! assert_eq!(postgres.name_parts(), 3);
//! # Ok::<(), chronicle_language::NameRulesError>(())
//! ```

use crate::name_places::NamePosition;
use chronicle_lexer::IdentifierQuote;
use std::num::NonZeroU8;
use std::sync::Arc;
use std::{error::Error, fmt};

/// How a dialect normalises an unquoted name before comparing it. A quoted name is always kept as
/// written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fold {
    /// `orders` and `ORDERS` both mean `ORDERS` (ANSI SQL, Snowflake).
    Upper,
    /// `orders` and `ORDERS` both mean `orders` (PostgreSQL).
    Lower,
    /// Unquoted names are kept as written, so `orders` and `ORDERS` differ.
    None,
}

/// How a dialect reads the text inside one identifier quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuotedName {
    /// The quoted text is one name part, dots included (`"a.b"` in PostgreSQL).
    OnePart,
    /// The quoted text is a dotted path of name parts (`` `my-project.test.table` `` in BigQuery).
    Path,
}

/// Whether the grammar holds a name to the most parts it may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameDepth {
    /// It does not: a name of any number of parts parses. This is what a dialect that states
    /// nothing has; Snowflake states its own in M20-30.
    Any,
    /// Only a schema's name, which has one part. Any other name may have any number, as in
    /// Postgres, where the grammar takes `a.b.c.d` for a table and the binder refuses it.
    UnqualifiedSchema,
    /// It does. A table's name has at most [`NameRules::name_parts`], a column's one more, and a
    /// function's as many as given here.
    Limited { function: NonZeroU8 },
}

#[derive(Debug, PartialEq, Eq)]
struct Rules {
    fold: Fold,
    default_schema: Option<Box<str>>,
    name_parts: u8,
    name_depth: NameDepth,
    identifier_quotes: Vec<IdentifierQuote>,
    quoted_paths: Vec<IdentifierQuote>,
}

/// A dialect's name rules, validated once. Cheap to clone (it is reference counted).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameRules(Arc<Rules>);

impl NameRules {
    /// Start from the standard's rules: unquoted names fold to upper case, a relation name has up
    /// to 3 parts, and no schema is assumed. A dialect states what differs.
    pub fn builder() -> NameRulesBuilder {
        NameRulesBuilder::default()
    }

    /// How unquoted names are normalised.
    pub fn fold(&self) -> Fold {
        self.0.fold
    }

    /// The schema an unqualified relation name belongs to, or `None` when the session decides. It
    /// is stored as declared and folded like an unquoted name when a key is made.
    // SCAFFOLD(M21-03): remove when binding options state the schemas an engine searches (D50).
    pub fn default_schema(&self) -> Option<&str> {
        self.0.default_schema.as_deref()
    }

    /// The most parts a relation name may have: `catalog.schema.name` is 3.
    pub fn name_parts(&self) -> u8 {
        self.0.name_parts
    }

    /// The most parts a name may have at `position`, or `None` if the grammar takes any number
    /// ([`NameDepth::Any`]). A type's name is not a matter of these rules but of
    /// [`TypeSpellings`](crate::TypeSpellings), so it has no limit here.
    pub fn most_parts(&self, position: NamePosition) -> Option<NonZeroU8> {
        let function = match self.0.name_depth {
            NameDepth::Any => return None,
            NameDepth::UnqualifiedSchema => {
                return (position == NamePosition::Schema).then_some(NonZeroU8::MIN);
            }
            NameDepth::Limited { function } => function,
        };
        // `build` refuses 0 parts.
        let relation = NonZeroU8::new(self.0.name_parts)?;
        match position {
            NamePosition::Table
            | NamePosition::Index
            | NamePosition::Constraint
            | NamePosition::Setting => Some(relation),
            NamePosition::Column | NamePosition::Operand => Some(relation.saturating_add(1)),
            NamePosition::Schema => {
                Some(NonZeroU8::new(relation.get() - 1).unwrap_or(NonZeroU8::MIN))
            }
            NamePosition::Function => Some(function),
            NamePosition::Alias
            | NamePosition::BareAlias
            | NamePosition::Label
            | NamePosition::CteName
            | NamePosition::Window
            | NamePosition::Parameter => Some(NonZeroU8::MIN),
            NamePosition::DataType => None,
        }
    }

    /// The identifier quotes names are written with, in the dialect's order: the first that reads
    /// as one part is the one a suggestion writes.
    pub fn identifier_quotes(&self) -> &[IdentifierQuote] {
        &self.0.identifier_quotes
    }

    /// How the text inside `quote` is read: one name part unless declared a path with
    /// [`NameRulesBuilder::quoted_path`].
    pub fn quoted_name(&self, quote: IdentifierQuote) -> QuotedName {
        if self.0.quoted_paths.contains(&quote) {
            QuotedName::Path
        } else {
            QuotedName::OnePart
        }
    }
}

/// Builds [`NameRules`] from a base and a list of differences.
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct NameRulesBuilder {
    base: Option<NameRules>,
    fold: Option<Fold>,
    default_schema: Option<String>,
    name_parts: Option<u8>,
    name_depth: Option<NameDepth>,
    identifier_quotes: Option<Vec<IdentifierQuote>>,
    quoted_paths: Vec<IdentifierQuote>,
}

impl NameRulesBuilder {
    /// Start from `base`'s rules; each one not given here is inherited.
    pub fn extends(mut self, base: &NameRules) -> Self {
        self.base = Some(base.clone());
        self
    }

    /// How unquoted names are normalised.
    pub fn fold(mut self, fold: Fold) -> Self {
        self.fold = Some(fold);
        self
    }

    /// The schema an unqualified relation name belongs to (`"public"` for PostgreSQL), in any
    /// case: it is folded with the rules' [`Fold`] when a key is made.
    pub fn default_schema(mut self, schema: &str) -> Self {
        self.default_schema = Some(schema.to_owned());
        self
    }

    /// The most parts a relation name may have (SQLite has 2: no catalog level).
    /// [`build`](Self::build) rejects a value outside 1 to 3 with
    /// [`NameRulesError::InvalidNameParts`].
    pub fn name_parts(mut self, parts: u8) -> Self {
        self.name_parts = Some(parts);
        self
    }

    /// Whether the grammar holds names to the most parts they may have, and how many a function's
    /// has. A dialect that states nothing, and extends none that does, takes any number
    /// ([`NameDepth::Any`]).
    pub fn name_depth(mut self, depth: NameDepth) -> Self {
        self.name_depth = Some(depth);
        self
    }

    /// The identifier quotes names are written with: the dialect's lexing declares them, and
    /// whoever assembles the dialect passes them here.
    pub fn identifier_quotes(mut self, quotes: impl IntoIterator<Item = IdentifierQuote>) -> Self {
        self.identifier_quotes = Some(quotes.into_iter().collect());
        self
    }

    /// Read the text inside `quote` as a dotted path of name parts rather than one part (BigQuery:
    /// `` `my-project.test.table` `` is `` `my-project`.test.table ``). Adds to the base's paths.
    ///
    /// [`build`](Self::build) does not check that `quote` is one of the identifier quotes. A
    /// dialect checks it against its lexing when it is assembled (`QuotedPathForUndeclaredQuote`
    /// in `chronicle-authoring`).
    pub fn quoted_path(mut self, quote: IdentifierQuote) -> Self {
        self.quoted_paths.push(quote);
        self
    }

    /// Validate the rules.
    pub fn build(self) -> Result<NameRules, NameRulesError> {
        if let Some(parts) = self.name_parts.filter(|parts| !(1..=3).contains(parts)) {
            return Err(NameRulesError::InvalidNameParts { parts });
        }
        let base = self.base.as_ref().map(|base| &*base.0);
        let identifier_quotes = self
            .identifier_quotes
            .or_else(|| base.map(|base| base.identifier_quotes.clone()))
            .unwrap_or_default();
        // A base's path rule has nothing to apply to when these rules no longer have its quote.
        let mut quoted_paths: Vec<_> = base
            .iter()
            .flat_map(|base| base.quoted_paths.iter().copied())
            .filter(|quote| identifier_quotes.contains(quote))
            .collect();
        for quote in self.quoted_paths {
            if !quoted_paths.contains(&quote) {
                quoted_paths.push(quote);
            }
        }
        Ok(NameRules(Arc::new(Rules {
            fold: self
                .fold
                .or(base.map(|base| base.fold))
                .unwrap_or(Fold::Upper),
            default_schema: self
                .default_schema
                .map(String::into_boxed_str)
                .or_else(|| base.and_then(|base| base.default_schema.clone())),
            name_parts: self
                .name_parts
                .or(base.map(|base| base.name_parts))
                .unwrap_or(3),
            name_depth: self
                .name_depth
                .or(base.map(|base| base.name_depth))
                .unwrap_or(NameDepth::Any),
            identifier_quotes,
            quoted_paths,
        })))
    }
}

/// Why name rules could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameRulesError {
    /// [`NameRulesBuilder::name_parts`] was given a value outside 1 to 3: a relation key has a
    /// catalog, a schema and a name, no more and no fewer than one.
    InvalidNameParts { parts: u8 },
}

impl fmt::Display for NameRulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidNameParts { parts } => write!(
                f,
                "a relation name has 1 to 3 parts (catalog, schema, name), not {parts}"
            ),
        }
    }
}

impl Error for NameRulesError {}
