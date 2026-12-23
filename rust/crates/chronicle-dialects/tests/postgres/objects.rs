//! `CREATE SCHEMA`, `CREATE EXTENSION`, `CREATE MATERIALIZED VIEW`, `CREATE TYPE`, `CREATE DOMAIN`,
//! `COMMENT ON`, `TRUNCATE`.

use super::*;

#[test]
fn create_schema_needs_a_name_or_an_owner() {
    all_are(
        "CreateSchema",
        &[
            "CREATE SCHEMA s",
            "CREATE SCHEMA IF NOT EXISTS s AUTHORIZATION r",
            "CREATE SCHEMA AUTHORIZATION r",
        ],
    );
    assert_eq!(
        parts("CREATE SCHEMA s AUTHORIZATION r"),
        ["Name \"s\"", "NameRef \"r\""]
    );
    fails("CREATE SCHEMA", Expectation::Name(NamePosition::Schema), "");
    fails("CREATE SCHEMA IF EXISTS s", word("NOT"), "EXISTS");
}

#[test]
fn create_extension_takes_its_options_in_any_order() {
    all_are(
        "CreateExtension",
        &[
            "CREATE EXTENSION IF NOT EXISTS pg_trgm",
            "CREATE EXTENSION \"uuid-ossp\" WITH SCHEMA public VERSION '1.1' CASCADE",
            "CREATE EXTENSION e VERSION v2 SCHEMA s",
        ],
    );
    assert_eq!(
        parts("CREATE EXTENSION e SCHEMA s"),
        ["Name \"e\"", "NameRef \"s\""]
    );
    fails("CREATE EXTENSION", named("an extension name"), "");
    fails(
        "CREATE EXTENSION e SCHEMA",
        Expectation::Name(NamePosition::Schema),
        "",
    );
}

#[test]
fn create_materialized_view_holds_its_query() {
    all_are(
        "CreateMaterializedView",
        &[
            "CREATE MATERIALIZED VIEW v AS SELECT a FROM t",
            "CREATE MATERIALIZED VIEW IF NOT EXISTS s.v (a, b) USING heap WITH (fillfactor = 70) TABLESPACE fast AS SELECT a, b FROM t WITH NO DATA",
            "CREATE MATERIALIZED VIEW v AS VALUES (1) WITH DATA",
            "CREATE MATERIALIZED VIEW v AS (WITH c AS (SELECT 1) SELECT * FROM c)",
        ],
    );
    assert_eq!(
        parts("CREATE MATERIALIZED VIEW s.v (a) AS SELECT 1 WITH NO DATA"),
        ["Path \"s.v\"", "Name \"a\"", "Query \"SELECT 1\""]
    );
    fails("CREATE MATERIALIZED VIEW v SELECT 1", word("AS"), "SELECT");
    fails(
        "CREATE MATERIALIZED VIEW v AS SELECT 1 WITH NO",
        word("DATA"),
        "",
    );
}

#[test]
fn create_type_has_a_form_for_each_kind_of_type() {
    all_are(
        "CreateType",
        &[
            "CREATE TYPE s.t AS ENUM ('a', 'b')",
            "CREATE TYPE t AS ENUM ()",
            "CREATE TYPE t AS (a int, b text COLLATE \"C\")",
            "CREATE TYPE t AS ()",
            "CREATE TYPE t AS RANGE (SUBTYPE = float8, subtype_diff = float8mi)",
            "CREATE TYPE t (INPUT = f, OUTPUT = s.g, INTERNALLENGTH = 16, PASSEDBYVALUE, LIKE = int, DEFAULT = 'x')",
            "CREATE TYPE t",
        ],
    );
    assert_eq!(
        parts("CREATE TYPE s.t AS (a int, b text)"),
        [
            "Path \"s.t\"",
            "ColumnDef \"a int\"",
            "ColumnDef \"b text\""
        ]
    );
    fails("CREATE TYPE", named("a type name"), "");
    fails("CREATE TYPE t AS ENUM (a)", Expectation::Literal, "a");
    fails(
        "CREATE TYPE t AS int",
        Expectation::OneOf(
            [
                Terminal::Symbol(Symbol::LParen),
                Terminal::Word(Word::other("ENUM")),
                Terminal::Word(Word::other("RANGE")),
            ]
            .into(),
        ),
        "int",
    );
}

#[test]
fn create_domain_holds_its_type_and_its_constraints() {
    all_are(
        "CreateDomain",
        &[
            "CREATE DOMAIN d AS text",
            "CREATE DOMAIN s.d numeric(10, 2) COLLATE \"C\" DEFAULT 0 NOT NULL CONSTRAINT c CHECK (VALUE > 0) NULL",
        ],
    );
    assert_eq!(
        parts("CREATE DOMAIN d AS int DEFAULT 1 CONSTRAINT c CHECK (VALUE > 0) NOT NULL"),
        [
            "Path \"d\"",
            "DataType \"int\"",
            "Constraint \"DEFAULT 1\"",
            "Constraint \"CONSTRAINT c CHECK (VALUE > 0)\"",
            "Constraint \"NOT NULL\"",
        ]
    );
    fails(
        "CREATE DOMAIN d AS",
        Expectation::Name(NamePosition::DataType),
        "",
    );
    fails(
        "CREATE DOMAIN d AS int CHECK 1",
        symbol(Symbol::LParen),
        "1",
    );
    fails(
        "CREATE DOMAIN d AS int CONSTRAINT c x",
        one_of(&["CHECK", "NOT", "NULL", "DEFAULT"]),
        "x",
    );
}

