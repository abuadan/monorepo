#![allow(clippy::unwrap_used, clippy::expect_used)] // Benchmark code: a panic is a failed run (R4).

use chronicle::{Dialect, Lexer, SourceText, parse};
use chronicle_benchmark::{ansi_cases, postgres_hand_written_cases, snowflake_cases};
use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use std::hint::black_box;

fn benchmark_cases(
    c: &mut Criterion,
    prefix: &str,
    cases: Vec<chronicle_benchmark::Case>,
    dialect: &Dialect,
) {
    let mut group = c.benchmark_group(format!("chronicle/{prefix}"));
    for case in &cases {
        // Validated once, outside the timed loop.
        let text = SourceText::try_from(case.sql.as_str()).expect("corpus case fits SourceText");
        group.bench_with_input(BenchmarkId::new("lex", &case.id), &case.sql, |b, _sql| {
            b.iter(|| {
                for token in Lexer::new(black_box(text), dialect.checked_lexical()) {
                    black_box(token);
                }
            });
        });
        if parse(&case.sql, dialect).errors().is_empty() {
            group.bench_with_input(BenchmarkId::new("parse", &case.id), &case.sql, |b, sql| {
                b.iter(|| {
                    parse(black_box(sql), dialect)
                        .into_result()
                        .expect("case accepted during setup")
                });
            });
        }
    }
    group.finish();
}

fn benchmark_corpus(c: &mut Criterion) {
    benchmark_cases(
        c,
        "ansi",
        ansi_cases(),
        &chronicle_dialects::ansi::dialect(),
    );
    // Not the frozen corpus: a benchmark per statement would take hours.
    benchmark_cases(
        c,
        "postgres",
        postgres_hand_written_cases(),
        &chronicle_dialects::postgres::dialect(),
    );
    benchmark_cases(
        c,
        "snowflake",
        snowflake_cases(),
        &chronicle_dialects::snowflake::dialect(),
    );
}

criterion_group!(benches, benchmark_corpus);
criterion_main!(benches);
