//! A user's own dialect, `acme`: `ansi` plus one statement, `ANVIL name`. It exists to test that
//! a binary can offer a dialect Chronicle does not ship (decisions.md D74).

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

use chronicle::Dialect;
use chronicle::dialects::ansi;
use chronicle::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle::operator_form::Word;
use chronicle::spec::{NamePosition, Terminal};

/// The `acme` dialect.
#[must_use]
pub fn dialect() -> Dialect {
    let ansi = ansi::dialect();
    Dialect::builder("acme", ansi.lexical().clone())
        .extends(&ansi)
        .reserve([Word::other("ANVIL")])
        .statement(Anvil)
        .build()
        .unwrap_or_else(|error| unreachable!("the acme dialect is valid: {error}"))
}

/// `ANVIL name`, a statement no built-in dialect has.
#[derive(Debug)]
struct Anvil;

impl SyntaxHook for Anvil {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("ANVIL"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Terminal::Word(Word::other("ANVIL")))?;
            p.name_path(NamePosition::Table)?;
            Ok(())
        })
    }
}
