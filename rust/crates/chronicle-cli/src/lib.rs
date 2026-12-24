//! The Chronicle command line.
//!
//! Library crates never print (conventions.md R12); this crate does, through [`run`]. Failures
//! are [`CliError`] values until the last moment, when [`run`] prints them.
//!
//! The exit code is 0 when no problem was found, 1 when the SQL has problems, and 2 when the
//! command could not do its whole job: a usage error, an unknown dialect, a path that could not be
//! read. A run that meets both exits 2, because its check is incomplete. A construct the dialect
//! does not read yet is a warning (D93): it is counted apart and changes no exit code.
//!
//! Dialect names are looked up in `chronicle_dialects::Registry`. An unknown name is
//! `CliError::UnknownDialect`, with a `help:` line saying how to add a dialect.

mod args;
mod console;
mod error;

pub use error::CliError;

use args::{CheckArgs, Command, CommandLine, Input};
use chronicle::{
    Dialect, FileId, Parse, SyntaxElement, SyntaxKind, SyntaxNode, WalkEvent, diagnostics, parse,
};
use chronicle_ast::{NotCheckedReason, Statement, lower};
use chronicle_binder::bind;
use chronicle_catalog::{Completeness, InMemoryCatalog, schema_changes};
use chronicle_diagnostics::{render, render_mapped, render_mapped_short};
use chronicle_dialects::Registry;
use chronicle_source::{DiskSources, SourceMap, SourceSet};
use clap::Parser;
use console::Console;
use std::{
    error::Error,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

/// What `--sql` text is called where a file would be named.
const SQL_TEXT: &str = "<sql>";

/// Parses the process arguments, runs the chosen command and returns the exit code.
///
/// `registry` holds the dialects `--dialect` can name: `Registry::builtin()` for `chronicle`
/// itself, or one a binary added its own dialects to (decisions.md D74):
///
/// ```text
/// fn main() -> Result<ExitCode, DuplicateDialect> {
///     let registry = Registry::builtin().with(acme::dialect())?;
///     Ok(chronicle_cli::run(registry))
/// }
/// ```
///
/// A refused registration is a mistake in that binary, whatever its arguments, so its `main`
/// reports it.
pub fn run(registry: Registry) -> ExitCode {
    let command = CommandLine::parse().command;
    let console = Console::new(io::stdout().lock(), io::stderr().lock());
    Run::new(console).execute(&command, &registry).into()
}

/// How a run ended, from best to worst: a run that did not do its whole job is `Failed`, whatever
/// else it found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Outcome {
    Clean,
    /// The SQL has problems.
    SqlProblems,
    /// An unknown dialect, a path that could not be read, or output that could not be written.
    /// Clap ends a usage error with the same exit code.
    Failed,
}

impl Outcome {
    fn of_errors(errors: usize) -> Self {
        if errors == 0 {
            Self::Clean
        } else {
            Self::SqlProblems
        }
    }
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        Self::from(match outcome {
            Outcome::Clean => 0,
            Outcome::SqlProblems => 1,
            Outcome::Failed => 2,
        })
    }
}

/// One run of a command: where it prints, and the worst it has met so far.
///
/// The methods fail only when the output cannot be written, which ends the run. The outcome is
/// noted before a problem is printed, so the exit code is right even if the reader has gone.
struct Run<'a> {
    console: Console<'a>,
    outcome: Outcome,
}

impl<'a> Run<'a> {
    fn new(console: Console<'a>) -> Self {
        Self {
            console,
            outcome: Outcome::Clean,
        }
    }

    fn execute(mut self, command: &Command, registry: &Registry) -> Outcome {
        let written = match registry.get(command.dialect()) {
            Ok(dialect) => self.dispatch(command, &dialect),
            Err(error) => self.fail(&error.into()),
        };
        self.finish(written)
    }

