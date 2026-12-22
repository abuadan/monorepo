//! Chronicle's built-in SQL dialects, one module each, and the [`Registry`] the command line looks
//! names up in.
//!
//! `Registry::builtin` lists the ANSI dialect first (`ansi`), then the others alphabetically.
//! `Registry::get` matches names ignoring ASCII case; an unknown name is an `UnknownDialect` error
//! that lists the built-in names.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub mod ansi;
pub mod postgres;
mod registry;
pub mod snowflake;
pub mod sqlite;

pub use registry::{DuplicateDialect, Registry, UnknownDialect};

#[cfg(test)]
mod tests {
    use super::{DuplicateDialect, Registry, UnknownDialect};

    #[test]
    fn the_builtin_registry_names_every_built_in_dialect_in_order() {
        assert_eq!(
            Registry::builtin().names().collect::<Vec<_>>(),
            ["ansi", "postgres", "snowflake", "sqlite"]
        );
    }

    #[test]
    fn lookup_finds_a_built_in_dialect_ignoring_ascii_case() {
        let registry = Registry::builtin();
        assert_eq!(registry.get("sqlite"), Ok(crate::sqlite::dialect()));
        assert_eq!(registry.get("SQLite"), Ok(crate::sqlite::dialect()));
        assert_eq!(registry.get("ansi"), Ok(crate::ansi::dialect()));
        assert_eq!(registry.get("ANSI"), Ok(crate::ansi::dialect()));
        assert_eq!(registry.get("postgres"), Ok(crate::postgres::dialect()));
        assert_eq!(registry.get("snowflake"), Ok(crate::snowflake::dialect()));
    }

    #[test]
    fn an_unknown_name_is_an_error_listing_the_known_names() {
        let error = Registry::builtin().get("oracle").unwrap_err();
        assert_eq!(error.name(), "oracle");
        assert_eq!(error.known(), ["ansi", "postgres", "snowflake", "sqlite"]);
        assert_eq!(
            error.to_string(),
            "unknown dialect `oracle`; expected one of: ansi, postgres, snowflake, sqlite"
        );
    }

    /// A dialect that is `ansi` under another name.
    fn named(name: &str) -> chronicle_authoring::Dialect {
        let ansi = crate::ansi::dialect();
        chronicle_authoring::Dialect::builder(name, ansi.lexical().clone())
            .extends(&ansi)
            .build()
            .unwrap()
    }

    #[test]
    fn a_registered_dialect_is_found_by_name_and_listed_last() {
        let registry = Registry::builtin().with(named("acme")).unwrap();
        assert_eq!(registry.get("ACME").unwrap().name(), "acme");
        assert_eq!(
            registry.names().collect::<Vec<_>>(),
            ["ansi", "postgres", "snowflake", "sqlite", "acme"]
        );
    }

    /// M20-04: `--dialect NAME` means one dialect, so a second one under a name is refused.
    #[test]
    fn registering_a_second_dialect_named_ansi_is_an_error_naming_the_clash() {
        for name in ["ansi", "ANSI"] {
            let error = Registry::builtin().with(named(name)).unwrap_err();
            assert_eq!(error.name(), name);
            assert_eq!(
                error.to_string(),
                format!("a dialect named `{name}` is already registered")
            );
        }
    }

    #[test]
    fn the_snowflake_poc_name_is_gone() {
        assert!(Registry::builtin().get("snowflake-poc").is_err());
    }

    #[test]
    fn errors_are_plain_data_that_cross_threads() {
        fn assert_error<T: std::error::Error + Clone + PartialEq + Eq + Send + Sync + 'static>() {}
        assert_error::<UnknownDialect>();
        assert_error::<DuplicateDialect>();
    }
}
