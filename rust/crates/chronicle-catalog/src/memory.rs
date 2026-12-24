//! An in-memory [`Catalog`] built from schema changes.

use std::collections::BTreeMap;

use chronicle_ast::ObjectName;
use chronicle_source::Span;

use crate::{Name, ObjectKey, Qualifier, SchemaChange};

/// What the catalog stores about one relation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationInfo {
    key: ObjectKey,
    written: ObjectName,
    defined_at: Span,
}

impl RelationInfo {
    /// A relation with `key`, created by a statement that wrote its name as `written`, at
    /// `defined_at`.
    pub fn new(key: ObjectKey, written: ObjectName, defined_at: Span) -> Self {
        RelationInfo {
            key,
            written,
            defined_at,
        }
    }

    /// The relation's key.
    pub fn key(&self) -> &ObjectKey {
        &self.key
    }

    /// The name as the defining statement wrote it, with its spelling and quoting. The key is
    /// folded; this is what to show a person. Locations in it are of the defining statement.
    pub fn written(&self) -> &ObjectName {
        &self.written
    }

    /// Where the relation was defined.
    pub fn defined_at(&self) -> Span {
        self.defined_at
    }
}

/// The result of looking a relation up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup<'a> {
    /// Exactly one relation has this key.
    Found(&'a RelationInfo),
    /// More than one definition has this key.
    Ambiguous(&'a [RelationInfo]),
    /// The catalog is complete and has no such relation.
    NotFound,
    /// The catalog cannot say whether the relation exists.
    Unknown(UnknownReason),
}

/// Why a lookup could not be answered with yes or no.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownReason {
    /// The catalog does not claim to list every relation.
    IncompleteMetadata,
    /// A relation with that name exists, but whether it is the one asked for depends on the
    /// session's catalog.
    SessionCatalog,
    /// A relation with that name exists, but whether it is the one asked for depends on the
    /// session's schema.
    SessionSchema,
}

/// A source of truth about which relations exist.
pub trait Catalog {
    /// Looks `key` up.
    fn relation(&self, key: &ObjectKey) -> Lookup<'_>;

    /// The relations this catalog is willing to consider as "did you mean" suggestions for
    /// `near`, one per key (the first definition, if a key was defined more than once).
    ///
    /// The catalog decides how far it looks, and the order it returns is the order ties are
    /// broken in, so it must be the same on every run. [`InMemoryCatalog`] returns every stored
    /// relation in key order. A catalog that lists everything in [`Catalog::relations`] returns
    /// the same here, and the binder reads its list once instead of asking for every name; one
    /// that does not list (a live connector) can narrow it to, say, the relations in the same
    /// schema or dataset as `near`.
    fn candidates(&self, near: &ObjectKey) -> Vec<&RelationInfo>;

    /// Every relation the catalog holds. A catalog should list everything it can; one
    /// that cannot must say so with [`Listing::NotListed`], never return part of them.
    fn relations(&self) -> Listing<'_>;
}

/// What a catalog can say about every relation it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listing<'a> {
    /// Every stored relation, in key order, each definition once.
    All(Vec<&'a RelationInfo>),
    /// The catalog looks relations up on demand and does not list them.
    NotListed,
}

/// Whether a catalog lists every relation that exists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completeness {
    /// A relation that is not stored does not exist.
    Complete,
    /// A relation that is not stored may still exist.
    Incomplete,
}

/// A [`Catalog`] held in memory, filled by [`InMemoryCatalog::apply`].
#[derive(Debug, Clone)]
pub struct InMemoryCatalog {
    completeness: Completeness,
    relations: BTreeMap<ObjectKey, Vec<RelationInfo>>,
    /// The stored keys for each relation name, so the session-default rule looks only at keys
    /// with the name asked for.
    by_name: BTreeMap<Name, Vec<ObjectKey>>,
}

/// Which level the session decides, for a stored key that matches the lookup key in every other
/// way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mismatch {
    Schema,
    Catalog,
}

/// How one level of a stored key relates to the same level of the wanted key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LevelMatch {
    /// Both are named and different: the keys cannot be the same relation.
    Differs,
    /// Both are named and equal, or both are session-decided.
    Same,
    /// Exactly one is session-decided, so the session decides whether they are the same.
    SessionDecides,
}

fn match_level(stored: &Qualifier, wanted: &Qualifier) -> LevelMatch {
    match (stored, wanted) {
        (Qualifier::Named(a), Qualifier::Named(b)) if a == b => LevelMatch::Same,
        (Qualifier::Named(_), Qualifier::Named(_)) => LevelMatch::Differs,
        (Qualifier::SessionDefault, Qualifier::SessionDefault) => LevelMatch::Same,
        (Qualifier::Named(_), Qualifier::SessionDefault)
        | (Qualifier::SessionDefault, Qualifier::Named(_)) => LevelMatch::SessionDecides,
    }
}

