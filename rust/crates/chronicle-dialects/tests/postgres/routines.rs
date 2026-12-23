//! `CREATE FUNCTION`, `DROP FUNCTION`, `DO`, `CALL`.

use super::*;

#[test]
fn create_function_is_one_node_over_the_statement() {
    all_are(
        "CreateFunction",
        &[
            "CREATE FUNCTION f() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN; END; $$",
            "CREATE OR REPLACE FUNCTION s.f(a text, b int DEFAULT 100, c text = 'x') RETURNS text[] AS $body$ x $body$ LANGUAGE sql IMMUTABLE STRICT",
            "CREATE FUNCTION f(int, uuid[], double precision, timestamp with time zone, s.t) RETURNS void AS 'x' LANGUAGE sql",
            "CREATE FUNCTION f(a character varying(10), b double precision, c timestamp with time zone) RETURNS int AS 'x' LANGUAGE sql",
            "CREATE FUNCTION f(IN a int, OUT b int, INOUT c int, VARIADIC d text[]) AS 'x' LANGUAGE sql",
            "CREATE FUNCTION f() RETURNS TABLE (a text, b timestamp with time zone) LANGUAGE plpgsql STABLE AS $$ x $$",
            "CREATE FUNCTION f() RETURNS SETOF s.t AS 'lib', 'symbol' LANGUAGE C",
            "CREATE FUNCTION f(a t.c%TYPE) RETURNS t.c%TYPE AS 'x' LANGUAGE sql",
            "CREATE FUNCTION f() RETURNS void LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, public AS 'x'",
            "CREATE FUNCTION f() RETURNS void LANGUAGE 'plpgsql' SET a.b TO DEFAULT SET work_mem FROM CURRENT AS 'x'",
            "CREATE FUNCTION f() RETURNS void WINDOW VOLATILE NOT LEAKPROOF CALLED ON NULL INPUT EXTERNAL SECURITY INVOKER PARALLEL SAFE COST 1 ROWS 10 SUPPORT s.g AS 'x'",
            "CREATE FUNCTION f(int) RETURNS int RETURNS NULL ON NULL INPUT TRANSFORM FOR TYPE jsonb, FOR TYPE hstore AS 'x'",
        ],
    );
}

/// The body is one string, whatever it holds: nothing in it is checked.
#[test]
fn a_function_holds_its_parameters_its_result_and_an_unread_body() {
    let source = "CREATE OR REPLACE FUNCTION s.f(a text, int DEFAULT 1) RETURNS TABLE (b int) AS $$ SELECT ( $$ LANGUAGE sql";
    assert_eq!(
        parts(source),
        [
            "Path \"s.f\"",
            "Name \"a\"",
            "DataType \"text\"",
            "DataType \"int\"",
            "ColumnDef \"b int\"",
            "NameRef \"sql\"",
        ]
    );
    let statement = clean(source).syntax().first_child().unwrap();
    let strings: Vec<_> = statement
        .children_with_tokens()
        .filter(|part| part.kind() == SyntaxKind::String)
        .map(|part| part.to_string())
        .collect();
    assert_eq!(strings, ["$$ SELECT ( $$"]);
}

#[test]
fn a_broken_create_function_says_what_it_needed() {
    let function = Expectation::Name(NamePosition::Function);
    fails("CREATE FUNCTION (a int)", function, "(");
    fails(
        "CREATE FUNCTION f RETURNS int",
        symbol(Symbol::LParen),
        "RETURNS",
    );
    fails(
        "CREATE FUNCTION f(a) RETURNS int AS LANGUAGE sql",
        Expectation::Literal,
        "LANGUAGE",
    );
    fails(
        "CREATE FUNCTION f(a int DEFAULT) RETURNS int",
        Expectation::Expression,
        ")",
    );
    fails(
        "CREATE FUNCTION f() RETURNS LANGUAGE sql AS 'x' BOGUS",
        statement_end(),
        "sql",
    );
    fails(
        "CREATE FUNCTION f() RETURNS int SECURITY sql",
        one_of(&["INVOKER", "DEFINER"]),
        "sql",
    );
    fails(
        "CREATE FUNCTION f() RETURNS int PARALLEL sql",
        one_of(&["SAFE", "RESTRICTED", "UNSAFE"]),
        "sql",
    );
}

#[test]
fn drop_function_names_functions_with_or_without_their_parameters() {
    all_are(
        "DropFunction",
        &[
            "DROP FUNCTION f",
            "DROP FUNCTION IF EXISTS s.f(text, integer, uuid[]), g() CASCADE",
            "DROP FUNCTION f(a text, OUT b double precision) RESTRICT",
        ],
    );
    assert_eq!(
        parts("DROP FUNCTION IF EXISTS s.f(text[], int), g"),
        [
            "Path \"s.f\"",
            "DataType \"text[]\"",
            "DataType \"int\"",
            "Path \"g\"",
        ]
    );
    fails(
        "DROP FUNCTION IF EXISTS",
        Expectation::Name(NamePosition::Function),
        "",
    );
    // Only `CREATE` gives a parameter a default.
    fails(
        "DROP FUNCTION f(int DEFAULT 1)",
        symbol(Symbol::RParen),
        "DEFAULT",
    );
}

#[test]
fn do_runs_a_body_that_is_one_unread_string() {
    all_are(
        "Do",
        &[
            "DO $$ BEGIN PERFORM 1; END $$",
            "do $x$ DECLARE a int; BEGIN END; $x$ language plpgsql",
            "DO LANGUAGE plpgsql 'BEGIN END'",
        ],
    );
    fails("DO", Expectation::Literal, "");
    fails("DO BEGIN END", Expectation::Literal, "BEGIN");
    fails("DO 'x' LANGUAGE", named("a language name"), "");
}

#[test]
fn call_runs_a_procedure_with_arguments() {
    all_are(
        "Call",
        &[
            "CALL p()",
            "CALL s.p(1, 'a', b + 1, (SELECT 1))",
            "CALL p(a => 1, VARIADIC ARRAY[1, 2])",
        ],
    );
    assert_eq!(
        parts("CALL s.p(a => 1, f(2))"),
        ["Path \"s.p\"", "NameRef \"a\"", "CallExpr \"f(2)\""]
    );
    fails("CALL p", symbol(Symbol::LParen), "");
    fails("CALL p(1,)", Expectation::Expression, ")");
    fails("CALL (1)", Expectation::Name(NamePosition::Function), "(");
}

#[test]
fn a_function_is_one_string_or_two() {
    all_are(
        "CreateFunction",
        &[
            "CREATE FUNCTION f() RETURNS int LANGUAGE c AS 'a'",
            "CREATE FUNCTION f() RETURNS int LANGUAGE c AS 'a', 'b'",
        ],
    );
    assert_eq!(
        errors("CREATE FUNCTION f() LANGUAGE c AS 'a', 'b', 'c'"),
        [(
            ParseErrorKind::UnexpectedToken {
                found: FoundToken::Symbol(Symbol::Comma),
                expected: statement_end(),
            },
            42..43,
        )]
    );
}
