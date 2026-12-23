//! Runs the real `chronicle project` on SQL files and text.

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

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .output()
        .expect("the binary starts")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn project_reports_an_unknown_table_and_exits_1() {
    let temp = tempfile::tempdir().unwrap();
    let fixture = temp.path().join("unknown_table.sql");
    fs::write(
        &fixture,
        include_str!("fixtures/postgres/unknown_table.sql"),
    )
    .unwrap();
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        fixture.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr(&output);
    assert!(stderr.contains("unknown_table.sql:2:15"), "{stderr}");
    assert!(stderr.contains("no table named `order_lines`"), "{stderr}");
    assert!(
        stderr.contains("checked 1 file(s): 1 error(s), 1 part(s) not checked"),
        "{stderr}"
    );
}

#[test]
fn project_resolves_a_table_regardless_of_case() {
    let output = run(&[
        "project",
        "--sql",
        "CREATE TABLE orders (id int); SELECT * FROM ORDERS",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("checked 1 file(s): 0 error(s), 1 part(s) not checked")
    );
}

#[test]
fn project_reports_parse_and_bind_errors_together() {
    let output = run(&["project", "--sql", "SELECT FROM; SELECT * FROM nope"]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr(&output);
    assert!(stderr.contains("expected"), "{stderr}");
    assert!(stderr.contains("no table named `nope`"), "{stderr}");
}

#[test]
fn project_of_a_missing_path_is_not_parsed_as_sql() {
    let output = run(&["project", "ordrs.sql"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("ordrs.sql: path is not a file or directory"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn project_reports_an_unknown_table_inside_create_table_as() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "CREATE TABLE revenue AS SELECT * FROM order_lines",
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("no table named `order_lines`"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn project_does_not_report_cte_names_as_unknown_tables() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "WITH c AS (SELECT 1) SELECT * FROM c",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
}

#[test]
fn project_reports_an_unknown_table_inside_a_bracketed_ctas_body() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "CREATE TABLE revenue AS (SELECT * FROM order_lines)",
    ]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("no table named `order_lines`"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn project_reports_a_name_error_and_the_parse_error_after_a_stray_statement() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "CREATE TABLE a (i int); SELECT * FROM zz; FROM t",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr(&output);
    assert!(stderr.contains("no table named `zz`"), "{stderr}");
    assert!(stderr.contains("expected"), "{stderr}");
    assert!(
        stderr.contains("checked 1 file(s): 2 error(s), 1 part(s) not checked"),
        "{stderr}"
    );
}

#[test]
fn project_counts_every_clause_it_does_not_check() {
    let output = run(&[
        "project",
        "--sql",
        "CREATE TABLE t (a int); SELECT nonexistent FROM t WHERE zzz = 1",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let stderr = stderr(&output);
    assert!(
        stderr.contains("the select list is not checked yet"),
        "{stderr}"
    );
    assert!(
        stderr.contains("the `WHERE` clause is not checked yet"),
        "{stderr}"
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("checked 1 file(s): 0 error(s), 2 part(s) not checked"),
        "{stdout}"
    );
}

#[test]
fn project_reports_not_checked_parts_without_failing() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "WITH c AS (SELECT 1) SELECT * FROM c",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let stderr = stderr(&output);
    assert!(stderr.contains("chronicle::bind::not_checked"), "{stderr}");
    assert!(
        stderr.contains("`WITH` queries are not checked yet"),
        "{stderr}"
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("checked 1 file(s): 0 error(s), 1 part(s) not checked"),
        "{stdout}"
    );
}

#[test]
fn project_counts_errors_and_not_checked_parts_separately() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "SELECT * FROM (SELECT 1) s, nope",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr(&output);
    assert!(stderr.contains("no table named `nope`"), "{stderr}");
    assert!(
        stderr.contains("checked 1 file(s): 1 error(s), 3 part(s) not checked"),
        "{stderr}"
    );
}

#[test]
fn project_reports_a_where_subquery_as_not_checked() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "CREATE TABLE t (x int); SELECT * FROM t WHERE x IN (SELECT y FROM nope)",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let stderr = stderr(&output);
    assert_eq!(
        stderr.matches("chronicle::bind::not_checked").count(),
        3,
        "{stderr}"
    );
    assert!(
        stderr.contains("subqueries outside `FROM` are not checked yet"),
        "{stderr}"
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("checked 1 file(s): 0 error(s), 3 part(s) not checked"),
        "{stdout}"
    );
}

#[test]
fn project_names_dialect_syntax_it_does_not_check() {
    let output = run(&[
        "project",
        "--dialect",
        "snowflake",
        "--sql",
        "CREATE TABLE t (x int); SELECT * FROM t QUALIFY row_number() OVER (ORDER BY x) = 1",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let stderr = stderr(&output);
    assert!(
        stderr.contains("snowflake `QUALIFY` clause is not checked"),
        "{stderr}"
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("checked 1 file(s): 0 error(s), 2 part(s) not checked"),
        "{stdout}"
    );
}

#[test]
fn project_reports_a_foreign_key_to_a_missing_table() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "CREATE TABLE orders (id int, customer_id int REFERENCES customers(id))",
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let stderr = stderr(&output);
    assert!(stderr.contains("no table named `customers`"), "{stderr}");
}

#[test]
fn project_shows_a_name_as_written_and_quoted_the_dialects_way() {
    let output = run(&[
        "project",
        "--dialect",
        "sqlite",
        "--sql",
        "CREATE TABLE [my tab] (x int); SELECT * FROM [my tabl]; SELECT * FROM \"a\"\"b\"",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr(&output);
    assert!(stderr.contains("no table named `[my tabl]`"), "{stderr}");
    assert!(stderr.contains("no table named `\"a\"\"b\"`"), "{stderr}");
    assert!(
        stderr.contains("`\"a\"\"b\"` was read as `MAIN.\"a\"\"b\"`"),
        "{stderr}"
    );
}

#[test]
fn project_names_other_tables_with_the_same_name() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "CREATE TABLE marts.orders (id int); CREATE TABLE raw.orders (id int); \
         SELECT * FROM staging.orders",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr(&output);
    assert!(
        stderr.contains(
            "a table named `orders` is defined in 2 places: `marts.orders`, `raw.orders`. \
             Tables that share a name across schemas are easy to confuse; give them distinct \
             names or always write them fully qualified."
        ),
        "{stderr}"
    );
}

#[test]
fn project_names_the_one_other_table_with_the_same_name() {
    let output = run(&[
        "project",
        "--dialect",
        "postgres",
        "--sql",
        "CREATE TABLE marts.orders (id int); SELECT * FROM staging.orders",
    ]);

    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr(&output);
    assert!(
        stderr.contains("a table named `orders` exists as `marts.orders`."),
        "{stderr}"
    );
}
