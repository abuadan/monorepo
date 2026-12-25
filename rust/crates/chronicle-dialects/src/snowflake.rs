//! Snowflake, stated in full (D74): it extends no other dialect and has what `build` and
//! `hooks` list. The reference is
//! Snowflake's documentation, docs.snowflake.com/en. **The dialect is not verified**: Snowflake publishes
//! no grammar and has no database to run here, so nothing has checked it but a reading of those pages.
//! Each construct names its page, "not verified" marks what no page settles, and
//! `tests/snowflake_rules.rs` and `tests/lists/` hold what was decided.
//!
//! It is still small: it has the constructs `ansi` also has, `QUALIFY` (a clause after `HAVING`) and
//! `@stage` (a table in a `FROM`). SQL it does not have yet is a warning if `unsupported` lists it (D93),
//! and a syntax error otherwise. Its hooks are `ansi`'s where
//! Snowflake has every form of them, and its own elsewhere, each a public type here:
//!
//! | Module | What it holds |
//! |---|---|
//! | `queries` | [`Query`], with no hint in a `WITH`; [`Join`], whose condition is optional; [`Limit`] and [`Fetch`], of constants |
//! | `expressions` | [`In`], [`Quantified`], [`QuantifiedLike`], [`Exists`], [`Position`], [`Interval`], [`TypedLiteral`], [`Over`] |
//! | `statements` | [`Create`], [`Drop`], [`AlterTable`], [`Insert`], [`Update`], [`Delete`], [`Merge`] |
//! | `words` | the words of "Reserved & limited keywords", with the places where each is a name |
//! | `operators`, `types` | the precedence levels ([`OperatorLevel`]) and the set operators; the types with a known meaning |
//! | `unsupported` | what is known not to be read yet, which gives a warning (D93) |
//!
//! A row in brackets, `(a, b)`, is documented before `IN` and in its list. `ansi`'s
//! [`Parenthesized`](ansi::Parenthesized) reads one wherever an expression stands: not verified. So is
//! a query as the argument of any function, without brackets of its own (`f(SELECT 1)`).
//!
//! Its lexing is stated in full in [`lexical`], each choice from the classification matrix in
//! `research-q2-sql-clause-5.md` §3 and the Snowflake corroboration. A choice that rests only on
//! Snowflake's editor grammar is marked unverified, and the lexical fixture
//! (`tests/lexical.rs`) names the worksheet query that would confirm it.

mod expressions;
mod operators;
mod queries;
mod statements;
mod types;
mod unsupported;
mod words;

pub use expressions::{
    Exists, In, Interval, Over, Position, Quantified, QuantifiedLike, TypedLiteral,
};
pub use operators::OperatorLevel;
pub use queries::{Fetch, Join, Limit, Query};
pub use statements::{AlterTable, Create, Delete, Drop, Insert, Merge, Update};

use crate::ansi;
use chronicle_authoring::hook::{After, First};
use chronicle_authoring::lexical::{
    BlockComment, CharsetIntroducers, DigitLedRun, DigitSeparators, DollarSign, Escapes,
    LeadingUnderscore, LengthMultipliers, LineComment, Names, NumberForms, PointNumbers,
    RadixIntegers, Repertoire, StringContent, StringContinuation, Whitespace,
};
use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::spec::{self, Anchor, ClauseSpec, NodeRef, Role, Separator, SourceSpec};
use chronicle_authoring::{
    Dialect, DollarQuotes, Fold, HexStrings, IdentifierQuote, Keyword, LexicalConfig, NameDepth,
    ParameterStyles, StringPrefix, name, node_name,
};
use std::num::NonZeroU8;
use std::sync::LazyLock;

/// The Snowflake dialect. Cheap to call: it is built once.
pub fn dialect() -> Dialect {
    static SNOWFLAKE: LazyLock<Dialect> = LazyLock::new(build);
    SNOWFLAKE.clone()
}

