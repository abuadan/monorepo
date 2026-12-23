//! `CREATE INDEX`, `DROP INDEX CONCURRENTLY`, `ALTER INDEX`.

use super::*;

#[test]
fn create_index_is_one_node_over_the_statement() {
    all_are(
        "CreateIndex",
        &[
            "CREATE INDEX i ON t (a)",
            "CREATE INDEX ON t (a)",
            "CREATE UNIQUE INDEX i ON s.t USING btree (a, b)",
            "CREATE INDEX CONCURRENTLY IF NOT EXISTS i ON t (a ASC, b DESC NULLS LAST, c NULLS FIRST)",
            "CREATE INDEX CONCURRENTLY ON ONLY t (a)",
            "CREATE INDEX \"i\" ON t USING gin (a gin_trgm_ops, b pg_catalog.text_ops)",
            "CREATE INDEX i ON t (lower(a) text_pattern_ops, (a || b), a COLLATE \"C\" DESC)",
            "CREATE INDEX i ON t USING gist (a gist_trgm_ops (siglen = 32))",
            "CREATE UNIQUE INDEX i ON t (a) INCLUDE (b, c) NULLS NOT DISTINCT",
            "CREATE INDEX i ON t (a) WITH (fastupdate = 'false', fillfactor = 70) TABLESPACE fast WHERE a IS NOT NULL",
            "create unique index i on t (a) nulls distinct where b > 1 and c",
        ],
    );
}

#[test]
fn an_index_holds_its_name_its_table_its_keys_and_its_condition() {
    assert_eq!(
        parts(
            "CREATE UNIQUE INDEX i ON s.t USING gin (a COLLATE \"C\" ops, lower(b)) INCLUDE (c) WHERE a > 1"
        ),
        [
            "Name \"i\"",
            "Path \"s.t\"",
            "NameRef \"gin\"",
            "ColumnRef \"a\"",
            "Path \"\\\"C\\\"\"",
            "Path \"ops\"",
            "CallExpr \"lower(b)\"",
            "NameRef \"c\"",
            "WhereClause \"WHERE a > 1\"",
        ]
    );
}

#[test]
fn a_broken_create_index_says_what_it_needed() {
    fails("CREATE INDEX i t (a)", word("ON"), "t");
    fails(
        "CREATE INDEX i ON (a)",
        Expectation::Name(NamePosition::Table),
        "(",
    );
    fails("CREATE INDEX i ON t a", symbol(Symbol::LParen), "a");
    fails("CREATE INDEX i ON t ()", Expectation::Expression, ")");
    fails("CREATE UNIQUE i ON t (a)", word("INDEX"), "i");
    fails(
        "CREATE INDEX i ON t (a) NULLS FIRST",
        word("DISTINCT"),
        "FIRST",
    );
    fails("CREATE INDEX i ON t (a) WHERE", Expectation::Expression, "");
    fails("CREATE INDEX i ON t (a) b", statement_end(), "b");
    // A bracket that is never closed points back at the one that opened it.
    assert_eq!(
        errors("CREATE INDEX i ON t (a"),
        [(
            ParseErrorKind::UnclosedDelimiter {
                delimiter: chronicle_authoring::Delimiter::Parenthesis
            },
            22..22
        )]
    );
}

#[test]
fn drop_index_concurrently_is_a_statement_of_its_own() {
    all_are(
        "DropIndexConcurrently",
        &[
            "DROP INDEX CONCURRENTLY i",
            "DROP INDEX CONCURRENTLY IF EXISTS s.i, j RESTRICT",
        ],
    );
    assert_eq!(
        parts("DROP INDEX CONCURRENTLY IF EXISTS s.i, j"),
        ["Path \"s.i\"", "Path \"j\""]
    );
    fails("DROP INDEX CONCURRENTLY IF i", word("EXISTS"), "i");
    fails(
        "DROP INDEX CONCURRENTLY",
        Expectation::Name(NamePosition::Index),
        "",
    );
}

#[test]
fn alter_index_is_one_node_over_the_statement() {
    all_are(
        "AlterIndex",
        &[
            "ALTER INDEX i ATTACH PARTITION s.j",
            "ALTER INDEX IF EXISTS s.i RENAME TO j",
            "ALTER INDEX i SET TABLESPACE fast",
            "ALTER INDEX i SET (fillfactor = 70)",
            "ALTER INDEX i RESET (fillfactor, fastupdate)",
            "ALTER INDEX i NO DEPENDS ON EXTENSION e",
            "ALTER INDEX i DEPENDS ON EXTENSION e",
            "ALTER INDEX i ALTER COLUMN 1 SET STATISTICS 100",
        ],
    );
    assert_eq!(
        parts("ALTER INDEX i ATTACH PARTITION s.j"),
        ["Path \"i\"", "Path \"s.j\""]
    );
}

#[test]
fn a_broken_alter_index_says_what_it_needed() {
    fails(
        "ALTER INDEX i",
        one_of(&["ATTACH", "RENAME", "SET", "RESET", "NO", "DEPENDS", "ALTER"]),
        "",
    );
    fails("ALTER INDEX i ATTACH j", word("PARTITION"), "j");
    fails(
        "ALTER INDEX i ATTACH PARTITION",
        Expectation::Name(NamePosition::Index),
        "",
    );
    fails("ALTER INDEX i RENAME j", word("TO"), "j");
}
