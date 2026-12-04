use chronicle::{Dialect, Lexer, SourceText, parse};
use chronicle_benchmark::{snowflake_cases, standard_cases};
use criterion::{BenchmarkId, Criterion, black_box, criterion_group, criterion_main};

fn benchmark_cases(
    c: &mut Criterion,
    prefix: &str,
    cases: Vec<chronicle_benchmark::Case>,
    dialect: Dialect,
) {
    let mut group = c.benchmark_group(format!("chronicle/{prefix}"));
    for case in &cases {
        // Validated once, outside the timed loop.
        let text = SourceText::try_from(case.sql.as_str()).expect("corpus case fits SourceText");
        group.bench_with_input(BenchmarkId::new("lex", &case.id), &case.sql, |b, _sql| {
            b.iter(|| {
                let mut lexer = Lexer::new(black_box(text));
                while let Some(token) = lexer.next_token() {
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
    benchmark_cases(c, "standard", standard_cases(), Dialect::STANDARD);
    benchmark_cases(
        c,
        "snowflake_poc",
        snowflake_cases(),
        Dialect::SNOWFLAKE_POC,
    );
}

criterion_group!(benches, benchmark_corpus);
criterion_main!(benches);
