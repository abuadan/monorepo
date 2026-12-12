//! Event-stream recursive-descent SQL parser prototype.
//!
//! The public API is [`parse`], [`Parse`], the error types and the dialect re-exports. The grammar
//! emits a flat `Event` stream that `tree::build_tree` turns into a green tree; both are
//! crate-private, because the event stream exists to place trivia in one place, not to be consumed
//! by callers.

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
#[cfg(test)]
mod tests;
mod tree;

pub use chronicle_diagnostics::{Code, Diagnostic};
pub use chronicle_dialect::{
    Construct, Dialect, DialectBuilder, DialectError, DollarQuotes, Fold, IdentifierQuote, Keyword,
    KeywordClass, LexicalConfig, ParameterStyles,
};
pub use error::{
    Delimiter, EmptyErrorList, Expectation, FoundToken, Help, NamePosition, ParseError,
    ParseErrorKind, ParseErrors, RelatedKind,
};
use event::Event;
use input::Input;

use chronicle_lexer::{SourceText, SourceTooLarge};
use chronicle_syntax::{GreenNode, SyntaxKind, SyntaxNode};

/// The kind of node a dialect's construct produces: the core kind a [`spec::Role`] stands for, or
/// the dialect's private kind for a [`spec::NodeRef::Private`] one.
///
/// Temporary: the owned-AST lowering uses it to find dialect-added nodes until typed syntax hooks
/// declare their own kinds and lowering (M6-03, M6-04).
// SCAFFOLD(M6-03): replace with the hook's own kind once dialect syntax is typed hooks.
pub fn node_kind(dialect: &Dialect, node: &spec::NodeRef) -> SyntaxKind {
    grammar::node_kind(dialect, node)
}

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
    fn new(green: GreenNode, errors: Vec<ParseError>, dialect: &Dialect) -> Self {
        Self {
            green,
            errors,
            dialect: dialect.clone(),
        }
    }

    /// The dialect this was parsed with.
    pub fn dialect(&self) -> &Dialect {
        &self.dialect
    }

    /// The name of a node or token kind in this tree: a core kind's own name, or the name its
    /// dialect gave a private kind (`SyntaxKind`'s own `Debug` can only print `Ext(n)`).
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
        Self::new(tree::empty_root(), vec![ParseError::from(error)], dialect)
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

/// Parse SQL into a lossless CST and collect all lexical and syntax errors.
///
/// This is the one parse entry point. It always returns a tree, with the errors beside it: an
/// editor uses the partial tree, a batch tool calls [`Parse::into_result`]. The `Ok` value of that
/// is the same [`Parse`], so the tree stays paired with the dialect that names its private kinds.
///
/// The tree reproduces the source exactly, with one documented exception: a source longer than
/// `SourceText::MAX_LEN` cannot be indexed, so it yields an empty `Root` and one error.
pub fn parse(source: &str, dialect: &Dialect) -> Parse {
    let source = match SourceText::try_from(source) {
        Ok(source) => source,
        Err(too_large) => return Parse::source_too_large(too_large, dialect),
    };
    let input = Input::new(source, dialect);
    let (events, errors) = grammar::parse_events(&input);
    let green = tree::build_tree(events, &input);
    Parse::new(green, errors, dialect)
}