/// Snowflake's lexical choices. Item IDs are those of `research-q2-sql-clause-5.md` §4.1; sources
/// are Snowflake's documentation (SF-*) and, marked unverified, its editor grammar
/// (`research-q2-snowflake-corroboration.md` §5).
#[allow(
    clippy::expect_used,
    reason = "invariant: each symbol and prefix below is a literal that `custom` and `new` accept"
)]
pub fn lexical() -> LexicalConfig {
    let symbol = |text: &str| Symbol::custom(text).expect("a standard token");
    LexicalConfig {
        symbols: vec![
            // S5 `:` (`col:path`), S6 `?`, S7 `[` `]`, S10 `{` `}` (object constants), D4 `->`
            // (lambdas, SF-FILTER), D9 `{-` `-}` (SF-MR), and the `!=` operator (SF-OPS). `:` is
            // a plain symbol, not a word prefix: `:id` (a bind variable) and `src:field` (path
            // access) are told apart by the grammar (D91).
            symbol(":"),
            symbol("?"),
            Symbol::LBracket,
            Symbol::RBracket,
            symbol("{"),
            symbol("}"),
            Symbol::Arrow,
            symbol("{-"),
            symbol("-}"),
            Symbol::BangEq,
        ],
        identifier_quotes: vec![IdentifierQuote::DoubleQuote],
        // L1: backslash escapes in single-quoted strings (SF-TEXT).
        string_escapes: Escapes::DoubledOrBackslash,
        // L2: unverified (editor grammar): `'a'` newline `'b'` is two strings.
        string_continuation: StringContinuation::Absent,
        // L6 `X'..'` (verified from the docs' examples). L4 `N'..'` and L5 `U&'..'` are absent,
        // L4 unverified: the docs never mention it.
        string_prefixes: vec![
            StringPrefix::new("X", StringContent::Hex, Escapes::Doubled).expect("a valid prefix"),
        ],
        // N6: no `U&"x"`; Snowflake has no `&` operator.
        identifier_prefixes: Vec::new(),
        // L3: absent, unverified: the docs never mention it.
        charset_introducers: CharsetIntroducers::Absent,
        dollar_quotes: DollarQuotes::Strings,
        // P4: comments do not nest (verified).
        block_comments: BlockComment::Flat,
        // P2: `--x` is a comment (editor grammar, agreeing with the docs' examples).
        line_comments: LineComment::AnyFollower,
        // P1: unverified (editor grammar): only ASCII whitespace.
        whitespace: Whitespace::Ascii,
        // S11: `$` in names (SF-ID).
        dollar_sign: DollarSign::WordCharacter,
        // N1: ASCII letters, digits, `_` and `$`; a leading `_` is allowed (SF-ID).
        names: Names {
            repertoire: Repertoire::Ascii,
            leading_underscore: LeadingUnderscore::Allowed,
        },
        numbers: NumberForms {
            // L7: `.5` (SF-NUM); `5.` unverified (editor grammar).
            leading_point: PointNumbers::Number,
            trailing_point: PointNumbers::Number,
            // L9 to L13, unverified (editor grammar): a digit run followed by letters is a number
            // then a name, so `0x1F` is `0` `x1F` and `1abc` is `1` `abc`.
            radix_integers: RadixIntegers::Absent,
            digit_separators: DigitSeparators::Absent,
            length_multipliers: LengthMultipliers::Absent,
            digit_led_run: DigitLedRun::NumberThenWord,
        },
        parameters: ParameterStyles::NONE,
        // `@stage` is one token, a stage reference. Declared everywhere on the assumption that `@`
        // begins nothing else in Snowflake (D91); neither that nor the prefix itself is traced to
        // a cited source in the research yet. Known gaps: `@~`, `@%t` and `@"name"` are stage
        // spellings too, and lex as an unexpected `@` followed by other tokens.
        word_prefixes: vec![Symbol::At],
    }
}

