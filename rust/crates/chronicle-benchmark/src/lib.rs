//! Shared SQL examples and a readout of Chronicle's current parse failures.

mod report_args;

pub use report_args::{ReportArgsError, ReportDialect, ReportScope};

use chronicle::Dialect;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Case {
    pub id: String,
    pub sql: String,
}

#[allow(
    clippy::expect_used,
    reason = "invariant: the corpora are files built into the crate (`include_str!`), not caller input"
)]
fn load(source: &str) -> Vec<Case> {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("corpus rows contain only id and sql"))
        .collect()
}

pub fn ansi_cases() -> Vec<Case> {
    load(include_str!("../corpus/ansi.jsonl"))
}

/// Every Postgres case: the hand-written ones and the frozen corpus.
pub fn postgres_cases() -> Vec<Case> {
    load(include_str!("../corpus/postgres.jsonl"))
}

/// The Postgres cases written by hand, which the frozen corpus's parse rate leaves out.
pub fn postgres_hand_written_cases() -> Vec<Case> {
    postgres_cases_from(PostgresOrigin::HandWritten)
}

/// The frozen corpus's cases from one source.
pub fn postgres_frozen_cases(source: PostgresSource) -> Vec<Case> {
    postgres_cases_from(PostgresOrigin::Frozen(source))
}

fn postgres_cases_from(origin: PostgresOrigin) -> Vec<Case> {
    postgres_cases()
        .into_iter()
        .filter(|case| PostgresOrigin::of(&case.id) == origin)
        .collect()
}

/// A public source of the frozen Postgres corpus (M20-18). The benchmark README records each
/// one's version, licence and how it was split into statements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostgresSource {
    Hatchet,
    Kratos,
    SupabaseStorage,
    Pgwatch,
    GitLab,
}

impl PostgresSource {
    pub const ALL: [Self; 5] = [
        Self::Hatchet,
        Self::Kratos,
        Self::SupabaseStorage,
        Self::Pgwatch,
        Self::GitLab,
    ];

    /// The source's name. The IDs of its cases start with it and an underscore.
    pub fn name(self) -> &'static str {
        match self {
            Self::Hatchet => "hatchet",
            Self::Kratos => "kratos",
            Self::SupabaseStorage => "supabase_storage",
            Self::Pgwatch => "pgwatch",
            Self::GitLab => "gitlab",
        }
    }
}

/// Where a case of `postgres.jsonl` comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostgresOrigin {
    HandWritten,
    Frozen(PostgresSource),
}

impl PostgresOrigin {
    /// Reads the origin from a case's ID: a source's name before the first part, or hand-written.
    pub fn of(id: &str) -> Self {
        PostgresSource::ALL
            .into_iter()
            .find(|source| {
                id.strip_prefix(source.name())
                    .is_some_and(|rest| rest.starts_with('_'))
            })
            .map_or(Self::HandWritten, Self::Frozen)
    }
}

pub fn snowflake_cases() -> Vec<Case> {
    load(include_str!("../corpus/snowflake.jsonl"))
}

/// Dialect examples stay in separate files until Chronicle exposes those
/// dialect configurations. The case records themselves still contain only ID and SQL.
pub fn pending_dialect_cases() -> Vec<Case> {
    load(include_str!("../corpus/bigquery.jsonl"))
        .into_iter()
        .chain(load(include_str!("../corpus/databricks.jsonl")))
        .chain(load(include_str!("../corpus/hive.jsonl")))
        .collect()
}

/// IDs of the Postgres corpus cases the Postgres dialect accepts, sorted. The ratchet test
/// compares against the checked-in list in `corpus/postgres_accepted.txt`.
pub fn postgres_accepted_ids() -> Vec<String> {
    let mut ids = accepted_ids(&chronicle_dialects::postgres::dialect(), postgres_cases());
    ids.sort();
    ids
}

/// The IDs of the cases a dialect accepts, in file order.
fn accepted_ids(dialect: &Dialect, cases: Vec<Case>) -> Vec<String> {
    cases
        .into_iter()
        .filter(|case| chronicle::parse(&case.sql, dialect).errors().is_empty())
        .map(|case| case.id)
        .collect()
}

