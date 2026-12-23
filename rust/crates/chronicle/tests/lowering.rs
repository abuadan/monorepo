//! Lowering drops nothing (conventions R15): checked over the built-in dialects' fixtures.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle::catalog::{Completeness, InMemoryCatalog};
use chronicle::hook::{After, FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle::operator_form::Word;
use chronicle::spec::Terminal;
use chronicle::{
    Dialect, FileId, SourceMap, SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken, TextRange,
};
use chronicle_dialects::Registry;
use chronicle_dialects::ansi::{self, OperatorLevel};

/// The fixtures of the built-in dialects, embedded so Cargo and Bazel read them the same way.
const FIXTURES: [(&str, &str); 4] = [
    (
        "ansi",
        include_str!("../../chronicle-dialects/tests/ansi.sql"),
    ),
    (
        "postgres",
        include_str!("../../chronicle-dialects/tests/postgres.sql"),
    ),
    (
        "snowflake",
        include_str!("../../chronicle-dialects/tests/snowflake.sql"),
    ),
    (
        "sqlite",
        include_str!("../../chronicle-dialects/tests/sqlite.sql"),
    ),
];

/// SQL the fixtures do not hold: every clause, joins and aliases, quantifiers, tails after
/// brackets, and subqueries wherever they can stand.
const MORE: [&str; 9] = [
    "SELECT DISTINCT a AS x, t.*, count(*) FROM s.t AS t, u v LEFT JOIN w ON v.a = w.a \
     NATURAL JOIN z WHERE a > 1 GROUP BY a, b HAVING count(*) > 1 WINDOW w1 AS (ORDER BY a) \
     ORDER BY a DESC NULLS LAST LIMIT 10 OFFSET 5",
    "SELECT ALL a FROM (SELECT b FROM u) AS s JOIN (SELECT 1) j USING (a, b)",
    "(SELECT a FROM t) ORDER BY a LIMIT 1",
    "((SELECT a FROM t ORDER BY b) LIMIT 1)",
    "SELECT (SELECT 1), a FROM t WHERE EXISTS (SELECT 2) AND a IN (SELECT 3)",
    "SELECT 1 UNION ALL (SELECT 2 LIMIT 1) ORDER BY 1",
    "SELECT a FROM t OFFSET 1 ROW FETCH NEXT 5 PERCENT ROWS WITH TIES",
    "WITH c (a) AS (SELECT 1) SELECT a FROM c",
    "CREATE TABLE r AS (SELECT DISTINCT a FROM t x WHERE a = 1)",
];

fn is_trivia(token: &SyntaxToken) -> bool {
    matches!(
        token.kind(),
        SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
    )
}

/// Whether `token` only introduces, separates or encloses what a query holds: a `SELECT`'s `SELECT`
/// and `FROM` words, the commas between tables, and the brackets around a query. What they
/// introduce is what must be accounted for.
fn is_scaffolding(token: &SyntaxToken) -> bool {
    let Some(parent) = token.parent() else {
        return false;
    };
    let word = |word: &str| token.text().eq_ignore_ascii_case(word);
    match parent.kind() {
        SyntaxKind::Select => word("SELECT"),
        SyntaxKind::FromClause => word("FROM") || token.kind() == SyntaxKind::Comma,
        SyntaxKind::ParenthesizedQuery => {
            matches!(token.kind(), SyntaxKind::LParen | SyntaxKind::RParen)
        }
        _ => false,
    }
}

/// The significant tokens of every query and of every node of a dialect's own kind under `root`
/// that lie in neither a bound table reference nor a part reported as not checked.
fn unaccounted(root: &SyntaxNode, accounted: &[TextRange]) -> Vec<String> {
    root.descendants()
        .filter(|node| node.kind() == SyntaxKind::Query || !node.kind().is_core())
        .flat_map(|node| node.descendants_with_tokens())
        .filter_map(SyntaxElement::into_token)
        .filter(|token| !is_trivia(token) && !is_scaffolding(token))
        .filter(|token| {
            !accounted
                .iter()
                .any(|part| part.contains_range(token.text_range()))
        })
        .map(|token| token.text().to_owned())
        .collect()
}

/// The id of a file. Which one does not matter: lowering only copies it into spans.
fn a_file() -> FileId {
    SourceMap::new().add("test.sql", "").unwrap()
}

/// Checks `sql` in `dialect`; returns whether it held a query, or syntax of the dialect's own, that
/// parses.
fn check(sql: &str, dialect: &Dialect) -> bool {
    let parsed = chronicle::parse(sql, dialect);
    if !parsed.errors().is_empty() {
        return false;
    }
    let statements = chronicle::ast::lower(&parsed, dialect.name_rules(), a_file());
    let is_error = |statement: &chronicle::ast::Statement| {
        matches!(statement, chronicle::ast::Statement::Error(_))
    };
    assert!(!statements.iter().any(is_error), "`{sql}`: {statements:?}");
    // The model holds what the CLI counts: every table bound, and every part not checked.
    let model = chronicle::binder::bind(
        &statements,
        &InMemoryCatalog::new(Completeness::Complete),
        dialect.name_rules(),
        dialect.words(),
        dialect.label(),
    );
    // A view is a statement reported whole, so its `SELECT` is accounted for with it.
    let accounted: Vec<TextRange> = model
        .references()
        .iter()
        .map(|reference| reference.span().range)
        .chain(model.not_checked().iter().map(|part| part.span.range))
        .collect();
    let root = parsed.syntax();
    let dropped = unaccounted(&root, &accounted);
    assert!(
        dropped.is_empty(),
        "{} drops {dropped:?} of `{sql}`",
        dialect.label()
    );
    root.descendants()
        .any(|node| node.kind() == SyntaxKind::Query || !node.kind().is_core())
}

#[test]
fn every_token_of_every_query_is_bound_or_reported_as_not_checked() {
    let registry = Registry::builtin();
    for (name, fixture) in FIXTURES {
        let dialect = registry.get(name).unwrap();
        // A case is a `--! ok` or `--! error` line and the SQL under it.
        let cases = fixture
            .split("--! ")
            .filter_map(|case| case.split_once('\n'))
            .map(|(_, sql)| sql.trim());
        let checked = cases.chain(MORE).filter(|sql| check(sql, &dialect)).count();
        assert!(checked > MORE.len(), "{name}: only {checked} cases checked");
    }
}

/// A hook of one word and what follows it, all in one node of `$kind`, or of its own kind.
macro_rules! hook {
    ($name:ident, $word:literal, |$p:ident| $rest:expr) => {
        hook!($name, $word, |$p| $rest, |p| p.node_self());
    };
    ($name:ident, $word:literal, |$p:ident| $rest:expr, |$k:ident| $kind:expr) => {
        #[derive(Debug)]
        struct $name;

        impl SyntaxHook for $name {
            fn first_words(&self) -> FirstWords {
                FirstWords::word(Word::other($word))
            }

            fn parse(&self, $k: &mut ParserApi<'_>) -> Result<(), Reported> {
                let kind = $kind;
                $k.wrap(kind, |$p| {
                    $p.expect(&Terminal::Word(Word::other($word)))?;
                    $rest
                })
            }
        }
    };
}

hook!(Statement, "STATEMENTX", |p| p.expr());
hook!(Clause, "CLAUSEX", |p| p.expr());
hook!(Atom, "ATOMX", |p| p.expect(&Terminal::Literal));
hook!(Prefix, "PREFIXX", |p| p.operand());
hook!(Infix, "INFIXX", |p| p.operand());
hook!(Postfix, "POSTFIXX", |_p| Ok(()));
hook!(Factor, "FACTORX", |p| p.expr());
hook!(Join, "JOINX", |p| p.table_reference());
hook!(Term, "TERMX", |p| p.expr());
// Hooks that build a core node with words of their own.
hook!(Source, "SOURCEX", |p| p.expr(), |p| SyntaxKind::TableSource);
hook!(CoreJoin, "COREJOINX", |p| p.table_reference(), |p| {
    SyntaxKind::JoinClause
});
hook!(CoreLimit, "CORELIMITX", |p| p.expr(), |p| {
    SyntaxKind::LimitClause
});

/// ANSI with a hook at each place a construct stands in, and three that build a core node.
fn hooked() -> Dialect {
    let ansi = ansi::dialect();
    Dialect::builder("hooked", ansi.lexical().clone())
        .extends(&ansi)
        .reserve(
            [
                "STATEMENTX",
                "CLAUSEX",
                "ATOMX",
                "PREFIXX",
                "INFIXX",
                "POSTFIXX",
                "FACTORX",
                "JOINX",
                "TERMX",
                "SOURCEX",
                "COREJOINX",
                "CORELIMITX",
            ]
            .map(Word::other),
        )
        .statement(Statement)
        .clause::<ansi::Select>(Clause, After(ansi::Having))
        .clause::<ansi::Select>(CoreLimit, After(ansi::Limit))
        .expression(Atom)
        .prefix(OperatorLevel::Unary, Prefix)
        .infix(OperatorLevel::Additive, Infix)
        .postfix(OperatorLevel::Is, Postfix)
        .table_factor(Factor)
        .table_factor(Source)
        .join(Join)
        .join(CoreJoin)
        .query_term(Term)
        .build()
        .unwrap()
}

/// What a dialect's hook parses is reported whole, wherever the hook stands and whatever its node
/// holds.
#[test]
fn every_token_a_hook_parses_is_reported_at_every_place() {
    let dialect = hooked();
    for sql in [
        "STATEMENTX a + ATOMX 1",
        "SELECT a FROM t CLAUSEX a + ATOMX 1",
        "SELECT ATOMX 1, b FROM t WHERE ATOMX 2 = c",
        "SELECT PREFIXX a + b FROM t",
        "SELECT a INFIXX b INFIXX c FROM t",
        "SELECT a POSTFIXX FROM t",
        "SELECT a FROM FACTORX a + ATOMX 1 AS x, t",
        "SELECT a FROM t JOINX u AS v WHERE a",
        "SELECT a FROM t JOINX FACTORX ATOMX 1 AS v",
        "TERMX a + ATOMX 1",
        "((TERMX 1)) ORDER BY a LIMIT 1",
        "SELECT a FROM (TERMX 1) AS s",
        "SELECT a UNION TERMX 1",
        "SELECT (TERMX 1), a IN (TERMX 2) FROM t",
        "SELECT * FROM SOURCEX a + ATOMX 3 AS x",
        "SELECT * FROM SOURCEX a AS x",
        "SELECT a FROM t COREJOINX SOURCEX ATOMX 1 AS v",
        "SELECT a FROM t CORELIMITX ATOMX 1",
        "SELECT a FROM t LIMIT 1 CORELIMITX 2",
    ] {
        assert!(check(sql, &dialect), "{sql} does not parse");
    }
}

/// An operator is what it does, not how it is spelled. Only SQLite spells `<>` as `!=` too.
#[test]
fn both_spellings_of_not_equal_are_one_operator() {
    let sqlite = Registry::builtin().get("sqlite").unwrap();
    let lowered = |sql: &str| {
        let parsed = chronicle::parse(sql, &sqlite);
        assert!(parsed.errors().is_empty(), "{sql}");
        chronicle::ast::lower(&parsed, sqlite.name_rules(), a_file())
    };
    assert_eq!(lowered("SELECT a != b"), lowered("SELECT a <> b"));
    assert_ne!(lowered("SELECT a != b"), lowered("SELECT a = b"));
}