/// `database.schema.function` (sql-reference/name-resolution).
const PARTS: NonZeroU8 = NonZeroU8::new(3).unwrap();

/// The dialect with the two constructs that a `Rule` describes, on top of [`hooks`]: such a clause is
/// placed among clauses that are there already.
///
/// `SCAFFOLD(M20-03): remove when QUALIFY and @stage are hooks`. Until then the dialect is built in two
/// steps.
fn build() -> Dialect {
    Dialect::builder("snowflake", lexical())
        .extends(&hooks())
        // `@stage`, one token by the lexing above, is a stage: usable as a table in FROM.
        .token_form(name!("stage"), Symbol::At)
        .table_source(SourceSpec::new(
            name!("stage_reference"),
            NodeRef::Private(node_name!("StageReference")),
            spec::token(name!("stage")),
        ))
        // `QUALIFY <expr>` after HAVING: the shared window-filter role.
        .select_clause::<ansi::Select>(ClauseSpec::new(
            name!("qualify"),
            Anchor::After(ansi::Having.into()),
            NodeRef::Role(Role::WindowFilter),
            spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
        ))
        .build()
        .unwrap_or_else(|error| unreachable!("the snowflake dialect is valid: {error}"))
}

/// Everything of the dialect but `QUALIFY` and `@stage`.
fn hooks() -> Dialect {
    let builder = Dialect::builder("snowflake", lexical())
        .separator(Separator::Terminator(Symbol::Semicolon))
        // sql-reference/identifiers-syntax and name-resolution.
        .fold(Fold::Upper)
        .default_schema("PUBLIC")
        .name_parts(PARTS.get())
        .name_depth(NameDepth::Limited { function: PARTS })
        // "Each byte is represented by two characters" (sql-reference/binary-input-output). That an odd
        // one is refused is not verified.
        .hex_strings(HexStrings::WholeBytes)
        .alias_word(Keyword::As)
        // `COUNT(DISTINCT a)`: no function's page has `ALL` there. `UNION` has it.
        .set_quantifiers([Keyword::Distinct])
        // `SELECT func(SELECT 1)`: no page has it, and the corpus does. Not verified.
        .query_arguments();
    let builder = operators::declare(types::declare(words::declare(builder)));
    crate::unsupported::declare(builder, unsupported::LISTED)
        .query(Query)
        .query_term(ansi::Select)
        .query_term(ansi::ParenthesizedQuery)
        .clause::<ansi::Select>(ansi::From, First)
        .clause::<ansi::Select>(ansi::Where, After(ansi::From))
        .clause::<ansi::Select>(ansi::GroupBy, After(ansi::Where))
        .clause::<ansi::Select>(ansi::Having, After(ansi::GroupBy))
        .clause::<ansi::Select>(ansi::OrderBy, After(ansi::Having))
        .clause::<ansi::Select>(Limit, After(ansi::OrderBy))
        .clause::<ansi::Select>(Fetch, After(Limit))
        .table_factor(ansi::DerivedTable)
        .join(Join)
        .expression(ansi::Parenthesized)
        .expression(ansi::Cast)
        .expression(ansi::Case)
        .expression(ansi::Extract)
        .expression(Exists)
        .expression(Interval)
        .expression(TypedLiteral)
        .prefix(OperatorLevel::Predicate, Position)
        .infix(OperatorLevel::Predicate, In)
        .infix(OperatorLevel::Predicate, QuantifiedLike)
        .infix(OperatorLevel::Comparison, Quantified)
        .infix(OperatorLevel::Cast, Over)
        .statement(Create)
        .statement(Drop)
        .statement(AlterTable)
        .statement(Insert)
        .statement(Update)
        .statement(Delete)
        .statement(Merge)
        .build()
        .unwrap_or_else(|error| unreachable!("the snowflake dialect is valid: {error}"))
}

#[cfg(test)]
mod tests {
    use super::dialect;
    use crate::ansi;
    use chronicle_authoring::operator_form::Symbol;
    use chronicle_authoring::spec::{NodeRef, Role};
    use chronicle_authoring::{DollarQuotes, KeywordClass, SyntaxKind};

