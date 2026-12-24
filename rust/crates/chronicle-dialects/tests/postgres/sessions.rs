//! `SET`, `SHOW`, `ANALYZE` and transaction control.

use super::*;

#[test]
fn set_gives_a_setting_a_value() {
    all_are(
        "Set",
        &[
            "SET statement_timeout = 0",
            "SET search_path TO a, \"b\", 'c'",
            "SET SESSION standard_conforming_strings = on",
            "SET LOCAL a.b = -1.5",
            "SET x TO DEFAULT",
            "SET row_security = off",
            "SET enable_seqscan = false",
            "SET TIME ZONE 'UTC'",
            "SET SESSION TIME ZONE LOCAL",
            "SET TIME ZONE -7",
            "SET TIME ZONE INTERVAL '1' HOUR",
            "SET NAMES 'UTF8'",
            "SET SCHEMA 's'",
            "SET ROLE r",
            "SET LOCAL ROLE NONE",
            "SET SESSION AUTHORIZATION DEFAULT",
            "SET SESSION AUTHORIZATION 'r'",
            "SET CONSTRAINTS ALL DEFERRED",
            "SET CONSTRAINTS a, s.b IMMEDIATE",
            "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY",
            "SET TRANSACTION SNAPSHOT '1'",
            "SET SESSION CHARACTERISTICS AS TRANSACTION READ WRITE",
        ],
    );
    assert_eq!(keywords("SET LOCAL a.b = on"), "SET LOCAL on");
    assert_eq!(
        parts("SET LOCAL a.b = c"),
        ["Path \"a.b\"", "NameRef \"c\""]
    );
}

#[test]
fn a_broken_set_says_what_it_needed() {
    let to = || {
        Expectation::OneOf(
            [
                Terminal::Word(Word::other("TO")),
                Terminal::Symbol(Symbol::Eq),
            ]
            .into(),
        )
    };
    fails("SET", Expectation::Name(NamePosition::Setting), "");
    fails("SET a", to(), "");
    fails("SET a 1", to(), "1");
    fails("SET a =", Expectation::LiteralOrWord, "");
    fails("SET a = -b", Expectation::Number, "b");
    fails("SET CONSTRAINTS a", one_of(&["DEFERRED", "IMMEDIATE"]), "");
    fails(
        "SET TRANSACTION",
        one_of(&["ISOLATION", "READ", "NOT", "DEFERRABLE"]),
        "",
    );
}

#[test]
fn show_names_a_setting() {
    all_are(
        "Show",
        &[
            "SHOW search_path",
            "show a.b",
            "SHOW ALL",
            "SHOW TIME ZONE",
            "SHOW TRANSACTION ISOLATION LEVEL",
            "SHOW SESSION AUTHORIZATION",
        ],
    );
    assert_eq!(parts("SHOW a.b"), ["Path \"a.b\""]);
    fails("SHOW", Expectation::Name(NamePosition::Setting), "");
    fails("SHOW a b", statement_end(), "b");
}

#[test]
fn analyze_names_tables_and_columns() {
    all_are(
        "Analyze",
        &[
            "ANALYZE",
            "ANALYZE t",
            "ANALYZE VERBOSE s.t (a, b), u",
            "ANALYZE (VERBOSE, SKIP_LOCKED false) t",
        ],
    );
    assert_eq!(
        parts("ANALYZE s.t (a), u"),
        ["Path \"s.t\"", "NameRef \"a\"", "Path \"u\""]
    );
    fails("ANALYZE t,", Expectation::Name(NamePosition::Table), "");
    fails("ANALYZE t ()", Expectation::Name(NamePosition::Column), ")");
}

#[test]
fn transactions_begin_and_end() {
    all_are(
        "Begin",
        &[
            "BEGIN",
            "BEGIN WORK",
            "BEGIN TRANSACTION ISOLATION LEVEL SERIALIZABLE, READ WRITE NOT DEFERRABLE",
            "BEGIN ISOLATION LEVEL READ UNCOMMITTED",
        ],
    );
    all_are(
        "Commit",
        &["COMMIT", "COMMIT WORK AND NO CHAIN", "COMMIT PREPARED 'x'"],
    );
    all_are(
        "Rollback",
        &[
            "ROLLBACK",
            "ROLLBACK TRANSACTION AND CHAIN",
            "ROLLBACK TO a",
            "ROLLBACK WORK TO SAVEPOINT a",
            "ROLLBACK PREPARED 'x'",
        ],
    );
    all_are("Savepoint", &["SAVEPOINT a"]);
    assert_eq!(parts("SAVEPOINT a"), ["Name \"a\""]);
    assert_eq!(parts("ROLLBACK TO SAVEPOINT a"), ["NameRef \"a\""]);
    fails("BEGIN x", statement_end(), "x");
    fails(
        "BEGIN ISOLATION LEVEL x",
        one_of(&["SERIALIZABLE", "REPEATABLE", "READ"]),
        "x",
    );
    fails("COMMIT AND", word("CHAIN"), "");
    fails("ROLLBACK TO", named("a savepoint name"), "");
    fails("SAVEPOINT", named("a savepoint name"), "");
}
