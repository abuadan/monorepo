//! SQLite's grammar (D74): what it registers, what it accepts and rejects, and how it groups.
//!
//! Each statement below was run in SQLite 3.54.0 while the dialect was written: SQLite parses those
//! listed as accepted, and has a syntax error in those listed as rejected. Nothing here runs SQLite.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::operators::OpKind;
use chronicle_authoring::{Dialect, SyntaxElement, SyntaxKind, SyntaxNode, parse};
use chronicle_dialects::sqlite;

fn errors(source: &str) -> Vec<String> {
    let parsed = parse(source, &sqlite::dialect());
    parsed.errors().iter().map(ToString::to_string).collect()
}

#[track_caller]
fn assert_accepted(sources: &[&str]) {
    for source in sources {
        assert_eq!(errors(source), [""; 0], "{source}");
    }
}

#[track_caller]
fn assert_rejected(sources: &[&str]) {
    let accepted: Vec<_> = sources.iter().filter(|s| errors(s).is_empty()).collect();
    assert!(accepted.is_empty(), "SQLite rejects {accepted:#?}");
}

/// The tree of a `SELECT`'s one item: an operator's node in angle brackets, any other by its kind.
fn item(expression: &str) -> String {
    let source = format!("SELECT {expression} FROM t");
    let parsed = parse(&source, &sqlite::dialect());
    assert!(
        parsed.errors().is_empty(),
        "{source}: {:?}",
        parsed.errors()
    );
    let item = parsed
        .syntax()
        .descendants()
        .find(|node| node.kind() == SyntaxKind::SelectItem)
        .unwrap();
    children(&item).join(" ")
}

fn name(kind: SyntaxKind) -> String {
    let sqlite = sqlite::dialect();
    match sqlite.syntax().private_kind_name(kind.raw()) {
        Some(name) => name.to_owned(),
        None => format!("{kind:?}"),
    }
}

fn children(node: &SyntaxNode) -> Vec<String> {
    node.children_with_tokens()
        .filter(|child| child.kind() != SyntaxKind::Whitespace)
        .map(|child| match child {
            SyntaxElement::Token(token) => token.text().to_owned(),
            SyntaxElement::Node(node) => match node.kind() {
                SyntaxKind::ColumnRef | SyntaxKind::Path | SyntaxKind::NameRef => {
                    node.text().to_string()
                }
                SyntaxKind::BinaryExpression
                | SyntaxKind::PostfixExpression
                | SyntaxKind::PrefixExpression
                | SyntaxKind::TernaryExpression => format!("<{}>", children(&node).join(" ")),
                kind => format!("{}({})", name(kind), children(&node).join(" ")),
            },
        })
        .collect()
}

#[test]
fn it_registers_each_of_its_constructs_by_name() {
    let sqlite = sqlite::dialect();
    let mut names: Vec<_> = sqlite
        .syntax()
        .hooks()
        .iter()
        .map(|slot| slot.name())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "AlterTable",
            "Case",
            "Cast",
            "Create",
            "CurrentTime",
            "Delete",
            "DerivedTable",
            "Drop",
            "Exists",
            "From",
            "GroupBy",
            "Having",
            "In",
            "InTable",
            "Insert",
            "IsTest",
            "Join",
            "Limit",
            "OrderBy",
            "Over",
            "Parenthesized",
            "PragmaStatement",
            "Query",
            "Raise",
            "Select",
            "Update",
            "Where",
            "Window",
        ]
    );
}

/// The keywords of lang_keywords.html are declared and no other word, and some of them can be names.
#[test]
fn only_sqlites_own_keywords_are_declared() {
    let sqlite = sqlite::dialect();
    let words = sqlite.words();
    for word in ["ABORT", "WITHOUT", "RETURNING", "MATERIALIZED", "WITHIN"] {
        assert_eq!(words.is_declared(word), word != "WITHIN", "{word}");
    }
    for word in [
        "SCHEMA", "INTERVAL", "ARRAY", "USER", "UNKNOWN", "FETCH", "MERGE", "ANY",
    ] {
        assert!(!words.is_declared(word), "{word}");
    }
    assert_accepted(&[
        "SELECT pragma, end, column, match, glob, key, row FROM t",
        "SELECT schema, date, user, value, array FROM t",
        "SELECT left, cross, natural, indexed FROM t",
        "SELECT 1 AS left",
        "SELECT 1 AS indexed",
        "SELECT 1 END",
        "SELECT 1 true",
        "SELECT 1 offset",
        "SELECT left(1), replace(1, 2, 3), glob(1, 2)",
    ]);
    assert_rejected(&[
        "SELECT table FROM t",
        "SELECT index FROM t",
        "SELECT check FROM t",
        "SELECT add FROM t",
        "SELECT to FROM t",
        "SELECT transaction FROM t",
        "SELECT escape FROM t",
        "SELECT isnull FROM t",
        "SELECT exists FROM t",
        "SELECT null AS null",
        "SELECT 1 left",
        "SELECT 1 indexed",
    ]);
}

