//! Event-stream recursive-descent SQL parser prototype.
//!
//! The public API is [`parse`], [`Parse`], the error types, and [`Syntax`]: what the parser reads
//! to parse a dialect, with the grammar types it is built from and the hook API. The grammar
//! emits a flat `Event` stream that `tree::build_tree` turns into a green tree; both are
//! crate-private, because the event stream exists to place trivia in one place, not to be consumed
//! by callers.

#[cfg(test)]
mod building_block_tests;
mod constructs;
#[cfg(test)]
mod dispatch_tests;
mod error;
mod event;
mod expectation;
pub mod extension;
mod grammar;
pub mod hook;
#[cfg(test)]
mod hook_tests;
mod input;
#[cfg(test)]
mod name_place_tests;
pub mod names;
pub mod operator_form;
pub mod operators;
mod parser;
#[cfg(test)]
mod place_tests;
pub mod spec;
mod syntax;
#[cfg(test)]
mod test_dialect;
#[cfg(test)]
mod test_sql;
#[cfg(test)]
mod tests;
mod tree;
pub mod unicode;
#[cfg(test)]
mod unsupported_tests;

pub use chronicle_diagnostics::{Code, Diagnostic};
pub use chronicle_language::{DialectLabel, Keyword, KeywordClass, keywords, name};
pub use chronicle_lexer::{DollarQuotes, IdentifierQuote, LexicalConfig, ParameterStyles};
pub use constructs::{AddedConstruct, DialectForm, added_constructs};
pub use error::{
    CheckedContent, Delimiter, EmptyErrorList, Expectation, FoundToken, Help, NamePosition,
    NoProgress, ParseError, ParseErrorKind, ParseErrors, RelatedKind,
};
use event::Event;
use input::Input;
pub use parser::MAX_DEPTH;
pub use syntax::{Construct, HexStrings, LiteralMeaning, Syntax, SyntaxBuilder, SyntaxError};

use chronicle_lexer::{Lexer, Shape, SourceText, SourceTooLarge};
use chronicle_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};
use tree::Tree;

/// The result of parsing: a lossless tree plus every error found.
///
/// It stores the immutable green tree, not a Rowan `SyntaxNode`, so it is `Send + Sync` and can be
/// parsed on one thread and used on another (project analysis parses files in parallel). Call
/// [`Parse::syntax`] for a navigable tree; that is a cheap reference-count increment.
#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parse {
    tree: Tree,
    errors: Vec<ParseError>,
    /// The syntax that produced the tree: it names the dialect's private node kinds and lexes a
    /// token again for its shape.
    syntax: Syntax,
}

impl Parse {
    fn new(tree: Tree, errors: Vec<ParseError>, syntax: &Syntax) -> Self {
        Self {
            tree,
            errors,
            syntax: syntax.clone(),
        }
    }

    /// The name of the dialect this was parsed with, so a tool can say which dialect produced the
    /// tree (D90). It can be shown, not compared (D21).
    pub fn dialect(&self) -> &DialectLabel {
        self.syntax.label()
    }

    /// Every construct the dialect this was parsed with adds to the SQL Chronicle knows (see
    /// [`added_constructs`]).
    pub fn added_constructs(&self) -> Vec<AddedConstruct> {
        added_constructs(&self.syntax)
    }

    /// The infix, prefix and postfix operators this was parsed with, by level, for telling which
    /// operators of the tree join one chain.
    pub fn operators(&self) -> &operators::OperatorTable {
        self.syntax.operators()
    }

    /// The set operators this was parsed with, by level; every level is left-associative.
    pub fn set_operators(&self) -> &operators::SetOperators {
        self.syntax.set_operators()
    }

    /// The name of a node or token kind in this tree: a core kind's own name, or the name its
    /// dialect gave a private kind (`SyntaxKind`'s own `Debug` can only print `Ext(n)`).
    pub fn kind_name(&self, kind: SyntaxKind) -> String {
        match self.syntax.private_kind_name(kind.raw()) {
            Some(name) => name.to_owned(),
            None => format!("{kind:?}"),
        }
    }

    /// The shape of `token`, a token of this parse's tree: which declared form the lexer matched,
    /// read with the dialect it was parsed with. `None` when the token's text is not exactly one
    /// token of that dialect, such as a token of another tree.
    ///
    /// It lexes the one token's text again through the public [`Lexer`], which is the only place
    /// outside the lexer that reads a token's text for its shape; the parser itself reads the shape
    /// stored on the token. Each call clones the dialect's lexical configuration, so it is for
    /// lowering and tools, not for a hot loop.
    pub fn shape(&self, token: &SyntaxToken) -> Option<Shape> {
        let text = SourceText::try_from(token.text()).ok()?;
        let mut lexer = Lexer::new(text, self.syntax.lexical().clone());
        match (lexer.next(), lexer.next()) {
            (Some(only), None) => Some(only.shape()),
            _ => None,
        }
    }

    /// Whether `token`, a token directly under the root, separates statements: one of the dialect's
    /// [`Separator`](spec::Separator)s, such as `;`.
    pub fn is_separator(&self, token: &SyntaxToken) -> bool {
        self.syntax
            .separators()
            .iter()
            .any(|separator| token.text().eq_ignore_ascii_case(separator.text()))
    }

    /// The root of the tree. It always exists and always reproduces the source text.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.tree.root().clone())
    }

    /// Every lexical and syntax error, in source order of discovery. Empty if the source is valid.
    /// A construct the dialect does not read yet is among them, though it says nothing against the
    /// source ([`ParseError::is_not_supported_yet`]).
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
    fn source_too_large(error: SourceTooLarge, syntax: &Syntax) -> Self {
        Self::new(Tree::empty(), vec![ParseError::from(error)], syntax)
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
/// is the same [`Parse`], so the tree stays paired with the syntax that names its private kinds.
///
/// The tree reproduces the source exactly, with one documented exception: a source longer than
/// `SourceText::MAX_LEN` cannot be indexed, so it yields an empty `Root` and one error.
pub fn parse(source: &str, syntax: &Syntax) -> Parse {
    let source = match SourceText::try_from(source) {
        Ok(source) => source,
        Err(too_large) => return Parse::source_too_large(too_large, syntax),
    };
    let input = Input::new(source, syntax);
    let (events, errors) = grammar::parse_events(&input);
    let tree = tree::build_tree(events, &input);
    Parse::new(tree, errors, syntax)
}
