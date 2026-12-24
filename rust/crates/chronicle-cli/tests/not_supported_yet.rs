//! What the real `chronicle` says of SQL it knows and does not read yet (D93): a warning, counted
//! apart, that leaves the exit code at 0.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

/// Cargo exposes the binary at compile time; under Bazel the `rust_test` passes its runfiles
/// path in `CHRONICLE_BIN` (`data` plus `env`).
fn binary() -> PathBuf {
    match option_env!("CARGO_BIN_EXE_chronicle") {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(
            std::env::var("CHRONICLE_BIN").expect("CHRONICLE_BIN names the binary under Bazel"),
        ),
    }
}

/// How a run ended, its standard output and its standard error.
#[derive(Debug)]
struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
}

/// Runs `chronicle` with `args` on `sql` with the Postgres dialect.
fn postgres(command: &str, args: &[&str], sql: &str) -> Ran {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(binary())
        .args([command, "--dialect", "postgres", "--sql", sql])
        .args(args)
        .output()
        .expect("the binary starts");
    Ran {
        code: status.code(),
        out: String::from_utf8(stdout).unwrap(),
        err: String::from_utf8(stderr).unwrap(),
    }
}

const WARNING: &str = "\
warning[chronicle::parse::not_supported_yet]: `FOR UPDATE` is not supported yet in the `postgres` dialect
 --> <sql>:1:17
  |
1 | SELECT a FROM t FOR UPDATE
  |                 ^^^^^^^^^^
  = note: the rest of this statement was not checked; the SQL may be valid

";

#[test]
fn check_warns_and_exits_0() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("orders.sql");
    fs::write(&file, "SELECT a FROM t FOR UPDATE\n").unwrap();
    let name = file.to_str().unwrap();
    let output = Command::new(binary())
        .args(["check", name, "--dialect", "postgres"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        WARNING.replace("<sql>", name)
            + "checked 1 file(s): 0 error(s), 1 not supported yet, 0 unreadable\n"
    );
    assert_eq!(output.stdout, b"");
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn check_short_prints_the_warning_on_one_line() {
    let ran = postgres("check", &["--short"], "SELECT a FROM t FOR UPDATE");
    assert_eq!(
        ran.err,
        "<sql>:1:17: warning[chronicle::parse::not_supported_yet]: `FOR UPDATE` is not supported \
         yet in the `postgres` dialect\n\
         checked 1 file(s): 0 error(s), 1 not supported yet, 0 unreadable\n"
    );
    assert_eq!(ran.code, Some(0));
}

#[test]
fn a_syntax_error_in_another_statement_is_shown_too_and_exits_1() {
    let ran = postgres(
        "check",
        &["--short"],
        "SELECT a FROM t FOR UPDATE;\nSELECT a FROM t WHERE;\n",
    );
    let lines: Vec<&str> = ran.err.lines().collect();
    assert_eq!(lines.len(), 3, "{ran:?}");
    assert!(lines[0].starts_with("<sql>:1:17: warning["), "{ran:?}");
    assert!(lines[1].starts_with("<sql>:2:22: error["), "{ran:?}");
    assert_eq!(
        lines[2],
        "checked 1 file(s): 1 error(s), 1 not supported yet, 0 unreadable"
    );
    assert_eq!(ran.code, Some(1));
}

#[test]
fn parse_prints_the_tree_and_the_warning_and_exits_0() {
    let ran = postgres("parse", &[], "SELECT a FROM t FOR UPDATE");
    assert_eq!(ran.err, WARNING);
    assert!(ran.out.starts_with("==> <sql>\nRoot\n  Query\n"), "{ran:?}");
    assert!(
        ran.out.ends_with(
            "  Error\n    Keyword \"FOR\" 16..19\n    Whitespace \" \" 19..20\n    \
             Identifier \"UPDATE\" 20..26\n"
        ),
        "{ran:?}"
    );
    assert_eq!(ran.code, Some(0));
}

/// With a syntax error in the text, `parse` prints no tree, as before.
#[test]
fn parse_prints_no_tree_beside_a_syntax_error() {
    let ran = postgres(
        "parse",
        &[],
        "SELECT a FROM t FOR UPDATE; SELECT FROM WHERE",
    );
    assert_eq!(ran.out, "==> <sql>\n");
    assert!(ran.err.starts_with("warning["), "{ran:?}");
    assert!(ran.err.contains("\nerror["), "{ran:?}");
    assert_eq!(ran.code, Some(1));
}

#[test]
fn project_warns_once_and_counts_the_statement_once() {
    let ran = postgres("project", &[], "SELECT a FROM t FOR UPDATE");
    assert_eq!(ran.err, WARNING);
    assert_eq!(
        ran.out,
        "checked 1 file(s): 0 error(s), 1 not supported yet, 0 part(s) not checked\n"
    );
    assert_eq!(ran.code, Some(0));
}

/// What a statement that was not read to its end defines is not known, so a table that is not found
/// may be one of its (D93: never a further error).
#[test]
fn a_table_an_unsupported_statement_may_define_is_not_an_error() {
    let ran = postgres(
        "project",
        &[],
        "CREATE TABLE u AS SELECT a FROM t FOR UPDATE; SELECT * FROM u",
    );
    assert!(!ran.err.contains("error["), "{ran:?}");
    assert!(
        ran.out.contains(" 0 error(s), 1 not supported yet, "),
        "{ran:?}"
    );
    assert_eq!(ran.code, Some(0));
}

/// A query and a write define no table.
#[test]
fn an_unsupported_query_or_write_hides_no_unknown_table() {
    for sql in [
        "SELECT 1 FOR UPDATE; SELECT * FROM u",
        "INSERT INTO t SELECT 1 FOR UPDATE; SELECT * FROM u",
    ] {
        let ran = postgres("project", &[], sql);
        assert!(ran.err.contains("no table named `u`"), "{ran:?}");
        assert_eq!(ran.code, Some(1), "{sql}");
    }
}
