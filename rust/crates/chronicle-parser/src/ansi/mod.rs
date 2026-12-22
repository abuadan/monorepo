//! SCAFFOLD(M20-12): remove when M20-12 moves ANSI's parts into `chronicle-dialects`. Every part of
//! the ANSI dialect, until ANSI is a dialect in `chronicle-dialects` that registers its constructs
//! like any other.
//!
//! ANSI's lexing, its words (the SQL:2023 keyword lists and the structural reserved list, D82), its
//! name rules, its type spellings and its grammar tables. [`syntax`] puts them together for the
//! parser's own tests and for [`added_constructs`](crate::added_constructs); a dialect is built
//! from them in `chronicle-authoring` with its `ansi_grammar` step, which only the ANSI dialect
//! calls.

mod lexical;
mod types;

use crate::hook::HookType;
use crate::names::Name;
use crate::operator_form::Symbol;
use crate::operators::{OperatorTable, SetOperators};
use crate::spec::{
    Anchor, ClauseSlot, ClauseSpec, CoreClause, FormSlot, LOOKAHEAD, NodeRef, Separator,
    SlotClause, Terminal, core_forms, core_joins, core_statements,
};
use crate::syntax::{Grammar, SlotSet, Syntax};
use chronicle_language::keywords::NON_RESERVED;
use chronicle_language::{
    AsName, DialectLabel, Fold, Keyword, KeywordClass, NameRules, TypeSpellings, Word, Words,
};
use chronicle_lexer::LexicalConfig;
use std::sync::LazyLock;

/// The words ANSI blocks as bare names, because a clause or statement begins with them (D82).
///
/// This is deliberately smaller than the 376-word SQL reserved list: `date`, `user` and `value` are
/// reserved there but are accepted as names here. A dialect that wants more calls `reserve`, and
/// checking the full list is a lint rule (M13). See chronicle/decisions.md.
const NAME_RESERVED: &[&str] = &[
    "ALL",
    "ALTER",
    "AS",
    "CASE",
    "CREATE",
    "DELETE",
    "DISTINCT",
    "DROP",
    "ELSE",
    "END",
    "EXCEPT",
    "FROM",
    "GROUP",
    "HAVING",
    "INSERT",
    "INTERSECT",
    "INTO",
    "JOIN",
    "LIMIT",
    "ON",
    "ORDER",
    "RECURSIVE",
    "RETURNING",
    "SELECT",
    "SET",
    "THEN",
    "UNION",
    "UPDATE",
    "USING",
    "VALUES",
    "WHEN",
    "WHERE",
    "WITH",
];

/// The ANSI dialect's syntax, for the parser's tests and for telling what another dialect adds.
pub fn syntax() -> Syntax {
    static ANSI: LazyLock<Syntax> = LazyLock::new(|| {
        #[allow(
            clippy::expect_used,
            reason = "invariant: ANSI's grammar fits its own words and lexing"
        )]
        Syntax::builder(DialectLabel::new("ansi"), lexical())
            .ansi_grammar()
            .build(words(), type_spellings())
            .expect("ANSI's grammar fits its own words and lexing")
    });
    ANSI.clone()
}

/// ANSI's lexing.
pub fn lexical() -> LexicalConfig {
    lexical::lexical()
}

/// ANSI's words: the SQL:2023 reserved and non-reserved lists, of which only the structural
/// reserved list (the words a clause or statement begins with) cannot be bare names. They are
/// ANSI's explicit word data, not a fallback (D82).
pub fn words() -> Words {
    static WORDS: LazyLock<Words> = LazyLock::new(|| {
        let as_name = |word: &str| {
            if NAME_RESERVED.contains(&word) {
                AsName::Reserved
            } else {
                AsName::Allowed
            }
        };
        let reserved = Keyword::iter().map(|keyword| (Word::from(keyword), KeywordClass::Reserved));
        let non_reserved = NON_RESERVED
            .iter()
            .map(|word| (Word::other(word), KeywordClass::NonReserved));
        #[allow(
            clippy::expect_used,
            reason = "invariant: the generated keyword lists are valid, disjoint spellings"
        )]
        reserved
            .chain(non_reserved)
            .fold(Words::builder(), |builder, (word, class)| {
                let use_as_name = as_name(word.text());
                builder.word(word, class, use_as_name)
            })
            .build()
            .expect("the SQL:2023 keyword lists are valid word data")
    });
    WORDS.clone()
}

/// ANSI's name rules: the standard's, written with the quotes its lexing declares.
pub fn name_rules() -> NameRules {
    #[allow(
        clippy::expect_used,
        reason = "invariant: the standard's name rules are valid"
    )]
    NameRules::builder()
        .fold(Fold::Upper)
        .name_parts(3)
        .identifier_quotes(lexical().identifier_quotes.iter().copied())
        .build()
        .expect("the standard's name rules are valid")
}

/// ANSI's type spellings, plus the array and struct forms most dialects share.
pub fn type_spellings() -> TypeSpellings {
    types::ansi_types()
}

/// SCAFFOLD(M20-12): remove when ANSI's `SELECT` is a hook. `SELECT` as the owner of its slot set
/// (`.clause::<ansi::Select>(..)`); the core grammar still parses it.
#[derive(Debug, Clone, Copy)]
pub struct Select;

/// ANSI's grammar tables: its operator levels, set operators, clause slots and forms.
#[allow(
    clippy::expect_used,
    reason = "invariant: every core clause name is a snake_case literal"
)]
pub(crate) fn grammar() -> Grammar {
    let slots = |specs: Vec<crate::spec::FormSpec>| -> Vec<FormSlot> {
        specs
            .into_iter()
            .map(|spec| FormSlot {
                dispatch: spec.rule.dispatch_keys().into_iter().collect(),
                spec,
            })
            .collect()
    };
    Grammar {
        operators: OperatorTable::new(crate::operators::ansi_levels()),
        set_operators: SetOperators::ansi(),
        slot_sets: vec![SlotSet {
            owner: HookType::of::<Select>(),
            slots: CoreClause::ALL
                .iter()
                .enumerate()
                .map(|(index, &core)| {
                    let spec = core.grammar().map(|(role, rule)| {
                        let anchor = match index.checked_sub(1).and_then(|i| CoreClause::ALL.get(i))
                        {
                            Some(previous) => Anchor::After((*previous).into()),
                            None => Anchor::Before(CoreClause::From.into()),
                        };
                        ClauseSpec::new(
                            Name::new(core.name()).expect("core clause names are snake_case"),
                            anchor,
                            NodeRef::Role(role),
                            rule,
                        )
                    });
                    match spec {
                        Some(spec) => ClauseSlot {
                            dispatch: spec.rule.dispatch_keys().into_iter().collect(),
                            clause: SlotClause::Rule(spec),
                        },
                        None => ClauseSlot {
                            clause: SlotClause::From,
                            dispatch: vec![
                                core.words()
                                    .into_iter()
                                    .take(LOOKAHEAD)
                                    .map(Terminal::Word)
                                    .collect(),
                            ],
                        },
                    }
                })
                .collect(),
        }],
        sources: Vec::new(),
        forms: slots(core_forms()),
        joins: slots(core_joins()),
        statements: slots(core_statements()),
        token_forms: Vec::new(),
        private_kinds: Vec::new(),
        extensions: Vec::new(),
        hooks: Vec::new(),
        separators: vec![Separator::Terminator(Symbol::Semicolon)],
    }
}
