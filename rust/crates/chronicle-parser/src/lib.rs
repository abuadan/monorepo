//! Event-stream recursive-descent SQL parser prototype.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod error;
mod event;
mod grammar;
mod input;
pub use chronicle_dialect::{
    extension, keywords, name, names, node_name, operator_form, operators, spec,
};
#[cfg(test)]
mod diagnostics_tests;
mod parser;
mod sink;
#[cfg(test)]
mod tests;

pub use chronicle_diagnostics::{Code, Diagnostic};
pub use chronicle_dialect::{
    Construct, Dialect, DialectBuilder, DialectError, IdentifierQuote, Keyword, KeywordClass,
    LexicalConfig, ParameterStyles, UnknownDialect,
};
pub use error::{
    Delimiter, EmptyErrorList, Expectation, FoundToken, Help, NamePosition, ParseError,
    ParseErrorKind, ParseErrors, RelatedKind,
};
pub use event::Event;
pub use input::Input;
pub use sink::{build_tree, RowanSink, TreeSink};

use chronicle_lexer::{SourceText, SourceTooLarge};
use chronicle_syntax::{GreenNode, SyntaxKind, SyntaxNode};

/// The result of parsing: a lossless tree plus every error found.
///
/// It stores the immutable green tree, not a Rowan `SyntaxNode`, so it is `Send + Sync` and can be
/// parsed on one thread and used on another (project analysis parses files in parallel). Call
/// [`Parse::syntax`] for a navigable tree; that is a cheap reference-count increment.
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parse {
    green: GreenNode,
    errors: Vec<ParseError>,
    /// The dialect that produced the tree: it names the dialect's private node kinds.
    dialect: Dialect,
}

impl Parse {
    fn new(syntax: &SyntaxNode, errors: Vec<ParseError>, dialect: &Dialect) -> Self {
        Self {
            green: syntax.green().to_owned(),
            errors,
            dialect: dialect.clone(),
        }
    }

    /// The dialect this was parsed with.
    pub fn dialect(&self) -> &Dialect {
        &self.dialect
    }

    /// The name of a node or token kind in this tree: a core kind's own name, or the name its
    /// dialect gave a private kind (`SyntaxKind`'s own `Debug` can only print `Ext(1024)`).
    pub fn kind_name(&self, kind: SyntaxKind) -> String {
        match self.dialect.private_kind_name(kind.raw()) {
            Some(name) => name.to_owned(),
            None => format!("{kind:?}"),
        }
    }

    /// The root of the tree. It always exists and always reproduces the source text.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    /// Every lexical and syntax error, in source order of discovery. Empty if the source is valid.
    pub fn errors(&self) -> &[ParseError] {
        &self.errors
    }

    /// This parse if there were no errors, otherwise all of the errors. The `Ok` value still
    /// carries the dialect, so it can name private kinds.
    pub fn into_result(mut self) -> Result<Parse, ParseErrors> {
        match ParseErrors::try_from(std::mem::take(&mut self.errors)) {
            Ok(errors) => Err(errors),
            Err(EmptyErrorList) => Ok(self),
        }
    }

    /// An empty `Root` plus the one error explaining why nothing was parsed.
    fn source_too_large(error: SourceTooLarge, dialect: &Dialect) -> Self {
        let mut sink = RowanSink::default();
        sink.start_node(SyntaxKind::Root);
        sink.finish_node();
        Self::new(&sink.finish(), vec![ParseError::from(error)], dialect)
    }
}

/// Iterate the errors directly.
impl<'a> IntoIterator for &'a Parse {
    type Item = &'a ParseError;
    type IntoIter = std::slice::Iter<'a, ParseError>;

    fn into_iter(self) -> Self::IntoIter {
        self.errors.iter()
    }
}

/// Parse SQL into a lossless CST, failing with every error found if there is any.
///
/// The `Ok` value is a [`Parse`] (with no errors), so the tree stays paired with the dialect that
/// names its private kinds. Use [`parse_with_recovery`] to get the partial tree alongside errors.
pub fn parse(source: &str, dialect: &Dialect) -> Result<Parse, ParseErrors> {
    parse_with_recovery(source, dialect).into_result()
}

/// Parse SQL into a lossless CST and collect all lexical and syntax errors.
///
/// The tree reproduces the source exactly, with one documented exception: a source longer than
/// `SourceText::MAX_LEN` cannot be indexed, so it yields an empty `Root` and one error.
pub fn parse_with_recovery(source: &str, dialect: &Dialect) -> Parse {
    let source = match SourceText::try_from(source) {
        Ok(source) => source,
        Err(too_large) => return Parse::source_too_large(too_large, dialect),
    };
    let input = Input::new(source, dialect);
    let (events, errors) = parse_events_with_recovery(&input);
    let syntax = build_tree(events, &input, RowanSink::default());
    Parse::new(&syntax, errors, dialect)
}

/// Parse SQL into a rust-analyzer-style flat event stream, failing with every error found if there is any.
///
/// Events refer to significant tokens of the returned [`Input`], which also holds the trivia a
/// tree sink needs; pass both to [`build_tree`].
pub fn parse_events<'src>(
    source: &'src str,
    dialect: &Dialect,
) -> Result<(Input<'src>, Vec<Event>), ParseErrors> {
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