impl InMemoryCatalog {
    /// An empty catalog.
    pub fn new(completeness: Completeness) -> Self {
        InMemoryCatalog {
            completeness,
            relations: BTreeMap::new(),
            by_name: BTreeMap::new(),
        }
    }

    /// Records a change.
    pub fn apply(&mut self, change: &SchemaChange) {
        match change {
            SchemaChange::Create {
                relation,
                written,
                at,
            } => {
                let ObjectKey::Relation { name, .. } = relation;
                let infos = self.relations.entry(relation.clone()).or_default();
                if infos.is_empty() {
                    self.by_name
                        .entry(name.clone())
                        .or_default()
                        .push(relation.clone());
                }
                infos.push(RelationInfo::new(relation.clone(), written.clone(), *at));
            }
        }
    }

    /// The level the session decides, if the stored key matches `wanted` in every other way (same
    /// name, and each level equal or session-decided on at least one side).
    fn mismatch(stored: &ObjectKey, wanted: &ObjectKey) -> Option<Mismatch> {
        let (
            ObjectKey::Relation {
                catalog: stored_catalog,
                schema: stored_schema,
                name: stored_name,
            },
            ObjectKey::Relation {
                catalog: wanted_catalog,
                schema: wanted_schema,
                name: wanted_name,
            },
        ) = (stored, wanted);
        if stored_name != wanted_name {
            return None;
        }
        let catalog = match_level(stored_catalog, wanted_catalog);
        let schema = match_level(stored_schema, wanted_schema);
        if catalog == LevelMatch::Differs || schema == LevelMatch::Differs {
            None
        } else if catalog == LevelMatch::SessionDecides {
            Some(Mismatch::Catalog)
        } else if schema == LevelMatch::SessionDecides {
            Some(Mismatch::Schema)
        } else {
            None
        }
    }
}