    /// Ends the run. A closed pipe is not a failure: whoever read the output has seen enough.
    fn finish(mut self, written: io::Result<()>) -> Outcome {
        match written.and_then(|()| self.console.flush()) {
            Ok(()) => self.outcome,
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => self.outcome,
            Err(error) => {
                let error = CliError::WriteOutput {
                    source: error.into(),
                };
                // Nothing is left to tell if standard error fails too.
                let _ = report(self.console.err_only(), &error);
                Outcome::Failed
            }
        }
    }

    fn note(&mut self, outcome: Outcome) {
        self.outcome = self.outcome.max(outcome);
    }

    /// Reports an error; the run goes on, and ends as failed.
    fn fail(&mut self, error: &CliError) -> io::Result<()> {
        self.note(Outcome::Failed);
        report(self.console.err()?, error)
    }

    fn dispatch(&mut self, command: &Command, dialect: &Dialect) -> io::Result<()> {
        match command {
            Command::Check(args) => self.check(args, dialect),
            Command::Parse(args) => match &args.input {
                Input::Path(path) => self.parse(&DiskSources::new(path), path, dialect),
                Input::Sql(sql) => self.parse_source(SQL_TEXT, sql, dialect),
            },
            Command::Project(args) => self.project(&args.input, dialect),
        }
    }

    /// `chronicle check`: every diagnostic in what it was given, and a one-line summary.
    fn check(&mut self, args: &CheckArgs, dialect: &Dialect) -> io::Result<()> {
        let detail = if args.short {
            Detail::Short
        } else {
            Detail::Full
        };
        let mut tally = Tally::default();
        if let Some(sql) = &args.input.sql {
            let checked = check_text(Path::new(SQL_TEXT), sql.clone(), dialect, detail);
            self.count(checked, &mut tally)?;
        }
        for path in &args.input.paths {
            self.check_set(&DiskSources::new(path), path, dialect, detail, &mut tally)?;
        }
        self.summarise(&tally)
    }

    /// Checks every SQL file of `sources`, and adds what it met to `tally`.
    fn check_set(
        &mut self,
        sources: &dyn SourceSet,
        named: &Path,
        dialect: &Dialect,
        detail: Detail,
        tally: &mut Tally,
    ) -> io::Result<()> {
        let SqlFiles { files, problems } = sql_files(sources, named);
        tally.unreadable += problems.len();
        for problem in &problems {
            self.fail(problem)?;
        }
        for file in &files {
            self.count(check_file(sources, file, dialect, detail), tally)?;
        }
        Ok(())
    }

    /// Prints what checking one source gave, and adds it to `tally`.
    fn count(&mut self, checked: Result<Checked, CliError>, tally: &mut Tally) -> io::Result<()> {
        tally.files += 1;
        match checked {
            Ok(checked) => {
                tally.errors += checked.errors;
                tally.unsupported += checked.unsupported;
                self.note(Outcome::of_errors(checked.errors));
                self.print_report(&checked.report)
            }
            Err(error) => {
                tally.unreadable += 1;
                self.fail(&error)
            }
        }
    }

    /// Nothing when no file was found: the problems printed already say why.
    fn summarise(&mut self, tally: &Tally) -> io::Result<()> {
        match *tally {
            Tally { files: 0, .. } => Ok(()),
            Tally {
                files,
                errors: 0,
                unsupported: 0,
                unreadable: 0,
            } => writeln!(
                self.console.out(),
                "checked {files} file(s): no problems found"
            ),
            Tally {
                files,
                errors,
                unsupported,
                unreadable,
            } => writeln!(
                self.console.err()?,
                "checked {files} file(s): {errors} error(s), {}{unreadable} unreadable",
                unsupported_count(unsupported)
            ),
        }
    }

    /// Prints rendered diagnostics, if there are any.
    fn print_report(&mut self, report: &str) -> io::Result<()> {
        if report.is_empty() {
            return Ok(());
        }
        write!(self.console.err()?, "{report}")
    }

