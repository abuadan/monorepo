//! The catalog: which relations exist, keyed so that two spellings of one table are one key.
//!
//! An [`ObjectKey`] is a relation's identity across runs, built from an owned-AST name and a
//! dialect ([`ObjectKey::relation`]). A [`Catalog`] answers whether a key exists
//! ([`InMemoryCatalog`] is one), and [`schema_changes`] reads the changes statements make to it.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod change;
mod key;
mod memory;

pub use change::{SchemaChange, schema_changes};
pub use key::{Name, ObjectKey, Qualifier, TooManyNameParts};
pub use memory::{
    Catalog, Completeness, InMemoryCatalog, Listing, Lookup, RelationInfo, UnknownReason,
};
