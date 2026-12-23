//! Canonical relation keys: what two spellings of one table have in common.

use std::fmt;

use chronicle_ast::{Ident, ObjectName, Quote};
use chronicle_language::{Fold, NameRules, QuotedName};

/// A name after folding: unquoted names are folded by the dialect, quoted names are kept exact.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    /// A name that is already in its canonical form (folded, or quoted and so exact), such as a
    /// dialect's default schema or a name read from stored metadata. No folding is applied.
    pub fn new(canonical: impl Into<String>) -> Name {
        Name(canonical.into())
    }

    /// The canonical form of `ident` under `fold`: an unquoted identifier is folded (`Lower` to
    /// lower case, `Upper` to upper case, `None` as written), a quoted one is kept exact. Only
    /// ASCII letters fold, as in PostgreSQL: `Ärger` and `ärger` stay different names.
    pub fn fold(ident: &Ident, fold: Fold) -> Name {
        match ident.quote {
            Quote::Delimited(_) => Name(ident.value.clone()),
            Quote::Unquoted => Name::fold_unquoted(&ident.value, fold),
        }
    }

    /// The canonical form of the unquoted spelling `text` under `fold`, as in [`Name::fold`].
    pub fn fold_unquoted(text: &str, fold: Fold) -> Name {
        Name(match fold {
            Fold::Lower => text.to_ascii_lowercase(),
            Fold::Upper => text.to_ascii_uppercase(),
            Fold::None => text.to_owned(),
        })
    }

    /// The canonical text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One qualifying level of a key (catalog or schema): either spelled out, or left to the session.
/// Ordering: every `Named` level sorts before `SessionDefault`, and `Named` levels sort by name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Qualifier {
    /// The level is known.
    Named(Name),
    /// The level was not written and the dialect has no default for it, so what it means depends
    /// on the session that runs the SQL.
    SessionDefault,
}

/// The identity of a database object that survives from one run to the next. Only relations
/// (tables and views) exist so far.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ObjectKey {
    /// A table or view.
    Relation {
        /// The database or catalog level.
        catalog: Qualifier,
        /// The schema level.
        schema: Qualifier,
        /// The relation's own name.
        name: Name,
    },
}

impl ObjectKey {
    /// The key of the relation `name` names under a dialect's name rules: each part folded by
    /// [`Name::fold`], then read as [`ObjectKey::of_names`] does.
    ///
    /// An empty part of a quoted path (`` `a..b` ``) is an error too. A quoted name that is one
    /// part may be empty here: whether it may be is the database's rule, not one about paths.
    pub fn relation(name: &ObjectName, rules: &NameRules) -> Result<ObjectKey, RelationNameError> {
        let is_empty_part = |part: &Ident| match part.quote {
            Quote::Delimited(quote) => {
                part.value.is_empty() && rules.quoted_name(quote) == QuotedName::Path
            }
            Quote::Unquoted => false,
        };
        if name.parts.iter().any(is_empty_part) {
            return Err(RelationNameError::EmptyPart);
        }
        let fold = rules.fold();
        let names = name.parts.iter().map(|part| Name::fold(part, fold));
        Ok(ObjectKey::of_names(names.collect(), rules)?)
    }

    /// The key of the relation whose name has the parts `names`, outermost first and already in
    /// canonical form. Levels fill from the right. A missing schema is the rules' default schema
    /// (folded like an unquoted name) or else [`Qualifier::SessionDefault`]; a missing catalog is
    /// always [`Qualifier::SessionDefault`].
    ///
    /// More parts than [`NameRules::name_parts`] is an error. A name with no parts cannot come
    /// from lowering; it gets an empty [`Name`] rather than a panic.
    pub fn of_names(
        mut names: Vec<Name>,
        rules: &NameRules,
    ) -> Result<ObjectKey, TooManyNameParts> {
        let allowed = rules.name_parts();
        if names.len() > usize::from(allowed) {
            return Err(TooManyNameParts {
                parts: names.len(),
                allowed,
            });
        }
        let name = names.pop().unwrap_or_else(|| Name::new(""));
        let default_schema = || {
            let schema = rules.default_schema()?;
            Some(Name::fold_unquoted(schema, rules.fold()))
        };
        let level = |name: Option<Name>| name.map_or(Qualifier::SessionDefault, Qualifier::Named);
        let schema = level(names.pop().or_else(default_schema));
        let catalog = level(names.pop());
        Ok(ObjectKey::Relation {
            catalog,
            schema,
            name,
        })
    }
}

/// Why a written relation name has no key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationNameError {
    /// It has more parts than its dialect allows, such as `a.b.c.d`.
    TooManyParts {
        /// How many parts the name has.
        parts: usize,
        /// The most parts the dialect allows.
        allowed: u8,
    },
    /// A quoted path has nothing before, after or between its dots: `` `a..b` ``.
    EmptyPart,
}

impl From<TooManyNameParts> for RelationNameError {
    fn from(TooManyNameParts { parts, allowed }: TooManyNameParts) -> Self {
        Self::TooManyParts { parts, allowed }
    }
}

impl fmt::Display for RelationNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::TooManyParts { parts, allowed } => TooManyNameParts { parts, allowed }.fmt(f),
            Self::EmptyPart => f.write_str("a relation name has an empty part"),
        }
    }
}

impl std::error::Error for RelationNameError {}

/// A list of names with more parts than a relation name has in its dialect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooManyNameParts {
    parts: usize,
    allowed: u8,
}

impl TooManyNameParts {
    /// How many parts the name has.
    pub fn parts(&self) -> usize {
        self.parts
    }

    /// The most parts the dialect allows.
    pub fn allowed(&self) -> u8 {
        self.allowed
    }
}