    /// `chronicle parse`: the syntax tree of every SQL file of `sources`.
    fn parse(
        &mut self,
        sources: &dyn SourceSet,
        named: &Path,
        dialect: &Dialect,
    ) -> io::Result<()> {
        let SqlFiles { files, problems } = sql_files(sources, named);
        for problem in &problems {
            self.fail(problem)?;
        }
        for file in &files {
            match sources.read(file) {
                Ok(source) => {
                    self.parse_source(&file.display().to_string(), &source, dialect)?;
                }
                Err(error) => self.fail(&error.into())?,
            }
        }
        Ok(())
    }

    fn parse_source(
        &mut self,
        source_name: &str,
        source: &str,
        dialect: &Dialect,
    ) -> io::Result<()> {
        writeln!(self.console.out(), "==> {source_name}")?;
        let parsed = parse(source, dialect);
        let found = Found::in_parse(&parsed);
        self.note(Outcome::of_errors(found.errors));
        if found.errors == 0 {
            print_tree(self.console.out(), &parsed.syntax())?;
        }
        self.print_report(&render(
            &diagnostics(parsed.errors(), source),
            source_name,
            source,
        ))
    }

    /// `chronicle project`: parse, then bind every table name against the tables the SQL creates.
    fn project(&mut self, input: &Input, dialect: &Dialect) -> io::Result<()> {
        let checked = match check_project(input, dialect) {
            Ok(checked) => checked,
            Err(error) => return self.fail(&error),
        };
        self.note(Outcome::of_errors(checked.errors));
        self.print_report(&checked.report)?;
        // Always every count.
        let out = if checked.errors == 0 {
            self.console.out()
        } else {
            self.console.err()?
        };
        writeln!(
            out,
            "checked 1 file(s): {} error(s), {}{} part(s) not checked",
            checked.errors,
            unsupported_count(checked.unsupported),
            checked.not_checked
        )
    }
}

/// What `chronicle check` met, over all its paths.
#[derive(Debug, Default)]
struct Tally {
    files: usize,
    errors: usize,
    /// Statements with a construct the dialect does not read yet.
    unsupported: usize,
    /// Files and directories that could not be read, and paths with no SQL file.
    unreadable: usize,
}

/// What a parse found, the constructs the dialect does not read yet apart: they are no mistakes
/// (D93), so only the errors decide the exit code.
#[derive(Debug, Clone, Copy)]
struct Found {
    errors: usize,
    unsupported: usize,
}

impl Found {
    fn in_parse(parsed: &Parse) -> Self {
        let errors = parsed.errors();
        let unsupported = errors.iter().filter(|error| error.is_not_supported_yet());
        let unsupported = unsupported.count();
        Self {
            errors: errors.len() - unsupported,
            unsupported,
        }
    }
}

/// The part of a summary that counts what is not supported yet; empty when there is none.
fn unsupported_count(count: usize) -> String {
    if count == 0 {
        return String::new();
    }
    format!("{count} not supported yet, ")
}

/// How much `chronicle check` prints for each diagnostic.
#[derive(Debug, Clone, Copy)]
enum Detail {
    /// With its source lines and fixes.
    Full,
    /// One line.
    Short,
}

/// Prints an error: its `Display` text, then the system's reason if there is one.
fn report(out: &mut dyn Write, error: &CliError) -> io::Result<()> {
    match error.source() {
        Some(cause) => writeln!(out, "{error}: {cause}")?,
        None => writeln!(out, "{error}")?,
    }
    match error.help() {
        Some(help) => writeln!(out, "help: {help}"),
        None => Ok(()),
    }
}

/// What checking one source found.
struct Checked {
    errors: usize,
    /// Statements with a construct the dialect does not read yet.
    unsupported: usize,
    /// Every diagnostic, rendered; empty when there is none.
    report: String,
}

/// Reads one file of `sources` and checks it.
fn check_file(
    sources: &dyn SourceSet,
    path: &Path,
    dialect: &Dialect,
    detail: Detail,
) -> Result<Checked, CliError> {
    check_text(path, sources.read(path)?, dialect, detail)
}

