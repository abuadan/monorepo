//! The binder: resolves the table references of the owned AST against a catalog.
//!
//! [`bind`] reads statements and produces a [`Model`]: one [`RelationRef`] per table reference,
//! with the [`Resolution`] the catalog gave, plus the [`BindError`]s found on the way. Ids
//! ([`RelationId`]) belong to the model that made them; an [`chronicle_catalog::ObjectKey`] is what
//! survives from one run to the next.
//!
//! `Model::key` returns `Result<&ObjectKey, ForeignId>`: ids carry their model's brand, so an id
//! from another model is a `ForeignId` error, never another relation's key or a silent `None`.

mod bind;
mod error;
mod model;
mod not_checked;
mod suggest;

pub use bind::bind;
pub use error::{BindError, BindErrorKind, SameName};
pub use model::{ForeignId, KeyLookup, Model, RelationDef, RelationId, RelationRef, Resolution};
pub use not_checked::{ReportedPart, not_checked_diagnostic};

#[cfg(test)]
mod tests;