impl fmt::Display for TooManyNameParts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a relation name has at most {} parts, found {}",
            self.allowed, self.parts
        )
    }
}

impl std::error::Error for TooManyNameParts {}

#[cfg(test)]
mod tests {
    use super::*;
    use chronicle_ast::{Statement, lower};
    use chronicle_authoring::Dialect;
    use chronicle_source::SourceMap;

    fn name_of(sql: &str, dialect: &Dialect) -> chronicle_ast::ObjectName {
        let parse = chronicle_authoring::parse(&format!("CREATE TABLE {sql} (id int)"), dialect);
        let file = SourceMap::new().add("test.sql", "").unwrap();
        match lower(&parse, dialect.name_rules(), file).remove(0) {
            Statement::CreateTable(create) => create.name,
            other => panic!("not a create table: {other:?}"),
        }
    }

    fn key(sql: &str, dialect: &Dialect) -> Result<ObjectKey, RelationNameError> {
        ObjectKey::relation(&name_of(sql, dialect), dialect.name_rules())
    }

    fn named(text: &str) -> Qualifier {
        Qualifier::Named(Name::new(text))
    }

    fn relation(catalog: Qualifier, schema: Qualifier, name: &str) -> ObjectKey {
        ObjectKey::Relation {
            catalog,
            schema,
            name: Name::new(name),
        }
    }

    #[test]
    fn postgres_folds_unquoted_names_to_lower_case_and_keeps_quoted_names_exact() {
        let postgres = chronicle_dialects::postgres::dialect();
        let expected = relation(Qualifier::SessionDefault, named("public"), "orders");
        assert_eq!(key("orders", &postgres), Ok(expected.clone()));
        assert_eq!(key("ORDERS", &postgres), Ok(expected));
        assert_eq!(
            key("\"Orders\"", &postgres),
            Ok(relation(
                Qualifier::SessionDefault,
                named("public"),
                "Orders"
            ))
        );
    }

    #[test]
    fn every_spelling_of_a_quoted_path_has_one_key() {
        use chronicle_authoring::IdentifierQuote;
        let bigquery = Dialect::builder(
            "bq",
            chronicle_authoring::LexicalConfig {
                identifier_quotes: vec![IdentifierQuote::Backtick],
                ..chronicle_dialects::ansi::dialect().lexical().clone()
            },
        )
        .extends(&chronicle_dialects::ansi::dialect())
        .quoted_path(IdentifierQuote::Backtick)
        .fold(Fold::None)
        .build()
        .unwrap();
        let expected = key("`my-project.analytics.orders`", &bigquery);
        assert!(expected.is_ok());
        assert_eq!(key("`my-project`.analytics.orders", &bigquery), expected);
        assert_eq!(key("`my-project`.`analytics`.orders", &bigquery), expected);
    }

    #[test]
    fn folding_changes_only_ascii_letters() {
        let postgres = chronicle_dialects::postgres::dialect();
        assert_ne!(key("Ärger", &postgres), key("ärger", &postgres));
        assert_eq!(
            key("Ärger", &postgres),
            Ok(relation(
                Qualifier::SessionDefault,
                named("public"),
                "Ärger"
            ))
        );
    }

    #[test]
    fn names_fill_levels_from_the_right() {
        let postgres = chronicle_dialects::postgres::dialect();
        assert_eq!(
            key("analytics.t", &postgres),
            Ok(relation(Qualifier::SessionDefault, named("analytics"), "t"))
        );
        assert_eq!(
            key("db.analytics.t", &postgres),
            Ok(relation(named("db"), named("analytics"), "t"))
        );
        // The ANSI baseline folds to upper case and has no default schema.
        assert_eq!(
            key("t", &chronicle_dialects::ansi::dialect()),
            Ok(relation(
                Qualifier::SessionDefault,
                Qualifier::SessionDefault,
                "T"
            ))
        );
    }

    #[test]
    fn the_default_schema_is_folded_like_an_unquoted_name() {
        let dialect = Dialect::builder(
            "test",
            chronicle_dialects::ansi::dialect().lexical().clone(),
        )
        .extends(&chronicle_dialects::ansi::dialect())
        .fold(chronicle_authoring::Fold::Lower)
        .default_schema("Main")
        .build()
        .unwrap();
        assert_eq!(
            key("t", &dialect),
            Ok(relation(Qualifier::SessionDefault, named("main"), "t"))
        );
    }

    #[test]
    fn too_many_parts_is_an_error() {
        let postgres = chronicle_dialects::postgres::dialect();
        let too_many = |parts, allowed| RelationNameError::TooManyParts { parts, allowed };
        let error = key("a.b.c.d", &postgres).unwrap_err();
        assert_eq!(error, too_many(4, 3));
        assert_eq!(
            error.to_string(),
            "a relation name has at most 3 parts, found 4"
        );
        // SQLite's own grammar refuses such a name, so the dialect is one that states no depth.
        let ansi = chronicle_dialects::ansi::dialect();
        let two = Dialect::builder("two", ansi.lexical().clone())
            .extends(&ansi)
            .name_parts(2)
            .build()
            .unwrap();
        assert_eq!(key("a.b.c", &two), Err(too_many(3, 2)));
    }

    #[test]
    fn errors_are_plain_data_that_cross_threads() {
        fn assert_error<T: std::error::Error + Clone + PartialEq + Eq + Send + Sync + 'static>() {}
        assert_error::<TooManyNameParts>();
        assert_error::<RelationNameError>();
    }

    #[test]
    fn keys_ignore_where_a_name_was_written() {
        let postgres = chronicle_dialects::postgres::dialect();
        assert_eq!(key("t", &postgres), key("  t", &postgres));
    }
}