#[test]
fn with_is_a_name_wherever_no_query_can_begin() {
    assert_accepted(&[
        "SELECT with FROM t",
        "SELECT (1 + with) FROM t",
        "SELECT abs(with) FROM t",
        "SELECT max(1, with), max(DISTINCT with) FROM t",
        "SELECT a AS with FROM t",
        "SELECT a with FROM t",
        "SELECT with.a FROM t with",
        "SELECT t.with FROM t",
        "SELECT * FROM t JOIN with",
        "SELECT * FROM t WHERE with = 1 AND a IN (1, with) ORDER BY with",
        "SELECT with(1)",
        "SELECT (\"with\") FROM t",
        "WITH with AS (SELECT 1) SELECT * FROM with",
        "WITH x (with) AS (SELECT 1) SELECT * FROM x",
        "UPDATE with SET with = with",
        "INSERT INTO t (with) VALUES (with)",
        "CREATE TABLE with (with INTEGER, a with)",
        "CREATE VIEW with (with) AS SELECT 1",
        "ALTER TABLE t RENAME with TO d",
        "DROP TABLE with",
        "PRAGMA with",
        "SELECT count(*) OVER with FROM t WINDOW with AS ()",
        "SELECT (WITH x AS (SELECT 1) SELECT * FROM x)",
        "SELECT a IN (WITH x AS (SELECT 1) SELECT * FROM x) FROM t",
    ]);
    assert_rejected(&[
        "SELECT (with) FROM t",
        "SELECT (with + 1) FROM t",
        "SELECT ((with)) FROM t",
        "SELECT * FROM (with)",
        "SELECT * FROM t WHERE a IN (with)",
        "SELECT EXISTS (with) FROM t",
        "WITH",
        "WITH.a",
    ]);
}

#[test]
fn only_exists_takes_a_bare_query_and_it_takes_nothing_else() {
    assert_accepted(&[
        "SELECT EXISTS (SELECT 1)",
        "SELECT NOT EXISTS (WITH x AS (SELECT 1) SELECT * FROM x)",
        "SELECT f((SELECT 1))",
    ]);
    assert_eq!(
        item("exists (SELECT 1)"),
        "CallExpr(exists ArgList(( Query(Select(SELECT SelectList(SelectItem(1)))) )))"
    );
    assert_rejected(&[
        "SELECT f(SELECT 1)",
        "SELECT f(1, SELECT 1)",
        "SELECT f(WITH x AS (SELECT 1) SELECT * FROM x)",
        "SELECT \"exists\"(SELECT 1)",
        "SELECT EXISTS ((SELECT 1))",
        "SELECT EXISTS (1)",
        "SELECT EXISTS ()",
        "SELECT EXISTS (*)",
    ]);
}

/// `IS` compares, at the level of `=`; `IS NULL` is a test on that level, and stands beside it.
#[test]
fn is_groups_with_equality_from_the_left() {
    for (expression, tree) in [
        ("a IS b", "<a IS b>"),
        ("a IS NOT b", "<a IS NOT b>"),
        ("a IS UNKNOWN", "<a IS UNKNOWN>"),
        ("a IS DISTINCT FROM b", "<a IS DISTINCT FROM b>"),
        ("a IS NOT DISTINCT FROM b", "<a IS NOT DISTINCT FROM b>"),
        ("a IS NULL", "<a IS NULL>"),
        ("a IS NOT NULL", "<a IS NOT NULL>"),
        ("a IS TRUE", "<a IS TRUE>"),
        ("a IS NOT FALSE", "<a IS NOT FALSE>"),
        ("a = b IS NULL", "<<a = b> IS NULL>"),
        ("a IS b = c", "<a IS b = c>"),
        ("a IS b IS NULL", "<<a IS b> IS NULL>"),
        ("a = b IS NULL = c", "<<<a = b> IS NULL> = c>"),
        ("a IS NULL IS NULL", "<<a IS NULL> IS NULL>"),
        ("a IS NULL AND b", "<<a IS NULL> AND b>"),
        ("NOT a IS NULL", "<NOT <a IS NULL>>"),
        ("a < b IS NULL", "<<a < b> IS NULL>"),
        ("a IS b < c", "<a IS <b < c>>"),
        // The word is an operand like any other, so a tighter operator takes it.
        ("a IS NULL + 1", "<a IS <NullLiteral(NULL) + 1>>"),
        ("a IS NOT NULL || b", "<a IS NOT <NullLiteral(NULL) || b>>"),
        ("a IS NULL < b", "<a IS <NullLiteral(NULL) < b>>"),
        ("a IS TRUE * 2 = c", "<<a IS <TrueLiteral(TRUE) * 2>> = c>"),
        ("a IS true.b", "<a IS true.b>"),
        ("a IS true(1)", "<a IS CallExpr(true ArgList(( 1 )))>"),
    ] {
        assert_eq!(item(expression), tree, "{expression}");
    }
}

