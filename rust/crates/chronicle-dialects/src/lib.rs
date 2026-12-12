//! Chronicle's built-in SQL dialects, one file each, and the [`Registry`] the command line looks
//! names up in.

pub mod postgres;
mod registry;
pub mod snowflake;
pub mod sqlite;
pub mod standard;

pub use registry::{Registry, UnknownDialect};

#[cfg(test)]
mod tests {
    use super::{Registry, UnknownDialect};

    #[test]
    fn the_builtin_registry_names_every_built_in_dialect_in_order() {
        assert_eq!(
            Registry::builtin().names().collect::<Vec<_>>(),
            ["standard", "postgres", "snowflake", "sqlite"]
        );
    }

    #[test]
    fn lookup_finds_a_built_in_dialect_ignoring_ascii_case() {
        let registry = Registry::builtin();
        assert_eq!(registry.get("sqlite"), Ok(crate::sqlite::dialect()));
        assert_eq!(registry.get("SQLite"), Ok(crate::sqlite::dialect()));
        assert_eq!(registry.get("standard"), Ok(crate::standard::dialect()));
        assert_eq!(registry.get("postgres"), Ok(crate::postgres::dialect()));
        assert_eq!(registry.get("snowflake"), Ok(crate::snowflake::dialect()));
    }

    #[test]
    fn an_unknown_name_is_an_error_listing_the_known_names() {
        let error = Registry::builtin().get("oracle").unwrap_err();
        assert_eq!(error.name(), "oracle");
        assert_eq!(
            error.known(),
            ["standard", "postgres", "snowflake", "sqlite"]
        );
        assert_eq!(
            error.to_string(),
            "unknown dialect `oracle`; expected one of: standard, postgres, snowflake, sqlite"
        );
    }

    #[test]
    fn the_snowflake_poc_name_is_gone() {
        assert!(Registry::builtin().get("snowflake-poc").is_err());
    }

    #[test]
    fn errors_are_plain_data_that_cross_threads() {
        fn assert_error<T: std::error::Error + Clone + PartialEq + Eq + Send + Sync + 'static>() {}
        assert_error::<UnknownDialect>();
    }
}
