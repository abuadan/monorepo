//! What a hook can say it begins with, and the building blocks that parse the shapes SQL is made
//! of: names a statement defines, aliases, lists that recover, brackets, lookahead, and the query
//! around the query terms. Every construct here is a test's own hook.

use super::{AddedConstruct, Expectation, ParseErrorKind, Syntax, added_constructs, parse};
use crate::error::Delimiter;
use crate::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use crate::operator_form::{Symbol, Word};
use crate::operators::{Assoc, Level, LevelPlacement, Operator, SetPlacement};
use crate::spec::{NamePosition, Terminal};
use crate::test_dialect::TestDialect;
use crate::test_sql as sql;
use crate::{Keyword, SyntaxBuilder, SyntaxError, name};
use chronicle_language::{DialectLabel, WordsBuilder};
use chronicle_lexer::LexicalConfig;
use chronicle_syntax::{SyntaxKind, SyntaxNode};

fn word(text: &str) -> Terminal {
    Terminal::Word(Word::other(text))
}

const COMMA: Terminal = Terminal::Symbol(Symbol::Comma);
const LBRACKET: Terminal = Terminal::Symbol(Symbol::LBracket);
const RBRACKET: Terminal = Terminal::Symbol(Symbol::RBracket);

/// A hook that begins with `$first` and runs `$parse` inside its node; with `$kind`, the node is
/// that core kind.
macro_rules! hook {
    ($name:ident, $first:expr, $parse:expr $(, $kind:expr)?) => {
        #[derive(Debug)]
        struct $name;

        impl SyntaxHook for $name {
            fn first_words(&self) -> FirstWords {
                $first
            }

            $(fn core_kind(&self) -> Option<SyntaxKind> {
                Some($kind)
            })?

            fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
                let parse: fn(&mut ParserApi<'_>) -> Result<(), Reported> = $parse;
                p.wrap(p.node_self(), parse)
            }
        }
    };
}

fn dialect() -> TestDialect {
    let lexical = LexicalConfig {
        word_prefixes: vec![Symbol::At],
        ..sql::lexical()
    };
    TestDialect::builder("blocks", lexical).reserve(
        [
            "DO", "TRY", "EACH", "SEVERAL", "VIA", "TAIL", "ONLY", "GIVEN",
        ]
        .map(Word::other),
    )
}

/// The nodes of the tree as `Kind(child child)`, without tokens; a private kind by its name.
fn outline(node: &SyntaxNode, syntax: &Syntax) -> String {
    let kind = node.kind();
    let name = syntax
        .private_kind_name(kind.raw())
        .map_or_else(|| format!("{kind:?}"), str::to_owned);
    let children: Vec<String> = node
        .children()
        .map(|child| outline(&child, syntax))
        .collect();
    if children.is_empty() {
        name
    } else {
        format!("{name}({})", children.join(" "))
    }
}

/// The outline of the first statement of `source`, which must parse without an error.
fn clean(source: &str, syntax: &Syntax) -> String {
    let parsed = parse(source, syntax);
    assert!(
        parsed.errors().is_empty(),
        "{source}: {:?}",
        parsed.errors()
    );
    assert_eq!(parsed.syntax().text().to_string(), source);
    outline(&parsed.syntax().first_child().unwrap(), syntax)
}

/// The text of each error's span and what was expected there.
fn errors(source: &str, syntax: &Syntax) -> Vec<(String, Option<Expectation>)> {
    let parsed = parse(source, syntax);
    assert_eq!(parsed.syntax().text().to_string(), source);
    parsed
        .errors()
        .iter()
        .map(|error| {
            let span = usize::from(error.span().start())..usize::from(error.span().end());
            (source[span].to_owned(), error.expected().cloned())
        })
        .collect()
}

// How a hook begins.

hook!(ListLiteral, FirstWords::symbol(Symbol::LBracket), |p| {
    p.expect(&LBRACKET)?;
    p.expr()?;
    p.expect(&RBRACKET)
});
hook!(Stage, FirstWords::token_form(name!("stage")), |p| {
    p.expect(&Terminal::Token(name!("stage")))
});
hook!(
    Quantified,
    FirstWords::word(Word::other("EACH"))
        .or(FirstWords::word(Word::other("SEVERAL")))
        .then(Symbol::LParen),
    |p| {
        p.bump_keyword()?;
        p.brackets(ParserApi::expr)
    }
);
hook!(
    AnyNumber,
    FirstWords::word(Word::other("DO"))
        .or(FirstWords::word(Word::other("EACH")).then(Symbol::LParen)),
    |p| p.bump_keyword()
);