#[test]
fn every_level_but_not_and_the_signs_groups_from_the_left() {
    for (expression, tree) in [
        ("a = b = c", "<a = b = c>"),
        ("a = b != c", "<a = b != c>"),
        ("a < b < c", "<a < b < c>"),
        ("a = b < c", "<a = <b < c>>"),
        ("a = b BETWEEN 1 AND 2", "<<a = b> BETWEEN 1 AND 2>"),
        ("a LIKE 'x' = b", "<<a LIKE 'x'> = b>"),
        ("a NOT LIKE 'x' ESCAPE 'y'", "<a NOT LIKE 'x' ESCAPE 'y'>"),
        ("a GLOB 'x' AND b", "<<a GLOB 'x'> AND b>"),
        ("a || b * c", "<<a || b> * c>"),
        ("a -> 'x' ->> 'y'", "<a -> 'x' ->> 'y'>"),
        ("a + b ->> 'x'", "<a + <b ->> 'x'>>"),
        ("-a || b", "<<- a> || b>"),
        ("a IN (1, 2)", "<a IN ParenthesizedExpression(( 1 , 2 ))>"),
        (
            "a IN (1, 2) + 1",
            "<<a IN ParenthesizedExpression(( 1 , 2 ))> + 1>",
        ),
        (
            "a NOT IN (1) IN (2)",
            "<<a NOT IN ParenthesizedExpression(( 1 ))> IN ParenthesizedExpression(( 2 ))>",
        ),
    ] {
        assert_eq!(item(expression), tree, "{expression}");
    }
    assert_rejected(&[
        "SELECT a IN 1 FROM t",
        "SELECT a IN -1 FROM t",
        "SELECT a IN NULL FROM t",
        "SELECT a IN CASE WHEN 1 THEN 2 END FROM t",
        "SELECT a IN EXISTS (SELECT 1) FROM t",
        "SELECT a ILIKE 'x' FROM t",
        "SELECT a SIMILAR TO 'x' FROM t",
        "SELECT a::INTEGER FROM t",
    ]);
}

/// What `ansi` reads as a form of its own is a call or an alias here, or an error.
#[test]
fn ansi_forms_sqlite_lacks_are_never_read_as_those_forms() {
    for (expression, tree) in [
        (
            "POSITION('a' IN (1))",
            "CallExpr(POSITION ArgList(( <'a' IN ParenthesizedExpression(( 1 ))> )))",
        ),
        (
            "POSITION('a' IN t)",
            "CallExpr(POSITION ArgList(( InTable('a' IN t) )))",
        ),
        ("ANY (b)", "CallExpr(ANY ArgList(( b )))"),
        ("a = SOME (b)", "<a = CallExpr(SOME ArgList(( b )))>"),
        ("STRUCT(1)", "CallExpr(STRUCT ArgList(( 1 )))"),
        ("TRIM(a)", "CallExpr(TRIM ArgList(( a )))"),
        ("SUBSTRING(a, 1)", "CallExpr(SUBSTRING ArgList(( a , 1 )))"),
        ("ARRAY[1, 2]", "ARRAY Alias(Name([1, 2]))"),
    ] {
        assert_eq!(item(expression), tree, "{expression}");
    }
    assert_rejected(&[
        "SELECT a = ANY (SELECT 1) FROM t",
        "SELECT a = SOME (SELECT 1) FROM t",
        "SELECT a = ALL (SELECT 1) FROM t",
        "SELECT EXTRACT(YEAR FROM a) FROM t",
        "SELECT TRIM(BOTH 'x' FROM a) FROM t",
        "SELECT SUBSTRING(a FROM 1) FROM t",
        "SELECT OVERLAY(a PLACING b FROM 1) FROM t",
        "SELECT INTERVAL '1' DAY",
        "SELECT a FROM t WHERE b > DATE '2024-01-01'",
        "SELECT a FROM t WHERE a = ARRAY[1]",
        "SELECT STRUCT(1 AS a)",
        "MERGE INTO t USING t s ON 1 WHEN MATCHED THEN DELETE",
    ]);
}

/// `RAISE` is a form of its own and no function.
#[test]
fn raise_takes_an_action_and_a_message() {
    assert_accepted(&[
        "SELECT RAISE(IGNORE)",
        "SELECT RAISE(ABORT, 'no')",
        "SELECT t.raise, 1 AS raise FROM t raise",
    ]);
    assert_rejected(&[
        "SELECT raise FROM t",
        "SELECT RAISE(1)",
        "SELECT RAISE(ABORT)",
        "SELECT RAISE()",
    ]);
}

