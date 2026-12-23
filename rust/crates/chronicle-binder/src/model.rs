//! The semantic model the binder builds.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use chronicle_ast::ObjectName;
use chronicle_catalog::{ObjectKey, RelationInfo, UnknownReason};
use chronicle_source::Span;

use crate::{BindError, ReportedPart};

/// A relation definition in one [`Model`]. It is only valid for the model that made it, and it
/// cannot be built outside this crate. Keep the [`ObjectKey`] to refer to a relation across runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RelationId {
    model: u64,
    index: usize,
}

/// A [`RelationId`] passed to a [`Model`] other than the one that made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignId {
    id: RelationId,
}

impl ForeignId {
    /// The id that was passed.
    pub fn id(&self) -> RelationId {
        self.id
    }
}

impl fmt::Display for ForeignId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("relation id from another model")
    }
}

impl std::error::Error for ForeignId {}

/// A relation definition the model knows: what [`chronicle_catalog::RelationInfo`] says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationDef {
    key: ObjectKey,
    defined_at: Span,
}

impl RelationDef {
    /// The relation's key.
    pub fn key(&self) -> &ObjectKey {
        &self.key
    }

    /// Where the relation was defined.
    pub fn defined_at(&self) -> Span {
        self.defined_at
    }
}

/// What a table reference resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// Exactly one definition.
    Definition(RelationId),
    /// More than one definition has this key.
    Ambiguous(Vec<RelationId>),
    /// The catalog is complete and has no such relation.
    NotFound,
    /// The catalog cannot say; this is not an error.
    Unknown(UnknownReason),
    /// The name is not a valid relation name, so there was nothing to look up.
    Invalid,
}

/// One table reference in the SQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationRef {
    name: ObjectName,
    span: Span,
    resolution: Resolution,
}

impl RelationRef {
    /// The name as lowered.
    pub fn name(&self) -> &ObjectName {
        &self.name
    }

    /// Where the name is, with no surrounding whitespace or comments.
    pub fn span(&self) -> Span {
        self.span
    }

    /// What the name resolved to.
    pub fn resolution(&self) -> &Resolution {
        &self.resolution
    }
}

/// The answer of [`Model::lookup`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyLookup {
    /// One definition in the model has the key.
    Found(RelationId),
    /// Several do.
    Ambiguous(Vec<RelationId>),
    /// None does.
    NotFound,
}

/// The bound view of some statements: the definitions they refer to, the references, and the
/// errors found.
#[derive(Debug, Clone)]
pub struct Model {
    brand: u64,
    definitions: Vec<RelationDef>,
    interned: HashMap<(ObjectKey, Span), RelationId>,
    /// The definitions of each key, in the order first met.
    by_key: HashMap<ObjectKey, Vec<RelationId>>,
    references: Vec<RelationRef>,
    errors: Vec<BindError>,
    not_checked: Vec<ReportedPart>,
}

static NEXT_BRAND: AtomicU64 = AtomicU64::new(0);

impl Model {
    pub(crate) fn new() -> Self {
        Model {
            brand: NEXT_BRAND.fetch_add(1, Ordering::Relaxed),
            definitions: Vec::new(),
            interned: HashMap::new(),
            by_key: HashMap::new(),
            references: Vec::new(),
            errors: Vec::new(),
            not_checked: Vec::new(),
        }
    }

    /// Every definition some reference resolved to, with its id, in the order first met.
    pub fn definitions(&self) -> impl Iterator<Item = (RelationId, &RelationDef)> {
        self.definitions.iter().enumerate().map(|(index, def)| {
            (
                RelationId {
                    model: self.brand,
                    index,
                },
                def,
            )
        })
    }

    /// Every table reference, in source order.
    pub fn references(&self) -> &[RelationRef] {
        &self.references
    }

    /// The key of `id`, or [`ForeignId`] if `id` came from another model.
    pub fn key(&self, id: RelationId) -> Result<&ObjectKey, ForeignId> {
        if id.model != self.brand {
            return Err(ForeignId { id });
        }
        self.definitions
            .get(id.index)
            .map(|def| &def.key)
            .ok_or(ForeignId { id })
    }

    /// The definitions in this model that have `key`.
    pub fn lookup(&self, key: &ObjectKey) -> KeyLookup {
        match self.by_key.get(key).map(Vec::as_slice) {
            None | Some([]) => KeyLookup::NotFound,
            Some([only]) => KeyLookup::Found(*only),
            Some(several) => KeyLookup::Ambiguous(several.to_vec()),
        }
    }

    /// The problems found while binding, in source order.
    pub fn errors(&self) -> &[BindError] {
        &self.errors
    }

    /// The parts of the SQL that were not analysed, in source order. Not an error: unknown is not
    /// wrong.
    pub fn not_checked(&self) -> &[ReportedPart] {
        &self.not_checked
    }

    pub(crate) fn push_not_checked(&mut self, part: ReportedPart) {
        self.not_checked.push(part);
    }

    pub(crate) fn intern(&mut self, info: &RelationInfo) -> RelationId {
        let slot = (info.key().clone(), info.defined_at());
        if let Some(id) = self.interned.get(&slot) {
            return *id;
        }
        let id = RelationId {
            model: self.brand,
            index: self.definitions.len(),
        };
        self.definitions.push(RelationDef {
            key: slot.0.clone(),
            defined_at: slot.1,
        });
        self.by_key.entry(slot.0.clone()).or_default().push(id);
        self.interned.insert(slot, id);
        id
    }

    pub(crate) fn push_reference(&mut self, name: ObjectName, span: Span, resolution: Resolution) {
        self.references.push(RelationRef {
            name,
            span,
            resolution,
        });
    }

    pub(crate) fn push_error(&mut self, error: BindError) {
        self.errors.push(error);
    }
}
