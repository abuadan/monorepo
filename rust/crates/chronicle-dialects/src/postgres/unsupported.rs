//! What Postgres has and this dialect does not read yet, by the words it begins with (D93). Building
//! the dialect parses each example, so a construct leaves this list when the dialect learns to read
//! it.

use chronicle_authoring::operator_form::{Form, Word};
use chronicle_authoring::spec::UnsupportedPlace;
use chronicle_authoring::{DialectBuilder, SyntaxKind};

/// The locking clauses of a query (`for_locking_strength`), each with an example.
const LOCKING: [(&[&str], &str); 4] = [
    (&["FOR", "UPDATE"], "SELECT a FROM t FOR UPDATE"),
    (
        &["FOR", "NO", "KEY", "UPDATE"],
        "SELECT a FROM t FOR NO KEY UPDATE",
    ),
    (&["FOR", "SHARE"], "SELECT a FROM t FOR SHARE"),
    (&["FOR", "KEY", "SHARE"], "SELECT a FROM t FOR KEY SHARE"),
];

pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    LOCKING.iter().fold(builder, |builder, (words, example)| {
        let begins = Form::words(words.iter().map(|word| Word::other(word)));
        builder.not_supported_yet(begins, UnsupportedPlace::After(SyntaxKind::Query), example)
    })
}