#[test]
fn queries() {
    assert_accepted(&[
        "SELECT 1 UNION ALL SELECT 2 EXCEPT SELECT 3 INTERSECT SELECT 4 ORDER BY 1 LIMIT 1",
        "WITH RECURSIVE x(p) AS NOT MATERIALIZED (SELECT 1), y AS (SELECT 2) SELECT * FROM x, y",
        "SELECT ALL t.*, a FROM main.t",
        "SELECT ((SELECT 1) + 2), ((SELECT 1))",
        "SELECT 1 FROM t NATURAL LEFT OUTER JOIN t u CROSS JOIN t v USING (a)",
        "SELECT count(a) OVER (ORDER BY b ROWS BETWEEN UNBOUNDED PRECEDING AND UNBOUNDED FOLLOWING) \
         FROM t",
        "SELECT count(a) OVER w FROM t WINDOW w AS (ORDER BY b GROUPS UNBOUNDED PRECEDING)",
    ]);
    // The set operators are on one level: this is ((1 UNION 2) INTERSECT 3).
    let parsed = parse(
        "SELECT 1 UNION SELECT 2 INTERSECT SELECT 3",
        &sqlite::dialect(),
    );
    let chains = parsed.syntax().descendants();
    let chains = chains.filter(|node| node.kind() == SyntaxKind::SetOperation);
    assert_eq!(chains.count(), 1);
    assert_rejected(&[
        "SELECT 1 UNION DISTINCT SELECT 2",
        "SELECT 1 EXCEPT ALL SELECT 2",
        "SELECT 1 EXCEPT DISTINCT SELECT 2",
        "SELECT 1 INTERSECT ALL SELECT 2",
        "(SELECT 1)",
        "(SELECT 1) ORDER BY 1",
        "(SELECT 1) UNION SELECT 2",
        "SELECT 1 UNION (SELECT 2)",
        "WITH x AS ((SELECT 1)) SELECT * FROM x",
        "SELECT main.t.* FROM t",
        "SELECT count(*) OVER (ORDER BY b ROWS UNBOUNDED FOLLOWING) FROM t",
        "SELECT count(*) OVER (ROWS BETWEEN UNBOUNDED FOLLOWING AND CURRENT ROW) FROM t",
        "SELECT count(*) OVER (ROWS BETWEEN CURRENT ROW AND UNBOUNDED PRECEDING) FROM t",
        "SELECT 1 FROM t WINDOW w AS (ROWS UNBOUNDED FOLLOWING)",
        "SELECT a FROM t FETCH FIRST 1 ROWS ONLY",
        "SELECT a FROM t OFFSET 1 ROWS",
    ]);
}

#[test]
fn create() {
    assert_accepted(&[
        "CREATE TABLE IF NOT EXISTS main.x (a INTEGER PRIMARY KEY, b, c TEXT NOT NULL UNIQUE)",
        "CREATE TEMP TABLE x AS SELECT 1",
        "CREATE TABLE x AS WITH y AS (SELECT 1) SELECT * FROM y",
        "CREATE TABLE x (a REFERENCES t (a), CHECK (a > 0), CONSTRAINT k PRIMARY KEY (a), \
         FOREIGN KEY (a) REFERENCES t (a))",
        "CREATE TABLE x (a DEFAULT 1, b DEFAULT -1, c DEFAULT 'q', d DEFAULT (1 + 2) NOT NULL)",
        "CREATE TABLE x (a DEFAULT NULL, b DEFAULT TRUE, c DEFAULT CURRENT_TIMESTAMP)",
        "CREATE TABLE x (a TIMESTAMP WITH TIME ZONE)",
        "CREATE TEMPORARY VIEW IF NOT EXISTS main.x (a, b) AS SELECT 1, 2",
    ]);
    assert_rejected(&[
        "CREATE OR REPLACE TABLE x (a)",
        "CREATE OR REPLACE VIEW x AS SELECT 1",
        "CREATE TABLE x",
        "CREATE TABLE x ()",
        "CREATE TABLE x (a) AS SELECT 1",
        "CREATE TABLE x AS (SELECT 1)",
        "CREATE TABLE x (PRIMARY KEY (a))",
        "CREATE TABLE x (PRIMARY KEY (a), a)",
        "CREATE TABLE x (a, PRIMARY KEY (a), b)",
        "CREATE TABLE x (a DEFAULT 1 + 2)",
        "CREATE TABLE x (a DEFAULT - -1)",
        "CREATE TABLE x (a DEFAULT -a)",
        "CREATE TABLE x (a DEFAULT f(1))",
        "CREATE TABLE x (a DEFAULT a.b)",
        "CREATE TABLE x (a DEFAULT NOT 1)",
        "CREATE TABLE x (a DEFAULT ?)",
        "CREATE TABLE x (a DEFAULT (SELECT 1))",
        "CREATE TABLE x (a DEFAULT CASE WHEN 1 THEN 2 END)",
        "CREATE TABLE x (a REFERENCES main.t (a))",
        "CREATE TABLE x (a, FOREIGN KEY (a) REFERENCES main.t (a))",
        "CREATE VIEW x",
        "CREATE VIEW x (a)",
        "CREATE VIEW x (a INTEGER) AS SELECT 1",
        "CREATE VIEW x (a PRIMARY KEY) AS SELECT 1",
        "CREATE VIEW x (PRIMARY KEY (a)) AS SELECT 1",
        "CREATE VIEW x AS (SELECT 1)",
    ]);
}

