//! The Chronicle command line.
//!
//! Library crates never print (conventions.md R12); this crate does, through [`run`]. Failures
//! are [`CliError`] values until the last moment, when [`run`] prints one and exits non-zero.
//!
//! Dialect names are looked up in `chronicle_dialects::Registry`. An unknown name is
//! `CliError::UnknownDialect` (exit 1, not clap's exit 2), with a `help:` line pointing at
//! `sqlite.rs` as the example for writing a dialect.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod error;

pub use error::CliError;

use chronicle::{
    Dialect, FileId, SyntaxElement, SyntaxNode, diagnostics, parse, render_parse_errors,
    render_short,
};
use chronicle_ast::lower;
use chronicle_binder::bind;
use chronicle_catalog::{Completeness, InMemoryCatalog, schema_changes};
use chronicle_dialects::{DuplicateDialect, Registry};
use clap::Parser;
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Debug, Parser)]
#[command(
    name = "chronicle",
    about = "Parse SQL and print its concrete syntax tree"
)]
struct Args {
    /// Parse a SQL file or recursively scan a directory for .sql files.
    #[arg(long, value_name = "PATH", conflicts_with = "query")]
    compile: Option<PathBuf>,

    /// Check a SQL file, or every .sql file under a directory, and report all diagnostics with
    /// suggested fixes instead of printing the syntax tree. Exits with failure if any is found.
    #[arg(long, value_name = "PATH", conflicts_with_all = ["compile", "query"])]
    check: Option<PathBuf>,

    /// With --check, print one `file:line:column: severity[code]: message` line per diagnostic.
    #[arg(long, requires = "check")]
    short: bool,

    /// Parse this SQL text directly.
    #[arg(long, value_name = "SQL", conflicts_with = "compile")]
    query: Option<String>,

    /// Check a project for unknown tables: a SQL file, or SQL text (a value with whitespace that
    /// is not an existing path). Reports parse errors and name errors together.
    #[arg(long, value_name = "PATH|SQL", conflicts_with_all = ["check", "compile", "query"])]
    project: Option<String>,

    /// The SQL dialect: a built-in name such as `ansi`, `snowflake` or `sqlite`.
    #[arg(long, value_name = "NAME", default_value = "ansi")]
    dialect: String,
}

/// Parses the process arguments, runs the chosen command and returns the exit code.
///
/// `registry` holds the dialects `--dialect` can name: `Registry::builtin()` for `chronicle`
/// itself, or what [`Registry::with`] returns for a binary that adds its own (decisions.md D74):
///
/// ```text
/// fn main() -> std::process::ExitCode {
///     chronicle_cli::run(Registry::builtin().with(acme::dialect()))
/// }
/// ```
///
/// Add a second dialect with `and_then`:
/// `Registry::builtin().with(a).and_then(|registry| registry.with(b))`. A refused registration is
/// reported like any other [`CliError`], and nothing else runs.
pub fn run(registry: impl Into<Result<Registry, DuplicateDialect>>) -> ExitCode {
    execute(&Args::parse(), registry.into())
}

fn execute(args: &Args, registry: Result<Registry, DuplicateDialect>) -> ExitCode {
    match command(args, registry) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            report(&error);
            ExitCode::FAILURE
        }
    }
}

/// Prints an error: its `Display` text, then the operating system's reason if there is one.
fn report(error: &CliError) {
    match error.reason() {
        Some(reason) => eprintln!("{error}: {reason}"),
        None => eprintln!("{error}"),
    }
    if let Some(help) = error.help() {
        eprintln!("help: {help}");
    }
}

/// Runs the command over the registry, or fails with the reason there is none.
fn command(args: &Args, registry: Result<Registry, DuplicateDialect>) -> Result<bool, CliError> {
    dispatch(args, &registry?)
}

/// Runs the command; `Ok(true)` means no problems were found.
fn dispatch(args: &Args, registry: &Registry) -> Result<bool, CliError> {
    let dialect = registry.get(&args.dialect)?;
    if let Some(project) = &args.project {
        return check_project(project, &dialect);
    }
    if let Some(path) = &args.check {
        return check(path, &dialect, args.short);
    }
    match (&args.compile, &args.query) {
        (Some(path), None) => {
            let mut clean = true;
            for file in collect_sql_files(path)? {
                clean &= match read_source(&file) {
                    Ok(source) => compile_source(&file.display().to_string(), &source, &dialect),
                    Err(error) => {
                        report(&error);
                        false
                    }
                };
            }
            Ok(clean)
        }
        (None, Some(query)) => Ok(compile_source("<query>", query, &dialect)),
        _ => Err(CliError::NoInput),
    }
}

