//! PostgreSQL: what it adds to ANSI, in part.
//!
//! - unquoted names fold to lower case ([`Fold::Lower`]), so `Orders` and `orders` are one table,
//! - `LIMIT`, `RETURNING` and `TABLE` are reserved (its documentation, Appendix C),
//! - it has every literal word of `ansi`'s but `CURRENT_PATH`,
//! - `$1`, `$2` parameters,
//! - `$tag$...$tag$` and `$$...$$` strings,
//! - the `!=` comparison,
//! - statements and query terms, one hook per construct, each a public type here:
//!
//! | Module | What it holds |
//! |---|---|
//! | `queries` | [`Values`] and [`Table`], which stand where a `SELECT` does; its own [`Fetch`] |
//! | `indexes` | [`CreateIndex`], [`DropIndexConcurrently`], [`AlterIndex`] |
//! | `routines` | [`CreateFunction`], [`DropFunction`], [`Do`], [`Call`] |
//! | `triggers` | [`CreateTrigger`], [`DropTrigger`] |
//! | `sequences` | [`CreateSequence`], [`AlterSequence`] |
//! | `objects` | [`CreateSchema`], [`CreateExtension`], [`CreateMaterializedView`], [`CreateType`], [`CreateDomain`], [`CommentOn`] |
//! | `access` | [`Grant`], [`Revoke`], [`CreatePolicy`] |
//! | `settings`, `transactions` | [`Set`], [`Show`]; [`Begin`], [`Commit`], [`Rollback`], [`Savepoint`] |
//! | `tables`, `explain` | [`Truncate`], [`Analyze`], [`Copy`](struct@Copy); [`Explain`] |
//! | `words`, `parts` | the words they read, and what several of them share |
//!
//! The body of a function or a `DO` is one string that nothing reads yet (D80), and none of these
//! constructs is lowered yet: each counts as syntax of the dialect that is not checked.
//!
//! Its lexing is stated in full in [`lexical`], each choice from the classification matrix in
//! `research-q2-sql-clause-5.md` §3 (sources PG-LEX, PostgreSQL 19 §4.1, and PG-SCAN, `scan.l`).
//!
//! The ANSI grammar already reads `x::type` casts, PostgreSQL type names such as `bigserial`,
//! `timestamptz` and `jsonb`, `DROP ... IF EXISTS` and `CREATE OR REPLACE VIEW`; the fixture
//! (`tests/postgres.sql`) holds that to account. Not covered yet: what Postgres adds inside `ansi`'s
//! statements (`ON CONFLICT`, `ALTER TABLE ... OWNER TO`, array subscripts), procedures, and the rows
//! after `COPY ... FROM stdin` in a dump.
//!
//! ```
//! let postgres = chronicle_dialects::postgres::dialect();
//! let parsed = chronicle_authoring::parse("SELECT $$it's$$, a::int FROM t WHERE id = $1", &postgres);
//! assert!(parsed.errors().is_empty());
//! ```

mod access;
mod explain;
mod indexes;
mod objects;
mod parts;
mod queries;
mod routines;
mod sequences;
mod settings;
mod tables;
mod transactions;
mod triggers;
mod words;

pub use access::{CreatePolicy, Grant, Revoke};
pub use explain::Explain;
pub use indexes::{AlterIndex, CreateIndex, DropIndexConcurrently};
pub use objects::{
    CommentOn, CreateDomain, CreateExtension, CreateMaterializedView, CreateSchema, CreateType,
};
pub use queries::{Fetch, Table, Values};
pub use routines::{Call, CreateFunction, Do, DropFunction};
pub use sequences::{AlterSequence, CreateSequence};
pub use settings::{Set, Show};
pub use tables::{Analyze, Copy, Truncate};
pub use transactions::{Begin, Commit, Rollback, Savepoint};
pub use triggers::{CreateTrigger, DropTrigger};

