//! `CREATE SEQUENCE`, `ALTER SEQUENCE`.

use super::*;

#[test]
fn create_sequence_takes_its_options_in_any_order() {
    all_are(
        "CreateSequence",
        &[
            "CREATE SEQUENCE s",
            "CREATE SEQUENCE a.s START WITH 1 INCREMENT BY 1 NO MINVALUE NO MAXVALUE CACHE 1",
            "CREATE TEMP SEQUENCE IF NOT EXISTS s AS bigint INCREMENT -1 MINVALUE -10 MAXVALUE 10 START 5 CYCLE",
            "CREATE TEMPORARY SEQUENCE s NO CYCLE OWNED BY t.a",
            "CREATE UNLOGGED SEQUENCE s OWNED BY NONE",
        ],
    );
    assert_eq!(
        parts("CREATE SEQUENCE a.s AS int OWNED BY t.b"),
        ["Path \"a.s\"", "DataType \"int\"", "Path \"t.b\""]
    );
}

#[test]
fn a_broken_create_sequence_says_what_it_needed() {
    fails("CREATE SEQUENCE", named("a sequence name"), "");
    fails("CREATE SEQUENCE s START WITH x", Expectation::Number, "x");
    fails(
        "CREATE SEQUENCE s NO x",
        one_of(&["MINVALUE", "MAXVALUE", "CYCLE"]),
        "x",
    );
    fails("CREATE SEQUENCE s OWNED t.a", word("BY"), "t");
    // Only `ALTER SEQUENCE` can restart one.
    fails("CREATE SEQUENCE s RESTART", statement_end(), "RESTART");
}

#[test]
fn alter_sequence_changes_options_or_the_sequence() {
    all_are(
        "AlterSequence",
        &[
            "ALTER SEQUENCE s OWNED BY t.id",
            "ALTER SEQUENCE IF EXISTS a.s RESTART",
            "ALTER SEQUENCE s RESTART WITH 5 INCREMENT BY 2",
            "ALTER SEQUENCE s RENAME TO r",
            "ALTER SEQUENCE s OWNER TO CURRENT_USER",
            "ALTER SEQUENCE s SET SCHEMA b",
            "ALTER SEQUENCE s SET UNLOGGED",
        ],
    );
    assert_eq!(
        parts("ALTER SEQUENCE s OWNED BY t.id"),
        ["Path \"s\"", "Path \"t.id\""]
    );
    fails(
        "ALTER SEQUENCE s",
        one_of(&[
            "RENAME",
            "OWNER",
            "SET",
            "RESTART",
            "AS",
            "INCREMENT",
            "MINVALUE",
            "MAXVALUE",
            "START",
            "CACHE",
            "NO",
            "CYCLE",
            "OWNED",
        ]),
        "",
    );
    fails(
        "ALTER SEQUENCE s OWNED BY",
        Expectation::Name(NamePosition::Column),
        "",
    );
}