/// Checks `text`, which `path` names.
fn check_text(
    path: &Path,
    text: String,
    dialect: &Dialect,
    detail: Detail,
) -> Result<Checked, CliError> {
    let mut map = SourceMap::new();
    let file = register(&mut map, path, text)?;
    Ok(check_source(&map, file, dialect, detail))
}

/// Checks one source in `map`. An error in text produced from other files is reported in the file
/// it came from.
fn check_source(map: &SourceMap, file: FileId, dialect: &Dialect, detail: Detail) -> Checked {
    let source = text_of(map, file);
    let parsed = parse(source, dialect);
    let Found {
        errors,
        unsupported,
    } = Found::in_parse(&parsed);
    let found = diagnostics(parsed.errors(), source);
    let render = match detail {
        Detail::Full => render_mapped,
        Detail::Short => render_mapped_short,
    };
    Checked {
        errors,
        unsupported,
        report: render(&found, map, file),
    }
}

/// Adds the text read from `path` to `map`. Text too large to index counts as unreadable.
fn register(map: &mut SourceMap, path: &Path, text: String) -> Result<FileId, CliError> {
    map.add(&path.display().to_string(), text)
        .map_err(|error| CliError::ReadFile {
            path: path.to_owned(),
            source: io::Error::new(io::ErrorKind::FileTooLarge, error).into(),
        })
}

/// The text of `file`, which the caller got from this `map`.
#[allow(clippy::expect_used)] // conventions.md R4: a file id comes from the map that is read.
fn text_of(map: &SourceMap, file: FileId) -> &str {
    map.file(file)
        .expect("the id was given out by this map")
        .text()
}

/// What checking a project found.
struct CheckedProject {
    errors: usize,
    /// Statements with a construct the dialect does not read yet.
    unsupported: usize,
    not_checked: usize,
    /// Every diagnostic and every part not checked, rendered; empty when there is none.
    report: String,
}

/// Checks one file, or the text of `--sql`.
///
/// SCAFFOLD(M21-01): remove when M21-01 makes a project span the files under its folder rules.
fn check_project(input: &Input, dialect: &Dialect) -> Result<CheckedProject, CliError> {
    let mut map = SourceMap::new();
    let file = match input {
        Input::Sql(sql) => register(&mut map, Path::new(SQL_TEXT), sql.clone())?,
        // SCAFFOLD(M21-01): remove when M21-01 makes a project span files
        Input::Path(path) if path.is_dir() => {
            return Err(CliError::ProjectDirectory { path: path.clone() });
        }
        Input::Path(path) if path.is_file() => {
            register(&mut map, path, DiskSources::new(path).read(path)?)?
        }
        Input::Path(path) => return Err(CliError::PathNotFound { path: path.clone() }),
    };

    let source = text_of(&map, file);
    let parsed = parse(source, dialect);
    let mut problems = diagnostics(parsed.errors(), source);
    let statements = lower(&parsed, dialect.name_rules(), file);
    let completeness = if statements.iter().any(may_define_something_unread) {
        Completeness::Incomplete
    } else {
        Completeness::Complete
    };
    let mut catalog = InMemoryCatalog::new(completeness);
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
    let Found {
        errors,
        unsupported,
    } = Found::in_parse(&parsed);
    // Not checked is not wrong: the notes never change the exit code. A statement with a construct
    // that is not supported yet has its warning already, and is counted by that.
    let mut not_checked = model.not_checked().to_vec();
    not_checked.retain(|part| !matches!(part.reason, NotCheckedReason::NotSupportedYet { .. }));
    problems.extend(
        not_checked
            .iter()
            .map(chronicle_binder::not_checked_diagnostic),
    );
    Ok(CheckedProject {
        errors: errors + model.errors().len(),
        unsupported,
        not_checked: not_checked.len(),
        report: render_mapped(&problems, &map, file),
    })
}

