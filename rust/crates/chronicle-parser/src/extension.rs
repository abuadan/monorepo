//! Parser extensions: Rust code a dialect plugs into a rule when the rule language is not enough.
//!
//! A rule names an extension with [`spec::extension`](crate::spec::extension), and the dialect
//! registers the code with [`SyntaxBuilder::extension`](crate::SyntaxBuilder::extension). The
//! parser runs it when the rule reaches that point, handing it an [`ExtensionContext`]: a small
//! window onto the token stream and the tree being built. The context is a trait defined here, so
//! this crate does not depend on the parser; the parser implements it.
//!
//! An extension cannot start a rule, because a construct is chosen by its first words. It can only
//! continue one, so a form still begins with a word or symbol the dispatcher can see.
//!
//! ```
//! use chronicle_parser::extension::{ExtensionContext, ExtensionFailed, ParserExtension};
//! use chronicle_parser::operator_form::Symbol;
//!
//! /// Accepts `( ... )` with anything inside, balanced.
//! #[derive(Debug)]
//! struct Balanced;
//!
//! impl ParserExtension for Balanced {
//!     fn parse(&self, cx: &mut dyn ExtensionContext) -> Result<(), ExtensionFailed> {
//!         if !cx.at_symbol(0, &Symbol::LParen) {
//!             return Err(cx.expected("`(`"));
//!         }
//!         let mut depth = 0usize;
//!         while !cx.at_end() {
//!             if cx.at_symbol(0, &Symbol::LParen) {
//!                 depth += 1;
//!             } else if cx.at_symbol(0, &Symbol::RParen) {
//!                 depth -= 1;
//!             }
//!             cx.bump()?;
//!             if depth == 0 {
//!                 return Ok(());
//!             }
//!         }
//!         Err(cx.expected("`)`"))
//!     }
//! }
//! ```

use crate::names::{Name, NodeName};
use crate::operator_form::Symbol;
use crate::spec::Primitive;
use std::fmt;
use std::sync::Arc;

/// An extension gave up. The reason was recorded through the context
/// ([`ExtensionContext::expected`]) so the parser can report it where it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtensionFailed;

/// What an extension can see and do while parsing.
pub trait ExtensionContext {
    /// Whether no tokens are left.
    fn at_end(&self) -> bool;

    /// The text of the token `offset` places ahead (0 is the next), or `None` past the end.
    fn peek_text(&self, offset: usize) -> Option<&str>;

    /// Whether the token `offset` ahead is the word `word`, compared without regard to case.
    fn at_word(&self, offset: usize, word: &str) -> bool;

    /// Whether the token `offset` ahead is `symbol`.
    fn at_symbol(&self, offset: usize, symbol: &Symbol) -> bool;

    /// Consume the next token, which is not a word: punctuation or a literal keeps its kind. A
    /// word's kind is the grammar's choice (D91), so a word fails here, as does the end of input;
    /// consume a word with [`bump_keyword`](Self::bump_keyword). Return the failure to give up.
    fn bump(&mut self) -> Result<(), ExtensionFailed>;

    /// Consume the next word as a keyword of the construct, whether or not it is reserved. Any
    /// other token, or the end of input, fails expecting a word, as a hook's `bump_keyword` does.
    /// Return the failure to give up.
    fn bump_keyword(&mut self) -> Result<(), ExtensionFailed>;

    /// Open a node of the dialect's own kind. Close it with [`finish_node`](Self::finish_node).
    fn start_node(&mut self, node: &NodeName);

    fn finish_node(&mut self);

    /// Parse one of the grammar's building blocks (an expression, a query, a data type).
    fn parse(&mut self, primitive: Primitive) -> Result<(), ExtensionFailed>;

    /// Report that `what` was expected at the next token, and return the marker to fail with.
    fn expected(&mut self, what: &str) -> ExtensionFailed;
}

/// Code that parses part of a construct.
pub trait ParserExtension: Send + Sync + fmt::Debug {
    /// Parse from the next token. On success the tokens consumed are part of the construct; on
    /// failure call [`ExtensionContext::expected`] (or return the failure of a nested parse).
    fn parse(&self, cx: &mut dyn ExtensionContext) -> Result<(), ExtensionFailed>;
}

/// A registered extension.
#[derive(Clone)]
pub struct ExtensionSlot {
    pub name: Name,
    pub extension: Arc<dyn ParserExtension>,
}

impl fmt::Debug for ExtensionSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtensionSlot")
            .field("name", &self.name)
            .field("extension", &self.extension)
            .finish()
    }
}

/// Two slots are equal when they are the same registration: the same name and the same code.
impl PartialEq for ExtensionSlot {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && Arc::ptr_eq(&self.extension, &other.extension)
    }
}

impl Eq for ExtensionSlot {}
