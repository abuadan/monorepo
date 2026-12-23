//! What the real binary's exit code says: 0 clean, 1 SQL problems, 2 anything that kept the
//! command from doing its whole job (usage, an unknown dialect, a path it could not read).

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

/// Runs the binary, checks its exit code and gives its standard error.
#[track_caller]
fn exits(code: i32, args: &[&str]) -> String {
    let output = run(args);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(code), "{args:?}: {stderr}");
    stderr
}

const COMMANDS: [&str; 3] = ["check", "parse", "project"];

#[test]
fn clean_sql_exits_0() {
    for command in COMMANDS {
        exits(0, &[command, "--sql", "CREATE TABLE t (a int)"]);
    }
}

#[test]
fn a_problem_in_the_sql_exits_1() {
    for command in COMMANDS {
        let stderr = exits(1, &[command, "--sql", "SELECT (1 +"]);
        assert!(stderr.contains("<sql>:1:12"), "{command}: {stderr}");
    }
    exits(1, &["project", "--sql", "SELECT * FROM nope"]);
}

#[test]
fn a_usage_error_exits_2_and_says_what_is_missing() {
    for command in COMMANDS {
        let stderr = exits(2, &[command]);
        assert!(stderr.contains("PATH"), "{command}: {stderr}");
        assert!(stderr.contains("--sql <TEXT>"), "{command}: {stderr}");

        let stderr = exits(2, &[command, "a.sql", "--sql", "SELECT 1"]);
        assert!(
            stderr.contains("cannot be used with"),
            "{command}: {stderr}"
        );
    }
    exits(2, &["parse", "--sql", "SELECT 1", "--short"]);
}

/// M21 gives the command with no subcommand its meaning (`chronicle --env dev`).
#[test]
fn no_subcommand_is_a_usage_error() {
    for args in [&[][..], &["--dialect", "ansi"], &["SELECT 1"]] {
        exits(2, args);
    }
    assert!(exits(2, &[]).contains("Usage: chronicle <COMMAND>"));
}

#[test]
fn an_unknown_dialect_exits_2() {
    for command in COMMANDS {
        let stderr = exits(2, &[command, "--sql", "SELECT 1", "--dialect", "oracle"]);
        assert!(stderr.contains("unknown dialect `oracle`"), "{stderr}");
    }
}

#[test]
fn a_path_that_cannot_be_read_exits_2() {
    let temp = tempfile::tempdir().unwrap();
    let latin1 = temp.path().join("latin1.sql");
    fs::write(&latin1, b"SELECT '\xe9'").unwrap();
    let empty = temp.path().join("empty");
    fs::create_dir(&empty).unwrap();

    for command in COMMANDS {
        for path in [&latin1, &empty, &temp.path().join("gone.sql")] {
            let stderr = exits(2, &[command, path.to_str().unwrap()]);
            assert!(stderr.contains(path.to_str().unwrap()), "{stderr}");
        }
    }
}

/// The check is incomplete, which matters more than what it found.
#[test]
fn sql_problems_beside_an_unreadable_file_exit_2() {
    // The unreadable file comes first in one directory and last in the other.
    for unreadable in ["a.sql", "z.sql"] {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join(unreadable), b"SELECT '\xe9'").unwrap();
        fs::write(temp.path().join("bad.sql"), "SELECT (1 +;\n").unwrap();

        for command in ["check", "parse"] {
            let stderr = exits(2, &[command, temp.path().to_str().unwrap()]);
            assert!(stderr.contains("bad.sql:1:12"), "{stderr}");
            assert!(stderr.contains(unreadable), "{stderr}");
        }
    }
}

#[test]
fn check_takes_several_paths_and_goes_on_after_a_missing_one() {
    let temp = tempfile::tempdir().unwrap();
    let path = |name: &str| temp.path().join(name).display().to_string();
    fs::write(path("good.sql"), "SELECT a FROM t;\n").unwrap();
    fs::write(path("bad.sql"), "SELECT (1 +;\n").unwrap();

    let stderr = exits(1, &["check", &path("good.sql"), &path("bad.sql")]);
    assert!(
        stderr.ends_with("checked 2 file(s): 2 error(s), 0 unreadable\n"),
        "{stderr}"
    );

    let stderr = exits(2, &["check", &path("gone.sql"), &path("bad.sql")]);
    assert!(
        stderr.contains("gone.sql: path is not a file or directory"),
        "{stderr}"
    );
    assert!(
        stderr.ends_with("checked 1 file(s): 2 error(s), 1 unreadable\n"),
        "{stderr}"
    );
}

#[test]
fn a_path_is_a_path_and_sql_is_sql_whatever_they_look_like() {
    // Whitespace does not make a path SQL.
    let stderr = exits(2, &["project", "my models/orders.sql"]);
    assert_eq!(
        stderr,
        "my models/orders.sql: path is not a file or directory\n"
    );
    // SQL needs no whitespace, and may start with a comment.
    let stderr = exits(1, &["project", "--sql", "SELECT"]);
    assert!(stderr.contains("<sql>:1:7"), "{stderr}");
    for command in COMMANDS {
        exits(0, &[command, "--sql", "-- one\nCREATE TABLE t (a int)"]);
    }
}