/// Whether `statement` was not read to its end and may define what later statements name: anything
/// but a query or a change of rows. A table that is not found may then be its own.
///
/// SCAFFOLD(M22): remove when M22 records what such a statement defines (D93).
fn may_define_something_unread(statement: &Statement) -> bool {
    let Statement::NotChecked(part) = statement else {
        return false;
    };
    match &part.reason {
        NotCheckedReason::NotSupportedYet { statement, .. } => !matches!(
            statement,
            Some(
                SyntaxKind::Query
                    | SyntaxKind::InsertStatement
                    | SyntaxKind::UpdateStatement
                    | SyntaxKind::DeleteStatement
                    | SyntaxKind::MergeStatement
            )
        ),
        _ => false,
    }
}

/// Prints a tree, one node or token a line, in a loop: a tree may be too deep to recurse over.
fn print_tree(out: &mut dyn Write, root: &SyntaxNode) -> io::Result<()> {
    let mut depth = 0_usize;
    for event in root.preorder_with_tokens() {
        let element = match event {
            WalkEvent::Enter(element) => element,
            WalkEvent::Leave(_) => {
                depth = depth.saturating_sub(1);
                continue;
            }
        };
        let indent = "  ".repeat(depth);
        match element {
            SyntaxElement::Node(node) => writeln!(out, "{indent}{:?}", node.kind())?,
            SyntaxElement::Token(token) => writeln!(
                out,
                "{indent}{:?} {:?} {:?}",
                token.kind(),
                token.text(),
                token.text_range()
            )?,
        }
        depth += 1;
    }
    Ok(())
}

/// The SQL files of a source set.
struct SqlFiles {
    files: Vec<PathBuf>,
    /// Why there may be more, or why there is none.
    problems: Vec<CliError>,
}

/// The SQL files of `sources`, sorted: every `.sql` file, whatever its case, and `named` whatever
/// its extension.
fn sql_files(sources: &dyn SourceSet, named: &Path) -> SqlFiles {
    let listing = sources.list();
    let mut files = listing.paths;
    files.retain(|file| {
        file == named
            || file
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("sql"))
    });
    let mut problems: Vec<CliError> = listing.problems.into_iter().map(CliError::from).collect();
    if files.is_empty() && problems.is_empty() {
        problems.push(CliError::NoSqlFiles {
            path: named.to_owned(),
        });
    }
    SqlFiles { files, problems }
}

#[cfg(test)]
mod tests {
    use super::{
        CliError, Command, CommandLine, Console, Detail, Outcome, Run, Tally, check_file,
        check_source, sql_files,
    };
    use chronicle_dialects::{Registry, ansi};
    use chronicle_source::{
        DiskSources, InMemorySources, Piece, SourceMap, SourceSet, SourceSetError, Span,
    };
    use clap::Parser;
    use std::{
        error::Error,
        fs,
        io::{self, Write},
        path::{Path, PathBuf},
    };

    /// The command `chronicle` runs for `args`.
    fn command(args: &[&str]) -> Command {
        CommandLine::try_parse_from([&["chronicle"], args].concat())
            .unwrap()
            .command
    }

    /// What a run gave: how it ended, its standard output and its standard error.
    #[derive(Debug)]
    struct Ran {
        outcome: Outcome,
        out: String,
        err: String,
    }

