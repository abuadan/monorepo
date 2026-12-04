//! Event-stream recursive-descent SQL parser prototype.

// Library code must not panic on caller-controlled input (plan-implementation.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod dialect;
mod error;
mod event;
mod grammar;
mod input;
#[macro_use]
mod keyword_macros {
    include!(concat!(env!("OUT_DIR"), "/keywords.rs"));
}
pub mod keywords;
mod parser;
mod sink;
#[cfg(test)]
mod tests;

pub use dialect::Dialect;
pub use error::{
    Delimiter, EmptyErrorList, ErrorCode, Expectation, FoundToken, Help, NamePosition, ParseError,
    ParseErrorKind, ParseErrors, RelatedKind,
};
pub use event::Event;
pub use input::Input;
pub use sink::{RowanSink, TreeSink, build_tree};

use chronicle_lexer::{SourceText, SourceTooLarge};
use chronicle_syntax::{SyntaxKind, SyntaxNode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseOutput {
    pub syntax: SyntaxNode,
    pub errors: Vec<ParseError>,
}

/// Parse SQL into a lossless CST, failing with every error found if there is any.
pub fn parse(source: &str, dialect: Dialect) -> Result<SyntaxNode, ParseErrors> {
    let output = parse_with_recovery(source, dialect);
    match ParseErrors::try_from(output.errors) {
        Ok(errors) => Err(errors),
        Err(EmptyErrorList) => Ok(output.syntax),
    }
}

/// Parse SQL into a lossless Rowan CST and collect all lexical/syntax diagnostics.
///
/// The tree reproduces the source exactly, with one documented exception: a source longer than
/// `SourceText::MAX_LEN` cannot be indexed, so it yields an empty `Root` and one error.
pub fn parse_with_recovery(source: &str, dialect: Dialect) -> ParseOutput {
    let source = match SourceText::try_from(source) {
        Ok(source) => source,
        Err(too_large) => return ParseOutput::source_too_large(too_large),
    };
    let input = Input::new(source, dialect);
    let (events, errors) = parse_events_with_recovery(&input);
    let syntax = build_tree(events, &input, RowanSink::default());
    ParseOutput { syntax, errors }
}

impl ParseOutput {
    /// An empty `Root` plus the one error explaining why nothing was parsed.
    fn source_too_large(error: SourceTooLarge) -> Self {
        let mut sink = RowanSink::default();
        sink.start_node(SyntaxKind::Root);
        sink.finish_node();
        Self {
            syntax: sink.finish(),
            errors: vec![ParseError::from(error)],
        }
    }
}

/// Parse SQL into a rust-analyzer-style flat event stream, failing with every error found if there is any.
///
/// Events refer to significant tokens of the returned [`Input`], which also holds the trivia a
/// tree sink needs; pass both to [`build_tree`].
pub fn parse_events(
    source: &str,
    dialect: Dialect,
) -> Result<(Input<'_>, Vec<Event>), ParseErrors> {
    let source =
        SourceText::try_from(source).map_err(|error| ParseErrors::from(ParseError::from(error)))?;
    let input = Input::new(source, dialect);
    let (events, errors) = parse_events_with_recovery(&input);
    match ParseErrors::try_from(errors) {
        Ok(errors) => Err(errors),
        Err(EmptyErrorList) => Ok((input, events)),
    }
}

/// Parse an [`Input`], recovering from errors into `SyntaxKind::Error` nodes.
pub fn parse_events_with_recovery(input: &Input<'_>) -> (Vec<Event>, Vec<ParseError>) {
    grammar::parse_with_recovery(input)
}