/// `chronicle --check`: every diagnostic in every file, and a one-line summary.
fn check(path: &Path, dialect: &Dialect, short: bool) -> Result<bool, CliError> {
    let files = collect_sql_files(path)?;
    let (mut errors, mut unreadable) = (0_usize, 0_usize);
    for file in &files {
        let name = file.display().to_string();
        let source = match read_source(file) {
            Ok(source) => source,
            Err(error) => {
                report(&error);
                unreadable += 1;
                continue;
            }
        };
        if let Err(found) = parse(&source, dialect).into_result() {
            errors += found.iter().count();
            if short {
                eprint!("{}", render_short(&found, &name, &source));
            } else {
                eprint!("{}", render_parse_errors(&found, &name, &source));
            }
        }
    }
    if errors == 0 && unreadable == 0 {
        println!("checked {} file(s): no problems found", files.len());
        Ok(true)
    } else {
        eprintln!(
            "checked {} file(s): {errors} error(s), {unreadable} unreadable",
            files.len()
        );
        Ok(false)
    }
}

/// `chronicle --project`: parse, then bind every table name against the tables the SQL creates.
///
/// One file or one piece of text.
///
/// SCAFFOLD(M21-01): remove when M21-01 makes a project span the files under its folder rules.
fn check_project(project: &str, dialect: &Dialect) -> Result<bool, CliError> {
    let path = Path::new(project);
    let (name, source) = if path.is_dir() {
        // SCAFFOLD(M21-01): remove when M21-01 makes a project span files
        return Err(CliError::ProjectDirectory {
            path: path.to_owned(),
        });
    } else if path.is_file() {
        (project.to_owned(), read_source(path)?)
    } else if project.contains(char::is_whitespace) {
        ("<project>".to_owned(), project.to_owned())
    } else {
        return Err(CliError::PathNotFound {
            path: path.to_owned(),
        });
    };

    let parsed = parse(&source, dialect);
    let mut problems = diagnostics(parsed.errors(), &source);
    let statements = lower(&parsed, dialect.name_rules(), FileId(0));
    let mut catalog = InMemoryCatalog::new(Completeness::Complete);
    for change in schema_changes(&statements, dialect.name_rules()) {
        catalog.apply(&change);
    }
    let model = bind(
        &statements,
        &catalog,
        dialect.name_rules(),
        dialect.words(),
        dialect.label(),
    );
    problems.extend(
        model
            .errors()
            .iter()
            .map(chronicle_binder::BindError::to_diagnostic),
    );
    let errors = problems.len();
    // Not checked is not wrong: the notes never change the exit code.
    problems.extend(
        model
            .not_checked()
            .iter()
            .map(chronicle_binder::not_checked_diagnostic),
    );
    let not_checked = model.not_checked().len();

    if !problems.is_empty() {
        eprint!(
            "{}",
            chronicle_diagnostics::render(&problems, &name, &source)
        );
    }
    let summary = project_summary(errors, not_checked);
    if errors == 0 {
        println!("{summary}");
        Ok(true)
    } else {
        eprintln!("{summary}");
        Ok(false)
    }
}

/// The one-line result of `--project`: always every count.
fn project_summary(errors: usize, not_checked: usize) -> String {
    format!("checked 1 file(s): {errors} error(s), {not_checked} part(s) not checked")
}

fn read_source(path: &Path) -> Result<String, CliError> {
    fs::read_to_string(path).map_err(|error| CliError::read_file(path.to_owned(), &error))
}

fn compile_source(source_name: &str, source: &str, dialect: &Dialect) -> bool {
    println!("==> {source_name}");
    match parse(source, dialect).into_result() {
        Ok(parsed) => {
            print_tree(&parsed.syntax(), 0);
            true
        }
        Err(errors) => {
            eprint!("{}", render_parse_errors(&errors, source_name, source));
            false
        }
    }
}

fn print_tree(node: &SyntaxNode, depth: usize) {
    let indent = "  ".repeat(depth);
    println!("{indent}{:?}", node.kind());
    for child in node.children_with_tokens() {
        match child {
            SyntaxElement::Node(child_node) => print_tree(&child_node, depth + 1),
            SyntaxElement::Token(token) => println!(
                "{}{:?} {:?} {:?}",
                "  ".repeat(depth + 1),
                token.kind(),
                token.text(),
                token.text_range()
            ),
        }
    }
}

/// The `.sql` files at `path` (the file itself, or every one under a directory), sorted.
fn collect_sql_files(path: &Path) -> Result<Vec<PathBuf>, CliError> {
    let files = if path.is_file() {
        vec![path.to_owned()]
    } else if path.is_dir() {
        let mut files = list_sql_files(path)?;
        files.sort();
        files
    } else {
        return Err(CliError::PathNotFound {
            path: path.to_owned(),
        });
    };
    if files.is_empty() {
        return Err(CliError::NoSqlFiles {
            path: path.to_owned(),
        });
    }
    Ok(files)
}