impl Catalog for InMemoryCatalog {
    fn relation(&self, key: &ObjectKey) -> Lookup<'_> {
        match self.relations.get(key).map(Vec::as_slice) {
            Some([only]) => return Lookup::Found(only),
            Some([]) | None => {}
            Some(several) => return Lookup::Ambiguous(several),
        }
        let ObjectKey::Relation { name, .. } = key;
        let mismatches: Vec<Mismatch> = self
            .by_name
            .get(name)
            .into_iter()
            .flatten()
            .filter_map(|stored| Self::mismatch(stored, key))
            .collect();
        if mismatches.contains(&Mismatch::Catalog) {
            Lookup::Unknown(UnknownReason::SessionCatalog)
        } else if !mismatches.is_empty() {
            Lookup::Unknown(UnknownReason::SessionSchema)
        } else {
            match self.completeness {
                Completeness::Complete => Lookup::NotFound,
                Completeness::Incomplete => Lookup::Unknown(UnknownReason::IncompleteMetadata),
            }
        }
    }

    fn candidates(&self, _near: &ObjectKey) -> Vec<&RelationInfo> {
        self.relations
            .values()
            .filter_map(|infos| infos.first())
            .collect()
    }

    fn relations(&self) -> Listing<'_> {
        Listing::All(self.relations.values().flatten().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Name, ObjectKey, Qualifier, SchemaChange};
    use chronicle_source::{SourceMap, Span};

    fn span() -> Span {
        Span {
            file: SourceMap::new().add("test.sql", "").unwrap(),
            range: <_>::default(),
        }
    }

    fn key(catalog: Option<&str>, schema: Option<&str>, name: &str) -> ObjectKey {
        let level = |text: Option<&str>| match text {
            Some(text) => Qualifier::Named(Name::new(text)),
            None => Qualifier::SessionDefault,
        };
        ObjectKey::Relation {
            catalog: level(catalog),
            schema: level(schema),
            name: Name::new(name),
        }
    }

    fn written_as(key: &ObjectKey) -> ObjectName {
        let ObjectKey::Relation { name, .. } = key;
        let loc = chronicle_ast::Loc(span());
        ObjectName {
            qualifiers: Vec::new(),
            name: chronicle_ast::Ident {
                value: name.as_str().to_owned(),
                quote: chronicle_ast::Quote::Unquoted,
                loc: loc.clone(),
            },
            written: name.as_str().to_owned(),
            loc,
        }
    }

    fn catalog_with(completeness: Completeness, keys: &[ObjectKey]) -> InMemoryCatalog {
        let mut catalog = InMemoryCatalog::new(completeness);
        for relation in keys {
            catalog.apply(&SchemaChange::Create {
                relation: relation.clone(),
                written: written_as(relation),
                at: span(),
            });
        }
        catalog
    }

    #[test]
    fn a_fully_qualified_name_defined_as_written_is_found() {
        let wanted = key(Some("analytics"), Some("events"), "page_views");
        let catalog = catalog_with(Completeness::Complete, std::slice::from_ref(&wanted));
        match catalog.relation(&wanted) {
            Lookup::Found(info) => {
                assert_eq!(info.key(), &wanted);
                assert_eq!(info.defined_at(), span());
            }
            other => panic!("expected Found, got {other:?}"),
        }
    }

    #[test]
    fn a_session_decided_level_is_unknown_not_missing() {
        let session = key(None, Some("events"), "page_views");
        let full = key(Some("analytics"), Some("events"), "page_views");
        let catalog = catalog_with(Completeness::Complete, std::slice::from_ref(&session));
        assert_eq!(
            catalog.relation(&full),
            Lookup::Unknown(UnknownReason::SessionCatalog)
        );
        let catalog = catalog_with(Completeness::Complete, std::slice::from_ref(&full));
        assert_eq!(
            catalog.relation(&session),
            Lookup::Unknown(UnknownReason::SessionCatalog)
        );
    }

    #[test]
    fn a_session_decided_schema_is_unknown_not_missing() {
        let session = key(None, None, "t");
        let named = key(None, Some("s"), "t");
        let catalog = catalog_with(Completeness::Incomplete, std::slice::from_ref(&session));
        assert_eq!(
            catalog.relation(&named),
            Lookup::Unknown(UnknownReason::SessionSchema)
        );
        // A different name is still just a miss.
        assert_eq!(
            catalog.relation(&key(None, None, "u")),
            Lookup::Unknown(UnknownReason::IncompleteMetadata)
        );
    }

    #[test]
    fn a_miss_against_complete_metadata_is_not_found() {
        let catalog = catalog_with(Completeness::Complete, &[key(None, Some("s"), "a")]);
        assert_eq!(
            catalog.relation(&key(None, Some("s"), "b")),
            Lookup::NotFound
        );
        assert_eq!(
            catalog.relation(&key(None, Some("other"), "a")),
            Lookup::NotFound
        );
    }

    #[test]
    fn a_miss_against_incomplete_metadata_is_unknown() {
        let catalog = catalog_with(Completeness::Incomplete, &[key(None, Some("s"), "a")]);
        assert_eq!(
            catalog.relation(&key(None, Some("s"), "b")),
            Lookup::Unknown(UnknownReason::IncompleteMetadata)
        );
    }

    #[test]
    fn a_table_created_twice_is_ambiguous() {
        let twice = key(None, Some("s"), "a");
        let catalog = catalog_with(Completeness::Complete, &[twice.clone(), twice.clone()]);
        match catalog.relation(&twice) {
            Lookup::Ambiguous(infos) => assert_eq!(infos.len(), 2),
            other => panic!("expected Ambiguous, got {other:?}"),
        }
    }

    #[test]
    fn candidates_are_every_stored_key_in_the_same_order_every_run() {
        let keys = [
            key(None, Some("s"), "c"),
            key(Some("db"), Some("s"), "a"),
            key(None, Some("s"), "b"),
            key(Some("db"), Some("s"), "c"),
            key(None, Some("other"), "z"),
        ];
        let mut expected: Vec<&ObjectKey> = keys.iter().collect();
        expected.sort();
        let near = key(None, Some("s"), "q");
        for order in [
            [0, 1, 2, 3, 4],
            [4, 3, 2, 1, 0],
            [2, 0, 3, 1, 4],
            [1, 3, 4, 0, 2],
        ] {
            let shuffled: Vec<ObjectKey> = order.iter().map(|&i| keys[i].clone()).collect();
            let catalog = catalog_with(Completeness::Complete, &shuffled);
            let got: Vec<&ObjectKey> = catalog
                .candidates(&near)
                .into_iter()
                .map(RelationInfo::key)
                .collect();
            assert_eq!(got, expected);
        }
    }

    #[test]
    fn both_levels_session_decided_is_reported_as_session_catalog() {
        let catalog = catalog_with(Completeness::Complete, &[key(None, None, "t")]);
        assert_eq!(
            catalog.relation(&key(Some("db"), Some("s"), "t")),
            Lookup::Unknown(UnknownReason::SessionCatalog)
        );
    }

    #[test]
    fn relations_lists_every_definition_in_key_order() {
        let b_y = key(None, Some("b"), "y");
        let a_z = key(None, Some("a"), "z");
        let catalog = catalog_with(
            Completeness::Complete,
            &[b_y.clone(), a_z.clone(), a_z.clone()],
        );
        let Listing::All(infos) = catalog.relations() else {
            panic!("an in-memory catalog lists its relations");
        };
        let keys: Vec<&ObjectKey> = infos.into_iter().map(RelationInfo::key).collect();
        assert_eq!(keys, [&a_z, &a_z, &b_y]);
    }
}
