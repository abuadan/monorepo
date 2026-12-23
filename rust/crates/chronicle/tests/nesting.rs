//! Valid SQL parses however deep it nests (Hardening-03): every construct that can hold itself
//! goes through every library layer at [`LEVELS`] levels, and as deep as the parser follows it, on
//! the smallest stack Rust gives a thread by default. A stack that overflows aborts the process.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle::ast::{self, Visit, VisitMut};
use chronicle::binder::bind;
use chronicle::catalog::{Completeness, InMemoryCatalog};
use chronicle::dialects::{Registry, ansi};
use chronicle::hook::{FirstWords, ParserApi, Reported, SyntaxHook, UNCOUNTED_NODES};
use chronicle::operator_form::Word;
use chronicle::views::{AstNode, DataType};
use chronicle::{Dialect, FileId, MAX_DEPTH, Parse, ParseErrorKind, SourceMap};
use std::{
    fmt::{self, Write as _},
    hash::{DefaultHasher, Hash, Hasher},
    thread,
};

/// The largest number any database documents: SQLite's expression depth.
const LEVELS: usize = 1_000;

/// The stack of a thread `std` spawns, tests included.
const STACK: usize = 2 * 1024 * 1024;

/// A construct that can hold itself: `open` and `close` once per level, around `core`.
struct Construct {
    dialect: &'static str,
    head: &'static str,
    open: &'static str,
    core: &'static str,
    close: &'static str,
    tail: &'static str,
}

impl Construct {
    fn nested(&self, levels: usize) -> String {
        let Self {
            dialect: _,
            head,
            open,
            core,
            close,
            tail,
        } = self;
        let (open, close) = (open.repeat(levels), close.repeat(levels));
        format!("{head}{open}{core}{close}{tail}")
    }

    fn dialect(&self) -> Dialect {
        Registry::builtin().get(self.dialect).unwrap()
    }
}

const fn ansi(
    head: &'static str,
    open: &'static str,
    core: &'static str,
    close: &'static str,
    tail: &'static str,
) -> Construct {
    Construct {
        dialect: "ansi",
        head,
        open,
        core,
        close,
        tail,
    }
}

const fn postgres(
    head: &'static str,
    open: &'static str,
    core: &'static str,
    close: &'static str,
    tail: &'static str,
) -> Construct {
    Construct {
        dialect: "postgres",
        ..ansi(head, open, core, close, tail)
    }
}

const EXPRESSIONS: &[Construct] = &[
    ansi("SELECT ", "(", "1", ")", ""),
    ansi("SELECT ", "(1, ", "1", ")", ""),
    ansi("SELECT ", "(", "x", " = 1)", ""),
    ansi("SELECT ", "- ", "1", "", ""),
    ansi("SELECT ", "NOT ", "a", "", ""),
    ansi("SELECT ", "", "a", " IS NULL", ""),
    ansi("SELECT ", "f(", "1", ")", ""),
    ansi("SELECT ", "CASE ", "a", " WHEN 1 THEN 1 END", ""),
    ansi("SELECT ", "CASE WHEN ", "a", " THEN 1 END", ""),
    ansi("SELECT ", "CASE WHEN a THEN ", "1", " END", ""),
    ansi("SELECT ", "CASE WHEN a THEN 1 ELSE ", "1", " END", ""),
    ansi("SELECT ", "CAST(", "1", " AS INT)", ""),
    ansi("SELECT ", "ARRAY[", "1", "]", ""),
    ansi("SELECT ", "STRUCT(", "1", ")", ""),
    ansi("SELECT ", "TRIM(BOTH 'x' FROM ", "a", ")", ""),
    ansi("SELECT ", "SUBSTRING(", "a", " FROM 1 FOR 2)", ""),
    ansi("SELECT ", "EXTRACT(YEAR FROM ", "a", ")", ""),
    ansi("SELECT ", "a BETWEEN 1 AND (", "1", ")", ""),
    ansi("SELECT ", "a IN (1, ", "1", ")", ""),
    ansi("SELECT CAST(a AS INT", "", "", "[]", ")"),
    ansi("SELECT CAST(a AS ", "ARRAY<", "INT", ">", ")"),
    ansi("SELECT CAST(a AS ", "STRUCT<a ", "INT", ">", ")"),
    ansi("SELECT a FROM t WHERE ", "(a AND ", "b", ")", ""),
];