use crate::ansi::{self, OperatorLevel};
use chronicle_authoring::lexical::{
    BlockComment, CharsetIntroducers, DigitLedRun, DigitSeparators, DollarSign, Escapes,
    IdentifierContent, IdentifierPrefix, LeadingUnderscore, LengthMultipliers, LineComment, Names,
    NumberForms, PointNumbers, RadixIntegers, Repertoire, StringContent, StringContinuation,
    Whitespace,
};
use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::operators::Operator;
use chronicle_authoring::{
    Dialect, DollarQuotes, Fold, IdentifierQuote, Keyword, LexicalConfig, ParameterStyles,
    StringPrefix,
};
use std::sync::LazyLock;

/// The PostgreSQL dialect. Cheap to call: it is built once.
pub fn dialect() -> Dialect {
    static POSTGRES: LazyLock<Dialect> = LazyLock::new(build);
    POSTGRES.clone()
}

/// PostgreSQL's lexical choices. Item IDs are those of `research-q2-sql-clause-5.md` §4.1.
#[allow(
    clippy::expect_used,
    reason = "invariant: each symbol and prefix below is a literal that `custom` and `new` accept"
)]
pub fn lexical() -> LexicalConfig {
    let prefix = |text: &str, content, escapes| {
        StringPrefix::new(text, content, escapes).expect("a valid prefix")
    };
    LexicalConfig {
        symbols: vec![
            // S5 `:` (array slices), S6 `?` (an operator character), S7 `[` `]`, D4 `->`, and the
            // `!=` operator. S10 `{` `}` and D9 `{-` `-}` are no tokens of PostgreSQL's.
            Symbol::custom(":").expect("a standard token"),
            Symbol::custom("?").expect("a standard token"),
            Symbol::LBracket,
            Symbol::RBracket,
            Symbol::Arrow,
            Symbol::BangEq,
        ],
        identifier_quotes: vec![IdentifierQuote::DoubleQuote],
        // L1: PostgreSQL 19 has no `standard_conforming_strings = off`: `''` only.
        string_escapes: Escapes::Doubled,
        // L2: PG-LEX 4.1.2.1, and `scan.l`, whose gap between parts allows `{comment}`, a `--`
        // comment only: narrower than the standard, which also allows `/* */`.
        string_continuation: StringContinuation::AcrossLineComments,
        // L4 `N'..'`, L6 `X'..'` (a bit string, lexically one token), L5 `U&'..'`.
        // `E'..'` is an escape string: backslash escapes belong to it, and `string_escapes` stays
        // the rule for unprefixed strings (PG-LEX 4.1.2.2).
        string_prefixes: vec![
            prefix("N", StringContent::Text, Escapes::Doubled),
            prefix("X", StringContent::Hex, Escapes::Doubled),
            prefix("U&", StringContent::UnicodeEscapes, Escapes::Doubled),
            prefix("E", StringContent::Text, Escapes::DoubledOrBackslash),
        ],
        // N6 `U&"x"` (PG-LEX 4.1.1).
        identifier_prefixes: vec![
            IdentifierPrefix::new("U&", IdentifierContent::UnicodeEscapes).expect("a valid prefix"),
        ],
        // L3: `_x'..'` is the name `_x` then a string, the `type 'string'` form.
        charset_introducers: CharsetIntroducers::Absent,
        dollar_quotes: DollarQuotes::Strings,
        // P4: comments nest (PG-LEX 4.1.5).
        block_comments: BlockComment::Nested,
        line_comments: LineComment::AnyFollower,
        // P1: only ASCII whitespace; every byte from 0x80 is a name byte (PG-SCAN `ident_cont`).
        whitespace: Whitespace::Ascii,
        // S11: `$` continues a name (PG-LEX 4.1.1).
        dollar_sign: DollarSign::WordCharacter,
        names: Names {
            repertoire: Repertoire::AnyNonAscii,
            leading_underscore: LeadingUnderscore::Allowed,
        },
        numbers: NumberForms {
            // L7: `.5` and `5.` (PG-LEX 4.1.2.6).
            leading_point: PointNumbers::Number,
            trailing_point: PointNumbers::Number,
            // L9, L10, L11: PostgreSQL 16 and later.
            radix_integers: RadixIntegers::HexOctalBinary,
            digit_separators: DigitSeparators::Underscore,
            // L12: `10K` is trailing junk after a number.
            length_multipliers: LengthMultipliers::Absent,
            // L13: PostgreSQL 15 and later reject trailing junk (PG-SCAN `integer_junk`).
            digit_led_run: DigitLedRun::Error,
        },
        parameters: ParameterStyles {
            dollar_number: true,
            colon_name: false,
            question_mark: false,
        },
        word_prefixes: Vec::new(),
    }
}

