//! A conformance harness for dialects: checks that a [`Dialect`] parses what it should, rejects
//! what it should, and keeps the guarantees every dialect must keep.
//!
//! A dialect crate depends on this one in its tests and calls [`assert_fixture`] with a fixture
//! file. A fixture is SQL cases, each introduced by a `--!` line that says what to expect:
//!
//! ```text
//! --! ok
//! SELECT a FROM t
//!
//! --! error chronicle::parse::unexpected_eof
//! SELECT a FROM
//!
//! --! error
//! SELECT FROM t
//! ```
//!
//! `--! ok` means the SQL parses with no errors; `--! error CODE` means the first error has that
//! code; `--! error` means any error. Every case, whichever the expectation, is also held to the
//! invariants in [`check_invariants`], so a dialect that breaks one on any input is caught by the
//! cases that happen to reach it.

mod contracts;

use chronicle_authoring::{Dialect, ParseError};
use chronicle_diagnostics::{Applicability, Suggestion};
use std::fmt;

pub use chronicle_authoring::Dialect as DialectUnderTest;

/// What a fixture case expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expect {
    /// Parses with no errors.
    Ok,
    /// Fails; if a code is given, the first error has it.
    Error(Option<String>),
}

/// One case of a fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    /// The line of the `--!` header, one-based.
    pub line: usize,
    pub expect: Expect,
    pub sql: String,
}

/// A case that did not behave as expected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub line: usize,
    pub sql: String,
    pub problem: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}: {}\n    {}",
            self.line,
            self.problem,
            self.sql.replace('\n', "\n    ")
        )
    }
}

/// A fixture that is not well formed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for FixtureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "fixture line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for FixtureError {}

/// Split a fixture into its cases.
pub fn parse_fixture(fixture: &str) -> Result<Vec<Case>, FixtureError> {
    let mut cases: Vec<Case> = Vec::new();
    let mut current: Option<(usize, Expect, Vec<&str>)> = None;
    let finish = |current: Option<(usize, Expect, Vec<&str>)>, cases: &mut Vec<Case>| {
        if let Some((line, expect, lines)) = current {
            cases.push(Case {
                line,
                expect,
                sql: lines.join("\n").trim().to_owned(),
            });
        }
    };
    for (index, text) in fixture.lines().enumerate() {
        let line = index + 1;
        if let Some(header) = text.trim_start().strip_prefix("--!") {
            finish(current.take(), &mut cases);
            let header = header.trim();
            let expect = match header.split_once(char::is_whitespace) {
                None if header == "ok" => Expect::Ok,
                None if header == "error" => Expect::Error(None),
                Some(("error", code)) => Expect::Error(Some(code.trim().to_owned())),
                _ => {
                    return Err(FixtureError {
                        line,
                        message: format!(
                            "expected `ok`, `error` or `error CODE`, found `{header}`"
                        ),
                    });
                }
            };
            current = Some((line, expect, Vec::new()));
        } else if let Some((_, _, lines)) = current.as_mut() {
            lines.push(text);
        } else if !text.trim().is_empty() {
            return Err(FixtureError {
                line,
                message: "SQL before the first `--!` header".to_owned(),
            });
        }
    }
    finish(current.take(), &mut cases);
    if let Some(case) = cases.iter().find(|case| case.sql.is_empty()) {
        return Err(FixtureError {
            line: case.line,
            message: "a case has no SQL".to_owned(),
        });
    }
    Ok(cases)
}

