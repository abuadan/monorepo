use chronicle::{Dialect, parse};
use chronicle_benchmark::{
    Case, Coverage, PostgresSource, ReportDialect, ReportScope, ansi_cases, not_supported_yet,
    pending_dialect_cases, postgres_coverage, postgres_frozen_cases, postgres_hand_written_cases,
    snowflake_cases, upstream_coverage,
};
use std::process::ExitCode;

fn report(name: &str, cases: Vec<Case>, dialect: &Dialect) {
    let unsupported = not_supported_yet(dialect, &cases);
    let mut accepted = Vec::new();
    let mut rejected = Vec::new();
    for case in cases {
        match parse(&case.sql, dialect).into_result() {
            Ok(_) => accepted.push(case.id),
            Err(errors) => rejected.push((case.id, case.sql, errors.first().clone())),
        }
    }

    println!(
        "{name}: {}/{} accepted",
        accepted.len(),
        accepted.len() + rejected.len()
    );
    print_unsupported(unsupported);
    println!("  accepted IDs: {}", accepted.join(", "));
    println!("  rejected:");
    for (id, sql, error) in rejected {
        println!(
            "    {id}: bytes {}..{}: {}; SQL: {sql:?}",
            usize::from(error.span().start()),
            usize::from(error.span().end()),
            error
        );
    }
}

fn main() -> ExitCode {
    let scope = match ReportScope::from_args(std::env::args().skip(1)) {
        Ok(scope) => scope,
        Err(error) => {
            eprintln!("corpus_report: {error}");
            return ExitCode::from(2);
        }
    };
    println!("Chronicle corpus report (informational; not a pass/fail parity check)");
    match scope {
        ReportScope::Everything => {
            for dialect in ReportDialect::ALL {
                report_dialect(dialect);
            }
            println!(
                "Other dialect examples not run (no Chronicle configuration yet): {}",
                pending_dialect_cases().len()
            );
            let upstream = upstream_coverage();
            report_upstream(&upstream);
            print_coverage(&Coverage::sum("total", &upstream));
        }
        ReportScope::Only(dialect) => {
            report_dialect(dialect);
            let upstream: Vec<_> = upstream_coverage()
                .into_iter()
                .filter(|file| file.name == dialect.name())
                .collect();
            if !upstream.is_empty() {
                report_upstream(&upstream);
            }
        }
    }
    ExitCode::SUCCESS
}

fn report_dialect(dialect: ReportDialect) {
    match dialect {
        ReportDialect::Ansi => {
            report("ANSI", ansi_cases(), &chronicle_dialects::ansi::dialect());
        }
        ReportDialect::Postgres => {
            let postgres = chronicle_dialects::postgres::dialect();
            report(
                "Postgres, hand-written",
                postgres_hand_written_cases(),
                &postgres,
            );
            report_frozen_postgres(&postgres);
        }
        ReportDialect::Snowflake => report(
            "Snowflake",
            snowflake_cases(),
            &chronicle_dialects::snowflake::dialect(),
        ),
    }
}

/// The frozen corpus's rejected cases, without their SQL (over a megabyte), then its parse rate
/// overall and per source.
fn report_frozen_postgres(dialect: &Dialect) {
    println!("Postgres, frozen corpus, rejected:");
    for case in PostgresSource::ALL
        .into_iter()
        .flat_map(postgres_frozen_cases)
    {
        if let Err(errors) = parse(&case.sql, dialect).into_result() {
            let error = errors.first();
            println!(
                "    {}: bytes {}..{}: {error}",
                case.id,
                usize::from(error.span().start()),
                usize::from(error.span().end()),
            );
        }
    }
    let coverage = postgres_coverage();
    println!("Postgres, frozen corpus (M20-18), parse rate:");
    for source in &coverage.sources {
        print_coverage(source);
    }
    print_coverage(&coverage.frozen());
    let sources = PostgresSource::ALL.into_iter();
    let unsupported = sources.map(|source| {
        let cases = postgres_frozen_cases(source);
        not_supported_yet(dialect, &cases)
    });
    print_unsupported(unsupported.sum());
}

/// How many of the rejected cases have nothing wrong but constructs that are not supported yet.
fn print_unsupported(count: usize) {
    if count > 0 {
        println!("  rejected only for what is not supported yet: {count}");
    }
}

fn report_upstream(coverage: &[Coverage]) {
    println!("sqlparser-rs corpus (a dialect with no Chronicle configuration is parsed as ansi):");
    for file in coverage {
        print_coverage(file);
    }
}

fn print_coverage(coverage: &Coverage) {
    let Coverage {
        name,
        accepted,
        total,
    } = coverage;
    let percent = 100.0 * *accepted as f64 / *total as f64;
    println!("  {name}: {accepted}/{total} accepted ({percent:.1}%)");
}
