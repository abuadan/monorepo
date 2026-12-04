use chronicle::{parse, Dialect};
use chronicle_benchmark::{pending_dialect_cases, snowflake_cases, standard_cases, Case};

fn report(name: &str, cases: Vec<Case>, dialect: &Dialect) {
    let mut accepted = Vec::new();
    let mut rejected = Vec::new();
    for case in cases {
        match parse(&case.sql, dialect) {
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
    report("Standard", standard_cases(), &Dialect::standard());
    report(
        "Snowflake POC",
        snowflake_cases(),
        &Dialect::snowflake_poc(),
    );
    println!(
        "Other dialect examples not run (no Chronicle configuration yet): {}",
        pending_dialect_cases().len()
    );
}
