//! PostgreSQL, minimal: what the first model and migration checks need, not all of PostgreSQL.
//!
//! What it adds to the standard:
//!
//! - unquoted names fold to lower case ([`Fold::Lower`]), so `Orders` and `orders` are one table,
//! - `$1`, `$2` parameters,
//! - `$tag$...$tag$` and `$$...$$` strings,
//! - nested block comments (`/* a /* b */ c */`).
//!
//! The standard grammar already reads `x::type` casts, PostgreSQL type names such as `bigserial`,
//! `timestamptz` and `jsonb`, `DROP ... IF EXISTS` and `CREATE OR REPLACE VIEW`; the fixture
//! (`tests/postgres.sql`) holds that to account. Not covered yet: `E'..'` strings, functions and
//! procedural bodies, and `pg_dump` output.
//!
//! ```
//! let postgres = chronicle_dialects::postgres::dialect();
//! let parsed = chronicle_authoring::parse("SELECT $$it's$$, a::int FROM t WHERE id = $1", &postgres);
//! assert!(parsed.errors().is_empty());
//! ```

use chronicle_authoring::{Dialect, DollarQuotes, Fold, ParameterStyles};
use std::sync::LazyLock;

/// The PostgreSQL dialect. Cheap to call: it is built once.
pub fn dialect() -> Dialect {
    static POSTGRES: LazyLock<Dialect> = LazyLock::new(build);
    POSTGRES.clone()
}

fn build() -> Dialect {
    Dialect::builder("postgres")
        .fold(Fold::Lower)
        .default_schema("public")
        .parameters(ParameterStyles {
            dollar_number: true,
            ..ParameterStyles::default()
        })
        .dollar_quotes(DollarQuotes::Strings)
        .nested_block_comments(true)
        .build()
        .unwrap_or_else(|error| unreachable!("the postgres dialect is valid: {error}"))
}

#[cfg(test)]
mod tests {
    use super::dialect;
    use chronicle_authoring::{Dialect, Fold, Lexer, SourceText, TokenKind};

    fn kinds(source: &str, dialect: &Dialect) -> Vec<TokenKind> {
        Lexer::with_config(
            SourceText::try_from(source).unwrap(),
            dialect.lexical().clone(),
        )
        .map(|token| token.kind())
        .collect()
    }

    #[test]
    fn unquoted_names_fold_to_lower_case() {
        assert_eq!(dialect().fold(), Fold::Lower);
    }

    #[test]
    fn unqualified_names_are_in_the_public_schema() {
        assert_eq!(dialect().default_schema(), Some("public"));
        assert_eq!(dialect().name_parts(), 3);
    }

    #[test]
    fn a_dollar_quoted_string_is_a_string_here_and_not_in_standard_sql() {
        let source = "$a$x$a$";
        assert_eq!(kinds(source, &dialect()), [TokenKind::String]);
        assert!(!kinds(source, &Dialect::standard()).contains(&TokenKind::String));
    }

    #[test]
    fn dollar_number_parameters_are_parameters() {
        assert_eq!(kinds("$1", &dialect()), [TokenKind::Parameter]);
    }
}
