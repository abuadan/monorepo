//! How ANSI's SQL, and what a dialect adds to it, lowers into the owned AST (`chronicle-ast`, which
//! sits below the dialects and so cannot test them itself).

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle::ast::*;
use chronicle::hook::{After, FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle::lexical::LexicalConfig;
use chronicle::operator_form::{Symbol, Word};
use chronicle::spec::{
    self, Anchor, ClauseSpec, FormSpec, NodeRef, Role, Separator, SourceSpec, Terminal,
};
use chronicle::{
    Dialect, DialectBuilder, FileId, IdentifierQuote, Keyword, SourceMap, SyntaxKind, name,
    node_name, parse,
};
use chronicle_dialects::ansi;
use std::hash::{DefaultHasher, Hash, Hasher};

mod built;
mod equality;
mod literal_words;
mod nodes;
mod queries;
mod shapes;
mod statements;
mod unsupported;

/// A dialect over ANSI, with `lexical` as its lexing.
fn over_ansi(name: &str, lexical: LexicalConfig) -> DialectBuilder {
    Dialect::builder(name, lexical).extends(&ansi::dialect())
}

/// The id of a file. Which one does not matter: lowering only copies it into spans.
fn a_file() -> FileId {
    SourceMap::new().add("test.sql", "").unwrap()
}
