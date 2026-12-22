//! Public entry point for the Chronicle SQL tooling.
//!
//! This crate is the top of the stack. It re-exports the dialect-writing API
//! (`chronicle-authoring`) with the owned AST ([`ast`]), the [`catalog`], the [`binder`] and the
//! built-in [`dialects`]. A dialect is built from the writing API alone.
//! This one adds a `QUALIFY` clause, a `@stage` table source and a `|>` operator level, and parses
//! with them:
//!
//! ```
//! use chronicle::operator_form::{Symbol, Word};
//! use chronicle::{name, node_name};
//! use chronicle::operators::{Assoc, Level, LevelPlacement, Operator};
//! use chronicle::spec::{self, Anchor, ClauseSpec, NodeRef, Role, SourceSpec};
//! use chronicle::dialects::ansi::{self, OperatorLevel};
//! use chronicle::{Dialect, LexicalConfig, parse};
//!
//! // A dialect states its whole lexing. This one reads `|>` too, makes `@` a word prefix (so
//! // `@stage` is one token), and takes `ansi`'s other choices.
//! let base = ansi::dialect().lexical().clone();
//! let lexical = LexicalConfig {
//!     symbols: [base.symbols.clone(), vec![Symbol::PipeForward]].concat(),
//!     word_prefixes: vec![Symbol::At],
//!     ..base
//! };
//! let acme = Dialect::builder("acme", lexical)
//!     .extends(&ansi::dialect())
//!     .reserve([Word::other("QUALIFY")])
//!     .token_form(name!("stage"), Symbol::At)
//!     .table_source(SourceSpec::new(
//!         name!("stage_reference"),
//!         NodeRef::Private(node_name!("StageReference")),
//!         spec::token(name!("stage")),
//!     ))
//!     .select_clause::<ansi::Select>(ClauseSpec::new(
//!         name!("qualify"),
//!         Anchor::After(ansi::Having.into()),
//!         NodeRef::Role(Role::WindowFilter),
//!         spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
//!     ))
//!     .operator_level(
//!         Level::new(name!("pipe"), Assoc::Left, [Operator::infix(Symbol::PipeForward)]),
//!         LevelPlacement::LooserThan(OperatorLevel::Additive.into()),
//!     )
//!     .build()?;
//!
//! let parsed = parse("SELECT a FROM @stage QUALIFY a > 1", &acme)
//!     .into_result()
//!     .map_err(|e| e.to_string())?;
//! assert!(parsed.errors().is_empty());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

pub use chronicle_authoring::*;

/// The owned AST and `lower`, which builds it from a parse. Equality and hashing ignore spans.
pub use chronicle_ast as ast;
/// The binder, which resolves names in a statement against a catalog.
pub use chronicle_binder as binder;
/// The catalog of tables and columns a query is bound against.
pub use chronicle_catalog as catalog;
/// The built-in dialects and their registry.
pub use chronicle_dialects as dialects;
