//! Literal words (`NULL`, `TRUE`, `CURRENT_DATE`) lower as values, never as columns (D73).

use super::*;
use chronicle_dialects::{postgres, snowflake, sqlite};

/// The statements of `sql`, which parses in `dialect`.
fn lowered(sql: &str, dialect: &Dialect) -> Vec<Statement> {
    let parsed = parse(sql, dialect);
    assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
    lower(&parsed, dialect.name_rules(), a_file())
}

fn ansi_lowered(sql: &str) -> Vec<Statement> {
    lowered(sql, &ansi::dialect())
}

/// Every column of `sql`, its parts joined by dots, in the order the visitor finds them.
fn columns(sql: &str, dialect: &Dialect) -> Vec<String> {
    struct Columns(Vec<String>);
    impl Visit for Columns {
        fn visit_column(&mut self, column: &ObjectName) {
            let parts: Vec<&str> = column.parts().map(|p| p.value.as_str()).collect();
            self.0.push(parts.join("."));
        }
        fn visit_not_checked(&mut self, part: &NotChecked) {
            panic!("{part:?}");
        }
    }
    let mut found = Columns(Vec::new());
    for statement in &lowered(sql, dialect) {
        found.visit_statement(statement);
    }
    found.0
}

/// The words `ansi` declares.
const WORDS: [&str; 15] = [
    "NULL",
    "TRUE",
    "FALSE",
    "CURRENT_DATE",
    "CURRENT_TIME",
    "CURRENT_TIMESTAMP",
    "LOCALTIME",
    "LOCALTIMESTAMP",
    "CURRENT_USER",
    "SESSION_USER",
    "SYSTEM_USER",
    "CURRENT_ROLE",
    "CURRENT_CATALOG",
    "CURRENT_SCHEMA",
    "CURRENT_PATH",
];

#[test]
fn the_case_of_a_literal_word_does_not_count() {
    for word in WORDS {
        let (upper, lower) = (
            format!("SELECT {word}"),
            format!("SELECT {}", word.to_lowercase()),
        );
        assert_eq!(ansi_lowered(&upper), ansi_lowered(&lower), "{word}");
    }
}

/// The only expression of `SELECT <expr>`.
fn only_expr_in(expr: &str, dialect: &Dialect) -> ExprKind {
    let sql = format!("SELECT {expr}");
    let statements = lowered(&sql, dialect);
    let [Statement::Query(query)] = &statements[..] else {
        panic!("{sql}");
    };
    let QueryBody::Select(select) = &query.body else {
        panic!("{sql}");
    };
    let [SelectItem::Expr { expr, alias: None }] = &select.items.value[..] else {
        panic!("{sql}");
    };
    expr.kind.clone()
}

fn only_expr(expr: &str) -> ExprKind {
    only_expr_in(expr, &ansi::dialect())
}

#[test]
fn a_literal_word_lowers_to_what_it_means() {
    assert_eq!(only_expr("null"), ExprKind::Null);
    assert_eq!(only_expr("True"), ExprKind::Boolean(true));
    assert_eq!(only_expr("false"), ExprKind::Boolean(false));
    for word in &WORDS[3..] {
        let function = Word::other(word);
        let call = ExprKind::BareCall { function };
        assert_eq!(only_expr(&word.to_lowercase()), call);
    }
}

#[test]
fn a_literal_word_is_no_column() {
    for word in WORDS {
        let sql = format!("SELECT {word}, a FROM t WHERE b = {word}");
        assert_eq!(columns(&sql, &ansi::dialect()), ["a", "b"], "{word}");
    }
}

/// `VALUE` may be a name (D82), and `USER` too but in Postgres, where it is a function called without
/// brackets. `UNKNOWN` is a word only after `IS`.
#[test]
fn user_value_and_unknown_are_columns() {
    let sql = "SELECT USER, value, UNKNOWN, a IS UNKNOWN";
    for dialect in [ansi::dialect(), snowflake::dialect()] {
        let found = columns(sql, &dialect);
        assert_eq!(found, ["USER", "value", "UNKNOWN", "a"], "{dialect}");
    }
    let postgres = postgres::dialect();
    assert_eq!(columns(sql, &postgres), ["value", "UNKNOWN", "a"]);
    let function = Keyword::User.into();
    assert_eq!(
        only_expr_in("USER", &postgres),
        ExprKind::BareCall { function }
    );
    // SQLite has no `IS UNKNOWN`: its `IS` compares `a` with a column of that name.
    let found = columns(sql, &sqlite::dialect());
    assert_eq!(found, ["USER", "value", "UNKNOWN", "a", "UNKNOWN"]);
}

#[test]
fn a_visitor_that_renames_every_column_leaves_literal_words_alone() {
    struct Rename;
    impl VisitMut for Rename {
        fn visit_column(&mut self, column: &mut ObjectName) {
            column.name.value.push_str("_new");
        }
    }
    let list = |a: &str| {
        let sql = format!("SELECT {a}, {}, f(NULL, {a}) FROM t", WORDS.join(", "));
        ansi_lowered(&sql)
    };
    let mut statements = list("a");
    for statement in &mut statements {
        Rename.visit_statement(statement);
    }
    assert_eq!(statements, list("a_new"));
}

/// Quoting makes a name, a dot a path and a bracket a call, trivia between them or not.
#[test]
fn a_word_that_is_quoted_dotted_or_called_is_a_name() {
    let ansi = ansi::dialect();
    let sql = "SELECT \"null\", null.a, true /* c */ . b, \"CURRENT_DATE\"";
    assert_eq!(
        columns(sql, &ansi),
        ["null", "null.a", "true.b", "CURRENT_DATE"]
    );
    for call in ["true(1)", "true (1)", "CURRENT_TIMESTAMP(3)", "null()"] {
        let kind = only_expr(call);
        assert!(matches!(kind, ExprKind::Call(_)), "{call}: {kind:?}");
    }
}

/// `DEFAULT` is followed by an expression, so its `NULL` is the null value.
#[test]
fn the_null_of_a_default_is_the_null_value() {
    let sql = "CREATE TABLE t (a int DEFAULT NULL, b date DEFAULT CURRENT_DATE)";
    assert_eq!(columns(sql, &ansi::dialect()), [""; 0]);
    assert_eq!(
        ansi_lowered("CREATE TABLE t (a int DEFAULT NULL)"),
        ansi_lowered("CREATE TABLE t (a int default null)")
    );
}

/// The words a database does not have without brackets are names in its dialect.
#[test]
fn a_word_a_dialect_drops_is_a_column_there() {
    let cases: [(Dialect, &[&str]); 3] = [
        (postgres::dialect(), &["CURRENT_PATH"]),
        (
            snowflake::dialect(),
            &[
                "SESSION_USER",
                "SYSTEM_USER",
                "CURRENT_ROLE",
                "CURRENT_CATALOG",
                "CURRENT_SCHEMA",
                "CURRENT_PATH",
            ],
        ),
        (
            sqlite::dialect(),
            &[
                "LOCALTIME",
                "LOCALTIMESTAMP",
                "CURRENT_USER",
                "SESSION_USER",
                "SYSTEM_USER",
                "CURRENT_ROLE",
                "CURRENT_CATALOG",
                "CURRENT_SCHEMA",
                "CURRENT_PATH",
            ],
        ),
    ];
    for (dialect, dropped) in cases {
        let sql = format!("SELECT {}", WORDS.join(", "));
        assert_eq!(columns(&sql, &dialect), dropped, "{dialect}");
    }
}