/// The guarantees every dialect keeps, whatever the input:
///
/// - the tree reproduces the source exactly (the parse is lossless, even with errors),
/// - every error span lies within the source, on character boundaries,
/// - every suggestion's edits apply to the source,
/// - in a parse with no errors, every core node has the shape its kind promises (the shape
///   contracts of D90), whoever emitted it,
/// - a machine-applicable suggestion removes the error it is for and adds none.
pub fn check_invariants(dialect: &Dialect, sql: &str) -> Result<(), String> {
    let parsed = dialect.parse(sql);
    let rebuilt = parsed.syntax().to_string();
    if rebuilt != sql {
        return Err(format!(
            "the tree does not reproduce the source: {rebuilt:?}"
        ));
    }
    if parsed.errors().is_empty() {
        contracts::check(&parsed.syntax()).map_err(|violation| violation.to_string())?;
    }
    for error in parsed.errors() {
        let span = error.span();
        let (start, end) = (usize::from(span.start()), usize::from(span.end()));
        if end > sql.len() || !sql.is_char_boundary(start) || !sql.is_char_boundary(end) {
            return Err(format!("error span {span:?} is not within the source"));
        }
        let diagnostic = error.to_diagnostic(sql);
        for suggestion in &diagnostic.suggestions {
            check_suggestion(dialect, sql, parsed.errors(), error, suggestion)?;
        }
    }
    Ok(())
}

/// The two guarantees on `suggestion`, a fix for `error`, which is one of the `errors` in `sql`.
fn check_suggestion(
    dialect: &Dialect,
    sql: &str,
    errors: &[ParseError],
    error: &ParseError,
    suggestion: &Suggestion,
) -> Result<(), String> {
    let Some(fixed) = suggestion.apply(sql) else {
        return Err(format!(
            "suggestion {:?} does not apply",
            suggestion.message
        ));
    };
    if suggestion.applicability == Applicability::MaybeIncorrect {
        return Ok(());
    }
    let same_kind = |errors: &[ParseError]| {
        let same = errors.iter().filter(|other| other.kind() == error.kind());
        same.count()
    };
    // A construct that is not supported yet is no mistake, and a fix may let the parser reach one.
    let mistakes = |errors: &[ParseError]| {
        let mistakes = errors.iter().filter(|error| !error.is_not_supported_yet());
        mistakes.count()
    };
    let after = dialect.parse(&fixed);
    if mistakes(after.errors()) < mistakes(errors) && same_kind(after.errors()) < same_kind(errors)
    {
        return Ok(());
    }
    Err(format!(
        "machine-applicable suggestion {:?} does not fix \"{error}\": {fixed:?}",
        suggestion.message
    ))
}

/// Run every case of `fixture` and return those that failed.
pub fn run_fixture(dialect: &Dialect, fixture: &str) -> Result<Vec<Failure>, FixtureError> {
    let mut failures = Vec::new();
    for case in parse_fixture(fixture)? {
        let fail = |problem: String| Failure {
            line: case.line,
            sql: case.sql.clone(),
            problem,
        };
        if let Err(problem) = check_invariants(dialect, &case.sql) {
            failures.push(fail(problem));
            continue;
        }
        let parsed = dialect.parse(&case.sql);
        match (&case.expect, parsed.errors().first()) {
            (Expect::Ok, None) | (Expect::Error(None), Some(_)) => {}
            (Expect::Ok, Some(error)) => {
                failures.push(fail(format!("expected no errors, found: {error}")));
            }
            (Expect::Error(_), None) => {
                failures.push(fail("expected an error, found none".to_owned()))
            }
            (Expect::Error(Some(code)), Some(error)) if error.code().as_str() == code => {}
            (Expect::Error(Some(code)), Some(error)) => failures.push(fail(format!(
                "expected error code {code}, found {} ({error})",
                error.code()
            ))),
        }
    }
    Ok(failures)
}

