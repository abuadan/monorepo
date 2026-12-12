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

    let output = run(&["--check", file.to_str().unwrap(), "--dialect", "standard"]);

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
fn without_compile_or_query_the_binary_says_what_to_choose() {
    let output = run(&["--dialect", "standard"]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "choose either --compile <PATH> or --query <SQL>; see --help\n"
    );
}