/// How many of `cases` are rejected for nothing but constructs the dialect lists as not supported
/// yet (D93). They are not among the accepted ones.
pub fn not_supported_yet(dialect: &Dialect, cases: &[Case]) -> usize {
    let only_unsupported = |case: &&Case| {
        let parsed = chronicle::parse(&case.sql, dialect);
        let mut errors = parsed.errors().iter();
        !parsed.errors().is_empty() && errors.all(|error| error.is_not_supported_yet())
    };
    cases.iter().filter(only_unsupported).count()
}

/// Statements harvested from sqlparser-rs's per-dialect test suites, one file per dialect.
/// IDs are `<dialect>_<line>`, the line in the upstream `tests/sqlparser_<dialect>.rs`.
pub fn upstream_cases() -> Vec<(&'static str, Vec<Case>)> {
    vec![
        (
            "bigquery",
            load(include_str!("../corpus/upstream/bigquery.jsonl")),
        ),
        (
            "databricks",
            load(include_str!("../corpus/upstream/databricks.jsonl")),
        ),
        ("hive", load(include_str!("../corpus/upstream/hive.jsonl"))),
        (
            "postgres",
            load(include_str!("../corpus/upstream/postgres.jsonl")),
        ),
        (
            "snowflake",
            load(include_str!("../corpus/upstream/snowflake.jsonl")),
        ),
    ]
}

/// The Chronicle dialect an upstream file is parsed with. Dialects Chronicle does not
/// configure yet fall back to the ANSI dialect; switch each one over as it lands.
pub fn upstream_dialect(name: &str) -> chronicle::Dialect {
    match name {
        "postgres" => chronicle_dialects::postgres::dialect(),
        "snowflake" => chronicle_dialects::snowflake::dialect(),
        _ => chronicle_dialects::ansi::dialect(),
    }
}

/// IDs of the upstream cases Chronicle accepts, sorted. The ratchet test compares against
/// the checked-in list in `corpus/upstream/accepted.txt`.
pub fn upstream_accepted_ids() -> Vec<String> {
    let mut ids: Vec<String> = upstream_cases()
        .into_iter()
        .flat_map(|(dialect, cases)| accepted_ids(&upstream_dialect(dialect), cases))
        .collect();
    ids.sort();
    ids
}

/// How many of a set of cases parse without a diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coverage {
    /// The upstream file, corpus source or group of cases that was measured.
    pub name: &'static str,
    pub accepted: usize,
    pub total: usize,
}

impl Coverage {
    fn measure(name: &'static str, dialect: &Dialect, cases: Vec<Case>) -> Self {
        let total = cases.len();
        Self {
            name,
            accepted: accepted_ids(dialect, cases).len(),
            total,
        }
    }

    /// One figure for several sets together.
    pub fn sum(name: &'static str, parts: &[Self]) -> Self {
        Self {
            name,
            accepted: parts.iter().map(|part| part.accepted).sum(),
            total: parts.iter().map(|part| part.total).sum(),
        }
    }
}

/// The measured parse coverage of `postgres.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostgresCoverage {
    /// The frozen corpus, one entry per source, in [`PostgresSource::ALL`] order.
    pub sources: Vec<Coverage>,
    /// The hand-written cases, which do not count towards the frozen corpus's rate.
    pub hand_written: Coverage,
}

impl PostgresCoverage {
    /// The frozen corpus's overall figure, which M20's parse-rate floor is measured on.
    pub fn frozen(&self) -> Coverage {
        Coverage::sum("overall", &self.sources)
    }
}

/// Measures `postgres.jsonl` with the Postgres dialect, per source.
pub fn postgres_coverage() -> PostgresCoverage {
    let dialect = chronicle_dialects::postgres::dialect();
    PostgresCoverage {
        sources: PostgresSource::ALL
            .into_iter()
            .map(|source| Coverage::measure(source.name(), &dialect, postgres_frozen_cases(source)))
            .collect(),
        hand_written: Coverage::measure("hand-written", &dialect, postgres_hand_written_cases()),
    }
}

