use chronicle::{parse, Dialect, Lexer, SourceText};
use chronicle_benchmark::{snowflake_cases, standard_cases};
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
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
                for token in Lexer::new(black_box(text)) {
                    black_box(token);
                }
            });
        });
        if parse(&case.sql, dialect).is_ok() {
            group.bench_with_input(BenchmarkId::new("parse", &case.id), &case.sql, |b, sql| {
                b.iter(|| parse(black_box(sql), dialect).expect("case accepted during setup"));
            });
        }
    }
    group.finish();
}

fn benchmark_corpus(c: &mut Criterion) {
    benchmark_cases(c, "standard", standard_cases(), &Dialect::standard());
    benchmark_cases(
        c,
        "snowflake_poc",
        snowflake_cases(),
        &Dialect::snowflake_poc(),
    );
}

criterion_group!(benches, benchmark_corpus);
criterion_main!(benches);