#[test]
fn a_hook_may_begin_with_a_symbol_a_token_form_or_any_of_several_ways() {
    let syntax = dialect()
        .token_form(name!("stage"), Symbol::At)
        .expression(ListLiteral)
        .expression(Quantified)
        .table_factor(Stage)
        .build()
        .unwrap();
    let list = clean("SELECT [1] FROM @s", &syntax);
    assert!(list.contains("SelectItem(ListLiteral)"), "{list}");
    assert!(list.contains("TableReference(Stage(StageName))"), "{list}");
    for source in ["SELECT a = EACH (b)", "SELECT a = several (b)"] {
        let outline = clean(source, &syntax);
        assert!(outline.contains("Quantified(ColumnRef"), "{outline}");
    }
    // Only a way that matches in full is chosen where a name can stand.
    let name = parse("SELECT each FROM t", &syntax);
    assert!(!outline(&name.syntax(), &syntax).contains("Quantified"));
}

#[test]
fn what_a_hook_begins_with_is_checked_against_the_lexing_and_the_token_forms() {
    hook!(
        Hash,
        FirstWords::symbol(Symbol::custom("##").unwrap()),
        |p| p.bump()
    );
    assert_eq!(
        dialect().expression(Hash).build(),
        Err(SyntaxError::UndeclaredSymbol {
            symbol: Symbol::custom("##").unwrap(),
            used_by: "Hash".into(),
        })
    );
    assert_eq!(
        dialect().table_factor(Stage).build(),
        Err(SyntaxError::UnknownTokenForm {
            name: name!("stage")
        })
    );
}

#[test]
fn hooks_that_share_one_of_their_ways_to_begin_are_ambiguous() {
    assert_eq!(
        dialect()
            .expression(Quantified)
            .expression(AnyNumber)
            .build(),
        Err(SyntaxError::AmbiguousForms {
            first: "Quantified".into(),
            second: "AnyNumber".into(),
            lookahead: "EACH (".into(),
        })
    );
}

// The kind a hook builds.

hook!(
    CoreCast,
    FirstWords::word(Word::other("TRY")),
    |p| {
        p.expect(&word("TRY"))?;
        p.expr()
    },
    SyntaxKind::CastExpr
);

#[test]
fn a_hook_that_builds_a_core_kind_gets_no_kind_of_its_own_and_is_no_dialect_syntax() {
    let syntax = dialect()
        .expression(CoreCast)
        .expression(ListLiteral)
        .build()
        .unwrap();
    assert!(clean("SELECT TRY a", &syntax).contains("CastExpr(ColumnRef"));
    assert_eq!(syntax.hook_kind::<CoreCast>(), Some(SyntaxKind::CastExpr));
    assert_eq!(
        syntax.hook_kind::<ListLiteral>(),
        Some(SyntaxKind::from_raw(SyntaxKind::CORE_END))
    );
    assert_eq!(syntax.private_kind_name(SyntaxKind::CastExpr.raw()), None);
    assert_eq!(syntax.private_kind_name(SyntaxKind::CORE_END + 1), None);
    let added: Vec<String> = added_constructs(&syntax)
        .into_iter()
        .map(|AddedConstruct { name, .. }| name)
        .collect();
    assert_eq!(added, ["ListLiteral"]);
}

#[test]
fn a_core_kind_a_hook_builds_must_be_one() {
    hook!(
        Invents,
        FirstWords::word(Word::other("TRY")),
        |p| p.bump_keyword(),
        SyntaxKind::from_raw(SyntaxKind::CORE_END)
    );
    assert_eq!(
        dialect().expression(Invents).build(),
        Err(SyntaxError::NotACoreKind {
            hook: "Invents".into()
        })
    );
}

// Building blocks, each run by the statement `DO`.

