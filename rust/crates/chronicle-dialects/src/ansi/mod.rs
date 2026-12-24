//! ANSI SQL (ISO/IEC 9075). The other built-in dialects extend nothing and register those of its hooks
//! that fit them (D74).
//!
//! `ansi` is built with the same API as any dialect: it states its lexing, declares its words,
//! names, types and operators, and registers one hook per construct. A dialect that wants all of
//! it extends [`dialect`]; one that wants some of it registers the hooks it needs, each a public
//! type here.
//!
//! | Module | What it holds |
//! |---|---|
//! | `lexical`, `words`, `types`, `operators` | the data: tokens, words, type names, operator levels |
//! | `query` | [`Query`] (`WITH`, and what follows a set operation), [`Select`], [`ParenthesizedQuery`] |
//! | `clauses` | `SELECT`'s clauses, [`From`] to [`Fetch`] |
//! | `window` | [`Over`] and the `WINDOW` clause, [`Window`] |
//! | `tables` | [`DerivedTable`] and [`Join`] |
//! | `expressions` | [`Parenthesized`], [`Cast`], [`Case`] and the other forms |
//! | `data_statements`, `schema_statements` | `INSERT` to `MERGE`; `CREATE`, `DROP`, `ALTER TABLE` |
//! | `parts` | what several of them share |

pub(crate) mod clauses;
pub(crate) mod data_statements;
pub(crate) mod expressions;
mod lexical;
mod non_reserved;
mod operators;
pub(crate) mod parts;
pub(crate) mod query;
pub(crate) mod schema_statements;
pub(crate) mod tables;
mod types;
pub(crate) mod window;
pub(crate) mod words;

pub use clauses::{Fetch, From, GroupBy, Having, Limit, OrderBy, Where};
pub use data_statements::{Delete, Insert, Merge, Update};
pub use expressions::{
    ArrayLiteral, Case, Cast, Exists, Extract, Interval, Overlay, Parenthesized, Position,
    Quantified, StructLiteral, Substring, Trim, TypedLiteral,
};
pub use operators::OperatorLevel;
pub use query::{ParenthesizedQuery, Query, Select};
pub use schema_statements::{AlterTable, Create, Drop};
pub use tables::{DerivedTable, Join};
pub use window::{Over, Window};

use chronicle_authoring::hook::{After, First};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::Separator;
use chronicle_authoring::{Dialect, Fold, Keyword};
use std::sync::LazyLock;

/// The ANSI dialect. Cheap to call: it is built once.
pub fn dialect() -> Dialect {
    static ANSI: LazyLock<Dialect> = LazyLock::new(build);
    ANSI.clone()
}

fn build() -> Dialect {
    let builder = Dialect::builder("ansi", lexical::lexical())
        .fold(Fold::Upper)
        .name_parts(3)
        .separator(Separator::Terminator(Symbol::Semicolon))
        .alias_word(Keyword::As)
        .set_quantifiers([Keyword::All, Keyword::Distinct])
        // `f(SELECT 1)`, in any call: it is more than the standard has.
        .query_arguments()
        .unicode_escape_word(Keyword::Uescape)
        .clause_words(words::clause_words());
    let builder = words::declare_literal_words(types::declare(words::declare(builder)));
    operators::declare(builder)
        .query(Query)
        .query_term(Select)
        .query_term(ParenthesizedQuery)
        .clause::<Select>(From, First)
        .clause::<Select>(Where, After(From))
        .clause::<Select>(GroupBy, After(Where))
        .clause::<Select>(Having, After(GroupBy))
        .clause::<Select>(Window, After(Having))
        .clause::<Select>(OrderBy, After(Window))
        .clause::<Select>(Limit, After(OrderBy))
        .clause::<Select>(Fetch, After(Limit))
        .table_factor(DerivedTable)
        .join(Join)
        .expression(Parenthesized)
        .expression(Cast)
        .expression(Case)
        .expression(Extract)
        .expression(Trim)
        .expression(Substring)
        .expression(Position)
        .expression(Overlay)
        .expression(Quantified)
        .expression(Exists)
        .expression(Interval)
        .expression(TypedLiteral)
        .expression(ArrayLiteral)
        .expression(StructLiteral)
        .infix(OperatorLevel::Cast, Over)
        .statement(Create)
        .statement(Drop)
        .statement(AlterTable)
        .statement(Insert)
        .statement(Update)
        .statement(Delete)
        .statement(Merge)
        .build()
        .unwrap_or_else(|error| unreachable!("the ansi dialect is valid: {error}"))
}

/// A word that `ansi` declares and that is no SQL:2023 reserved word, both checked while the
/// program compiles.
macro_rules! word {
    ($text:literal) => {{
        const WORD: chronicle_authoring::operator_form::Word = {
            assert!(
                $crate::ansi::words::is_declared($text),
                "`ansi` does not declare this word: see `ansi::words`"
            );
            chronicle_authoring::operator_form::Word::from_static($text)
        };
        WORD
    }};
}
use word;