fn list_sql_files(root: &Path) -> Result<Vec<PathBuf>, CliError> {
    let read_error = |directory: &Path, error: &std::io::Error| {
        CliError::read_directory(directory.to_owned(), error)
    };
    let mut pending = vec![root.to_owned()];
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).map_err(|e| read_error(&directory, &e))? {
            let entry = entry.map_err(|e| read_error(&directory, &e))?;
            let entry_path = entry.path();
            if entry
                .file_type()
                .map_err(|e| read_error(&directory, &e))?
                .is_dir()
            {
                pending.push(entry_path);
            } else if entry_path.extension().is_some_and(|ext| ext == "sql") {
                files.push(entry_path);
            }
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::{Args, CliError, collect_sql_files, command, dispatch};
    use chronicle_dialects::Registry;
    use clap::Parser;
    use std::{fs, path::Path};

    #[test]
    fn accepts_query_and_dialect_options() {
        let args =
            Args::try_parse_from(["chronicle", "--query", "SELECT x", "--dialect", "snowflake"])
                .unwrap();
        assert_eq!(args.query.as_deref(), Some("SELECT x"));
        assert_eq!(args.dialect, "snowflake");
    }

    #[test]
    fn finds_sql_files_recursively_and_ignores_other_files() {
        let temp = tempfile::tempdir().unwrap();
        let nested = temp.path().join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(temp.path().join("a.sql"), "SELECT 1").unwrap();
        fs::write(nested.join("b.sql"), "SELECT 2").unwrap();
        fs::write(nested.join("notes.txt"), "not SQL").unwrap();

        let files = collect_sql_files(Path::new(temp.path())).unwrap();
        assert_eq!(files.len(), 2);
        assert!(files[0].ends_with("a.sql"));
        assert!(files[1].ends_with("b.sql"));
    }

    #[test]
    fn a_directory_without_sql_files_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("notes.txt"), "not SQL").unwrap();

        assert_eq!(
            collect_sql_files(temp.path()),
            Err(CliError::NoSqlFiles {
                path: temp.path().to_owned()
            })
        );
    }

    /// `SELECT t op t op ... t` with `terms` terms.
    fn chain(term: &str, operator: &str, terms: usize) -> String {
        let mut source = format!("SELECT {term}");
        for _ in 1..terms {
            source.push_str(&format!(" {operator} {term}"));
        }
        source
    }

    /// `SELECT 1 UNION SELECT 1 INTERSECT SELECT 1 UNION ...` with `terms` queries.
    fn alternating_set_operations(terms: usize) -> String {
        let mut source = String::from("SELECT 1");
        for index in 1..terms {
            source.push_str(if index % 2 == 1 {
                " UNION SELECT 1"
            } else {
                " INTERSECT SELECT 1"
            });
        }
        source
    }

    /// M20-15: no input aborts the process. Every mode runs on the test thread, with the default
    /// test-thread stack, over 200,000-term chains, set operations included; the parenthesised `=`
    /// comparisons nested on the left are real nesting and end in the nesting error, so those
    /// modes report failure.
    #[test]
    fn every_mode_runs_a_two_hundred_thousand_term_chain_without_aborting() {
        const LONG: usize = 200_000;
        let nested = format!("SELECT {}x = 1{}", "(".repeat(LONG), ") = 1".repeat(LONG));
        let inputs = [
            (chain("1", "+", LONG), true),
            (chain("x", "AND", LONG), true),
            (chain("'a'", "||", LONG), true),
            (chain("(x = 1)", "AND", LONG), true),
            (chain("1", "UNION SELECT", LONG), true),
            (alternating_set_operations(LONG), true),
            (nested, false),
        ];
        let registry = Registry::builtin();
        let temp = tempfile::tempdir().unwrap();
        for (index, (source, clean)) in inputs.into_iter().enumerate() {
            let file = temp.path().join(format!("chain{index}.sql"));
            fs::write(&file, &source).unwrap();
            let file = file.display().to_string();
            for mode in ["--compile", "--check", "--project"] {
                let args = Args::try_parse_from(["chronicle", mode, &file]).unwrap();
                assert_eq!(
                    dispatch(&args, &registry),
                    Ok(clean),
                    "{mode} on input {index}"
                );
            }
        }
    }

    /// M20-04: a binary whose dialect clashes with a registered name fails, naming the clash,
    /// whatever it was asked to do.
    #[test]
    fn a_refused_registration_is_the_commands_error() {
        let args = Args::try_parse_from(["chronicle", "--query", "SELECT 1"]).unwrap();
        let refused = Registry::builtin().with(chronicle_dialects::ansi::dialect());
        let error = command(&args, refused).unwrap_err();
        assert_eq!(
            error,
            CliError::DuplicateDialect {
                name: "ansi".to_owned()
            }
        );
        assert_eq!(
            error.to_string(),
            "a dialect named `ansi` is already registered"
        );
    }

    #[test]
    fn a_missing_path_is_an_error() {
        let path = Path::new("/nonexistent/chronicle/path");
        assert_eq!(
            collect_sql_files(path),
            Err(CliError::PathNotFound {
                path: path.to_owned()
            })
        );
    }
}