/// The measured parse coverage of each upstream file, in [`upstream_cases`] order.
/// `corpus_report` prints it; the documents quote it.
pub fn upstream_coverage() -> Vec<Coverage> {
    upstream_cases()
        .into_iter()
        .map(|(name, cases)| Coverage::measure(name, &upstream_dialect(name), cases))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        PostgresOrigin, PostgresSource, ansi_cases, pending_dialect_cases, postgres_accepted_ids,
        postgres_cases, snowflake_cases, upstream_accepted_ids, upstream_cases,
    };
    use chronicle::parse;
    use std::collections::BTreeSet;

    const ACCEPTED: &str = include_str!("../corpus/upstream/accepted.txt");
    const UPDATE_ENV: &str = "CHRONICLE_UPDATE_UPSTREAM_BASELINE";

    fn baseline() -> BTreeSet<&'static str> {
        ACCEPTED
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect()
    }

    /// Ratchet over the upstream corpus: a case in `accepted.txt` must keep parsing, and a
    /// newly accepted case must be added to the list so it is protected from then on.
    /// Refresh the list with:
    /// `CHRONICLE_UPDATE_UPSTREAM_BASELINE=1 cargo test -p chronicle-benchmark upstream`
    #[test]
    fn upstream_corpus_never_loses_an_accepted_case() {
        let accepted = upstream_accepted_ids();
        if std::env::var_os(UPDATE_ENV).is_some() {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus/upstream/accepted.txt");
            let header = "# Upstream corpus cases Chronicle accepts. Generated; do not edit by hand.\n\
                          # Refresh: CHRONICLE_UPDATE_UPSTREAM_BASELINE=1 cargo test -p chronicle-benchmark upstream\n";
            std::fs::write(path, format!("{header}{}\n", accepted.join("\n"))).unwrap();
            return;
        }

        let baseline = baseline();
        let now: BTreeSet<&str> = accepted.iter().map(String::as_str).collect();
        let known: BTreeSet<String> = upstream_cases()
            .into_iter()
            .flat_map(|(_, cases)| cases.into_iter().map(|case| case.id))
            .collect();

        let regressed: Vec<_> = baseline.difference(&now).collect();
        let newly_accepted: Vec<_> = now.difference(&baseline).collect();
        let unknown: Vec<_> = baseline.iter().filter(|id| !known.contains(**id)).collect();
        assert!(
            regressed.is_empty() && newly_accepted.is_empty() && unknown.is_empty(),
            "upstream corpus baseline is out of date\n\
             no longer accepted (regressions): {regressed:?}\n\
             newly accepted (add to accepted.txt): {newly_accepted:?}\n\
             in accepted.txt but not in the corpus: {unknown:?}\n\
             If only new cases pass, refresh with {UPDATE_ENV}=1 cargo test -p chronicle-benchmark upstream"
        );
    }

    const POSTGRES_ACCEPTED: &str = include_str!("../corpus/postgres_accepted.txt");

    /// Ratchet over the Postgres corpus, parsed with the Postgres dialect (D43, D86): a case in
    /// `postgres_accepted.txt` must keep parsing, and a newly accepted case fails until the list
    /// is refreshed with `CHRONICLE_UPDATE_POSTGRES_BASELINE=1 cargo test -p chronicle-benchmark postgres`.
    #[test]
    fn postgres_corpus_never_loses_an_accepted_case() {
        let accepted = postgres_accepted_ids();
        if std::env::var_os("CHRONICLE_UPDATE_POSTGRES_BASELINE").is_some() {
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus/postgres_accepted.txt");
            let header = "# Postgres corpus cases Chronicle accepts with the Postgres dialect. Generated; do not edit by hand.\n\
                          # Refresh: CHRONICLE_UPDATE_POSTGRES_BASELINE=1 cargo test -p chronicle-benchmark postgres\n";
            std::fs::write(path, format!("{header}{}\n", accepted.join("\n"))).unwrap();
            return;
        }
        let baseline: BTreeSet<&str> = POSTGRES_ACCEPTED
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        let now: BTreeSet<&str> = accepted.iter().map(String::as_str).collect();
        let known: BTreeSet<String> = postgres_cases().into_iter().map(|case| case.id).collect();
        let regressed: Vec<_> = baseline.difference(&now).collect();
        let newly_accepted: Vec<_> = now.difference(&baseline).collect();
        let unknown: Vec<_> = baseline.iter().filter(|id| !known.contains(**id)).collect();
        assert!(
            regressed.is_empty() && newly_accepted.is_empty() && unknown.is_empty(),
            "postgres corpus baseline is out of date\n\
             no longer accepted (regressions): {regressed:?}\n\
             newly accepted (add to postgres_accepted.txt): {newly_accepted:?}\n\
             in postgres_accepted.txt but not in the corpus: {unknown:?}\n\
             If only new cases pass, refresh with CHRONICLE_UPDATE_POSTGRES_BASELINE=1 cargo test -p chronicle-benchmark postgres"
        );
    }

    /// A case with a construct that is not supported yet is rejected (D93); it is counted apart only
    /// if nothing else in it is wrong.
    #[test]
    fn cases_not_supported_yet_are_rejected_and_counted_apart() {
        let case = |id: &str, sql: &str| super::Case {
            id: id.to_owned(),
            sql: sql.to_owned(),
        };
        let cases = vec![
            case("read", "SELECT a FROM t"),
            case("listed", "SELECT a FROM t FOR UPDATE"),
            case("wrong", "SELECT FROM WHERE"),
            case("both", "SELECT a FROM t FOR UPDATE; SELECT FROM WHERE"),
        ];
        let postgres = chronicle_dialects::postgres::dialect();
        assert_eq!(super::not_supported_yet(&postgres, &cases), 1);
        assert_eq!(super::accepted_ids(&postgres, cases), ["read"]);
    }

    /// M20-14: the upstream Postgres cases are parsed with the Postgres dialect.
    #[test]
    fn upstream_postgres_is_parsed_with_the_postgres_dialect() {
        assert_eq!(
            super::upstream_dialect("postgres"),
            chronicle_dialects::postgres::dialect()
        );
    }

    /// M20-14: the numbers the documents quote per dialect are the accepted-list's, per file.
    #[test]
    fn upstream_coverage_counts_what_each_file_holds_and_what_is_accepted() {
        let accepted = upstream_accepted_ids();
        let expected: Vec<_> = upstream_cases()
            .into_iter()
            .map(|(dialect, cases)| {
                let prefix = format!("{dialect}_");
                super::Coverage {
                    name: dialect,
                    accepted: accepted.iter().filter(|id| id.starts_with(&prefix)).count(),
                    total: cases.len(),
                }
            })
            .collect();
        assert_eq!(super::upstream_coverage(), expected);
    }

    const FROZEN: &str = "the frozen Postgres corpus changed. It stays as it was chosen until M20 \
                          closes (D86): restore postgres.jsonl, do not update this test";

    /// FNV-1a (64-bit) over each case's ID and SQL, in order. 0xFF ends each field: it never occurs
    /// in UTF-8, so text cannot move from one field to the next unnoticed.
    fn digest<'a>(cases: impl IntoIterator<Item = &'a super::Case>) -> u64 {
        cases
            .into_iter()
            .flat_map(|case| [&case.id, &case.sql])
            .flat_map(|field| field.bytes().chain([0xFF]))
            .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
            })
    }

    /// M20-18: the frozen corpus as it was chosen, before the work it measures (D86). The counts say
    /// which source changed; the digest catches any edit to a case's ID, SQL or place in the file.
    #[test]
    fn frozen_postgres_corpus_holds_what_each_source_gave() {
        let found: Vec<_> = PostgresSource::ALL
            .into_iter()
            .map(|source| (source, super::postgres_frozen_cases(source).len()))
            .collect();
        assert_eq!(
            found,
            [
                (PostgresSource::Hatchet, 705),
                (PostgresSource::Kratos, 518),
                (PostgresSource::SupabaseStorage, 335),
                (PostgresSource::Pgwatch, 76),
                (PostgresSource::GitLab, 311),
            ],
            "{FROZEN}"
        );
        let cases = postgres_cases();
        let frozen = cases
            .iter()
            .filter(|case| PostgresOrigin::of(&case.id) != PostgresOrigin::HandWritten);
        assert_eq!(digest(frozen), 0x8f19_dc52_57a8_f5ed, "{FROZEN}");
    }

    /// D92: SQL copied from another project keeps that project's licence, so its text is here.
    #[test]
    fn every_source_of_copied_sql_has_its_licence() {
        for source in PostgresSource::ALL {
            let (text, licence) = match source {
                PostgresSource::Hatchet => (
                    include_str!("../corpus/licenses/hatchet.txt"),
                    "Permission is hereby granted, free of charge",
                ),
                PostgresSource::Kratos => (
                    include_str!("../corpus/licenses/kratos.txt"),
                    "Apache License",
                ),
                PostgresSource::SupabaseStorage => (
                    include_str!("../corpus/licenses/supabase_storage.txt"),
                    "Apache License",
                ),
                PostgresSource::Pgwatch => (
                    include_str!("../corpus/licenses/pgwatch.txt"),
                    "Redistribution and use in source and binary forms",
                ),
                PostgresSource::GitLab => (
                    include_str!("../corpus/licenses/gitlab.txt"),
                    "Permission is hereby granted, free of charge",
                ),
            };
            assert!(text.contains(licence), "{source:?}");
        }

        let upstream = include_str!("../corpus/licenses/sqlparser_rs.txt");
        for part in ["Apache DataFusion sqlparser-rs", "Apache License"] {
            assert!(upstream.contains(part), "sqlparser-rs: {part}");
        }
    }

    /// M20-18: a case that names no source is one of the two hand-written ones, so a mistyped
    /// source cannot leave the frozen corpus's rate unnoticed.
    #[test]
    fn postgres_cases_are_hand_written_or_name_their_source() {
        let hand_written: Vec<String> = super::postgres_hand_written_cases()
            .into_iter()
            .map(|case| case.id)
            .collect();
        assert_eq!(
            hand_written,
            ["expression_concat_chain", "postgres_operator"]
        );
        let mut seen = BTreeSet::new();
        for case in postgres_cases() {
            assert!(!case.sql.trim().is_empty(), "{} is empty", case.id);
            assert!(seen.insert(case.id.clone()), "duplicate id {}", case.id);
        }
    }

    /// M20-18: the origin is a whole first part of the ID, not any text it starts with.
    #[test]
    fn postgres_origin_is_read_from_the_id() {
        for source in PostgresSource::ALL {
            let id = format!("{}_x_1", source.name());
            assert_eq!(PostgresOrigin::of(&id), PostgresOrigin::Frozen(source));
        }
        for id in ["postgres_operator", "gitlabs_x_1", "hatchet", ""] {
            assert_eq!(PostgresOrigin::of(id), PostgresOrigin::HandWritten, "{id}");
        }
    }

    /// M20-18: the rate per source is the accepted-list's, and the overall rate leaves out the
    /// hand-written cases.
    #[test]
    fn postgres_coverage_reports_the_hand_written_cases_apart() {
        let accepted = postgres_accepted_ids();
        let from = |origin| {
            accepted
                .iter()
                .filter(|id| PostgresOrigin::of(id) == origin)
                .count()
        };
        let coverage = super::postgres_coverage();
        for (source, measured) in PostgresSource::ALL.into_iter().zip(&coverage.sources) {
            assert_eq!(measured.name, source.name());
            assert_eq!(measured.accepted, from(PostgresOrigin::Frozen(source)));
        }
        assert_eq!(
            coverage.hand_written,
            super::Coverage {
                name: "hand-written",
                accepted: from(PostgresOrigin::HandWritten),
                total: 2,
            }
        );
        let frozen = coverage.frozen();
        assert_eq!(frozen.total, postgres_cases().len() - 2);
        assert_eq!(
            frozen.accepted,
            accepted.len() - coverage.hand_written.accepted
        );
    }

    /// The Postgres corpus is not empty and the accepted list is not either, so the ratchet guards something.
    #[test]
    fn postgres_corpus_is_parsed_and_guarded() {
        assert!(!postgres_cases().is_empty());
        assert!(!postgres_accepted_ids().is_empty());
    }

    /// One Snowflake file (D86): the former proof-of-concept cases live in `snowflake.jsonl`.
    #[test]
    fn snowflake_has_one_file_holding_every_case() {
        let ids: Vec<String> = snowflake_cases().into_iter().map(|case| case.id).collect();
        for id in [
            "select_quoted",
            "snowflake_projection_modifiers",
            "snowflake_qualify",
        ] {
            assert!(
                ids.iter().any(|found| found == id),
                "{id} missing from snowflake.jsonl"
            );
        }
        // A guard on the merge (M20-08), not a reference: the old file must not come back. It is
        // meaningful under Cargo only; Bazel's runfiles never hold the file, so there it passes.
        let poc = concat!(env!("CARGO_MANIFEST_DIR"), "/corpus/snowflake_poc.jsonl");
        assert!(
            !std::path::Path::new(poc).exists(),
            "snowflake_poc.jsonl still exists"
        );
    }

    #[test]
    fn upstream_ids_are_unique_and_name_their_dialect() {
        let mut seen = BTreeSet::new();
        for (dialect, cases) in upstream_cases() {
            assert!(!cases.is_empty(), "{dialect} has no upstream cases");
            for case in cases {
                assert!(case.id.starts_with(&format!("{dialect}_")), "{}", case.id);
                assert!(seen.insert(case.id.clone()), "duplicate id {}", case.id);
            }
        }
    }

    #[test]
    fn ansi_smoke_cases_parse() {
        let smoke_ids = [
            "select_literal",
            "select_columns",
            "select_wildcard",
            "single_cte",
            "multiple_cte_chain",
            "set_union",
            "comments_multiline",
        ];
        let cases = ansi_cases();
        for id in smoke_ids {
            let case = cases
                .iter()
                .find(|case| case.id == id)
                .expect("smoke case exists");
            let _ = parse(&case.sql, &chronicle_dialects::ansi::dialect())
                .into_result()
                .unwrap_or_else(|error| panic!("smoke case {id} failed: {error:?}"));
        }
    }

    /// Every case lowers without a panic, the ones the dialect rejects included, and a visitor walks
    /// the result. In a case the dialect accepts, no statement is a syntax error, and lowering knows
    /// the shape of every statement and of every part of one: only what a dialect added may be kept as
    /// not checked.
    #[test]
    fn every_corpus_case_lowers() {
        use chronicle::SourceMap;
        use chronicle::ast::{NotChecked, NotCheckedReason, Statement, Visit, lower};
        struct UnknownShapes(Vec<NotChecked>);
        impl Visit for UnknownShapes {
            fn visit_not_checked(&mut self, part: &NotChecked) {
                if matches!(
                    part.reason,
                    NotCheckedReason::UnexpectedShape(_) | NotCheckedReason::StatementKind(_)
                ) {
                    self.0.push(part.clone());
                }
            }
        }
        let upstream = upstream_cases()
            .into_iter()
            .map(|(name, cases)| match name {
                "postgres" => (chronicle_dialects::postgres::dialect(), cases),
                name => (super::upstream_dialect(name), cases),
            });
        let own = [
            (chronicle_dialects::ansi::dialect(), ansi_cases()),
            (chronicle_dialects::postgres::dialect(), postgres_cases()),
            (chronicle_dialects::snowflake::dialect(), snowflake_cases()),
        ];
        for (dialect, cases) in own.into_iter().chain(upstream) {
            let mut queries = 0_usize;
            let mut map = SourceMap::new();
            for case in cases {
                let file = map.add(&case.id, case.sql.as_str()).unwrap();
                let parsed = parse(&case.sql, &dialect);
                let mut unknown = UnknownShapes(Vec::new());
                for statement in lower(&parsed, dialect.name_rules(), file) {
                    if parsed.errors().is_empty() {
                        let is_error = matches!(statement, Statement::Error(_));
                        assert!(!is_error, "{}: {statement:?}", case.id);
                    }
                    unknown.visit_statement(&statement);
                    queries += usize::from(matches!(statement, Statement::Query(_)));
                }
                if parsed.errors().is_empty() {
                    assert!(unknown.0.is_empty(), "{}: {:?}", case.id, unknown.0);
                }
            }
            assert!(queries > 0, "{}: no query lowered", dialect.label());
        }
    }

    #[test]
    fn snowflake_smoke_case_parses() {
        let case = snowflake_cases()
            .into_iter()
            .find(|case| case.id == "snowflake_qualify")
            .expect("Snowflake smoke case exists");
        let _ = parse(&case.sql, &chronicle_dialects::snowflake::dialect())
            .into_result()
            .expect("Snowflake smoke example should parse");
    }

    #[test]
    fn every_corpus_record_contains_only_id_and_sql() {
        let all_cases = ansi_cases()
            .into_iter()
            .chain(snowflake_cases())
            .chain(pending_dialect_cases());
        let count = all_cases.count();
        assert!(count >= 30, "unexpectedly small SQL corpus: {count}");

        for line in [
            include_str!("../corpus/ansi.jsonl"),
            include_str!("../corpus/bigquery.jsonl"),
            include_str!("../corpus/databricks.jsonl"),
            include_str!("../corpus/hive.jsonl"),
            include_str!("../corpus/postgres.jsonl"),
            include_str!("../corpus/snowflake.jsonl"),
            include_str!("../corpus/upstream/bigquery.jsonl"),
            include_str!("../corpus/upstream/databricks.jsonl"),
            include_str!("../corpus/upstream/hive.jsonl"),
            include_str!("../corpus/upstream/postgres.jsonl"),
            include_str!("../corpus/upstream/snowflake.jsonl"),
        ]
        .into_iter()
        .flat_map(str::lines)
        .filter(|line| !line.trim().is_empty())
        {
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            let fields = value.as_object().unwrap();
            assert_eq!(fields.len(), 2, "case has extra fields: {line}");
            assert!(fields.contains_key("id") && fields.contains_key("sql"));
        }
    }

    /// `Parse::shape` of every token of every corpus case equals the shape the lexer stored when it
    /// lexed it (M20-24, "Drawbacks addressed" 2), under the dialect each case is parsed with and
    /// under Postgres and SQLite as well.
    #[test]
    fn parse_shape_equals_the_stored_shape_over_the_corpus() {
        use chronicle::{Dialect, Lexer, SourceText, parse};
        let sets: Vec<(Dialect, Vec<super::Case>)> = {
            let mut sets = vec![
                (chronicle_dialects::ansi::dialect(), ansi_cases()),
                (chronicle_dialects::snowflake::dialect(), snowflake_cases()),
            ];
            for (name, cases) in upstream_cases() {
                sets.push((super::upstream_dialect(name), cases));
            }
            sets
        };
        let mut checked = 0_usize;
        for (dialect, cases) in sets {
            let dialects = [
                dialect,
                chronicle_dialects::postgres::dialect(),
                chronicle_dialects::sqlite::dialect(),
            ];
            for case in &cases {
                for dialect in &dialects {
                    let parsed = parse(&case.sql, dialect);
                    let syntax = parsed.syntax();
                    let tokens: std::collections::HashMap<_, _> = syntax
                        .descendants_with_tokens()
                        .filter_map(|element| element.into_token())
                        .map(|token| (token.text_range(), token))
                        .collect();
                    let source = SourceText::try_from(case.sql.as_str()).unwrap();
                    for token in Lexer::new(source, dialect.checked_lexical()) {
                        let found = tokens.get(&token.span()).unwrap_or_else(|| {
                            panic!("{}: no syntax token at {:?}", case.id, token.span())
                        });
                        assert_eq!(
                            parsed.shape(found),
                            Some(token.shape()),
                            "{} {:?}",
                            case.id,
                            token.text()
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 10_000, "only {checked} tokens checked");
    }
}
