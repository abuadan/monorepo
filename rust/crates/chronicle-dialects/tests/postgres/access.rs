//! `GRANT`, `REVOKE`, `CREATE POLICY`. Roles are plain names (D15).

use super::*;

#[test]
fn grant_gives_privileges_on_objects_or_roles() {
    all_are(
        "Grant",
        &[
            "GRANT SELECT ON t TO r",
            "GRANT SELECT (a, b), UPDATE (a), INSERT ON TABLE s.t, u TO r, PUBLIC WITH GRANT OPTION",
            "GRANT ALL PRIVILEGES ON ALL TABLES IN SCHEMA s, u TO GROUP r GRANTED BY CURRENT_USER",
            "GRANT ALL ON SCHEMA s TO r",
            "GRANT EXECUTE ON FUNCTION s.f(int, text[]), g TO r",
            "GRANT USAGE ON SEQUENCE s TO r",
            "GRANT USAGE ON FOREIGN DATA WRAPPER w TO r",
            "GRANT USAGE ON FOREIGN SERVER w TO r",
            "GRANT CONNECT, TEMP ON DATABASE d TO r",
            "GRANT SELECT ON LARGE OBJECT 1, 2 TO r",
            "GRANT SET, ALTER SYSTEM ON PARAMETER a.b TO r",
            "GRANT admin, \"other\" TO r WITH ADMIN OPTION",
            "GRANT admin TO r WITH INHERIT FALSE, SET TRUE GRANTED BY q",
        ],
    );
    assert_eq!(
        parts("GRANT SELECT (a) ON s.t TO r"),
        ["NameRef \"a\"", "Path \"s.t\"", "NameRef \"r\""]
    );
    // `schema` is a word Postgres lets be a table's name.
    assert_eq!(
        parts("GRANT SELECT ON schema TO r"),
        ["Path \"schema\"", "NameRef \"r\""]
    );
    // So is every kind of object that is no reserved word, alone, in a list or in a schema.
    assert_eq!(
        parts("REVOKE SELECT ON sequence, type.a, domain FROM r"),
        [
            "Path \"sequence\"",
            "Path \"type.a\"",
            "Path \"domain\"",
            "NameRef \"r\""
        ]
    );
}

#[test]
fn revoke_takes_them_back() {
    all_are(
        "Revoke",
        &[
            "REVOKE ALL ON FUNCTION s.f(text, boolean) FROM PUBLIC",
            "REVOKE GRANT OPTION FOR SELECT ON t FROM r CASCADE",
            "REVOKE ADMIN OPTION FOR admin FROM r GRANTED BY q RESTRICT",
            "REVOKE admin FROM r",
        ],
    );
    assert_eq!(
        parts("REVOKE ALL ON FUNCTION s.f(text) FROM PUBLIC"),
        ["Path \"s.f\"", "DataType \"text\"", "NameRef \"PUBLIC\""]
    );
}

#[test]
fn a_broken_grant_or_revoke_says_what_it_needed() {
    fails("GRANT ON t TO r", named("a privilege or a role name"), "ON");
    fails("GRANT SELECT ON t FROM r", word("TO"), "FROM");
    fails("GRANT SELECT ON t TO", named("a role name"), "");
    fails("GRANT ALL TO r", word("ON"), "TO");
    fails(
        "GRANT USAGE ON SCHEMA s, 1 TO r",
        Expectation::Name(NamePosition::Schema),
        "1",
    );
    fails("REVOKE SELECT ON t TO r", word("FROM"), "TO");
    for (kind, what) in [
        ("SEQUENCE", "a sequence name"),
        ("DATABASE", "a database name"),
        ("DOMAIN", "a domain name"),
        ("FOREIGN DATA WRAPPER", "a foreign data wrapper name"),
        ("FOREIGN SERVER", "a server name"),
        ("LANGUAGE", "a language name"),
        ("PARAMETER", "a parameter name"),
        ("TABLESPACE", "a tablespace name"),
        ("TYPE", "a type name"),
        ("PROCEDURAL LANGUAGE", "a language name"),
    ] {
        fails(&format!("GRANT ALL ON {kind} 1 TO r"), named(what), "1");
        fails(&format!("GRANT ALL ON {kind} a, 1 TO r"), named(what), "1");
    }
    let dot = || Expectation::NameAfterDot;
    fails("GRANT USAGE ON SEQUENCE s., t TO r", dot(), ",");
    fails(
        "GRANT ALL ON FUNCTION 1 TO r",
        Expectation::Name(NamePosition::Function),
        "1",
    );
    fails(
        "GRANT ALL ON TABLE 1 TO r",
        Expectation::Name(NamePosition::Table),
        "1",
    );
    fails(
        "REVOKE GRANT OPTION SELECT ON t FROM r",
        word("FOR"),
        "SELECT",
    );
}

#[test]
fn create_policy_holds_its_conditions() {
    all_are(
        "CreatePolicy",
        &[
            "CREATE POLICY p ON t",
            "CREATE POLICY p ON s.t AS RESTRICTIVE FOR SELECT TO r, PUBLIC USING (a = 1) WITH CHECK (b IN (SELECT 1))",
            "CREATE POLICY p ON t AS PERMISSIVE FOR ALL WITH CHECK (true)",
        ],
    );
    assert_eq!(
        parts("CREATE POLICY p ON s.t FOR UPDATE TO r USING (a = 1) WITH CHECK (b)"),
        [
            "Name \"p\"",
            "Path \"s.t\"",
            "NameRef \"r\"",
            "BinaryExpression \"a = 1\"",
            "ColumnRef \"b\"",
        ]
    );
    fails("CREATE POLICY ON t", named("a policy name"), "ON");
    fails("CREATE POLICY p t", word("ON"), "t");
    fails(
        "CREATE POLICY p ON t FOR x",
        one_of(&["ALL", "SELECT", "INSERT", "UPDATE", "DELETE"]),
        "x",
    );
    fails("CREATE POLICY p ON t USING a", symbol(Symbol::LParen), "a");
    fails("CREATE POLICY p ON t WITH (a)", word("CHECK"), "(");
}