const QUERIES: &[Construct] = &[
    // Windows.
    ansi("SELECT ", "f(1) OVER (PARTITION BY ", "1", ")", ""),
    ansi("SELECT ", "f(1) OVER (ORDER BY ", "1", ")", ""),
    ansi(
        "SELECT ",
        "f(1) OVER (ORDER BY 1 ROWS ",
        "1",
        " PRECEDING)",
        "",
    ),
    ansi(
        "SELECT 1 WINDOW w AS (PARTITION BY ",
        "(SELECT 1 WINDOW w AS (PARTITION BY ",
        "1",
        "))",
        ")",
    ),
    // Subqueries and brackets.
    ansi("SELECT ", "(SELECT ", "1", ")", ""),
    ansi(
        "SELECT a FROM t WHERE ",
        "a IN (SELECT a FROM t WHERE ",
        "a = 1",
        ")",
        "",
    ),
    ansi(
        "SELECT a FROM t WHERE ",
        "EXISTS (SELECT a FROM t WHERE ",
        "a = 1",
        ")",
        "",
    ),
    ansi(
        "SELECT a FROM t WHERE ",
        "a = ANY (SELECT a FROM t WHERE ",
        "a = 1",
        ")",
        "",
    ),
    ansi("SELECT 1 HAVING ", "a IN (SELECT 1 HAVING ", "a", ")", ""),
    ansi("SELECT 1 GROUP BY ", "(SELECT 1 GROUP BY ", "1", ")", ""),
    ansi("SELECT 1 ORDER BY ", "(SELECT 1 ORDER BY ", "1", ")", ""),
    ansi("SELECT 1 LIMIT ", "(SELECT 1 LIMIT ", "1", ")", ""),
    ansi("SELECT * FROM ", "(SELECT * FROM ", "t", ") x", ""),
    ansi(
        "SELECT * FROM t JOIN ",
        "(SELECT * FROM t JOIN ",
        "u ON 1 = 1",
        ") x ON 1 = 1",
        "",
    ),
    ansi(
        "SELECT * FROM t JOIN u ON ",
        "a IN (SELECT a FROM t JOIN u ON ",
        "a = 1",
        ")",
        "",
    ),
    ansi("", "WITH c AS (", "SELECT 1", ") SELECT * FROM c", ""),
    ansi("", "(SELECT 1 UNION ", "SELECT 1", ")", ""),
    ansi("", "(", "SELECT 1", ")", ""),
    ansi("", "(", "SELECT 1", ") LIMIT 1", ""),
];

/// The other statements an expression or a query stands in, and what other dialects add.
const STATEMENTS_AND_DIALECTS: &[Construct] = &[
    ansi("INSERT INTO t VALUES (", "(SELECT ", "1", ")", ")"),
    ansi("UPDATE t SET a = ", "(SELECT ", "1", ")", ""),
    ansi(
        "DELETE FROM t WHERE ",
        "a IN (SELECT a FROM t WHERE ",
        "a = 1",
        ")",
        "",
    ),
    ansi(
        "MERGE INTO t USING ",
        "(SELECT * FROM ",
        "u",
        ") x",
        " ON 1 = 1 WHEN MATCHED THEN DELETE",
    ),
    ansi("CREATE TABLE t (a INT DEFAULT ", "(", "1", ")", ")"),
    postgres("SELECT ", "", "a", "::INT", ""),
    Construct {
        dialect: "snowflake",
        ..ansi(
            "SELECT a FROM t QUALIFY ",
            "a IN (SELECT a FROM t QUALIFY ",
            "a = 1",
            ")",
            "",
        )
    },
];