fn build() -> Dialect {
    let builder = Dialect::builder("postgres", lexical()).extends(&ansi::dialect());
    words::declare(builder)
        // `TABLE t` is a query, so `(table)` cannot be a column in brackets.
        .reserve(["LIMIT", "RETURNING", "TABLE"].map(Word::other))
        // Reserved by the standard, but no word of PostgreSQL's (its documentation, Appendix C).
        .without_literal_words([Keyword::CurrentPath])
        .fold(Fold::Lower)
        .default_schema("public")
        .operator(OperatorLevel::Comparison, Operator::infix(Symbol::BangEq))
        .replace::<ansi::Fetch>(Fetch)
        .query_term(Values)
        .query_term(Table)
        .statement(CreateIndex)
        .statement(DropIndexConcurrently)
        .statement(AlterIndex)
        .statement(CreateFunction)
        .statement(DropFunction)
        .statement(Do)
        .statement(Call)
        .statement(CreateTrigger)
        .statement(DropTrigger)
        .statement(CreateSequence)
        .statement(AlterSequence)
        .statement(CreateSchema)
        .statement(CreateExtension)
        .statement(CreateMaterializedView)
        .statement(CreateType)
        .statement(CreateDomain)
        .statement(CommentOn)
        .statement(Grant)
        .statement(Revoke)
        .statement(CreatePolicy)
        .statement(Set)
        .statement(Show)
        .statement(Begin)
        .statement(Commit)
        .statement(Rollback)
        .statement(Savepoint)
        .statement(Truncate)
        .statement(Analyze)
        .statement(Copy)
        .statement(Explain)
        .build()
        .unwrap_or_else(|error| unreachable!("the postgres dialect is valid: {error}"))
}

#[cfg(test)]
mod tests {
    use super::dialect;
    use chronicle_authoring::{Dialect, Fold, Lexer, SourceText, TokenKind};

    fn kinds(source: &str, dialect: &Dialect) -> Vec<TokenKind> {
        Lexer::new(
            SourceText::try_from(source).unwrap(),
            dialect.lexical().clone(),
        )
        .map(|token| token.kind())
        .collect()
    }

    #[test]
    fn unquoted_names_fold_to_lower_case() {
        assert_eq!(dialect().name_rules().fold(), Fold::Lower);
    }

    #[test]
    fn unqualified_names_are_in_the_public_schema() {
        assert_eq!(dialect().name_rules().default_schema(), Some("public"));
        assert_eq!(dialect().name_rules().name_parts(), 3);
    }

    #[test]
    fn a_dollar_quoted_string_is_a_string_here_and_not_in_ansi_sql() {
        let source = "$a$x$a$";
        assert_eq!(kinds(source, &dialect()), [TokenKind::String]);
        assert!(!kinds(source, &crate::ansi::dialect()).contains(&TokenKind::String));
    }

    #[test]
    fn dollar_number_parameters_are_parameters() {
        assert_eq!(kinds("$1", &dialect()), [TokenKind::Parameter]);
    }
}
