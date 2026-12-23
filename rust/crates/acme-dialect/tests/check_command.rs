//! Runs the `acme` binary, `chronicle` with a user's dialect registered, on SQL files.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

/// Cargo exposes the binary at compile time; under Bazel the `rust_test` passes its runfiles
/// path in `ACME_BIN` (`data` plus `env`).
fn binary() -> PathBuf {
    match option_env!("CARGO_BIN_EXE_acme") {
        Some(path) => PathBuf::from(path),
        None => {
            PathBuf::from(std::env::var("ACME_BIN").expect("ACME_BIN names the binary under Bazel"))
        }
    }
}

/// `acme check <a file holding sql> --dialect <dialect>`.
fn check(sql: &str, dialect: &str) -> Output {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("q.sql");
    fs::write(&file, sql).unwrap();
    Command::new(binary())
        .args(["check", file.to_str().unwrap(), "--dialect", dialect])
        .output()
        .expect("the binary starts")
}

/// The statement only `acme` has, then one from `ansi`, which `acme` extends.
const SQL: &str = "ANVIL warehouse.orders;\nSELECT a FROM t;\n";

#[test]
fn check_runs_with_the_registered_dialect() {
    let output = check(SQL, "acme");

    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout, "checked 1 file(s): no problems found\n");
}

#[test]
fn the_built_in_dialects_are_still_there_and_lack_the_new_statement() {
    let output = check(SQL, "ansi");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("q.sql:1:1"), "{stderr}");
}

#[test]
fn an_unknown_dialect_lists_the_registered_one_last() {
    let output = check(SQL, "oracle");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("expected one of: ansi, postgres, snowflake, sqlite, acme"),
        "{stderr}"
    );
}