/// What Postgres's own statements and query terms hold.
const POSTGRES: &[Construct] = &[
    postgres("VALUES (", "(VALUES (", "1", "))", ")"),
    postgres("", "(", "TABLE t", ")", ""),
    postgres("CREATE MATERIALIZED VIEW v AS ", "(", "SELECT 1", ")", ""),
    postgres("EXPLAIN ", "(", "SELECT 1", ")", ""),
    postgres("EXPLAIN INSERT INTO t VALUES (", "(SELECT ", "1", ")", ")"),
    postgres("EXPLAIN UPDATE t SET a = ", "(SELECT ", "1", ")", ""),
    postgres(
        "EXPLAIN DELETE FROM t WHERE ",
        "a IN (SELECT a FROM t WHERE ",
        "a = 1",
        ")",
        "",
    ),
    postgres(
        "EXPLAIN MERGE INTO t USING ",
        "(SELECT * FROM ",
        "u",
        ") x",
        " ON 1 = 1 WHEN MATCHED THEN DELETE",
    ),
    postgres("EXPLAIN CREATE TABLE t AS ", "(", "SELECT 1", ")", ""),
    postgres("COPY (", "(", "SELECT 1", ")", ") TO STDOUT"),
    postgres(
        "COPY (DELETE FROM t WHERE ",
        "a IN (SELECT a FROM t WHERE ",
        "a = 1",
        ")",
        ") TO STDOUT",
    ),
    postgres("CREATE INDEX i ON t (", "(", "a", ")", ")"),
    postgres("CREATE INDEX i ON t (a) WHERE ", "(", "a", ")", ""),
    postgres(
        "CREATE FUNCTION f(a INT DEFAULT ",
        "(",
        "1",
        ")",
        ") RETURNS INT LANGUAGE sql AS 'x'",
    ),
    postgres(
        "CREATE TRIGGER g BEFORE INSERT ON t WHEN (",
        "(",
        "a",
        ")",
        ") EXECUTE FUNCTION f()",
    ),
    postgres("CREATE POLICY p ON t USING (", "(", "a", ")", ")"),
    postgres("CREATE POLICY p ON t WITH CHECK (", "(", "a", ")", ")"),
    postgres("CREATE DOMAIN d AS INT DEFAULT ", "(", "1", ")", ""),
    postgres("CREATE DOMAIN d AS INT CHECK (", "(", "a", ")", ")"),
    postgres("CALL p(", "(", "a", ")", ")"),
    postgres("CREATE TYPE t AS (a INT", "", "", "[]", ")"),
];