    #[test]
    fn a_stage_in_from_is_a_stage_name_node_around_one_prefixed_word() {
        let snowflake = dialect();
        let parsed = chronicle_authoring::parse("SELECT a FROM @stage", &snowflake)
            .into_result()
            .unwrap();
        let stage_name = parsed
            .syntax()
            .descendants()
            .find(|node| parsed.kind_name(node.kind()) == "StageName")
            .expect("a StageName node");
        assert_eq!(
            parsed.kind_name(stage_name.parent().unwrap().kind()),
            "StageReference"
        );
        let tokens: Vec<_> = stage_name
            .children_with_tokens()
            .filter_map(|element| element.into_token())
            .map(|token| (token.kind(), token.text().to_owned()))
            .collect();
        assert_eq!(tokens, [(SyntaxKind::PrefixedWord, "@stage".to_owned())]);
    }

    #[test]
    fn has_dollar_quoted_strings() {
        assert_eq!(dialect().lexical().dollar_quotes, DollarQuotes::Strings);
    }

    #[test]
    fn unqualified_names_are_in_the_public_schema() {
        assert_eq!(dialect().name_rules().default_schema(), Some("PUBLIC"));
    }

    #[test]
    fn reserves_qualify_and_declares_at_as_a_word_prefix() {
        let snowflake = dialect();
        assert_eq!(snowflake.name(), "snowflake");
        assert_eq!(
            snowflake.words().keyword_class("qualify"),
            Some(KeywordClass::Reserved)
        );
        assert!(snowflake.words().is_reserved_as_name("QUALIFY"));
        // `@` is a word prefix: lexing, stated in Snowflake's own `LexicalConfig`.
        assert_eq!(snowflake.lexical().word_prefixes, [Symbol::At]);
        // As SQL itself does.
        assert_eq!(
            snowflake.words().keyword_class("select"),
            Some(KeywordClass::Reserved)
        );
        assert_ne!(snowflake, ansi::dialect());
    }

    #[test]
    fn qualify_comes_after_having_and_the_stage_gets_private_kinds() {
        let snowflake = dialect();
        let names: Vec<_> = snowflake
            .syntax()
            .clauses_of::<ansi::Select>()
            .iter()
            .map(|slot| slot.key().to_string())
            .collect();
        assert_eq!(
            names,
            [
                "FROM", "WHERE", "GROUP BY", "HAVING", "qualify", "ORDER BY", "LIMIT", "OFFSET"
            ]
        );
        let qualify = snowflake.syntax().clauses_of::<ansi::Select>()[4]
            .spec()
            .unwrap();
        assert_eq!(qualify.node, NodeRef::Role(Role::WindowFilter));
        assert_eq!(snowflake.syntax().table_sources().len(), 1);
        // A role needs no private kind. The `@` token form's name node gets one, then the stage
        // reference.
        assert_eq!(
            snowflake.syntax().private_kind("StageName"),
            Some(SyntaxKind::CORE_END)
        );
        assert_eq!(
            snowflake.syntax().private_kind("StageReference"),
            Some(SyntaxKind::CORE_END + 1)
        );
        assert_eq!(
            snowflake
                .syntax()
                .private_kind_name(SyntaxKind::CORE_END + 1),
            Some("StageReference")
        );
        assert_eq!(snowflake.syntax().private_kind("Nope"), None);
        assert_eq!(
            snowflake
                .syntax()
                .private_kind_name(SyntaxKind::CORE_END + 2),
            None
        );
        assert_eq!(snowflake.syntax().private_kind_name(3), None);
        // The ANSI dialect is untouched.
        assert!(
            !ansi::dialect()
                .syntax()
                .clauses_of::<ansi::Select>()
                .iter()
                .any(|slot| slot.key().as_str() == "qualify")
        );
    }
}