    /// Runs `body` over a console in memory.
    fn ran(body: impl FnOnce(Run<'_>) -> Outcome) -> Ran {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = body(Run::new(Console::new(&mut out, &mut err)));
        Ran {
            outcome,
            out: String::from_utf8(out).unwrap(),
            err: String::from_utf8(err).unwrap(),
        }
    }

    /// A stream that refuses everything, for `kind`.
    struct Refuses(io::ErrorKind);

    impl Write for Refuses {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(self.0.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn output_that_cannot_be_written_is_an_error_unless_its_reader_has_gone() {
        let args = command(&["parse", "--sql", "SELECT 1"]);
        for (kind, outcome, message) in [
            (io::ErrorKind::BrokenPipe, Outcome::Clean, ""),
            (
                io::ErrorKind::StorageFull,
                Outcome::Failed,
                "could not write the output: ",
            ),
        ] {
            let mut err = Vec::new();
            let run = Run::new(Console::new(Refuses(kind), &mut err));
            assert_eq!(run.execute(&args, &Registry::builtin()), outcome);
            let err = String::from_utf8(err).unwrap();
            assert!(err.starts_with(message), "{err}");
            assert_eq!(err.is_empty(), message.is_empty(), "{err}");
        }
    }

    #[test]
    fn finds_sql_files_recursively_and_ignores_other_files() {
        let temp = tempfile::tempdir().unwrap();
        let nested = temp.path().join("nested");
        fs::create_dir(&nested).unwrap();
        fs::write(temp.path().join("a.sql"), "SELECT 1").unwrap();
        fs::write(nested.join("b.sql"), "SELECT 2").unwrap();
        fs::write(nested.join("notes.txt"), "not SQL").unwrap();

        let found = sql_files(&DiskSources::new(temp.path()), temp.path());
        assert_eq!(
            found.files,
            [temp.path().join("a.sql"), nested.join("b.sql")]
        );
        assert_eq!(found.problems, []);
    }

    #[test]
    fn a_directory_without_sql_files_is_an_error() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("notes.txt"), "not SQL").unwrap();

        let found = sql_files(&DiskSources::new(temp.path()), temp.path());
        assert_eq!(
            found.problems,
            [CliError::NoSqlFiles {
                path: temp.path().to_owned()
            }]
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
            (chain("1", "+", LONG), Outcome::Clean),
            (chain("x", "AND", LONG), Outcome::Clean),
            (chain("'a'", "||", LONG), Outcome::Clean),
            (chain("(x = 1)", "AND", LONG), Outcome::Clean),
            (chain("1", "UNION SELECT", LONG), Outcome::Clean),
            (alternating_set_operations(LONG), Outcome::Clean),
            (nested, Outcome::SqlProblems),
        ];
        let registry = Registry::builtin();
        let temp = tempfile::tempdir().unwrap();
        for (index, (source, outcome)) in inputs.into_iter().enumerate() {
            let file = temp.path().join(format!("chain{index}.sql"));
            fs::write(&file, &source).unwrap();
            let file = file.display().to_string();
            for mode in ["parse", "check", "project"] {
                let args = command(&[mode, &file]);
                let ran = ran(|run| run.execute(&args, &registry));
                assert_eq!(ran.outcome, outcome, "{mode} on input {index}");
            }
        }
    }

    /// Hardening-03: SQL the parser follows goes through every mode, on the test-thread stack.
    #[test]
    fn every_mode_follows_sql_as_deep_as_the_parser_does() {
        let nested = |open: &str, core: &str, close: &str, levels: usize| {
            format!(
                "SELECT {}{core}{}",
                open.repeat(levels),
                close.repeat(levels)
            )
        };
        let registry = Registry::builtin();
        for source in [
            nested("(", "1", ")", 1_000),
            nested("(SELECT ", "1", ")", 1_000),
            nested("* FROM (SELECT ", "1", ") x", 1_000),
            nested("CASE WHEN a THEN ", "1", " END", 1_000),
            nested("f(", "1", ")", 1_000),
            // The query and the expression take a step each, and every `NOT` one.
            nested("NOT ", "1", "", chronicle::MAX_DEPTH - 2),
        ] {
            for mode in ["parse", "check"] {
                let args = command(&[mode, "--sql", &source]);
                let ran = ran(|run| run.execute(&args, &registry));
                assert_eq!(ran.outcome, Outcome::Clean, "{mode}: {source:.40}");
            }
            // The columns are unknown to `project`, which must still end.
            let args = command(&["project", "--sql", &source]);
            ran(|run| run.execute(&args, &registry));
        }
    }

    #[test]
    fn a_missing_path_is_an_error() {
        let path = Path::new("/nonexistent/chronicle/path");
        let found = sql_files(&DiskSources::new(path), path);
        assert_eq!(found.files, [] as [PathBuf; 0]);
        assert_eq!(
            found.problems,
            [CliError::PathNotFound {
                path: path.to_owned()
            }]
        );
    }

    /// M20-05: what `check` does, with no file system.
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

        let files = sql_files(&sources, Path::new("models")).files;
        assert_eq!(
            files,
            ["models/bad.sql", "models/good.sql"].map(PathBuf::from)
        );

        let bad = check_file(&sources, &files[0], &dialect, Detail::Short).unwrap();
        assert_eq!(bad.errors, 2);
        assert!(
            bad.report.starts_with("models/bad.sql:2:12: error["),
            "{}",
            bad.report
        );
        let bad = check_file(&sources, &files[0], &dialect, Detail::Full).unwrap();
        assert!(
            bad.report.contains("--> models/bad.sql:2:12\n"),
            "{}",
            bad.report
        );
        assert!(bad.report.contains("2 | SELECT (1 +;\n"), "{}", bad.report);

        let good = check_file(&sources, &files[1], &dialect, Detail::Full).unwrap();
        assert_eq!((good.errors, good.report.as_str()), (0, ""));

        let check = |sources: &dyn SourceSet| {
            ran(|mut run| {
                let mut tally = Tally::default();
                let models = Path::new("models");
                let written = run
                    .check_set(sources, models, &dialect, Detail::Full, &mut tally)
                    .and_then(|()| run.summarise(&tally));
                run.finish(written)
            })
        };
        let both = check(&sources);
        assert_eq!(both.outcome, Outcome::SqlProblems);
        assert!(
            both.err
                .ends_with("checked 2 file(s): 2 error(s), 0 unreadable\n"),
            "{}",
            both.err
        );
        let good: InMemorySources = [("models/good.sql", "SELECT a FROM t;\n")]
            .into_iter()
            .collect();
        let good = check(&good);
        assert_eq!(good.outcome, Outcome::Clean, "{}", good.err);
        assert_eq!(good.out, "checked 1 file(s): no problems found\n");
    }

