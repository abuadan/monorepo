//! Snowflake. Still a small wiring example, not a claim of Snowflake support: it reserves
//! `QUALIFY` (a clause after `HAVING`), lets `@` begin a stage reference usable as a table in
//! `FROM`, and reads `$$...$$` as a string. Each addition is covered by the fixture
//! (`tests/snowflake.sql`).

use chronicle_authoring::operator_form::Word;
use chronicle_authoring::spec::{self, Anchor, ClauseSpec, CoreClause, NodeRef, Role, SourceSpec};
use chronicle_authoring::{Dialect, DollarQuotes, name, node_name};
use std::sync::LazyLock;

/// The Snowflake dialect. Cheap to call: it is built once.
pub fn dialect() -> Dialect {
    static SNOWFLAKE: LazyLock<Dialect> = LazyLock::new(build);
    SNOWFLAKE.clone()
}

fn build() -> Dialect {
    Dialect::builder("snowflake")
        .extends(Dialect::standard())
        .reserve([Word::other("QUALIFY")])
        .dollar_quotes(DollarQuotes::Strings)
        .default_schema("PUBLIC")
        // `@stage` is one token, usable as a table in FROM.
        .token_form(name!("stage"), '@')
        .table_source(SourceSpec::new(
            name!("stage_reference"),
            NodeRef::Private(node_name!("StageReference")),
            spec::token(name!("stage")),
        ))
        // `QUALIFY <expr>` after HAVING: the shared window-filter role.
        .select_clause(ClauseSpec::new(
            name!("qualify"),
            Anchor::After(CoreClause::Having.into()),
            NodeRef::Role(Role::WindowFilter),
            spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
        ))
        .build()
        .unwrap_or_else(|error| unreachable!("the snowflake dialect is valid: {error}"))
}

#[cfg(test)]
mod tests {
    use super::dialect;
    use chronicle_authoring::spec::{NodeRef, Role};
    use chronicle_authoring::{Dialect, DollarQuotes, KeywordClass, SyntaxKind};

    #[test]
    fn has_dollar_quoted_strings() {
        assert_eq!(dialect().lexical().dollar_quotes, DollarQuotes::Strings);
    }

    #[test]
    fn unqualified_names_are_in_the_public_schema() {
        assert_eq!(dialect().default_schema(), Some("PUBLIC"));
    }

    #[test]
    fn reserves_qualify_and_glues_at_to_a_stage_name() {
        let snowflake = dialect();
        assert_eq!(snowflake.name(), "snowflake");
        assert_eq!(
            snowflake.keyword_class("qualify"),
            Some(KeywordClass::Reserved)
        );
        assert!(snowflake.is_reserved_as_name("QUALIFY"));
        assert!(snowflake.is_word_prefix("@"));
        assert!(!snowflake.is_word_prefix("#"));
        // Inherits the baseline.
        assert_eq!(
            snowflake.keyword_class("select"),
            Some(KeywordClass::Reserved)
        );
        assert_ne!(snowflake, Dialect::standard());
    }

    #[test]
    fn qualify_comes_after_having_and_the_stage_gets_private_kinds() {
        let snowflake = dialect();
        let names: Vec<_> = snowflake
            .select_clauses()
            .iter()
            .map(|slot| slot.key.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "from", "where", "group_by", "having", "qualify", "window", "order_by", "limit"
            ]
        );
        let qualify = snowflake.select_clauses()[4].spec.as_ref().unwrap();
        assert_eq!(qualify.node, NodeRef::Role(Role::WindowFilter));
        assert_eq!(snowflake.table_sources().len(), 1);
        // A role needs no private kind. The `@` token form gets one, then the stage reference.
        assert_eq!(
            snowflake.private_kind("StageToken"),
            Some(SyntaxKind::CORE_END)
        );
        assert_eq!(
            snowflake.private_kind("StageReference"),
            Some(SyntaxKind::CORE_END + 1)
        );
        assert_eq!(
            snowflake.private_kind_name(SyntaxKind::CORE_END + 1),
            Some("StageReference")
        );
        assert_eq!(snowflake.private_kind("Nope"), None);
        assert_eq!(snowflake.private_kind_name(SyntaxKind::CORE_END + 2), None);
        assert_eq!(snowflake.private_kind_name(3), None);
        // A glued token's kind is found from its text.
        assert_eq!(snowflake.token_kind("@stage"), Some(SyntaxKind::CORE_END));
        assert_eq!(snowflake.token_kind("stage"), None);
        assert_eq!(Dialect::standard().token_kind("@stage"), None);
        // The standard dialect is untouched.
        assert!(
            !Dialect::standard()
                .select_clauses()
                .iter()
                .any(|slot| slot.key.as_str() == "qualify")
        );
    }
}
