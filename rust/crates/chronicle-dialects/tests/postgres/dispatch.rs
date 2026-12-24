//! Statements that begin with the same words: the longest way to begin wins, whichever dialect
//! registered it.

use super::*;

fn each_is(cases: &[(&str, &str)]) {
    for (source, kind) in cases {
        all_are(kind, &[source]);
    }
}

#[test]
fn create_or_replace_goes_to_the_kind_of_object() {
    each_is(&[
        ("CREATE OR REPLACE VIEW v AS SELECT 1", "CreateStatement"),
        (
            "CREATE OR REPLACE TEMP VIEW v AS SELECT 1",
            "CreateStatement",
        ),
        (
            "CREATE OR REPLACE FUNCTION f() RETURNS int AS 'x'",
            "CreateFunction",
        ),
        (
            "CREATE OR REPLACE TRIGGER g AFTER INSERT ON t EXECUTE FUNCTION f()",
            "CreateTrigger",
        ),
        (
            "CREATE OR REPLACE CONSTRAINT TRIGGER g AFTER INSERT ON t EXECUTE FUNCTION f()",
            "CreateTrigger",
        ),
    ]);
    // What no other hook knows is `Create`'s, and of what that reads only a view is replaced.
    fails("CREATE OR REPLACE x", word("VIEW"), "x");
    fails("CREATE OR x", word("REPLACE"), "x");
}

#[test]
fn create_goes_to_the_kind_of_object() {
    each_is(&[
        ("CREATE TABLE t (a int)", "CreateStatement"),
        ("CREATE VIEW v AS SELECT 1", "CreateStatement"),
        ("CREATE INDEX i ON t (a)", "CreateIndex"),
        ("CREATE UNIQUE INDEX i ON t (a)", "CreateIndex"),
        (
            "CREATE MATERIALIZED VIEW v AS SELECT 1",
            "CreateMaterializedView",
        ),
        ("CREATE TEMP TABLE t (a int)", "CreateStatement"),
        ("CREATE TEMPORARY TABLE t (a int)", "CreateStatement"),
        ("CREATE TEMP SEQUENCE s", "CreateSequence"),
        ("CREATE TEMPORARY SEQUENCE s", "CreateSequence"),
        ("CREATE FUNCTION f() RETURNS int AS 'x'", "CreateFunction"),
        (
            "CREATE TRIGGER g AFTER INSERT ON t EXECUTE FUNCTION f()",
            "CreateTrigger",
        ),
        ("CREATE SCHEMA s", "CreateSchema"),
        ("CREATE TYPE t AS (a int)", "CreateType"),
        ("CREATE DOMAIN d AS int", "CreateDomain"),
        ("CREATE POLICY p ON t", "CreatePolicy"),
        ("CREATE EXTENSION e", "CreateExtension"),
    ]);
    fails("CREATE x", one_of(&["TABLE", "VIEW"]), "x");
    fails("CREATE TEMP x", one_of(&["TABLE", "VIEW"]), "x");
}

#[test]
fn drop_and_alter_go_to_the_kind_of_object() {
    each_is(&[
        ("DROP INDEX i", "DropStatement"),
        ("DROP INDEX IF EXISTS i", "DropStatement"),
        ("DROP INDEX CONCURRENTLY i", "DropIndexConcurrently"),
        ("DROP TABLE t", "DropStatement"),
        ("DROP FUNCTION f", "DropFunction"),
        ("DROP TRIGGER g ON t", "DropTrigger"),
        ("ALTER TABLE t ADD a int", "AlterStatement"),
        ("ALTER INDEX i RENAME TO j", "AlterIndex"),
        ("ALTER SEQUENCE s RESTART", "AlterSequence"),
    ]);
    fails("ALTER x", word("TABLE"), "x");
    fails("DROP x", one_of(&["TABLE", "VIEW", "SCHEMA", "INDEX"]), "x");
}

/// `UPDATE .. SET` and `INSERT .. VALUES` hold the words `SET` and `VALUES` begin statements with.
#[test]
fn a_word_inside_a_statement_begins_no_other() {
    assert_eq!(
        statements("UPDATE t SET a = 1; SET a = 1; INSERT INTO t VALUES (1); VALUES (1)"),
        ["UpdateStatement", "Set", "InsertStatement", "Query"]
    );
}

/// After stray punctuation the parse goes on at the next statement, which a new first word now
/// begins too.
#[test]
fn a_new_first_word_is_where_the_parse_goes_on_after_stray_punctuation() {
    for source in [
        "SELECT 1; ) SET a = 1; SELECT 2",
        "SELECT 1; ) VALUES (1); SELECT 2",
        "SELECT 1; ) GRANT SELECT ON t TO r; SELECT 2",
    ] {
        let found = errors(source);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert_eq!(found[0].1, 10..11, "{source}");
    }
}

/// `CONCURRENTLY` after `DROP INDEX` is always the option, as in Postgres: an index of that name
/// must be quoted, and the word after it is an index.
#[test]
fn concurrently_after_drop_index_is_no_name() {
    fails(
        "DROP INDEX concurrently",
        Expectation::Name(NamePosition::Index),
        "",
    );
    all_are(
        "DropIndexConcurrently",
        &["DROP INDEX concurrently CASCADE"],
    );
    assert_eq!(
        parts("DROP INDEX concurrently CASCADE"),
        ["Path \"CASCADE\""]
    );
    all_are("DropStatement", &["DROP INDEX \"concurrently\" CASCADE"]);
}