/// The syntax whose statement `DO` runs `$parse` after its first word.
macro_rules! doing {
    ($parse:expr) => {{
        hook!(Do, FirstWords::word(Word::other("DO")), |p| {
            p.expect(&word("DO"))?;
            let parse: fn(&mut ParserApi<'_>) -> Result<(), Reported> = $parse;
            parse(p)
        });
        dialect().statement(Do).build().unwrap()
    }};
}

#[test]
fn a_name_is_a_use_or_a_definition_alone_or_dotted() {
    let one = doing!(|p| p.name(NamePosition::Column));
    assert_eq!(clean("DO a", &one), "Do(NameRef)");
    let defined = doing!(|p| p.define_name(NamePosition::Column));
    assert_eq!(clean("DO \"a\"", &defined), "Do(Name)");
    let path = doing!(|p| p.define_path(NamePosition::Table));
    assert_eq!(clean("DO a.b", &path), "Do(Path(Name Name))");
    assert_eq!(
        errors("DO 1", &defined),
        [("1".into(), Some(Expectation::Name(NamePosition::Column)))]
    );
}

#[test]
fn an_alias_is_optional_and_never_the_next_clause() {
    let syntax = doing!(|p| {
        p.name_path(NamePosition::Table)?;
        p.alias()
    });
    assert_eq!(clean("DO t", &syntax), "Do(Path(NameRef))");
    assert_eq!(clean("DO t u", &syntax), "Do(Path(NameRef) Alias(Name))");
    assert_eq!(clean("DO t AS u", &syntax), "Do(Path(NameRef) Alias(Name))");
    assert_eq!(errors("DO t WHERE", &syntax)[0].0, "WHERE");
}

#[test]
fn brackets_point_back_at_an_opener_that_is_not_closed() {
    let syntax = doing!(|p| p.brackets(ParserApi::expr));
    assert_eq!(clean("DO (1)", &syntax), "Do");
    let parsed = parse("DO (a", &syntax);
    assert_eq!(
        parsed.errors()[0].kind(),
        &ParseErrorKind::UnclosedDelimiter {
            delimiter: Delimiter::Parenthesis
        }
    );
    // What stands where the closer should is reported with the opener too.
    let parsed = parse("DO (a b", &syntax);
    assert_eq!(
        parsed.errors()[0].expected(),
        Some(&Expectation::Symbol(Symbol::RParen))
    );
}

#[test]
fn a_list_reports_each_bad_item_and_goes_on_with_the_next() {
    let syntax = doing!(|p| p.items(|p| p.name(NamePosition::Column)));
    assert_eq!(clean("DO a, b, c", &syntax), "Do(NameRef NameRef NameRef)");
    let parsed = parse("DO a, 1, b, (2, 3), c", &syntax);
    let found = outline(&parsed.syntax().first_child().unwrap(), &syntax);
    assert_eq!(found, "Do(NameRef Error NameRef Error NameRef)");
    let spans: Vec<String> = errors("DO a, 1, b, (2, 3), c", &syntax)
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    assert_eq!(spans, ["1", "("]);
}

#[test]
fn a_hook_looks_as_far_ahead_as_it_needs() {
    // `( name` is a list of columns; `( SELECT` is a query.
    let syntax = doing!(|p| {
        if p.at(&Terminal::Symbol(Symbol::LParen))? && p.at_name_nth(1)? {
            return p.brackets(|p| p.name(NamePosition::Column));
        }
        if p.at_query_nth(1)? {
            return p.brackets(ParserApi::query);
        }
        if p.at_nth(1, &COMMA)? {
            p.bump_name()?;
            return p.bump();
        }
        p.expr()
    });
    assert_eq!(clean("DO (a)", &syntax), "Do(NameRef)");
    assert!(clean("DO (SELECT 1)", &syntax).starts_with("Do(Query"));
    assert_eq!(clean("DO a ,", &syntax), "Do");
}

#[test]
fn a_hook_sees_past_a_dotted_name_of_any_length() {
    let syntax = doing!(|p| {
        if p.at_path_then(&[Symbol::Dot.into(), Symbol::Star.into()])? {
            p.name_path(NamePosition::Table)?;
            p.bump()?;
            return p.bump();
        }
        p.expr()
    });
    assert_eq!(clean("DO a.b.*", &syntax), "Do(Path(NameRef NameRef))");
    assert!(clean("DO a.b", &syntax).starts_with("Do(ColumnRef"));
    // Longer than the calls a hook may make at one position.
    let long = format!("DO {}*", "a.".repeat(3_000));
    assert!(parse(&long, &syntax).errors().is_empty());
}

#[test]
fn a_hook_can_ask_whether_an_expression_a_type_or_a_query_begins() {
    let syntax = doing!(|p| {
        let found = (p.at_expr()?, p.at_data_type()?, p.at_query()?);
        assert_eq!(found, (true, true, false), "a name");
        p.bump_name()?;
        assert_eq!((p.at_expr()?, p.at_query()?), (true, true), "a bracket");
        p.brackets(|p| {
            assert_eq!((p.at_expr()?, p.at_query()?), (false, true), "SELECT");
            p.query()
        })?;
        assert_eq!((p.at_expr()?, p.at_data_type()?), (false, false), "the end");
        Ok(())
    });
    clean("DO a (SELECT 1)", &syntax);
}

#[test]
fn tables_are_listed_and_joined_and_each_recovers_alone() {
    let syntax = doing!(|p| p.table_references());
    assert_eq!(
        clean("DO a, b JOIN c", &syntax),
        "Do(TableReference(Path(NameRef)) TableReference(Path(NameRef)) \
         JoinClause(TableReference(Path(NameRef))))"
    );
    let spans: Vec<String> = errors("DO 1, a JOIN 2 JOIN b, 3", &syntax)
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    assert_eq!(spans, ["1", "2", "3"]);
}

// The query around the query terms.

hook!(TailClause, FirstWords::word(Word::other("TAIL")), |p| {
    p.expect(&word("TAIL"))?;
    p.expect(&Terminal::Literal)
});
hook!(
    Given,
    FirstWords::word(Word::other("GIVEN")),
    |p| {
        if p.eat(&word("GIVEN"))? {
            p.name(NamePosition::CteName)?;
        }
        p.query_body()?;
        p.clause::<TailClause>()?;
        Ok(())
    },
    SyntaxKind::Query
);
hook!(Rows, FirstWords::word(Word::other("ONLY")), |p| {
    p.expect(&word("ONLY"))?;
    p.expect(&Terminal::Literal)?;
    p.clauses()
});

/// The words of [`dialect`] over the grammar with no query hook of its own.
fn terms() -> TestDialect {
    let words = ["ONLY", "TAIL", "GIVEN", "VIA"].map(Word::other);
    TestDialect::builder("terms", sql::lexical())
        .extends(sql::without_query_hook())
        .reserve(words)
}

fn given() -> Syntax {
    terms()
        .query(Given)
        .query_term(Rows)
        .clause::<Rows>(TailClause, crate::hook::First)
        .build()
        .unwrap()
}

#[test]
fn the_query_hook_parses_every_query_and_what_begins_one() {
    let syntax = given();
    assert_eq!(clean("ONLY 1", &syntax), "Query(Rows)");
    assert_eq!(clean("GIVEN a ONLY 1", &syntax), "Query(NameRef Rows)");
    assert_eq!(
        clean("ONLY 1 UNION ONLY 2", &syntax),
        "Query(SetOperation(Rows Rows))"
    );
    let nested = clean("SELECT (GIVEN a ONLY 1) + 1", &syntax);
    assert!(
        nested.contains("SubqueryExpr(Query(NameRef Rows))"),
        "{nested}"
    );
}

#[test]
fn a_clause_can_be_taken_alone_where_its_owner_does_not_stand() {
    let syntax = given();
    // The term takes the clause itself; after brackets only the query can.
    assert_eq!(clean("ONLY 1 TAIL 2", &syntax), "Query(Rows(TailClause))");
    assert_eq!(
        clean("(ONLY 1) TAIL 2", &syntax),
        "Query(ParenthesizedQuery(Query(Rows)) TailClause)"
    );
    // It recovers like any clause.
    let parsed = parse("(ONLY 1) TAIL x; ONLY 3", &syntax);
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(parsed.syntax().children().count(), 2);
}

#[test]
fn a_dialect_has_one_query_hook() {
    hook!(Second, FirstWords::word(Word::other("VIA")), |p| p
        .query_body());
    assert_eq!(
        terms().query(Given).query(Second).build(),
        Err(SyntaxError::SecondQueryHook {
            first: "Given".into(),
            second: "Second".into(),
        })
    );
}

// Forms after an operand.

hook!(Via, FirstWords::word(Word::other("VIA")), |p| {
    p.after_call()?;
    p.expect(&word("VIA"))?;
    p.name(NamePosition::Column)
});

#[test]
fn an_infix_hook_can_need_a_call_on_its_left() {
    let syntax = dialect().infix(sql::Level::Cast, Via).build().unwrap();
    assert!(clean("SELECT f(1) VIA w", &syntax).contains("Via(CallExpr"));
    let parsed = parse("SELECT a VIA w", &syntax);
    let error = &parsed.errors()[0];
    assert!(
        matches!(error.kind(), ParseErrorKind::OperatorNeedsCall { .. }),
        "{error:?}"
    );
    assert_eq!(usize::from(error.span().start()), 9);
}

// The words the parser reads around a dialect's constructs are the dialect's.

fn bare(change: impl FnOnce(SyntaxBuilder) -> SyntaxBuilder) -> Result<Syntax, SyntaxError> {
    change(sql::without_structure_words()).build(sql::words(), sql::type_spellings())
}

/// What `source` is rejected with, as text; empty if it is accepted.
fn messages(source: &str, syntax: &Syntax) -> Vec<String> {
    let parsed = parse(source, syntax);
    parsed.errors().iter().map(ToString::to_string).collect()
}

#[test]
fn each_word_around_the_constructs_is_read_only_where_a_dialect_gives_it() {
    let none = bare(|builder| builder).unwrap();
    let cases = [
        (
            "SELECT a AS b",
            bare(|builder| builder.alias_word(Keyword::As)),
            "expected `;` or end of input, found keyword `AS`",
        ),
        (
            "SELECT 1 UNION ALL SELECT 2",
            bare(|builder| builder.set_quantifiers([Keyword::All])),
            "expected keyword `SELECT`, found keyword `ALL`",
        ),
        (
            "SELECT U&'!0041' UESCAPE '!'",
            bare(|builder| builder.unicode_escape_word(Keyword::Uescape)),
            "expected `;` or end of input, found keyword `UESCAPE`",
        ),
    ];
    for (source, given, without) in cases {
        assert_eq!(messages(source, &given.unwrap()), [""; 0], "{source}");
        assert_eq!(messages(source, &none), [without], "{source}");
    }
    // An alias needs no word before it.
    assert_eq!(messages("SELECT a b", &none), [""; 0]);
}

#[test]
fn a_misspelt_clause_is_recognised_by_the_clause_words_a_dialect_gives() {
    let source = "SELECT a FORM t";
    let fixes = |syntax: &Syntax| {
        let diagnostic = parse(source, syntax).errors()[0].to_diagnostic(source);
        let fixes = diagnostic.suggestions.into_iter();
        fixes.map(|fix| fix.message).collect::<Vec<_>>()
    };
    let given = bare(|builder| builder.clause_words([Keyword::From])).unwrap();
    assert_eq!(
        fixes(&given),
        ["`FORM` was read as a name; if you meant the keyword, write `FROM`"]
    );
    assert_eq!(fixes(&bare(|builder| builder).unwrap()), [""; 0]);
}

#[test]
fn a_word_around_the_constructs_must_be_declared() {
    let ghost = || Word::other("GHOST");
    for built in [
        bare(|builder| builder.alias_word(ghost())),
        bare(|builder| builder.set_quantifiers([ghost()])),
        bare(|builder| builder.unicode_escape_word(ghost())),
        bare(|builder| builder.clause_words([ghost()])),
    ] {
        assert!(
            matches!(&built, Err(SyntaxError::UndeclaredWord { word, .. }) if *word == ghost()),
            "{built:?}"
        );
    }
}

#[test]
fn a_loosest_placement_goes_below_every_level_there_is() {
    let syntax = bare(|builder| {
        builder
            .operator_level(
                Level::new(name!("else"), Assoc::Left, [Operator::infix(Keyword::Else)]),
                LevelPlacement::Loosest,
            )
            .set_operator(Keyword::Corresponding, SetPlacement::Loosest)
    })
    .unwrap();
    let expression = clean("SELECT a OR b ELSE c", &syntax);
    assert!(
        expression.contains("BinaryExpression(BinaryExpression("),
        "{expression}"
    );
    let query = clean("SELECT 1 CORRESPONDING SELECT 2 UNION SELECT 3", &syntax);
    assert!(
        query.starts_with("Query(SetOperation(Select(SelectList(SelectItem)) SetOperation("),
        "{query}"
    );
}

#[test]
fn a_missing_statement_names_what_the_dialect_can_begin_one_with() {
    hook!(Vacuum, FirstWords::word(Word::other("DO")), |p| p
        .expect(&word("DO")));
    let only = Syntax::builder(DialectLabel::new("vacuum"), sql::lexical())
        .statement(Vacuum)
        .build(
            WordsBuilder::default()
                .reserve([Word::other("DO")])
                .build()
                .unwrap(),
            sql::type_spellings(),
        )
        .unwrap();
    assert_eq!(
        messages("SELECT 1", &only),
        ["expected a statement (such as DO), found `SELECT`"]
    );
}
