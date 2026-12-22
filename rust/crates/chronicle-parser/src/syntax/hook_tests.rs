//! Syntax hooks as the builder sees them: each hook type gets a node kind of its own when the
//! dialect is built, and its first words are checked like a rule's (D73).

use crate::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use crate::operator_form::Word;
use crate::spec::{self, FormSpec, NodeRef};
use crate::test_dialect::TestDialect;
use crate::test_sql as sql;
use crate::{Expectation, SyntaxError, name, node_name};
use chronicle_syntax::SyntaxKind;

/// A hook whose parsing does not matter here: it fails at once.
macro_rules! hook {
    ($name:ident, $first:literal $(, $then:literal)*) => {
        #[derive(Debug)]
        struct $name;

        impl SyntaxHook for $name {
            fn first_words(&self) -> FirstWords {
                FirstWords::word(Word::other($first))$(.then(Word::other($then)))*
            }

            fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
                Err(p.expected(Expectation::Literal))
            }
        }
    };
}

hook!(Pragma, "PRAGMA");
hook!(Vacuum, "VACUUM");
hook!(ShowTables, "SHOW", "TABLES");
hook!(ShowColumns, "SHOW", "COLUMNS");
hook!(Frob, "FROB");
hook!(NotRegistered, "NEVER");

fn words() -> [Word; 5] {
    ["PRAGMA", "VACUUM", "SHOW", "TABLES", "COLUMNS"].map(Word::other)
}

#[test]
fn each_hook_type_gets_a_kind_after_the_private_kinds() {
    let dialect = TestDialect::builder("hooks", sql::syntax().lexical().clone())
        .reserve(words())
        .statement_form(FormSpec::new(
            name!("thing"),
            NodeRef::Private(node_name!("Thing")),
            spec::seq([spec::word(Word::other("THING")), spec::name()]),
        ))
        .reserve([Word::other("THING")])
        .statement(Pragma)
        .statement(Vacuum)
        .build()
        .unwrap();
    assert_eq!(dialect.private_kind("Thing"), Some(SyntaxKind::CORE_END));
    let pragma = dialect.hook_kind::<Pragma>().unwrap();
    let vacuum = dialect.hook_kind::<Vacuum>().unwrap();
    assert_eq!(pragma, SyntaxKind::from_raw(SyntaxKind::CORE_END + 1));
    assert_eq!(vacuum, SyntaxKind::from_raw(SyntaxKind::CORE_END + 2));
    assert_eq!(dialect.private_kind_name(pragma.raw()), Some("Pragma"));
    assert_eq!(dialect.private_kind_name(vacuum.raw()), Some("Vacuum"));
    assert_eq!(dialect.hook_kind::<NotRegistered>(), None);
    assert_eq!(sql::syntax().hook_kind::<Pragma>(), None);
}

#[test]
fn a_derived_dialect_keeps_its_bases_hooks_and_adds_its_own() {
    let base = TestDialect::builder("base", sql::syntax().lexical().clone())
        .reserve(words())
        .statement(Pragma)
        .build()
        .unwrap();
    let derived = TestDialect::builder("derived", sql::syntax().lexical().clone())
        .extends(base)
        .statement(Vacuum)
        .build()
        .unwrap();
    let pragma = derived.hook_kind::<Pragma>().unwrap();
    let vacuum = derived.hook_kind::<Vacuum>().unwrap();
    assert_ne!(pragma, vacuum);
    assert_eq!(derived.private_kind_name(pragma.raw()), Some("Pragma"));
    assert_eq!(derived.private_kind_name(vacuum.raw()), Some("Vacuum"));
}

#[test]
fn hooks_that_share_a_first_word_but_differ_later_are_not_ambiguous() {
    let dialect = TestDialect::builder("show", sql::syntax().lexical().clone())
        .reserve(words())
        .statement(ShowTables)
        .statement(ShowColumns)
        .build()
        .unwrap();
    assert_ne!(
        dialect.hook_kind::<ShowTables>(),
        dialect.hook_kind::<ShowColumns>()
    );
}