#[test]
fn drop_and_alter() {
    assert_accepted(&[
        "DROP TABLE t",
        "DROP TABLE IF EXISTS main.t",
        "DROP VIEW IF EXISTS v",
        "DROP INDEX IF EXISTS main.i",
        "ALTER TABLE main.t ADD d",
        "ALTER TABLE t ADD COLUMN d INTEGER NOT NULL DEFAULT 1 REFERENCES t (a)",
        "ALTER TABLE t ADD CONSTRAINT k CHECK (a > 0)",
        "ALTER TABLE t ADD CHECK (a > 0)",
        "ALTER TABLE t DROP COLUMN c",
        "ALTER TABLE t DROP c",
        "ALTER TABLE t RENAME TO u",
        "ALTER TABLE t RENAME COLUMN a TO d",
        "ALTER TABLE t RENAME a TO d",
    ]);
    assert_rejected(&[
        "DROP SCHEMA t",
        "DROP TABLE t, u",
        "DROP TABLE t CASCADE",
        "DROP TABLE t RESTRICT",
        "ALTER TABLE t",
        "ALTER TABLE IF EXISTS t ADD d",
        "ALTER TABLE t ADD d, ADD e",
        "ALTER TABLE t ADD PRIMARY KEY (a)",
        "ALTER TABLE t ADD CONSTRAINT k PRIMARY KEY (a)",
        "ALTER TABLE t ADD UNIQUE (a)",
        "ALTER TABLE t ADD FOREIGN KEY (a) REFERENCES t (a)",
        "ALTER TABLE t ADD COLUMN CHECK (a > 0)",
        "ALTER TABLE t DROP COLUMN IF EXISTS c",
        "ALTER TABLE t DROP COLUMN c CASCADE",
        "ALTER TABLE t RENAME TO main.u",
        "ALTER TABLE t ALTER COLUMN a TYPE INTEGER",
        "ALTER TABLE t ALTER COLUMN a SET DATA TYPE INTEGER",
        "ALTER TABLE t ALTER COLUMN a SET DEFAULT 1",
    ]);
}

#[test]
fn insert_update_and_delete() {
    assert_accepted(&[
        "INSERT INTO t (a) VALUES (1), (2) RETURNING a, b",
        "INSERT INTO main.t DEFAULT VALUES",
        "INSERT INTO t (a) WITH x AS (SELECT 1) SELECT * FROM x",
        "UPDATE main.t AS x SET a = 1, b = 2 FROM t u, t v WHERE c RETURNING a",
        "DELETE FROM main.t AS x WHERE a = 1 RETURNING a, b",
        "DELETE FROM t",
    ]);
    assert_rejected(&[
        "INSERT INTO t (a) VALUES (DEFAULT)",
        "INSERT INTO t (a) VALUES (SELECT 1)",
        "INSERT INTO t (a) VALUES ()",
        "INSERT INTO t (a) (SELECT 1)",
        "INSERT INTO t (SELECT 1)",
        "UPDATE t x SET a = 1",
        "UPDATE t SET a = DEFAULT",
        "UPDATE t SET t.a = 1",
        "DELETE FROM t x",
        "DELETE FROM t x WHERE a",
        "DELETE FROM t x RETURNING a",
        "DELETE FROM t USING u",
        "DELETE FROM t AS x USING u WHERE a",
        "DELETE t",
        "DELETE FROM t, u",
    ]);
}

/// `CAST` and `CURRENT_DATE` can be names, but no expression begins with one as a name.
#[test]
fn a_word_with_a_form_of_its_own_begins_only_that_form() {
    assert_accepted(&[
        "SELECT CAST(a AS TEXT), current_date FROM t",
        "SELECT t.cast, t.current_date, 1 AS cast, 1 current_date FROM t cast",
        "SELECT \"cast\".*, [raise].*, left.*, over.* FROM t",
        "CREATE TABLE x (cast, raise, UNIQUE (\"cast\"), FOREIGN KEY (cast) REFERENCES cast (raise))",
    ]);
    assert_rejected(&[
        "SELECT cast FROM t",
        "SELECT cast.a FROM t cast",
        "SELECT CAST(a, 1) FROM t",
        "SELECT current_date(1)",
        "SELECT current_date.a FROM t",
        "SELECT EXISTS (SELECT 1) OVER ()",
        "SELECT a IN a.b.c FROM t",
        "SELECT cast.* FROM t cast",
        "SELECT raise.* FROM t raise",
        "SELECT current_date.* FROM t",
        "SELECT current_time.* FROM t",
        "SELECT current_timestamp.* FROM t",
        "CREATE TABLE x (a, UNIQUE (cast))",
        "CREATE TABLE x (a, UNIQUE (a, raise))",
        "CREATE TABLE x (a, CONSTRAINT k PRIMARY KEY (cast))",
    ]);
}

