use chronicle::{Dialect, parse};
use chronicle_benchmark::{
    Case, Coverage, ansi_cases, pending_dialect_cases, postgres_cases, snowflake_cases,
    upstream_coverage,
};

fn report(name: &str, cases: Vec<Case>, dialect: &Dialect) {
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

fn main() {
    println!("Chronicle corpus report (informational; not a pass/fail parity check)");
    report("ANSI", ansi_cases(), &chronicle_dialects::ansi::dialect());
    report(
        "Postgres",
        postgres_cases(),
        &chronicle_dialects::postgres::dialect(),
    );
    report(
        "Snowflake",
        snowflake_cases(),
        &chronicle_dialects::snowflake::dialect(),
    );
    println!(
        "Other dialect examples not run (no Chronicle configuration yet): {}",
        pending_dialect_cases().len()
    );
    report_upstream(&upstream_coverage());
}

fn report_upstream(coverage: &[Coverage]) {
    println!("sqlparser-rs corpus (a dialect with no Chronicle configuration is parsed as ansi):");
    for file in coverage {
        println!(
            "  {}: {}/{} accepted",
            file.dialect, file.accepted, file.total
        );
    }
    println!(
        "  total: {}/{} accepted",
        coverage.iter().map(|file| file.accepted).sum::<usize>(),
        coverage.iter().map(|file| file.total).sum::<usize>()
    );
}
