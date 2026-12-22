//! Runs the real `chronicle` binary from this crate on SQL files.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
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

/// The write end of a pipe nobody reads, as after `chronicle ... | head -1`.
fn closed_pipe() -> Stdio {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    writer.into()
}

#[test]
fn a_closed_standard_output_ends_the_run_without_a_panic() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("ok.sql");
    fs::write(&file, "SELECT a FROM t;\n").unwrap();

    for mode in ["--compile", "--check", "--project"] {
        let output = Command::new(binary())
            .args([mode, file.to_str().unwrap()])
            .stdout(closed_pipe())
            .output()
            .unwrap();

        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(!stderr.contains("panicked"), "{mode}: {stderr}");
        // `--project` may fail on the unknown table, but not with a panic's 101.
        let expected = if mode == "--project" { 1 } else { 0 };
        assert_eq!(output.status.code(), Some(expected), "{mode}: {stderr}");
    }
}

#[test]
fn a_closed_standard_error_ends_the_run_and_still_says_there_are_problems() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("bad.sql");
    fs::write(&file, "SELECT (1 +;\n").unwrap();

    for mode in ["--compile", "--check", "--project"] {
        let status = Command::new(binary())
            .args([mode, file.to_str().unwrap()])
            .stdout(Stdio::null())
            .stderr(closed_pipe())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(1), "{mode}");
    }
}

#[test]
fn a_directory_scan_finds_sql_files_whatever_the_case_of_their_extension() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join("lower.sql"), "SELECT a FROM t;\n").unwrap();
    fs::write(temp.path().join("UPPER.SQL"), "SELECT (1 +;\n").unwrap();

    let output = run(&["--check", temp.path().to_str().unwrap()]);

    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("UPPER.SQL:1:12"), "{stderr}");
    assert!(stderr.contains("checked 2 file(s): 2 error(s)"), "{stderr}");
    assert_eq!(output.status.code(), Some(1));
}

/// A directory under `root` that no user can list, root included: its path is longer than the
/// system accepts. Permissions would not stop root, and would have to be restored.
///
/// The tree is made under a short name, then its top is renamed to a long one.
#[cfg(unix)]
fn directory_too_deep_to_list(root: &Path) -> PathBuf {
    let long = "d".repeat(200);
    let short_top = root.join("d");
    let mut deepest = short_top.clone();
    while fs::create_dir(&deepest).is_ok() {
        deepest.push(&long);
    }
    deepest.pop();
    // Shorter names fill what is left, so that the deepest path fits under the short name only.
    while fs::create_dir(deepest.join("e".repeat(50))).is_ok() {
        deepest.push("e".repeat(50));
    }
    fs::rename(&short_top, root.join(&long)).unwrap();
    let moved = root
        .join(&long)
        .join(deepest.strip_prefix(&short_top).unwrap());
    assert!(fs::read_dir(&moved).is_err(), "{moved:?} can be listed");
    moved
}

#[cfg(unix)]
#[test]
fn an_unreadable_directory_is_reported_and_the_other_files_are_checked() {
    let temp = tempfile::tempdir().unwrap();
    directory_too_deep_to_list(temp.path());
    fs::write(temp.path().join("bad.sql"), "SELECT (1 +;\n").unwrap();

    let output = run(&["--check", temp.path().to_str().unwrap()]);

    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(": could not read directory: "), "{stderr}");
    assert!(stderr.contains("bad.sql:1:12"), "{stderr}");
    assert!(
        stderr.contains("checked 1 file(s): 2 error(s), 1 unreadable"),
        "{stderr}"
    );
    assert_eq!(output.status.code(), Some(1));

    let output = run(&["--compile", temp.path().to_str().unwrap()]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains(": could not read directory: "), "{stderr}");
    assert!(stdout.contains("bad.sql"), "{stdout}");
    assert_eq!(output.status.code(), Some(1));
}