/// A type is one name. The eight words that are a name and no bare alias are no type either.
#[test]
fn a_type_is_one_name_with_one_or_two_plain_numbers() {
    for ty in [
        "foo",
        "foo(1)",
        "foo(1, 2)",
        "foo(+1, -2.5)",
        "int(-1)",
        "int(- 1)",
        "int(0x1F)",
        "int(1e3)",
        "double precision(-1)",
        "\"left\"",
        "\"a.b\"(1)",
        "cast",
        "raise",
        "current_date",
        "over(1)",
    ] {
        assert_accepted(&[
            &format!("SELECT CAST(1 AS {ty})"),
            &format!("CREATE TABLE x (a {ty})"),
        ]);
    }
    for (ty, error) in [
        (
            "foo.bar",
            "17..24 too_many_name_parts: a data type cannot be qualified",
        ),
        (
            "foo.bar(1)",
            "17..24 too_many_name_parts: a data type cannot be qualified",
        ),
        (
            "foo(1, 2, 3)",
            "25..26 unexpected_token: expected `)`, found `,`",
        ),
        (
            "foo()",
            "21..22 unexpected_token: expected a size, found `)`",
        ),
        (
            "foo('a')",
            "21..24 unexpected_token: expected a size, found a string literal",
        ),
        (
            "foo(?)",
            "21..22 unexpected_token: expected a size, found a parameter",
        ),
        (
            "foo(1_0)",
            "21..24 unexpected_token: expected a size, found a number",
        ),
        (
            "int(1_0)",
            "21..24 unexpected_token: expected a size, found a number",
        ),
        (
            "int(-1_0)",
            "22..25 unexpected_token: expected a size, found a number",
        ),
        (
            "int(0x1_F)",
            "21..26 unexpected_token: expected a size, found a number",
        ),
        (
            "int(- -1)",
            "23..24 unexpected_token: expected a size, found `-`",
        ),
        (
            "int(-)",
            "22..23 unexpected_token: expected a size, found `)`",
        ),
        (
            "left",
            "17..21 reserved_word_as_name: `LEFT` is a reserved word and cannot be used as a name",
        ),
        (
            "natural(1)",
            "17..24 reserved_word_as_name: `NATURAL` is a reserved word and cannot be used as a name",
        ),
        (
            "indexed",
            "17..24 reserved_word_as_name: `INDEXED` is a reserved word and cannot be used as a name",
        ),
    ] {
        let source = format!("SELECT CAST(1 AS {ty})");
        assert_eq!(spans_and_codes(&source), [error], "{source}");
    }
    for word in [
        "cross", "full", "indexed", "inner", "left", "natural", "outer", "right",
    ] {
        assert_rejected(&[
            &format!("SELECT CAST(1 AS {word})"),
            &format!("CREATE TABLE x (a {word})"),
        ]);
        assert_accepted(&[&format!(
            "SELECT {word}, t.{word}, {word}(1) AS {word} FROM t"
        )]);
    }
    assert_rejected(&[
        "CREATE TABLE x (a foo.bar)",
        "CREATE TABLE x (a natural(1))",
        "CREATE TABLE x (a geometry('POINT'))",
        "CREATE TABLE x (a int(1_0))",
    ]);
}

/// A table's name has at most two parts, in each place a table can be named, and a longer one is
/// one error over the whole name.
#[test]
fn a_table_name_has_two_parts_wherever_it_stands() {
    for template in [
        "SELECT 1 FROM {}",
        "SELECT 1 FROM t, {}",
        "SELECT 1 FROM t JOIN {} ON 1",
        "SELECT 1 FROM (SELECT 1 FROM {})",
        "SELECT a IN {} FROM t",
        "SELECT a NOT IN {} FROM t",
        "CREATE TABLE {} (a)",
        "CREATE TABLE {} AS SELECT 1",
        "CREATE VIEW {} AS SELECT 1",
        "DROP TABLE {}",
        "DROP TABLE IF EXISTS {}",
        "DROP VIEW {}",
        "ALTER TABLE {} RENAME TO u",
        "INSERT INTO {} VALUES (1)",
        "INSERT INTO {} DEFAULT VALUES",
        "INSERT INTO t SELECT 1 FROM {}",
        "UPDATE {} SET a = 1",
        "UPDATE t SET a = 1 FROM {}",
        "DELETE FROM {}",
    ] {
        assert_accepted(&[
            &template.replace("{}", "t"),
            &template.replace("{}", "main.t"),
        ]);
        for name in ["x.main.t", "a.b.c.d", "\"a\".[b].`c`", "a . b . c"] {
            let start = template.find("{}").unwrap();
            let end = start + name.len();
            assert_eq!(
                spans_and_codes(&template.replace("{}", name)),
                [format!(
                    "{start}..{end} too_many_name_parts: a table name has at most 2 parts"
                )],
                "{template} with {name}"
            );
        }
    }
    // A foreign key names a table of its own schema.
    assert_rejected(&[
        "CREATE TABLE x (a REFERENCES a.b)",
        "CREATE TABLE x (a REFERENCES a.b.c)",
        "CREATE TABLE x (a, FOREIGN KEY (a) REFERENCES a.b.c)",
        "SELECT a.b.c.* FROM t",
    ]);
}

