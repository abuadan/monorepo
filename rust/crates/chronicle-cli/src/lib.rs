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
};
use chronicle_ast::lower;
use chronicle_binder::bind;
use chronicle_catalog::{Completeness, InMemoryCatalog, schema_changes};
use chronicle_diagnostics::{render_mapped, render_mapped_short};
use chronicle_dialects::{DuplicateDialect, Registry};
use chronicle_source::{DiskSources, SourceMap, SourceSet};
use clap::Parser;
use std::{
    io,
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
        let files = collect_sql_files(path)?;
        return Ok(check(&DiskSources::new(path), &files, &dialect, args.short));
    }
    match (&args.compile, &args.query) {
        (Some(path), None) => {
            let sources = DiskSources::new(path);
            let mut clean = true;
            for file in collect_sql_files(path)? {
                clean &= match sources.read(&file) {
                    Ok(source) => compile_source(&file.display().to_string(), &source, &dialect),
                    Err(error) => {
                        report(&error.into());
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

/// `chronicle --check`: every diagnostic in every one of `files`, and a one-line summary. True
/// means no problems were found.
fn check(sources: &dyn SourceSet, files: &[PathBuf], dialect: &Dialect, short: bool) -> bool {
    let (mut errors, mut unreadable) = (0_usize, 0_usize);
    for file in files {
        match check_file(sources, file, dialect, short) {
            Ok(checked) => {
                errors += checked.errors;
                eprint!("{}", checked.report);
            }
            Err(error) => {
                report(&error);
                unreadable += 1;
            }
        }
    }
    if errors == 0 && unreadable == 0 {
        println!("checked {} file(s): no problems found", files.len());
        true
    } else {
        eprintln!(
            "checked {} file(s): {errors} error(s), {unreadable} unreadable",
            files.len()
        );
        false
    }
}

/// What checking one source found.
struct Checked {
    errors: usize,
    /// Every diagnostic, rendered; empty when there is none.
    report: String,
}

/// Reads one file of `sources` and checks it.
fn check_file(
    sources: &dyn SourceSet,
    path: &Path,
    dialect: &Dialect,
    short: bool,
) -> Result<Checked, CliError> {
    let mut map = SourceMap::new();
    let file = register(&mut map, path, sources.read(path)?)?;
    Ok(check_source(&map, file, dialect, short))
}

/// Checks one source in `map`. An error in text produced from other files is reported in the file
/// it came from.
fn check_source(map: &SourceMap, file: FileId, dialect: &Dialect, short: bool) -> Checked {
    let source = text_of(map, file);
    let found = diagnostics(parse(source, dialect).errors(), source);
    let render = if short {
        render_mapped_short
    } else {
        render_mapped
    };
    Checked {
        errors: found.len(),
        report: render(&found, map, file),
    }
}

/// Adds the text read from `path` to `map`. Text too large to index counts as unreadable.
fn register(map: &mut SourceMap, path: &Path, text: String) -> Result<FileId, CliError> {
    map.add(&path.display().to_string(), text)
        .map_err(|error| CliError::ReadFile {
            path: path.to_owned(),
            kind: io::ErrorKind::FileTooLarge,
            reason: error.to_string(),
        })
}

/// The text of `file`, which the caller got from this `map`.
#[allow(clippy::expect_used)] // conventions.md R4: a file id comes from the map that is read.
fn text_of(map: &SourceMap, file: FileId) -> &str {
    map.file(file)
        .expect("the id was given out by this map")
        .text()
}

/// `chronicle --project`: parse, then bind every table name against the tables the SQL creates.
///
/// One file or one piece of text.
///
/// SCAFFOLD(M21-01): remove when M21-01 makes a project span the files under its folder rules.
fn check_project(project: &str, dialect: &Dialect) -> Result<bool, CliError> {
    let path = Path::new(project);
    let mut map = SourceMap::new();
    let file = if path.is_dir() {
        // SCAFFOLD(M21-01): remove when M21-01 makes a project span files
        return Err(CliError::ProjectDirectory {
            path: path.to_owned(),
        });
    } else if path.is_file() {
        register(&mut map, path, DiskSources::new(path).read(path)?)?
    } else if project.contains(char::is_whitespace) {
        register(&mut map, Path::new("<project>"), project.to_owned())?
    } else {
        return Err(CliError::PathNotFound {
            path: path.to_owned(),
        });
    };

    let source = text_of(&map, file);
    let parsed = parse(source, dialect);
    let mut problems = diagnostics(parsed.errors(), source);
    let statements = lower(&parsed, dialect.name_rules(), file);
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
        eprint!("{}", render_mapped(&problems, &map, file));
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

/// The SQL files on disk at `path`: the file itself, or every `.sql` file under a directory.
fn collect_sql_files(path: &Path) -> Result<Vec<PathBuf>, CliError> {
    sql_files(&DiskSources::new(path), path)
}

/// The SQL files of `sources`, sorted: every `.sql` file, and `named` whatever its extension.
fn sql_files(sources: &dyn SourceSet, named: &Path) -> Result<Vec<PathBuf>, CliError> {
    let mut files = sources.list()?;
    files.retain(|file| file == named || file.extension().is_some_and(|ext| ext == "sql"));
    if files.is_empty() {
        return Err(CliError::NoSqlFiles {
            path: named.to_owned(),
        });
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::{
        Args, CliError, check, check_file, check_source, collect_sql_files, command, dispatch,
        sql_files,
    };
    use chronicle_dialects::{Registry, ansi};
    use chronicle_source::{
        DiskSources, InMemorySources, Piece, SourceMap, SourceSet, SourceSetError, Span,
    };
    use clap::Parser;
    use std::{
        fs,
        path::{Path, PathBuf},
    };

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

    /// M20-05: what `--check` does, with no file system.
    #[test]
    fn the_same_check_runs_over_sources_in_memory() {
        let sources: InMemorySources = [
            ("models/good.sql", "SELECT a FROM t;\n"),
            ("models/bad.sql", "SELECT a FROM t;\nSELECT (1 +;\n"),
            ("models/notes.txt", "not SQL"),
        ]
        .into_iter()
        .collect();
        let dialect = ansi::dialect();

        let files = sql_files(&sources, Path::new("models")).unwrap();
        assert_eq!(
            files,
            ["models/bad.sql", "models/good.sql"].map(PathBuf::from)
        );

        let bad = check_file(&sources, &files[0], &dialect, true).unwrap();
        assert_eq!(bad.errors, 2);
        assert!(
            bad.report.starts_with("models/bad.sql:2:12: error["),
            "{}",
            bad.report
        );
        let bad = check_file(&sources, &files[0], &dialect, false).unwrap();
        assert!(
            bad.report.contains("--> models/bad.sql:2:12\n"),
            "{}",
            bad.report
        );
        assert!(bad.report.contains("2 | SELECT (1 +;\n"), "{}", bad.report);

        let good = check_file(&sources, &files[1], &dialect, false).unwrap();
        assert_eq!((good.errors, good.report.as_str()), (0, ""));

        assert!(!check(&sources, &files, &dialect, false));
        assert!(check(&sources, &files[1..], &dialect, false));
        // A source that cannot be read makes the run fail.
        assert!(!check(
            &sources,
            &[PathBuf::from("gone.sql")],
            &dialect,
            false
        ));
    }

    #[test]
    fn sources_in_memory_without_sql_are_an_error() {
        let sources: InMemorySources = [("notes.txt", "not SQL")].into_iter().collect();
        assert_eq!(
            sql_files(&sources, Path::new("models")),
            Err(CliError::NoSqlFiles {
                path: PathBuf::from("models")
            })
        );
    }

    /// M20-05: an error in text produced from two files is reported in the file it came from.
    #[test]
    fn a_syntax_error_in_a_joined_source_points_into_its_own_file() {
        let mut map = SourceMap::new();
        let mut pieces = Vec::new();
        for (name, text) in [
            ("a.sql", "SELECT a\nFROM t;\n"),
            ("b.sql", "SELECT b FROM u;\nSELECT (1 +;\n"),
        ] {
            let file = map.add(name, text).unwrap();
            let range = chronicle::TextRange::up_to(chronicle::TextSize::of(text));
            pieces.push(Piece::Original(Span { file, range }));
        }
        let joined = map.produce("joined", pieces).unwrap();

        let short = check_source(&map, joined, &ansi::dialect(), true);
        assert_eq!(short.errors, 2);
        for line in short.report.lines() {
            assert!(line.starts_with("b.sql:2:12: error["), "{line}");
        }
        let full = check_source(&map, joined, &ansi::dialect(), false);
        assert!(full.report.contains("--> b.sql:2:12\n"), "{}", full.report);
        assert!(
            full.report.contains("2 | SELECT (1 +;\n"),
            "{}",
            full.report
        );
        assert!(!full.report.contains("joined"), "{}", full.report);
    }

    /// M20-05: a disk set reads what is written as its root or below it, and nothing else.
    #[test]
    fn a_disk_set_refuses_a_path_outside_its_root() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("shop");
        fs::create_dir_all(root.join("models")).unwrap();
        fs::create_dir(temp.path().join("shop2")).unwrap();
        for file in [
            "shop/chronicle.toml",
            "shop/models/a.sql",
            "shop2/b.sql",
            "c.sql",
        ] {
            fs::write(temp.path().join(file), file).unwrap();
        }

        let sources = DiskSources::new(&root);
        for inside in ["chronicle.toml", "models/a.sql"] {
            assert_eq!(
                sources.read(&root.join(inside)),
                Ok(format!("shop/{inside}"))
            );
        }
        let one_file = root.join("models/a.sql");
        assert_eq!(
            DiskSources::new(&one_file).read(&one_file),
            Ok("shop/models/a.sql".to_owned())
        );

        for outside in [
            temp.path().join("c.sql"),
            // The root's name is only the start of this one.
            temp.path().join("shop2/b.sql"),
            root.join("../c.sql"),
            root.join("models/../../c.sql"),
        ] {
            // Refused by the set, not by the file system.
            assert!(outside.is_file(), "{outside:?}");
            let error = sources.read(&outside).unwrap_err();
            assert!(
                matches!(
                    &error,
                    SourceSetError::Read { path, kind: std::io::ErrorKind::NotFound, .. }
                        if *path == outside
                ),
                "{error:?}"
            );
        }
    }

    #[test]
    fn a_disk_file_that_is_not_utf8_is_unreadable_and_named() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("latin1.sql");
        fs::write(&file, b"SELECT '\xe9'").unwrap();
        let sources = DiskSources::new(temp.path());
        let error = check_file(&sources, &file, &ansi::dialect(), false).err();
        assert!(
            matches!(
                &error,
                Some(CliError::ReadFile { path, kind: std::io::ErrorKind::InvalidData, .. })
                    if *path == file
            ),
            "{error:?}"
        );
    }
}