#[test]
fn a_hooks_first_words_must_be_declared() {
    assert_eq!(
        TestDialect::builder("x", sql::syntax().lexical().clone())
            .statement(Frob)
            .build(),
        Err(SyntaxError::UndeclaredWord {
            word: Word::other("FROB"),
            used_by: "Frob".into(),
        })
    );
}

#[test]
fn a_hook_type_is_registered_once() {
    assert_eq!(
        TestDialect::builder("x", sql::syntax().lexical().clone())
            .reserve(words())
            .statement(Pragma)
            .statement(Pragma)
            .build(),
        Err(SyntaxError::DuplicateHook {
            hook: "Pragma".into()
        })
    );
}

#[test]
fn a_hook_cannot_begin_like_a_statement_form_or_another_hook() {
    assert_eq!(
        TestDialect::builder("x", sql::syntax().lexical().clone())
            .reserve(words())
            .statement_form(FormSpec::new(
                name!("pragma"),
                NodeRef::Private(node_name!("PragmaForm")),
                spec::seq([spec::word(Word::other("PRAGMA")), spec::name()]),
            ))
            .statement(Pragma)
            .build(),
        Err(SyntaxError::AmbiguousForms {
            first: "pragma".into(),
            second: "Pragma".into(),
            lookahead: "PRAGMA".into(),
        })
    );
    hook!(OtherPragma, "PRAGMA");
    assert_eq!(
        TestDialect::builder("x", sql::syntax().lexical().clone())
            .reserve(words())
            .statement(Pragma)
            .statement(OtherPragma)
            .build(),
        Err(SyntaxError::AmbiguousForms {
            first: "Pragma".into(),
            second: "OtherPragma".into(),
            lookahead: "PRAGMA".into(),
        })
    );
}

#[test]
fn a_hook_cannot_begin_like_a_query() {
    // The engine would choose the hook on its first word alone, hiding every query.
    hook!(MySelect, "SELECT", "TOP");
    hook!(MyWith, "WITH");
    assert_eq!(
        TestDialect::builder("x", sql::syntax().lexical().clone())
            .reserve([Word::other("TOP")])
            .statement(MySelect)
            .build(),
        Err(SyntaxError::AmbiguousForms {
            first: "MySelect".into(),
            second: "Select".into(),
            lookahead: "SELECT".into(),
        })
    );
    assert_eq!(
        TestDialect::builder("x", sql::syntax().lexical().clone())
            .statement(MyWith)
            .build(),
        Err(SyntaxError::AmbiguousForms {
            first: "MyWith".into(),
            second: "Query".into(),
            lookahead: "WITH".into(),
        })
    );
}

#[test]
fn first_words_keep_their_order() {
    assert_eq!(
        ShowTables.first_words().ways(),
        [vec![
            Word::other("SHOW").into(),
            Word::other("TABLES").into()
        ]]
    );
}

/// A statement form that declares `count` private node kinds, one per node inside its rule.
fn form_with_private_kinds(count: usize) -> FormSpec {
    let nodes = (0..count).map(|index| {
        let node = crate::names::NodeName::new(&format!("N{index}")).unwrap();
        spec::node(NodeRef::Private(node), spec::word(Word::other("BIG")))
    });
    FormSpec::new(
        name!("big"),
        NodeRef::Private(node_name!("Big")),
        spec::seq(std::iter::once(spec::word(Word::other("BIG"))).chain(nodes)),
    )
}

#[test]
fn a_dialect_with_more_kinds_than_fit_fails_to_build() {
    // Every kind number at or above `CORE_END` is a dialect's; `Big` takes the first of them.
    let free = usize::from(u16::MAX - SyntaxKind::CORE_END) + 1;
    let builder = || {
        TestDialect::builder("big", sql::syntax().lexical().clone())
            .reserve(words())
            .reserve([Word::other("BIG")])
            .statement_form(form_with_private_kinds(free - 2))
    };
    // `Big`, the nodes inside it and one hook fill every number.
    let full = builder().statement(Pragma).build().unwrap();
    assert_eq!(
        full.hook_kind::<Pragma>(),
        Some(SyntaxKind::from_raw(u16::MAX))
    );
    // One hook more does not fit.
    assert_eq!(
        builder().statement(Pragma).statement(Vacuum).build(),
        Err(SyntaxError::TooManyNodeKinds { max: free })
    );
}
