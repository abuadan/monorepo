//! PostgreSQL, stated in full (D74): it extends no dialect and has what `build` lists. The reference is
//! the grammar of PostgreSQL 19 (`gram.y`, `kwlist.h`, `scan.l`); `checks/README.md` says how the
//! dialect is compared with it, and `tests/lists/` holds what it still accepts wrongly (D86).
//!
//! Its hooks are `ansi`'s where Postgres has every form of them, and its own elsewhere, each a public
//! type here:
//!
//! | Module | What it holds |
//! |---|---|
//! | `queries` | [`Values`] and [`Table`], which stand where a `SELECT` does; [`Fetch`] |
//! | `joins` | [`Join`], whose condition is not optional; [`UserTable`], until functions are read in a `FROM` |
//! | `expressions` | [`In`], [`Quantified`], [`QuantifiedLike`], [`Position`], [`Trim`], [`Interval`], [`TypedLiteral`], [`CurrentTime`], [`Exists`], [`QueryCall`], [`KeywordCall`] |
//! | `definitions` | [`Create`], where a column needs a type, and [`AlterTable`] |
//! | `rows` | [`Insert`], [`Update`], [`Merge`] |
//! | `indexes` | [`CreateIndex`], [`DropIndexConcurrently`], [`AlterIndex`] |
//! | `routines` | [`CreateFunction`], [`DropFunction`], [`Do`], [`Call`] |
//! | `triggers` | [`CreateTrigger`], [`DropTrigger`] |
//! | `sequences` | [`CreateSequence`], [`AlterSequence`] |
//! | `objects` | [`CreateSchema`], [`CreateExtension`], [`CreateMaterializedView`], [`CreateType`], [`CreateDomain`], [`CommentOn`] |
//! | `access` | [`Grant`], [`Revoke`], [`CreatePolicy`] |
//! | `settings`, `transactions` | [`Set`], [`Show`]; [`Begin`], [`Commit`], [`Rollback`], [`Savepoint`] |
//! | `tables`, `explain` | [`Truncate`], [`Analyze`], [`Copy`](struct@Copy); [`Explain`] |
//! | `words` | every keyword, with the places where it is a name |
//! | `operators`, `types` | the precedence levels ([`OperatorLevel`]) and the set operators; the types with a known meaning |
//! | `unsupported` | what is known not to be read yet, which gives a warning (D93) |
//! | `parts` | what several of them share |
//!
//! The body of a function or a `DO` is one string that nothing reads yet (D80), and none of the
//! statements that only Postgres has is lowered yet: each counts as syntax of the dialect that is not
//! checked.
//!
//! Its lexing is stated in full in [`lexical`], each choice from the classification matrix in
//! `research-q2-sql-clause-5.md` §3 (sources PG-LEX, PostgreSQL 19 §4.1, and PG-SCAN, `scan.l`).
//!
//! Not covered yet: what M20-20 and M20-32 list, procedures, and the rows after `COPY ... FROM stdin` in
//! a dump. What `unsupported` lists of that gives a warning; the rest is a syntax error.
//!
//! ```
//! let postgres = chronicle_dialects::postgres::dialect();
//! let parsed = chronicle_authoring::parse("SELECT $$it's$$, a::int FROM t WHERE id = $1", &postgres);
//! assert!(parsed.errors().is_empty());
//! ```

mod access;
mod definitions;
mod explain;
mod expressions;
mod indexes;
mod joins;
mod objects;
mod operators;
mod parts;
mod queries;
mod routines;
mod rows;
mod sequences;
mod settings;
mod tables;
mod transactions;
mod triggers;
mod types;
mod unsupported;
mod words;

pub use access::{CreatePolicy, Grant, Revoke};
pub use definitions::{AlterTable, Create};
pub use explain::Explain;
pub use expressions::{
    CurrentTime, Exists, In, Interval, KeywordCall, Position, Quantified, QuantifiedLike,
    QueryCall, Trim, TypedLiteral,
};
pub use indexes::{AlterIndex, CreateIndex, DropIndexConcurrently};
pub use joins::{Join, UserTable};
pub use objects::{
    CommentOn, CreateDomain, CreateExtension, CreateMaterializedView, CreateSchema, CreateType,
};
pub use operators::OperatorLevel;
pub use queries::{Fetch, Table, Values};
pub use routines::{Call, CreateFunction, Do, DropFunction};
pub use rows::{Insert, Merge, Update};
pub use sequences::{AlterSequence, CreateSequence};
pub use settings::{Set, Show};
pub use tables::{Analyze, Copy, Truncate};
pub use transactions::{Begin, Commit, Rollback, Savepoint};
pub use triggers::{CreateTrigger, DropTrigger};

