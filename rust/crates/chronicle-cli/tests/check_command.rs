//! Runs the real `chronicle` binary from this crate on SQL files.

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

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .output()
        .expect("the binary starts")
}

#[test]
fn check_reports_a_syntax_error_and_exits_non_zero() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("bad.sql");
    fs::write(&file, "SELECT (1 +;\n").unwrap();

    let output = run(&["--check", file.to_str().unwrap(), "--dialect", "ansi"]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("bad.sql:1:12"), "{stderr}");
    assert!(stderr.contains("expected an expression"), "{stderr}");
    assert!(
        stderr.contains("checked 1 file(s): 2 error(s), 0 unreadable"),
        "{stderr}"
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn check_accepts_valid_sql() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("ok.sql"), "SELECT a FROM t;\n").unwrap();

    let output = run(&["--check", temp.path().to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "checked 1 file(s): no problems found\n"
    );
}

#[test]
fn check_of_a_missing_path_names_the_path_and_exits_non_zero() {
    let output = run(&["--check", "/nonexistent/chronicle/path"]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "/nonexistent/chronicle/path: path is not a file or directory\n"
    );
}

#[test]
fn check_with_the_sqlite_dialect_accepts_pragma() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("pragma.sql");
    fs::write(&file, "PRAGMA journal_mode = WAL;\n").unwrap();

    let output = run(&["--check", file.to_str().unwrap(), "--dialect", "sqlite"]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "checked 1 file(s): no problems found\n"
    );
}

/// The Postgres models M22 checks across files: `orders.sql` defines a table, `revenue.sql` a view
/// over it. Embedded so Cargo and Bazel read them the same way.
const POSTGRES_MODELS: [(&str, &str); 2] = [
    (
        "orders.sql",
        include_str!("fixtures/postgres/models/orders.sql"),
    ),
    (
        "revenue.sql",
        include_str!("fixtures/postgres/models/revenue.sql"),
    ),
];

#[test]
fn check_with_the_postgres_dialect_accepts_the_models() {
    let temp = tempfile::tempdir().unwrap();
    let models = temp.path().join("models");
    fs::create_dir(&models).unwrap();
    for (name, sql) in POSTGRES_MODELS {
        fs::write(models.join(name), sql).unwrap();
    }

    let output = run(&["--check", models.to_str().unwrap(), "--dialect", "postgres"]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "checked 2 file(s): no problems found\n"
    );
}

#[test]
fn an_unknown_dialect_lists_the_built_ins_and_points_at_the_example() {
    let output = run(&["--query", "SELECT 1", "--dialect", "oracle"]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "unknown dialect `oracle`; expected one of: ansi, postgres, snowflake, sqlite\n\
         help: to define your own dialect, start from the example in \
         rust/crates/chronicle-dialects/src/sqlite.rs\n"
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn without_compile_or_query_the_binary_says_what_to_choose() {
    let output = run(&["--dialect", "ansi"]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "choose either --compile <PATH> or --query <SQL>; see --help\n"
    );
}

#[test]
fn the_ansi_dialect_is_accepted_and_is_the_default() {
    let output = run(&["--query", "SELECT a FROM t", "--dialect", "ansi"]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");

    let help = String::from_utf8(run(&["--help"]).stdout).unwrap();
    assert!(help.contains("[default: ansi]"), "{help}");
}