/// Run a fixture and panic, listing every failed case, if any case fails.
///
/// # Panics
/// If the fixture is malformed or a case fails.
pub fn assert_fixture(dialect: &Dialect, fixture: &str) {
    match run_fixture(dialect, fixture) {
        Err(error) => panic!("{error}"),
        Ok(failures) if failures.is_empty() => {}
        Ok(failures) => {
            let report: Vec<String> = failures.iter().map(ToString::to_string).collect();
            panic!(
                "{} of the fixture's cases failed:\n{}",
                failures.len(),
                report.join("\n")
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chronicle_diagnostics::Edit;

    const FIXTURE: &str = "\
--! ok
SELECT a FROM t

--! error chronicle::parse::unexpected_eof
SELECT a FROM

--! error
SELECT FROM t
";

    #[test]
    fn a_fixture_splits_into_cases() {
        let cases = parse_fixture(FIXTURE).unwrap();
        assert_eq!(cases.len(), 3);
        assert_eq!(cases[0].expect, Expect::Ok);
        assert_eq!(cases[0].sql, "SELECT a FROM t");
        assert_eq!(
            cases[1].expect,
            Expect::Error(Some("chronicle::parse::unexpected_eof".to_owned()))
        );
        assert_eq!(cases[2].expect, Expect::Error(None));
        assert_eq!(cases[2].line, 7);
    }

    #[test]
    fn malformed_fixtures_are_rejected() {
        assert!(parse_fixture("SELECT 1").is_err());
        assert!(parse_fixture("--! maybe\nSELECT 1").is_err());
        assert!(parse_fixture("--! ok\n").is_err());
    }

    #[test]
    fn the_ansi_dialect_meets_the_fixture() {
        assert_fixture(&chronicle_dialects::ansi::dialect(), FIXTURE);
    }

    #[test]
    fn failing_cases_are_reported_with_their_line() {
        let failures = run_fixture(
            &chronicle_dialects::ansi::dialect(),
            "--! ok\nSELECT FROM t\n\n--! error\nSELECT 1\n",
        )
        .unwrap();
        assert_eq!(failures.len(), 2);
        assert_eq!(failures[0].line, 1);
        assert_eq!(failures[1].line, 4);
    }

    #[test]
    fn invariants_hold_for_a_spread_of_broken_inputs() {
        let dialect = chronicle_dialects::ansi::dialect();
        for sql in [
            "SELECT (1 +",
            "SELECT 'é, FROM",
            "SELECT a, b, FROM t WHERE (x = 1",
            "SELECT x FORM t",
            "SELECT 1 AS select",
            "",
            "))((",
            "SELECT /* open",
        ] {
            check_invariants(&dialect, sql).unwrap_or_else(|problem| panic!("{sql:?}: {problem}"));
        }
    }

    #[test]
    fn a_fix_that_reaches_a_construct_not_supported_yet_adds_no_error() {
        let dialect = chronicle_dialects::postgres::dialect();
        // The bracket hides the locking clause until it is closed.
        let sql = "SELECT a FROM t WHERE (a FOR UPDATE";
        let parsed = dialect.parse(sql);
        let [error] = parsed.errors() else {
            panic!("{:?}", parsed.errors());
        };
        assert!(!error.is_not_supported_yet());
        let fix = Suggestion::new(
            "close it",
            Applicability::MachineApplicable,
            [Edit::insert(24.into(), ")")],
        );
        let checked = check_suggestion(&dialect, sql, parsed.errors(), error, &fix);
        assert_eq!(checked, Ok(()));
    }

    #[test]
    fn a_machine_applicable_fix_must_remove_its_error() {
        let dialect = chronicle_dialects::ansi::dialect();
        let check = |sql: &str, at: u32, applicability| {
            let parsed = dialect.parse(sql);
            let fix = Suggestion::new("close it", applicability, [Edit::insert(at.into(), ")")]);
            check_suggestion(&dialect, sql, parsed.errors(), &parsed.errors()[0], &fix)
        };
        let sure = Applicability::MachineApplicable;
        assert_eq!(check("SELECT (1 + 2", 13, sure), Ok(()));
        // `f(*), 1)` has another error in place of the first.
        assert!(check("SELECT f(*, 1)", 10, sure).is_err());
        assert_eq!(
            check("SELECT f(*, 1)", 10, Applicability::MaybeIncorrect),
            Ok(())
        );
    }
}