use crate::ansi;
use chronicle_authoring::hook::{After, First};
use chronicle_authoring::lexical::{
    BlockComment, CharsetIntroducers, DigitLedRun, DigitSeparators, DollarSign, Escapes,
    IdentifierContent, IdentifierPrefix, LeadingUnderscore, LengthMultipliers, LineComment, Names,
    NumberForms, PointNumbers, RadixIntegers, Repertoire, StringContent, StringContinuation,
    SurrogatePairs, Whitespace,
};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::Separator;
use chronicle_authoring::{
    DeclaredParameter, Dialect, DollarQuotes, Fold, HexStrings, IdentifierQuote, Keyword,
    LexicalConfig, NameDepth, ParameterStyles, StringPrefix,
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
            // Operators of `scan.l` that nothing reads yet (`unsupported`).
            Symbol::Contains,
            Symbol::ContainedBy,
            Symbol::LongArrow,
            Symbol::custom("#>>").expect("a standard token"),
            Symbol::BitNot,
            Symbol::custom("~*").expect("a standard token"),
            Symbol::custom("!~").expect("a standard token"),
            Symbol::custom("!~*").expect("a standard token"),
        ],
        identifier_quotes: vec![IdentifierQuote::DoubleQuote],
        // L1: PostgreSQL 19 has no `standard_conforming_strings = off`: `''` only.
        string_escapes: Escapes::Doubled,
        // L2: PG-LEX 4.1.2.1, and `scan.l`, whose gap between parts allows `{comment}`, a `--`
        // comment only: narrower than the standard, which also allows `/* */`.
        string_continuation: StringContinuation::AcrossLineComments,
        // L4 `N'..'`, L6 `X'..'` (a bit string, lexically one token), L5 `U&'..'`, where a
        // surrogate pair is one character (PG-LEX 4.1.2.3).
        // `E'..'` is an escape string: backslash escapes belong to it, and `string_escapes` stays
        // the rule for unprefixed strings (PG-LEX 4.1.2.2).
        string_prefixes: vec![
            prefix("N", StringContent::Text, Escapes::Doubled),
            prefix("X", StringContent::Hex, Escapes::Doubled),
            prefix(
                "U&",
                StringContent::UnicodeEscapes(SurrogatePairs::OneCharacter),
                Escapes::Doubled,
            ),
            prefix("E", StringContent::Text, Escapes::DoubledOrBackslash),
        ],
        // N6 `U&"x"`, with surrogate pairs as in strings (PG-LEX 4.1.1).
        identifier_prefixes: vec![
            IdentifierPrefix::new(
                "U&",
                IdentifierContent::UnicodeEscapes(SurrogatePairs::OneCharacter),
            )
            .expect("a valid prefix"),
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
        parameters: ParameterStyles::from([DeclaredParameter::DollarNumber]),
        word_prefixes: Vec::new(),
    }
}

fn build() -> Dialect {
    let builder = Dialect::builder("postgres", lexical())
        .separator(Separator::Terminator(Symbol::Semicolon))
        .fold(Fold::Lower)
        .default_schema("public")
        // `catalog.schema.table`; a schema is one name, and a setting any number (`any_name`,
        // `var_name`).
        .name_parts(3)
        .name_depth(NameDepth::UnqualifiedSchema)
        .hex_strings(HexStrings::AnyDigits)
        .unicode_escape_word(Keyword::Uescape)
        .alias_word(Keyword::As)
        .set_quantifiers([Keyword::All, Keyword::Distinct]);
    let builder = operators::declare(types::declare(words::declare(builder)));
    crate::unsupported::declare(builder, unsupported::LISTED)
        .query(ansi::Query)
        .query_term(ansi::Select)
        .query_term(ansi::ParenthesizedQuery)
        .query_term(Values)
        .query_term(Table)
        .clause::<ansi::Select>(ansi::From, First)
        .clause::<ansi::Select>(ansi::Where, After(ansi::From))
        .clause::<ansi::Select>(ansi::GroupBy, After(ansi::Where))
        .clause::<ansi::Select>(ansi::Having, After(ansi::GroupBy))
        .clause::<ansi::Select>(ansi::Window, After(ansi::Having))
        .clause::<ansi::Select>(ansi::OrderBy, After(ansi::Window))
        .clause::<ansi::Select>(ansi::Limit, After(ansi::OrderBy))
        .clause::<ansi::Select>(Fetch, After(ansi::Limit))
        .table_factor(ansi::DerivedTable)
        .table_factor(UserTable)
        .join(Join)
        .expression(ansi::Parenthesized)
        .expression(ansi::Cast)
        .expression(ansi::Case)
        .expression(ansi::Extract)
        .expression(ansi::Substring)
        .expression(ansi::Overlay)
        .expression(ansi::ArrayLiteral)
        .expression(Trim)
        .expression(Interval)
        .expression(TypedLiteral)
        .expression(CurrentTime)
        .expression(Exists)
        .expression(QueryCall)
        .expression(KeywordCall)
        .prefix(OperatorLevel::Predicate, Position)
        .infix(OperatorLevel::Predicate, In)
        .infix(OperatorLevel::Predicate, QuantifiedLike)
        .infix(OperatorLevel::Comparison, Quantified)
        .infix(OperatorLevel::Cast, ansi::Over)
        .statement(Create)
        .statement(ansi::Drop)
        .statement(AlterTable)
        .statement(Insert)
        .statement(Update)
        .statement(ansi::Delete)
        .statement(Merge)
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
            dialect.checked_lexical(),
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
