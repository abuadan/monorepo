//! `CREATE TRIGGER`, `DROP TRIGGER`.

use super::*;

#[test]
fn create_trigger_is_one_node_over_the_statement() {
    all_are(
        "CreateTrigger",
        &[
            "CREATE TRIGGER g BEFORE UPDATE ON s.t FOR EACH ROW EXECUTE PROCEDURE f()",
            "CREATE OR REPLACE TRIGGER g AFTER INSERT OR UPDATE OF a, b OR DELETE OR TRUNCATE ON t EXECUTE FUNCTION s.f ()",
            "CREATE TRIGGER g INSTEAD OF INSERT ON v FOR ROW EXECUTE FUNCTION f(1, 'x', a)",
            "CREATE TRIGGER g AFTER UPDATE ON t REFERENCING OLD TABLE AS o NEW TABLE n FOR EACH STATEMENT EXECUTE FUNCTION f()",
            "CREATE TRIGGER g BEFORE UPDATE ON t FOR EACH ROW WHEN (NEW.a != OLD.a OR NEW.b != OLD.b) EXECUTE FUNCTION f()",
            "CREATE CONSTRAINT TRIGGER g AFTER INSERT ON t FROM u NOT DEFERRABLE INITIALLY IMMEDIATE FOR EACH ROW EXECUTE FUNCTION f()",
            "CREATE OR REPLACE CONSTRAINT TRIGGER g AFTER INSERT ON t DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION f()",
        ],
    );
}

#[test]
fn a_trigger_holds_its_name_its_table_its_condition_and_its_function() {
    assert_eq!(
        parts(
            "CREATE TRIGGER g BEFORE UPDATE OF a ON s.t FOR EACH ROW WHEN (NEW.a > 1) EXECUTE FUNCTION f('x')"
        ),
        [
            "Name \"g\"",
            "NameRef \"a\"",
            "Path \"s.t\"",
            "BinaryExpression \"NEW.a > 1\"",
            "Path \"f\"",
        ]
    );
}

#[test]
fn a_broken_create_trigger_says_what_it_needed() {
    fails(
        "CREATE TRIGGER BEFORE UPDATE ON t EXECUTE FUNCTION f()",
        one_of(&["BEFORE", "AFTER", "INSTEAD"]),
        "UPDATE",
    );
    fails(
        "CREATE TRIGGER g BEFORE ON t EXECUTE PROCEDURE f()",
        one_of(&["INSERT", "UPDATE", "DELETE", "TRUNCATE"]),
        "ON",
    );
    fails(
        "CREATE TRIGGER g BEFORE INSERT t EXECUTE FUNCTION f()",
        word("ON"),
        "t",
    );
    fails(
        "CREATE TRIGGER g BEFORE INSERT ON t EXECUTE f()",
        one_of(&["FUNCTION", "PROCEDURE"]),
        "f",
    );
    fails(
        "CREATE TRIGGER g BEFORE INSERT ON t EXECUTE FUNCTION f",
        symbol(Symbol::LParen),
        "",
    );
    fails(
        "CREATE TRIGGER g BEFORE INSERT ON t WHEN a EXECUTE FUNCTION f()",
        symbol(Symbol::LParen),
        "a",
    );
}

#[test]
fn drop_trigger_names_the_trigger_and_its_table() {
    all_are(
        "DropTrigger",
        &[
            "DROP TRIGGER g ON t",
            "DROP TRIGGER IF EXISTS g ON s.t CASCADE",
        ],
    );
    assert_eq!(
        parts("DROP TRIGGER g ON s.t"),
        ["NameRef \"g\"", "Path \"s.t\""]
    );
    fails("DROP TRIGGER g", word("ON"), "");
    fails("DROP TRIGGER ON t", named("a trigger name"), "ON");
}

#[test]
fn only_a_constraint_trigger_is_deferred_and_it_runs_after() {
    for (clause, at) in [
        ("FROM u", "FROM"),
        ("NOT DEFERRABLE", "NOT"),
        ("DEFERRABLE", "DEFERRABLE"),
        ("INITIALLY DEFERRED", "INITIALLY"),
    ] {
        fails(
            &format!("CREATE TRIGGER g AFTER INSERT ON t {clause} EXECUTE FUNCTION f()"),
            word("EXECUTE"),
            at,
        );
    }
    for first in ["BEFORE", "INSTEAD"] {
        fails(
            &format!("CREATE CONSTRAINT TRIGGER g {first} INSERT ON t EXECUTE FUNCTION f()"),
            word("AFTER"),
            first,
        );
    }
}
