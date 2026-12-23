//! Snowflake. Still a small wiring example, not a claim of Snowflake support: it reserves
//! `QUALIFY` (a clause after `HAVING`), declares `@` a word prefix so that `@stage` is one token,
//! a stage reference usable as a table in `FROM`, and reads `$$...$$` as a string. Each addition
//! is covered by the fixture (`tests/snowflake.sql`). It also blocks `LIMIT` as a bare name, which
//! `ansi` does not, calls without brackets only the six functions its documentation shows so, and
//! has a [`Fetch`] of its own.
//!
//! Its lexing is stated in full in [`lexical`], each choice from the classification matrix in
//! `research-q2-sql-clause-5.md` §3 and the Snowflake corroboration. A choice that rests only on
//! Snowflake's editor grammar is marked unverified, and the lexical fixture
//! (`tests/lexical.rs`) names the worksheet query that would confirm it.

use crate::ansi::clauses::{FIRST_OR_NEXT, ROW_OR_ROWS};
use crate::ansi::parts::{Parsed, at, eat, eat_any, expect};
use crate::ansi::{self, OperatorLevel};
use chronicle_authoring::hook::{FirstWords, LiteralForm, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::lexical::{
    BlockComment, CharsetIntroducers, DigitLedRun, DigitSeparators, DollarSign, Escapes,
    LeadingUnderscore, LengthMultipliers, LineComment, Names, NumberForms, PointNumbers,
    RadixIntegers, Repertoire, StringContent, StringContinuation, Whitespace,
};
use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::operators::Operator;
use chronicle_authoring::spec::{self, Anchor, ClauseSpec, NodeRef, Role, SourceSpec};
use chronicle_authoring::{
    Dialect, DollarQuotes, Expectation, IdentifierQuote, Keyword, KeywordClass, LexicalConfig,
    NamePlaces, ParameterStyles, StringPrefix, SyntaxKind, name, node_name,
};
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
        parameters: ParameterStyles {
            dollar_number: false,
            colon_name: false,
            question_mark: false,
        },
        // `@stage` is one token, a stage reference. Declared everywhere on the assumption that `@`
        // begins nothing else in Snowflake (D91); neither that nor the prefix itself is traced to
        // a cited source in the research yet. Known gaps: `@~`, `@%t` and `@"name"` are stage
        // spellings too, and lex as an unexpected `@` followed by other tokens.
        word_prefixes: vec![Symbol::At],
    }
}

fn build() -> Dialect {
    Dialect::builder("snowflake", lexical())
        .extends(&ansi::dialect())
        .reserve([Word::other("QUALIFY")])
        // Not on Snowflake's list of reserved words, but no bare name: it begins a clause.
        .word(
            Word::other("LIMIT"),
            KeywordClass::NonReserved,
            NamePlaces::NOWHERE,
        )
        // `CURRENT_ROLE()` and `CURRENT_SCHEMA()` need their brackets (Snowflake's documentation of
        // each); it documents no function by the other four names.
        .without_literal_words([
            Keyword::SessionUser,
            Keyword::SystemUser,
            Keyword::CurrentRole,
            Keyword::CurrentCatalog,
            Keyword::CurrentSchema,
            Keyword::CurrentPath,
        ])
        .operator(OperatorLevel::Comparison, Operator::infix(Symbol::BangEq))
        .default_schema("PUBLIC")
        .replace::<ansi::Fetch>(Fetch)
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

/// `[OFFSET 2 [ROWS]] FETCH [FIRST] 5 [ROWS] [ONLY]`, in place of [`ansi::Fetch`]
/// (docs.snowflake.com, `LIMIT / FETCH`). The number is a non-negative integer constant and must be
/// there, and there is neither `PERCENT` nor `WITH TIES`.
///
/// ```text
/// fetch  = [ "OFFSET" count [ "ROW" | "ROWS" ] ]
///          "FETCH" [ "FIRST" | "NEXT" ] count [ "ROW" | "ROWS" ] [ "ONLY" ]
/// count  = digits | "NULL"
/// ```
///
/// `''` and `$$$$`, which mean what `NULL` does, are not supported yet.
#[derive(Debug, Clone, Copy)]
pub struct Fetch;

impl SyntaxHook for Fetch {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Keyword::Offset).or(FirstWords::word(Keyword::Fetch))
    }

    fn core_kind(&self) -> Option<SyntaxKind> {
        Some(SyntaxKind::FetchClause)
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::FetchClause, |p| {
            if eat(p, Keyword::Offset)? {
                count(p)?;
                eat_any(p, &ROW_OR_ROWS)?;
            }
            expect(p, Keyword::Fetch)?;
            eat_any(p, &FIRST_OR_NEXT)?;
            count(p)?;
            eat_any(p, &ROW_OR_ROWS)?;
            eat(p, Keyword::Only)?;
            Ok(())
        })
    }
}

fn count(p: &mut ParserApi<'_>) -> Parsed {
    if at(p, Keyword::Null)? {
        return p.wrap(SyntaxKind::NullLiteral, |p| expect(p, Keyword::Null));
    }
    if !p.at_literal(LiteralForm::Integer)? {
        return Err(p.expected(Expectation::Named("a whole number".into())));
    }
    p.expect_number()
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
        // Inherits the baseline.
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
                "FROM", "WHERE", "GROUP BY", "HAVING", "qualify", "WINDOW", "ORDER BY", "LIMIT",
                "OFFSET"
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
