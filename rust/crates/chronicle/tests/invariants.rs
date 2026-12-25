//! Invariants checked over generated inputs (chronicle/conventions.md, code style: tests).
//!
//! The generator is dependency-free: it enumerates every concatenation of up to
//! `depth` atoms from a small alphabet chosen to hit the awkward lexical edges
//! (quotes, comment openers, dollar tags, multibyte characters, stray symbols).
//! Depth 3 (about 40k inputs) runs by default. Set `CHRONICLE_INVARIANT_DEPTH=4`
//! for a deeper, slower sweep (about 1.3M inputs).

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle::{Dialect, Lexer, SourceText, parse};
use chronicle_dialects::Registry;
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

const ATOMS: &[&str] = &[
    "SELECT",
    " ",
    "\n",
    "\t",
    "x",
    "é",
    "日",
    "'",
    "\"",
    "`",
    "[",
    "]",
    "$",
    "$a$",
    "--",
    "/*",
    "*/",
    "1",
    "1e",
    "+",
    "-",
    ".",
    ",",
    "(",
    ")",
    ";",
    "<",
    ">",
    "=",
    "|",
    "::",
    "@",
    "£",
    "\u{00a0}",
    "U&",
    "\\",
    "_",
    "0x",
    "!",
    "&",
    " UESCAPE ",
    // A literal in place, so three atoms reach the escape check beside non-ASCII text.
    "SELECT U&'\\0é",
];

/// Every built-in dialect.
fn dialects() -> Vec<Dialect> {
    let registry = Registry::builtin();
    registry
        .names()
        .map(|name| registry.get(name).unwrap())
        .collect()
}

fn depth() -> usize {
    std::env::var("CHRONICLE_INVARIANT_DEPTH")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3)
}

/// Every concatenation of `1..=max_atoms` atoms, in a fixed order.
fn all_inputs(max_atoms: usize) -> impl Iterator<Item = String> {
    (1..=max_atoms).flat_map(|len| {
        let total = ATOMS.len().pow(u32::try_from(len).unwrap());
        (0..total).map(move |mut n| {
            let mut input = String::new();
            for _ in 0..len {
                input.push_str(ATOMS[n % ATOMS.len()]);
                n /= ATOMS.len();
            }
            input
        })
    })
}

/// Run `check` on every generated input. On failure or panic, print the offending
/// input first so the minimal reproduction is visible in the test output.
fn check_all(name: &str, mut check: impl FnMut(&str)) {
    for input in all_inputs(depth()) {
        if let Err(payload) = catch_unwind(AssertUnwindSafe(|| check(&input))) {
            eprintln!("{name}: invariant failed for input {input:?}");
            resume_unwind(payload);
        }
    }
}

/// The tokens of `input` as `dialect` lexes them (its lexical options decide, for example,
/// whether `->` is one token).
fn lex_all<'a>(input: &'a str, dialect: &Dialect) -> Vec<chronicle::Token<'a>> {
    Lexer::new(
        SourceText::try_from(input).unwrap(),
        dialect.checked_lexical(),
    )
    .collect()
}

#[test]
fn lexer_is_lossless_ordered_and_makes_progress() {
    for dialect in dialects() {
        check_all("lexer", |input| {
            let mut offset = 0_usize;
            let mut rebuilt = String::new();
            for token in lex_all(input, &dialect) {
                let start = usize::from(token.span().start());
                let end = usize::from(token.span().end());
                assert_eq!(start, offset, "gap or overlap before {:?}", token.text());
                assert!(end > start, "zero-length token");
                assert!(input.is_char_boundary(end), "token ends inside a character");
                assert_eq!(token.text(), &input[start..end], "text does not match span");
                rebuilt.push_str(token.text());
                offset = end;
            }
            assert_eq!(offset, input.len(), "lexer stopped before the end of input");
            assert_eq!(rebuilt, input);
        });
    }
}

#[test]
fn parse_is_lossless_and_never_panics() {
    for dialect in dialects() {
        check_all("parse", |input| {
            let output = parse(input, &dialect);
            assert_eq!(output.syntax().text().to_string(), input);
            assert_eq!(
                parse(input, &dialect).into_result().is_ok(),
                output.errors().is_empty(),
                "into_result disagrees with errors() about success"
            );
        });
    }
}

#[test]
fn error_spans_are_in_bounds_and_token_aligned() {
    for dialect in dialects() {
        check_all("error spans", |input| {
            let output = parse(input, &dialect);
            let mut edges: HashSet<usize> = HashSet::from([0, input.len()]);
            for token in lex_all(input, &dialect) {
                edges.insert(usize::from(token.span().start()));
                edges.insert(usize::from(token.span().end()));
            }
            for error in output.errors() {
                let start = usize::from(error.span().start());
                let end = usize::from(error.span().end());
                assert!(start <= end && end <= input.len(), "out of bounds: {error}");
                assert!(
                    input.is_char_boundary(start) && input.is_char_boundary(end),
                    "span splits a character: {error}"
                );
                // R8's one exception: a bad escape is reported at the escape, inside its token.
                if error.code().as_str() == "chronicle::parse::invalid_unicode_escape" {
                    assert!(
                        lex_all(input, &dialect).iter().any(|token| {
                            token.span().start() <= error.span().start()
                                && error.span().end() <= token.span().end()
                        }),
                        "escape span is not inside one token ({start}..{end}): {error}"
                    );
                    continue;
                }
                assert!(
                    edges.contains(&start) && edges.contains(&end),
                    "span is not token-aligned ({start}..{end}): {error}"
                );
            }
        });
    }
}