#[test]
fn other_names_have_as_many_parts_as_sqlite_gives_them() {
    assert_accepted(&[
        "SELECT main.t.a, t.a, a FROM t",
        "SELECT main.t.a + abs(1) FROM t WHERE main.t.a ORDER BY main.t.a",
        "SELECT \"abs\"(1), \"a.b\"(1)",
        "DROP INDEX main.i",
        "PRAGMA main.user_version",
    ]);
    for (source, error) in [
        (
            "SELECT a.b.c.d FROM t",
            "7..14 too_many_name_parts: a column name has at most 3 parts",
        ),
        (
            "SELECT 1 FROM t WHERE x.main.t.a = 1",
            "22..32 too_many_name_parts: a column name has at most 3 parts",
        ),
        (
            "SELECT main.f(1) FROM t",
            "7..13 too_many_name_parts: a function name cannot be qualified",
        ),
        (
            "SELECT a.b.c.d.f(1, 2) FROM t",
            "7..16 too_many_name_parts: a function name cannot be qualified",
        ),
        (
            "SELECT t.cast(1) FROM t",
            "7..13 too_many_name_parts: a function name cannot be qualified",
        ),
        (
            "SELECT main.sum(a) OVER () FROM t",
            "7..15 too_many_name_parts: a function name cannot be qualified",
        ),
        (
            "DROP INDEX a.b.c",
            "11..16 too_many_name_parts: an index name has at most 2 parts",
        ),
        (
            "PRAGMA a.b.c",
            "7..12 too_many_name_parts: a setting name has at most 2 parts",
        ),
        (
            "PRAGMA a.b.c = 1",
            "7..12 too_many_name_parts: a setting name has at most 2 parts",
        ),
        (
            "PRAGMA a.b.c(1)",
            "7..12 too_many_name_parts: a setting name has at most 2 parts",
        ),
    ] {
        assert_eq!(spans_and_codes(source), [error], "{source}");
    }
}

/// A blob is whole bytes, two digits each.
#[test]
fn a_blob_has_an_even_number_of_digits() {
    assert_accepted(&["SELECT X'', x'00', X'0fA9'"]);
    let odd = "odd_hex_digits: a hex string holds two digits for each byte";
    for (source, errors) in [
        ("SELECT X'0'", vec![format!("7..11 {odd}")]),
        (
            "SELECT a FROM t WHERE b = x'000'",
            vec![format!("26..32 {odd}")],
        ),
        (
            "SELECT X'0G0'",
            vec!["7..13 invalid_string_content: a hex string holds only hex digits".to_owned()],
        ),
    ] {
        assert_eq!(spans_and_codes(source), errors, "{source}");
    }
}

/// What SQLite states of its names, types and blobs holds in a dialect over it.
#[test]
fn a_dialect_over_sqlite_inherits_its_limits() {
    let over = Dialect::builder("over-sqlite", sqlite::lexical())
        .extends(&sqlite::dialect())
        .build()
        .unwrap();
    for source in [
        "SELECT CAST(1 AS left)",
        "SELECT CAST(1 AS foo.bar)",
        "SELECT CAST(1 AS foo('a'))",
        "SELECT a FROM x.main.t",
        "SELECT main.f(1)",
        "SELECT X'0'",
    ] {
        assert_eq!(parse(source, &over).errors().len(), 1, "{source}");
    }
}

/// SQLite has no `FETCH FIRST`, and says so once.
#[test]
fn offset_and_fetch_first_are_one_error() {
    let source = "SELECT a FROM t OFFSET 2 FETCH FIRST 5 ROWS ONLY";
    assert_eq!(spans_and_codes(source).len(), 1, "{:?}", errors(source));
}