    #[test]
    fn sources_in_memory_without_sql_are_an_error() {
        let sources: InMemorySources = [("notes.txt", "not SQL")].into_iter().collect();
        assert_eq!(
            sql_files(&sources, Path::new("models")).problems,
            [CliError::NoSqlFiles {
                path: PathBuf::from("models")
            }]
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

        let short = check_source(&map, joined, &ansi::dialect(), Detail::Short);
        assert_eq!(short.errors, 2);
        for line in short.report.lines() {
            assert!(line.starts_with("b.sql:2:12: error["), "{line}");
        }
        let full = check_source(&map, joined, &ansi::dialect(), Detail::Full);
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
                    SourceSetError::Read { path, source }
                        if *path == outside && source.kind() == io::ErrorKind::NotFound
                ),
                "{error:?}"
            );
        }
    }

    /// Hardening-05: the cause is an `io::Error` a caller can look at, not only its text.
    #[test]
    fn a_file_that_cannot_be_read_keeps_the_systems_error_as_its_source() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("latin1.sql");
        fs::write(&file, b"SELECT '\xe9'").unwrap();
        let sources = DiskSources::new(temp.path());
        let error = check_file(&sources, &file, &ansi::dialect(), Detail::Full)
            .err()
            .unwrap();
        let cause = error.source().and_then(|cause| cause.downcast_ref());
        assert_eq!(
            cause.map(io::Error::kind),
            Some(io::ErrorKind::InvalidData),
            "{error:?}"
        );
    }

    #[test]
    fn a_disk_file_that_is_not_utf8_is_unreadable_and_named() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("latin1.sql");
        fs::write(&file, b"SELECT '\xe9'").unwrap();
        let sources = DiskSources::new(temp.path());
        let error = check_file(&sources, &file, &ansi::dialect(), Detail::Full).err();
        assert!(
            matches!(
                &error,
                Some(CliError::ReadFile { path, source })
                    if *path == file && source.kind() == io::ErrorKind::InvalidData
            ),
            "{error:?}"
        );
    }
}