/// Runs `job` on a thread with [`STACK`] bytes.
fn on_a_default_stack(job: impl FnOnce() + Send) {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn_scoped(scope, job).unwrap();
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

/// Counts names, through the default walk of every node.
#[derive(Default)]
struct Names(usize);

impl Visit for Names {
    fn visit_ident(&mut self, _: &ast::Ident) {
        self.0 += 1;
    }
}

impl VisitMut for Names {
    fn visit_ident(&mut self, _: &mut ast::Ident) {
        self.0 += 1;
    }
}

/// Reads what is written to it and keeps nothing.
struct Nowhere;

impl fmt::Write for Nowhere {
    fn write_str(&mut self, _: &str) -> fmt::Result {
        Ok(())
    }
}

fn hash_of(statements: &[ast::Statement]) -> u64 {
    let mut hasher = DefaultHasher::new();
    statements.hash(&mut hasher);
    hasher.finish()
}

/// The id of a file. Which one does not matter: lowering only copies it into spans.
fn a_file() -> FileId {
    SourceMap::new().add("test.sql", "").unwrap()
}

/// Takes `parsed` through every layer: lowering, the visitors, the derived traits, binding, and
/// freeing it all.
fn every_layer(parsed: &Parse, dialect: &Dialect) {
    let mut statements = ast::lower(parsed, dialect.name_rules(), a_file());
    let (mut read, mut changed) = (Names::default(), Names::default());
    for statement in &mut statements {
        Visit::visit_statement(&mut read, statement);
        VisitMut::visit_statement(&mut changed, statement);
    }
    assert_eq!(read.0, changed.0);
    let copy = statements.clone();
    assert!(copy == statements);
    assert_eq!(hash_of(&copy), hash_of(&statements));
    write!(Nowhere, "{copy:?}").unwrap();
    let outermost = parsed.syntax().descendants().find_map(DataType::cast);
    if let Some(data_type) = outermost {
        // Reading and freeing it; its other traits recurse without room until M23.
        drop(data_type.logical(dialect.type_spellings()).unwrap());
    }
    let catalog = InMemoryCatalog::new(Completeness::Complete);
    let _ = bind(
        &statements,
        &catalog,
        dialect.name_rules(),
        dialect.words(),
        dialect.label(),
    );
}

fn nests_a_thousand_levels(construct: &Construct) {
    let (source, sample) = (construct.nested(LEVELS), construct.nested(2));
    on_a_default_stack(|| {
        let dialect = construct.dialect();
        let parsed = dialect.parse(&source);
        assert_eq!(parsed.errors(), [], "{sample}");
        every_layer(&parsed, &dialect);
    });
}

/// A construct that takes few of the parser's steps nests deeper than [`LEVELS`]: the parser stops
/// it with an error, and what it still accepts goes through every layer.
fn is_safe_as_deep_as_the_parser_follows_it(construct: &Construct) {
    let sample = construct.nested(2);
    on_a_default_stack(|| {
        let dialect = construct.dialect();
        // Every level takes a step or more.
        let refused = dialect.parse(&construct.nested(MAX_DEPTH));
        let error = &refused.errors()[0];
        let ParseErrorKind::NestingTooDeep { limit: MAX_DEPTH } = error.kind() else {
            panic!("{sample}: {error:?}");
        };
        // The error stands in the first level that is too deep, or one near it.
        let (before, level) = match construct.open {
            "" => (construct.head.len() + construct.core.len(), construct.close),
            open => (construct.head.len(), open),
        };
        let reached = (usize::from(error.span().start()) - before) / level.len();
        let parsed = (LEVELS..=reached + 1)
            .rev()
            .take(4)
            .map(|levels| dialect.parse(&construct.nested(levels)))
            .find(|parsed| parsed.errors().is_empty())
            .unwrap_or_else(|| panic!("{sample}: refused near level {reached}"));
        every_layer(&parsed, &dialect);
    });
}

fn nests(constructs: &[Construct]) {
    for construct in constructs {
        nests_a_thousand_levels(construct);
        is_safe_as_deep_as_the_parser_follows_it(construct);
    }
}

#[test]
fn every_expression_nests_a_thousand_levels_and_is_safe_as_deep_as_it_parses() {
    nests(EXPRESSIONS);
}

#[test]
fn every_query_nests_a_thousand_levels_and_is_safe_as_deep_as_it_parses() {
    nests(QUERIES);
}

#[test]
fn every_other_construct_nests_a_thousand_levels_and_is_safe_as_deep_as_it_parses() {
    nests(STATEMENTS_AND_DIALECTS);
}

#[test]
fn every_postgres_construct_nests_a_thousand_levels_and_is_safe_as_deep_as_it_parses() {
    nests(POSTGRES);
}

/// Freeing and comparing a deep tree takes a loop of our own, and has to give what rowan's does.
#[test]
fn deep_parses_are_equal_when_their_trees_are() {
    on_a_default_stack(|| {
        let dialect = Registry::builtin().get("ansi").unwrap();
        let parse = |core: &str| {
            let construct = ansi("SELECT ", "(", "", ")", "");
            let source = construct.nested(LEVELS).replace("()", &format!("({core})"));
            dialect.parse(&source)
        };
        let one = parse("a");
        assert!(one == parse("a"));
        assert!(one == one.clone());
        assert!(one != parse("b"));
        assert!(one != parse("a + a"));
        // Dropped before the tree that shares its nodes.
        let node = one.syntax();
        drop(one);
        assert_eq!(node.text().len(), parse("a").syntax().text().len());
    });
}

/// `DEEP x`: opens every node the nesting limit does not count, at every level.
#[derive(Debug)]
struct Deep;

impl SyntaxHook for Deep {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("DEEP"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        fn open(p: &mut ParserApi<'_>, more: usize) -> Result<(), Reported> {
            if more == 0 {
                return p.expr();
            }
            p.wrap(p.node_self(), |p| {
                if more == UNCOUNTED_NODES {
                    p.bump_keyword()?;
                }
                open(p, more - 1)
            })
        }
        open(p, UNCOUNTED_NODES)
    }
}

/// The deepest tree a dialect can have: a level takes one step and opens [`UNCOUNTED_NODES`] nodes.
#[test]
fn a_hook_that_opens_every_uncounted_node_is_safe_as_deep_as_it_parses() {
    let dialect = Dialect::builder("deep", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .reserve([Word::other("DEEP")])
        .expression(Deep)
        .build()
        .unwrap();
    on_a_default_stack(|| {
        // The query and the expression take a step each.
        let parsed = dialect.parse(&format!("SELECT {}1", "DEEP ".repeat(MAX_DEPTH - 2)));
        assert_eq!(parsed.errors(), []);
        every_layer(&parsed, &dialect);
    });
}