/// `PRAGMA x = value` takes a number, a string, a name and three keywords (`nmnum` in `parse.y`).
#[test]
fn pragma_values() {
    for value in [
        "1", "1.5", "0x1F", "+1", "-1.5", "'a'", "wal", "ON", "DELETE", "DEFAULT", "full",
    ] {
        assert_accepted(&[
            &format!("PRAGMA x = {value}"),
            &format!("PRAGMA main.x({value})"),
        ]);
    }
    for value in [
        "?", ":a", "X'00'", "x'00'", "1_0", "-1_0", "+'a'", "-?", "NULL", "1 + 1", "",
    ] {
        assert_rejected(&[
            &format!("PRAGMA x = {value}"),
            &format!("PRAGMA main.x({value})"),
        ]);
    }
}

/// `tokenize.c` reads `OVER` and `WINDOW` as names unless a window's name follows, and does not
/// count `INDEXED` or `FILTER` as one, though both name anything else.
#[test]
fn indexed_and_filter_name_no_window() {
    for name in [
        "a",
        "left",
        "natural",
        "cross",
        "over",
        "window",
        "\"indexed\"",
        "[filter]",
    ] {
        assert_accepted(&[
            &format!("SELECT sum(a) OVER {name} FROM t"),
            &format!("SELECT 1 FROM t WINDOW {name} AS ()"),
        ]);
    }
    for name in ["indexed", "FILTER"] {
        assert_rejected(&[
            &format!("SELECT sum(a) OVER {name} FROM t"),
            &format!("SELECT 1 WINDOW {name} AS ()"),
            &format!("SELECT 1 FROM t WINDOW {name} AS (), w AS ()"),
        ]);
        // Only the word right after `WINDOW` decides.
        assert_accepted(&[
            &format!("SELECT 1 FROM t WINDOW w AS (), {name} AS ()"),
            &format!("SELECT {name}, 1 AS {name} FROM {name}"),
        ]);
    }
}

/// Where every operator binds tighter than `IS`, `NULL` is its left operand and no test. This holds
/// for each operator the dialect declares, so one added to it cannot be forgotten in `IsTest`.
#[test]
fn is_null_goes_on_with_every_tighter_operator() {
    let sqlite = sqlite::dialect();
    let levels = sqlite.syntax().operators().levels().iter();
    let mut tighter = levels.skip_while(|level| level.name.as_str() != "equality");
    assert!(tighter.next().is_some());
    let operators = tighter.flat_map(|level| &level.operators);
    let infix = operators.filter(|operator| operator.kind() == OpKind::Infix);
    let mut tried = 0;
    for operator in infix {
        let form = &operator.form;
        assert_eq!(
            item(&format!("a IS NULL {form} 1")),
            format!("<a IS <NullLiteral(NULL) {form} 1>>")
        );
        tried += 1;
    }
    assert!(tried >= 12, "{tried}");
}

/// Each error a hook of SQLite's own builds: where it is, its code and what it says.
#[test]
fn errors_say_what_was_needed() {
    for (source, error) in [
        (
            "SELECT EXISTS (SELECT 1) OVER w",
            "25..29 unexpected_token: expected the end of the expression, found `OVER`",
        ),
        (
            "CREATE TABLE x",
            "14..14 unexpected_eof: expected one of `(`, `AS`, found end of input",
        ),
        (
            "CREATE TABLE x (a DEFAULT ?)",
            "26..27 unexpected_token: expected a literal, found a parameter",
        ),
        (
            "CREATE TABLE x (a DEFAULT -a)",
            "27..28 unexpected_token: expected a literal, found `a`",
        ),
        (
            "PRAGMA x = ?",
            "11..12 unexpected_token: expected a number without `_`, a string without a prefix, or a word, \
             found a parameter",
        ),
        (
            "PRAGMA x = X'00'",
            "11..16 unexpected_token: expected a number without `_`, a string without a prefix, or a word, \
             found a string literal",
        ),
        (
            "PRAGMA x = -1_0",
            "12..15 unexpected_token: expected a number without `_`, found a number",
        ),
        (
            "SELECT sum(a) OVER indexed FROM t",
            "19..26 unexpected_token: expected a window name or `(`, found keyword `INDEXED`",
        ),
        (
            "SELECT 1 WINDOW filter AS ()",
            "16..22 unexpected_token: expected a window name, found `filter`",
        ),
        (
            "SELECT cast.* FROM t",
            "11..12 unexpected_token: expected `(`, found `.`",
        ),
        (
            "SELECT current_date.* FROM t",
            "19..20 unexpected_token: expected the end of the expression, found `.`",
        ),
        (
            "CREATE TABLE x (a, UNIQUE (cast))",
            "31..32 unexpected_token: expected `(`, found `)`",
        ),
    ] {
        assert_eq!(spans_and_codes(source), [error], "{source}");
    }
}

fn spans_and_codes(source: &str) -> Vec<String> {
    let parsed = parse(source, &sqlite::dialect());
    let errors = parsed.errors().iter();
    errors
        .map(|error| {
            let code = error.code().as_str().replace("chronicle::parse::", "");
            format!("{:?} {code}: {error}", error.span())
        })
        .collect()
}