#[test]
fn comment_on_names_any_object() {
    all_are(
        "CommentOn",
        &[
            "COMMENT ON COLUMN s.t.a IS 'text'",
            "COMMENT ON TABLE t IS NULL",
            "COMMENT ON MATERIALIZED VIEW v IS 'x'",
            "COMMENT ON FUNCTION f(int, text) IS 'x'",
            "COMMENT ON AGGREGATE f(*) IS 'x'",
            "COMMENT ON TRIGGER g ON s.t IS 'x'",
            "COMMENT ON CONSTRAINT c ON DOMAIN d IS 'x'",
            "COMMENT ON CONSTRAINT c ON t IS 'x'",
            "COMMENT ON EXTENSION e IS 'x'",
            "COMMENT ON SCHEMA s IS E'it\\'s'",
            "COMMENT ON FOREIGN TABLE t IS 'x'",
        ],
    );
    assert_eq!(
        parts("COMMENT ON FUNCTION s.f(a int) IS 'x'"),
        ["Path \"s.f\"", "Name \"a\"", "DataType \"int\""]
    );
    fails("COMMENT ON x IS 'a'", named("a kind of object"), "x");
    fails("COMMENT ON TABLE t 'a'", word("IS"), "'a'");
    fails("COMMENT ON TRIGGER g IS 'a'", word("ON"), "IS");
    fails("COMMENT ON TABLE t IS", Expectation::Literal, "");
    for (kind, position) in [
        ("TABLE", NamePosition::Table),
        ("FOREIGN TABLE", NamePosition::Table),
        ("COLUMN", NamePosition::Column),
        ("SCHEMA", NamePosition::Schema),
        ("FUNCTION", NamePosition::Function),
        ("INDEX", NamePosition::Index),
        ("CONSTRAINT", NamePosition::Constraint),
    ] {
        fails(
            &format!("COMMENT ON {kind} 1"),
            Expectation::Name(position),
            "1",
        );
    }
}

/// What a missing name of each other kind is called.
#[test]
fn comment_on_calls_a_missing_name_what_it_names() {
    for (kind, what) in [
        ("SEQUENCE", "a sequence name"),
        ("VIEW", "a view name"),
        ("MATERIALIZED VIEW", "a materialized view name"),
        ("FOREIGN DATA WRAPPER", "a foreign data wrapper name"),
        ("SERVER", "a server name"),
        ("EXTENSION", "an extension name"),
        ("TYPE", "a type name"),
        ("DOMAIN", "a domain name"),
        ("DATABASE", "a database name"),
        ("ROLE", "a role name"),
        ("TABLESPACE", "a tablespace name"),
        ("LANGUAGE", "a language name"),
        ("PROCEDURAL LANGUAGE", "a language name"),
        ("COLLATION", "a collation name"),
        ("CONVERSION", "a conversion name"),
        ("STATISTICS", "a statistics name"),
        ("EVENT TRIGGER", "an event trigger name"),
        ("TRIGGER", "a trigger name"),
        ("POLICY", "a policy name"),
        ("RULE", "a rule name"),
    ] {
        fails(&format!("COMMENT ON {kind} 1"), named(what), "1");
    }
    fails(
        "COMMENT ON SEQUENCE s. 'x'",
        Expectation::NameAfterDot,
        "'x'",
    );
    // A reserved word meant as a name is told to be quoted, whatever it names.
    for source in [
        "COMMENT ON VIEW order IS 'x'",
        "COMMENT ON INDEX order IS 'x'",
    ] {
        let error = &parse(source, &postgres::dialect()).errors()[0].clone();
        assert!(
            matches!(error.kind(), ParseErrorKind::ReservedWordAsName { .. }),
            "{source}: {error:?}"
        );
    }
}

#[test]
fn truncate_names_tables() {
    all_are(
        "Truncate",
        &[
            "TRUNCATE t",
            "TRUNCATE TABLE ONLY s.t, u * RESTART IDENTITY CASCADE",
            "TRUNCATE t CONTINUE IDENTITY RESTRICT",
        ],
    );
    assert_eq!(
        parts("TRUNCATE TABLE s.t, u"),
        ["Path \"s.t\"", "Path \"u\""]
    );
    fails("TRUNCATE TABLE", Expectation::Name(NamePosition::Table), "");
    fails("TRUNCATE t RESTART", word("IDENTITY"), "");
}
