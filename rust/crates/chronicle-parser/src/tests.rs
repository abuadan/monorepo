use super::{Event, Expectation, FoundToken, Help, Input, SourceText, Syntax, grammar, parse};
use crate::test_dialect::TestDialect;
use crate::{SyntaxError, ansi};

/// What ANSI expects after a complete statement: `;` or the end of input.
fn statement_end() -> Expectation {
    Expectation::StatementEnd(ansi::syntax().separators().into())
}

fn src(source: &str) -> SourceText<'_> {
    SourceText::try_from(source).unwrap()
}
use chronicle_lexer::{LexicalConfig, TextRange, TextSize};

/// ANSI's lexing with `@` as a word prefix, so `@stage` is one `PrefixedWord` token.
fn ansi_lexing_with_at() -> LexicalConfig {
    LexicalConfig {
        word_prefixes: vec![Symbol::At],
        ..ansi::syntax().lexical().clone()
    }
}

fn text_range(start: usize, end: usize) -> TextRange {
    TextRange::new(
        TextSize::from(u32::try_from(start).unwrap()),
        TextSize::from(u32::try_from(end).unwrap()),
    )
}
use super::ParseErrorKind;
use crate::Keyword;
use crate::input::TreeKind;
use crate::names::{AnsiLevel, ClauseKey, Name, NodeName};
use crate::operator_form::{Symbol, Word};
use crate::operators::{Assoc, Level, LevelPlacement, Operator};
use crate::spec::CoreClause;
use crate::spec::{self, Anchor, ClauseSpec, FormSpec, NodeRef, Role, Rule, SourceSpec, Terminal};
use crate::{name, node_name};
use chronicle_lexer::{IdentifierQuote, TokenKind};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

/// A test dialect with a `QUALIFY` clause after `HAVING` and `@stage` table sources: one clause
/// slot, one token form and one table source, built through the public builder. (Snowflake's own
/// definition lives in `chronicle-dialects`, which the parser cannot depend on.)
fn qualify_and_stage() -> Syntax {
    TestDialect::builder("qualify-and-stage", ansi_lexing_with_at())
        .extends(ansi::syntax())
        .reserve([Word::other("QUALIFY")])
        .token_form(name!("stage"), Symbol::At)
        .table_source(SourceSpec::new(
            name!("stage_reference"),
            NodeRef::Private(node_name!("StageReference")),
            spec::token(name!("stage")),
        ))
        .select_clause(ClauseSpec::new(
            name!("qualify"),
            Anchor::After(CoreClause::Having.into()),
            NodeRef::Role(Role::WindowFilter),
            spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
        ))
        .build()
        .unwrap()
}

/// A dialect that spells wildcards the BigQuery way: `* EXCEPT (a) REPLACE (b + 1 AS b)`.
fn wildcard_dialect() -> Syntax {
    let except = || {
        spec::node(
            NodeRef::Role(Role::WildcardExcept),
            spec::seq([
                spec::word(Keyword::Except),
                spec::symbol(Symbol::LParen),
                spec::list(spec::name(), Symbol::Comma),
                spec::symbol(Symbol::RParen),
            ]),
        )
    };
    let replace = || {
        spec::node(
            NodeRef::Role(Role::WildcardReplace),
            spec::seq([
                spec::word(Word::other("REPLACE")),
                spec::symbol(Symbol::LParen),
                spec::list(
                    spec::seq([spec::expr(), spec::word(Keyword::As), spec::name()]),
                    Symbol::Comma,
                ),
                spec::symbol(Symbol::RParen),
            ]),
        )
    };
    TestDialect::builder("wildcards", ansi::syntax().lexical().clone())
        .extends(ansi::syntax())
        .non_reserved([Word::other("REPLACE")])
        .expression_form(FormSpec::new(
            name!("wildcard"),
            NodeRef::Role(Role::Wildcard),
            spec::seq([
                spec::symbol(Symbol::Star),
                spec::one_of([spec::seq([except(), spec::opt(replace())]), replace()]),
            ]),
        ))
        .build()
        .unwrap()
}

#[test]
fn a_dialect_form_that_begins_with_a_star_wins_over_the_bare_star() {
    let dialect = wildcard_dialect();
    let wildcards = |source: &str| -> Vec<String> {
        let parsed = parse(source, &dialect).into_result().unwrap();
        parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::Wildcard)
            .map(|node| node.text().to_string())
            .collect()
    };
    assert_eq!(
        wildcards("SELECT * EXCEPT (a, b) REPLACE (c + 1 AS c), d FROM t"),
        ["* EXCEPT (a, b) REPLACE (c + 1 AS c)"]
    );
    // A bare `*` stays a token of its select item, and only a form that matches in full wins.
    assert!(wildcards("SELECT * FROM t").is_empty());
    assert!(
        parse("SELECT * EXCEPT (a) FROM t", &ansi::syntax())
            .into_result()
            .is_err()
    );
}

fn syntax_snapshot(root: &SyntaxNode) -> Vec<String> {
    syntax_snapshot_in(root, &ansi::syntax())
}

/// The tree as text, naming a dialect's private kinds through the dialect.
fn syntax_snapshot_in(root: &SyntaxNode, dialect: &Syntax) -> Vec<String> {
    fn visit(element: SyntaxElement, dialect: &Syntax, snapshot: &mut Vec<String>) {
        let name = |kind: SyntaxKind| match dialect.private_kind_name(kind.raw()) {
            Some(name) => name.to_owned(),
            None => format!("{kind:?}"),
        };
        match element {
            SyntaxElement::Node(node) => {
                snapshot.push(format!("Node({})", name(node.kind())));
                for child in node.children_with_tokens() {
                    visit(child, dialect, snapshot);
                }
            }
            SyntaxElement::Token(token) => snapshot.push(format!(
                "Token({}, {:?})",
                name(token.kind()),
                token.text().to_string()
            )),
        }
    }

    let mut snapshot = Vec::new();
    visit(SyntaxElement::Node(root.clone()), dialect, &mut snapshot);
    snapshot
}

/// A parse names the dialect it was parsed with, so a tool can say which dialect produced a tree
/// (D90); the name is a label, shown and not compared (D21).
#[test]
fn a_parse_shows_the_label_of_the_dialect_it_was_parsed_with() {
    let acme = TestDialect::builder("acme", ansi::lexical())
        .build()
        .unwrap();
    assert_eq!(parse("SELECT 1", &acme).dialect().to_string(), "acme");
    assert_eq!(
        parse("SELECT 1", &ansi::syntax()).dialect().to_string(),
        "ansi"
    );
}

#[test]
fn parses_ansi_select_and_preserves_source() {
    let source = "SELECT x";
    let root = parse(source, &ansi::syntax())
        .into_result()
        .expect("valid subset")
        .syntax();
    assert_eq!(root.text().to_string(), source);
    assert_eq!(
        syntax_snapshot(&root),
        [
            "Node(Root)",
            "Node(Query)",
            "Node(Select)",
            "Token(Keyword, \"SELECT\")",
            "Token(Whitespace, \" \")",
            "Node(SelectList)",
            "Node(SelectItem)",
            "Node(ColumnRef)",
            "Node(Path)",
            "Node(NameRef)",
            "Token(Identifier, \"x\")",
        ]
    );

    let source = "SELECT x, 7 FROM t -- keep me";
    let root = parse(source, &ansi::syntax())
        .into_result()
        .expect("valid subset")
        .syntax();
    assert_eq!(root.text().to_string(), source);
    let input = Input::new(src(source), &ansi::syntax());
    let (events, errors) = grammar::parse_events(&input);
    assert!(errors.is_empty());
    // Events carry no text: each `Token` consumes the next significant token of the input.
    let mut significant = 0;
    let event_kinds: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Start(kind) => Some(format!("Node({kind:?})")),
            Event::Token { kind } => {
                let token = input.nth(significant).unwrap();
                significant += 1;
                Some(format!("Token({kind:?}, {:?})", token.text))
            }
            Event::Finish => None,
        })
        .collect();
    assert!(input.nth(significant).is_none(), "every token was consumed");
    assert_eq!(
        event_kinds,
        [
            "Node(Root)",
            "Node(Query)",
            "Node(Select)",
            "Token(Keyword, \"SELECT\")",
            "Node(SelectList)",
            "Node(SelectItem)",
            "Node(ColumnRef)",
            "Node(Path)",
            "Node(NameRef)",
            "Token(Identifier, \"x\")",
            "Token(Comma, \",\")",
            "Node(SelectItem)",
            "Token(Number, \"7\")",
            "Node(FromClause)",
            "Token(Keyword, \"FROM\")",
            "Node(TableReference)",
            "Node(Path)",
            "Node(NameRef)",
            "Token(Identifier, \"t\")",
        ]
    );
}

#[test]
fn parses_dialect_additions_only_when_selected() {
    let source = "SELECT x FROM @stage QUALIFY x";
    let root = parse(source, &qualify_and_stage())
        .into_result()
        .expect("Snowflake subset")
        .syntax();
    assert_eq!(root.text().to_string(), source);
    assert_eq!(
        syntax_snapshot_in(&root, &qualify_and_stage()),
        [
            "Node(Root)",
            "Node(Query)",
            "Node(Select)",
            "Token(Keyword, \"SELECT\")",
            "Token(Whitespace, \" \")",
            "Node(SelectList)",
            "Node(SelectItem)",
            "Node(ColumnRef)",
            "Node(Path)",
            "Node(NameRef)",
            "Token(Identifier, \"x\")",
            "Token(Whitespace, \" \")",
            "Node(FromClause)",
            "Token(Keyword, \"FROM\")",
            "Token(Whitespace, \" \")",
            "Node(TableReference)",
            "Node(StageReference)",
            "Node(StageName)",
            "Token(PrefixedWord, \"@stage\")",
            "Token(Whitespace, \" \")",
            "Node(WindowFilterClause)",
            "Token(Keyword, \"QUALIFY\")",
            "Token(Whitespace, \" \")",
            "Node(ColumnRef)",
            "Node(Path)",
            "Node(NameRef)",
            "Token(Identifier, \"x\")",
        ]
    );
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    let offset = source.find('@').unwrap();
    assert_eq!(error.span(), text_range(offset, offset + 1));
    assert_eq!(error.to_string(), "unexpected character");
}

#[test]
fn dialect_keyword_interpretation_is_above_the_raw_lexer() {
    let ansi = Input::new(src("QUALIFY"), &ansi::syntax());
    let ansi_word = ansi.nth(0).unwrap();
    assert_eq!(ansi_word.kind(), TokenKind::Word);
    assert!(!ansi.is_keyword(ansi_word, "QUALIFY"));
    // The input reports facts about a word, never its tree kind: the grammar decides that (D91).
    assert_eq!(ansi.tree_kind(ansi_word), TreeKind::Word);

    let snowflake = Input::new(src("QUALIFY"), &qualify_and_stage());
    let snowflake_word = snowflake.nth(0).unwrap();
    assert_eq!(snowflake_word.kind(), TokenKind::Word);
    assert!(snowflake.is_keyword(snowflake_word, "QUALIFY"));
    assert_eq!(snowflake.tree_kind(snowflake_word), TreeKind::Word);
}

#[test]
fn reports_malformed_input_offsets_and_expectations() {
    let error = parse("SELECT FROM t", &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.span(), text_range(7, 11));
    assert_eq!(error.expected(), Some(&Expectation::SelectItem));
    assert_eq!(
        error.found(),
        Some(&FoundToken::Keyword(Word::other("FROM")))
    );
    assert_eq!(
        error.help(),
        Some(&Help::Static(
            "In SQL, the SELECT list supplies values to return, commonly column references or expressions; a nested SELECT may also appear as an item."
        ))
    );

    let source = "SELECT x FROM";
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.span(), text_range(source.len(), source.len()));
    assert_eq!(error.expected(), Some(&Expectation::TableReference));
    assert_eq!(error.found(), None);

    let source = "SELECT 'oops";
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(
        error.span(),
        text_range(source.find('\'').unwrap(), source.len())
    );
    assert_eq!(error.to_string(), "unterminated string literal");
}

#[test]
fn error_span_and_diagnostic_label_use_utf8_byte_offsets() {
    let source = "SELECT 'é', FROM t";
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    let start = source.find("FROM").unwrap();

    assert_eq!(error.span(), text_range(start, start + 4));
    assert_eq!(
        &source[usize::from(error.span().start())..usize::from(error.span().end())],
        "FROM"
    );
    let diagnostic = error.to_diagnostic(source);
    assert_eq!(
        diagnostic.primary_span(),
        Some(text_range(start, start + 4))
    );
}

#[test]
fn rejects_dialect_grammar_under_ansi_mode() {
    let source = "SELECT x FROM t AS u QUALIFY x";
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    let offset = source.find("QUALIFY").unwrap();
    assert_eq!(error.span(), text_range(offset, offset + 7));
    assert_eq!(error.expected(), Some(&statement_end()));
}

#[test]
fn parses_ctes_and_nested_queries_into_distinct_cst_nodes() {
    let source = "WITH c AS (SELECT x) SELECT * FROM (SELECT x)";
    let root = parse(source, &ansi::syntax())
        .into_result()
        .expect("CTE and derived query")
        .syntax();
    assert_eq!(root.text().to_string(), source);
    let node_kinds: Vec<_> = syntax_snapshot(&root)
        .into_iter()
        .filter(|entry| entry.starts_with("Node("))
        .collect();
    assert_eq!(
        node_kinds,
        [
            "Node(Root)",
            "Node(Query)",
            "Node(WithClause)",
            "Node(CommonTableExpression)",
            "Node(Name)",
            "Node(ParenthesizedQuery)",
            "Node(Query)",
            "Node(Select)",
            "Node(SelectList)",
            "Node(SelectItem)",
            "Node(ColumnRef)",
            "Node(Path)",
            "Node(NameRef)",
            "Node(Select)",
            "Node(SelectList)",
            "Node(SelectItem)",
            "Node(FromClause)",
            "Node(TableReference)",
            "Node(ParenthesizedQuery)",
            "Node(Query)",
            "Node(Select)",
            "Node(SelectList)",
            "Node(SelectItem)",
            "Node(ColumnRef)",
            "Node(Path)",
            "Node(NameRef)",
        ]
    );
}

#[test]
fn parses_set_operations_as_a_query_expression() {
    let source = "SELECT a UNION ALL SELECT b";
    let root = parse(source, &ansi::syntax())
        .into_result()
        .expect("set operation")
        .syntax();
    assert_eq!(root.text().to_string(), source);
    assert_eq!(
        syntax_snapshot(&root),
        [
            "Node(Root)",
            "Node(Query)",
            "Node(SetOperation)",
            "Node(Select)",
            "Token(Keyword, \"SELECT\")",
            "Token(Whitespace, \" \")",
            "Node(SelectList)",
            "Node(SelectItem)",
            "Node(ColumnRef)",
            "Node(Path)",
            "Node(NameRef)",
            "Token(Identifier, \"a\")",
            "Token(Whitespace, \" \")",
            "Token(SetOperator, \"UNION\")",
            "Token(Whitespace, \" \")",
            "Token(Keyword, \"ALL\")",
            "Token(Whitespace, \" \")",
            "Node(Select)",
            "Token(Keyword, \"SELECT\")",
            "Token(Whitespace, \" \")",
            "Node(SelectList)",
            "Node(SelectItem)",
            "Node(ColumnRef)",
            "Node(Path)",
            "Node(NameRef)",
            "Token(Identifier, \"b\")",
        ]
    );
}

#[test]
fn parses_every_query_production_and_rejects_incomplete_forms() {
    let valid = [
        "SELECT x;",
        "WITH RECURSIVE c AS (SELECT x) SELECT x",
        "WITH a AS (SELECT x), b AS ((SELECT y)) SELECT z FROM b",
        "SELECT x UNION SELECT y INTERSECT ALL SELECT z EXCEPT DISTINCT SELECT q",
        "(SELECT x UNION SELECT y)",
    ];
    for source in valid {
        let root = parse(source, &ansi::syntax())
            .into_result()
            .unwrap_or_else(|error| panic!("expected valid query {source:?}: {error}"))
            .syntax();
        assert_eq!(root.text().to_string(), source, "{source:?}");
    }

    let invalid = [
        "WITH SELECT x",
        "WITH c AS SELECT x",
        "WITH c AS (SELECT x; ) SELECT y",
        "WITH c AS (SELECT x), SELECT y",
        "SELECT x UNION",
        "SELECT x INTERSECT ALL",
        "SELECT x UNION ALL DISTINCT SELECT y",
        "SELECT x UNION EXCEPT SELECT y",
    ];
    for source in invalid {
        assert!(
            parse(source, &ansi::syntax()).into_result().is_err(),
            "expected invalid query {source:?} to be rejected"
        );
    }
}

#[test]
fn query_entry_point_rejects_non_query_statement_families() {
    for source in ["TRUNCATE t", "GRANT SELECT ON t TO u"] {
        let error = parse(source, &ansi::syntax())
            .into_result()
            .unwrap_err()
            .first()
            .clone();
        assert_eq!(
            error.expected(),
            Some(&Expectation::Statement),
            "{source:?}"
        );
        assert_eq!(error.span().start(), TextSize::from(0), "{source:?}");
    }
}

#[test]
fn allows_non_clause_keywords_as_names() {
    let source = "SELECT date, user FROM value";
    let root = parse(source, &ansi::syntax())
        .into_result()
        .expect("non-clause keywords as names")
        .syntax();
    assert_eq!(root.text().to_string(), source);
}

#[test]
fn a_digit_led_run_in_ansi_is_one_lexical_error_at_its_exact_span() {
    use super::ParseErrorKind;
    use chronicle_lexer::LexErrorKind;
    // SQL:2011 WD 5.2 SR7: a non-delimiter token is followed by a delimiter or separator, so the
    // whole run is malformed, not a number and a name (D91, R8).
    for (source, run) in [
        ("SELECT 1eg3", "1eg3"),
        ("SELECT 1e+", "1e+"),
        ("SELECT 1abc", "1abc"),
    ] {
        let errors = parse(source, &ansi::syntax()).into_result().unwrap_err();
        let error = errors.first();
        assert_eq!(
            error.kind(),
            &ParseErrorKind::Lexical(LexErrorKind::MalformedNumber),
            "{source:?}"
        );
        let start = TextSize::try_from(source.find(run).unwrap()).unwrap();
        assert_eq!(
            error.span(),
            TextRange::at(start, TextSize::of(run)),
            "{source:?}"
        );
    }
}

#[test]
fn parse_preserves_partial_cst_and_records_errors() {
    let source = "SELECT x FROM )";
    let output = parse(source, &ansi::syntax());
    assert!(!output.errors().is_empty());
    assert_eq!(output.syntax().text().to_string(), source);
    assert!(
        syntax_snapshot(&output.syntax())
            .iter()
            .any(|entry| entry == "Node(Error)")
    );
}

#[test]
fn oversized_source_yields_an_empty_root_and_one_error_instead_of_panicking() {
    // A real 4 GiB string is never allocated: the output builder is exercised directly.
    let output = super::Parse::source_too_large(
        chronicle_lexer::SourceTooLarge { len: 5_000_000_000 },
        &ansi::syntax(),
    );
    assert_eq!(output.syntax().text().to_string(), "");
    assert_eq!(output.errors().len(), 1);
    assert!(output.errors()[0].to_string().contains("5000000000 bytes"));
    assert_eq!(output.errors()[0].span(), text_range(0, 0));
}

#[test]
fn error_types_are_send_sync_and_static() {
    fn assert_send_sync_static<T: Send + Sync + 'static>() {}
    assert_send_sync_static::<super::ParseError>();
    assert_send_sync_static::<chronicle_lexer::LexError>();
    assert_send_sync_static::<chronicle_lexer::LexErrorKind>();
    assert_send_sync_static::<chronicle_lexer::SourceTooLarge>();
}

#[test]
fn recovery_keeps_every_byte_for_lexical_errors() {
    for source in [
        "SELECT 'oops",
        "SELECT x £ FROM t",
        "SELECT [a",
        "/* open",
        "SELECT $t$x",
        "SELECT x ! y",
        "SELECT x FROM t WHERE £",
    ] {
        let output = parse(source, &ansi::syntax());
        assert!(!output.errors().is_empty(), "{source:?}");
        assert_eq!(output.syntax().text().to_string(), source, "{source:?}");
    }
}

#[test]
fn recovery_keeps_every_byte_when_dialect_punctuation_has_no_word() {
    for source in [
        "SELECT x FROM @",
        "SELECT x FROM @ t",
        "@",
        "SELECT ! FROM t",
    ] {
        let output = parse(source, &qualify_and_stage());
        assert!(!output.errors().is_empty(), "{source:?}");
        assert_eq!(output.syntax().text().to_string(), source, "{source:?}");
    }
}

fn is_trivia_kind(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
    )
}

#[test]
fn trivia_is_not_inside_nodes_at_the_edges() {
    let sources = [
        "  SELECT /*c*/ x ,\n y  -- end",
        "SELECT x FROM t -- keep me",
        "-- lead\nWITH c AS ( SELECT x ) SELECT * FROM c ;  ",
        "SELECT a /* mid */ UNION ALL SELECT b",
    ];
    for source in sources {
        let root = parse(source, &ansi::syntax())
            .into_result()
            .unwrap()
            .syntax();
        assert_eq!(root.text().to_string(), source, "{source:?}");
        for node in root.descendants().filter(|n| n.kind() != SyntaxKind::Root) {
            let first = node.first_token().unwrap().kind();
            let last = node.last_token().unwrap().kind();
            assert!(
                !is_trivia_kind(first),
                "{source:?}: {:?} starts with trivia",
                node.kind()
            );
            assert!(
                !is_trivia_kind(last),
                "{source:?}: {:?} ends with trivia",
                node.kind()
            );
        }
    }
}

#[test]
fn trailing_and_leading_trivia_belong_to_the_root() {
    let source = "  SELECT x  -- end";
    let root = parse(source, &ansi::syntax())
        .into_result()
        .unwrap()
        .syntax();
    let first = root.first_token().unwrap();
    let last = root.last_token().unwrap();
    assert_eq!((first.kind(), first.text()), (SyntaxKind::Whitespace, "  "));
    assert_eq!(last.kind(), SyntaxKind::LineComment);
    assert_eq!(first.parent().unwrap().kind(), SyntaxKind::Root);
    assert_eq!(last.parent().unwrap().kind(), SyntaxKind::Root);
}

#[test]
fn recovery_creates_no_empty_error_node_when_nothing_remains() {
    let output = parse("SELECT x FROM", &ansi::syntax());
    assert_eq!(output.errors().len(), 1);
    assert!(
        output
            .syntax()
            .descendants()
            .all(|node| node.kind() != SyntaxKind::Error)
    );
}

#[test]
fn each_lexical_error_is_reported_exactly_once() {
    for (source, expected) in [
        ("SELECT 'oops", 1),
        ("SELECT x £ FROM t", 1),
        ("/* open", 1),
        ("SELECT £ FROM t WHERE £", 2),
    ] {
        let output = parse(source, &ansi::syntax());
        let lexical = output
            .errors
            .iter()
            .filter(|error| error.expected().is_none())
            .count();
        assert_eq!(lexical, expected, "{source:?}: {:?}", output.errors());
        assert_eq!(output.syntax().text().to_string(), source, "{source:?}");
    }
}

fn significant_tokens(root: &SyntaxNode) -> Vec<(SyntaxKind, String)> {
    root.descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .filter(|token| !is_trivia_kind(token.kind()))
        .map(|token| (token.kind(), token.text().to_string()))
        .collect()
}

#[test]
fn a_dialect_keyword_is_only_reserved_as_a_name_in_that_dialect() {
    let source = "SELECT qualify FROM t";
    let _ = parse(source, &ansi::syntax())
        .into_result()
        .expect("QUALIFY is an ordinary name under ANSI");
    let error = parse(source, &qualify_and_stage())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.expected(), Some(&Expectation::SelectItem));
    assert_eq!(
        error.found(),
        Some(&FoundToken::Keyword(Word::other("QUALIFY")))
    );
}

#[test]
fn name_positions_hold_identifier_tokens_never_keyword_tokens() {
    // DATE, USER and VALUE are on the ANSI reserved word list but are accepted as names here.
    let source = "WITH value AS (SELECT date, user FROM value) SELECT * FROM value";
    let root = parse(source, &ansi::syntax())
        .into_result()
        .unwrap()
        .syntax();
    let tokens = significant_tokens(&root);
    for (kind, text) in &tokens {
        let is_name_word = ["value", "date", "user"]
            .iter()
            .any(|name| text.eq_ignore_ascii_case(name));
        if is_name_word {
            assert_eq!(
                *kind,
                SyntaxKind::Identifier,
                "{text:?} is in a name position"
            );
        }
        if *kind == SyntaxKind::Keyword {
            assert!(
                ["WITH", "AS", "SELECT", "FROM"]
                    .iter()
                    .any(|keyword| text.eq_ignore_ascii_case(keyword)),
                "{text:?} is not a keyword in this statement"
            );
        }
    }
}

#[test]
fn quoted_reserved_words_are_quoted_identifier_names() {
    let source = "SELECT \"SELECT\", `from` FROM [where]";
    let dialect = TestDialect::builder(
        "quotes",
        chronicle_lexer::LexicalConfig {
            identifier_quotes: vec![
                IdentifierQuote::DoubleQuote,
                IdentifierQuote::Backtick,
                IdentifierQuote::Bracket,
            ],
            symbols: Vec::new(),
            ..ansi::syntax().lexical().clone()
        },
    )
    .build()
    .unwrap();
    let root = parse(source, &dialect).into_result().unwrap().syntax();
    let quoted: Vec<_> = significant_tokens(&root)
        .into_iter()
        .filter(|(kind, _)| *kind == SyntaxKind::QuotedIdentifier)
        .map(|(_, text)| text)
        .collect();
    assert_eq!(quoted, ["\"SELECT\"", "`from`", "[where]"]);
}

#[test]
fn unexpected_select_item_has_a_typed_kind_and_exact_span() {
    use super::ParseErrorKind;
    let error = parse("SELECT FROM t", &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedToken {
            found: FoundToken::Keyword(Word::other("FROM")),
            expected: Expectation::SelectItem,
        }
    );
    assert_eq!(error.span(), text_range(7, 11));
    assert_eq!(
        error.to_string(),
        "expected a select item, found keyword `FROM`"
    );
}

#[test]
fn a_missing_keyword_names_the_keyword() {
    let error = parse("SELECT x AS y t", &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.expected(), Some(&statement_end()));
    let error = parse("WITH c SELECT x", &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(
        error.expected(),
        Some(&Expectation::Keyword(super::keywords::Keyword::As))
    );
    assert_eq!(
        error.to_string(),
        "expected keyword `AS`, found keyword `SELECT`"
    );
}

#[test]
fn missing_syntax_is_reported_right_after_the_last_token_not_after_trivia() {
    use super::ParseErrorKind;
    let error = parse("SELECT x FROM   \n", &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedEof {
            expected: Expectation::TableReference
        }
    );
    assert_eq!(error.span(), text_range(13, 13));
    assert_eq!(error.help(), Some(&Help::AddMissing));
}

#[test]
fn literal_contents_never_appear_in_errors() {
    let error = parse("SELECT x FROM 'secret@example.com'", &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.found(), Some(&FoundToken::String));
    assert_eq!(
        error.to_string(),
        "expected a table reference, found a string literal"
    );
    assert!(!format!("{error:?}").contains("secret"));

    let error = parse("SELECT x FROM t WHERE 12345 +", &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert!(!format!("{error:?}").contains("12345"));
}

#[test]
fn a_reserved_word_used_as_a_name_gets_a_quoting_hint() {
    use super::ParseErrorKind;
    let source = "WITH select AS (SELECT 1) SELECT x";
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(
        error.kind(),
        &ParseErrorKind::ReservedWordAsName {
            word: "SELECT".into(),
            quote: Some(chronicle_lexer::IdentifierQuote::DoubleQuote),
        }
    );
    assert_eq!(error.span(), text_range(5, 11));
    assert_eq!(
        error.help().map(ToString::to_string).as_deref(),
        Some("`SELECT` is a reserved word; quote it to use it as a name")
    );
    let output = parse("WITH \"select\" AS (SELECT 1) SELECT x", &ansi::syntax());
    assert!(output.errors().is_empty(), "{:?}", output.errors());
}

#[test]
fn every_error_kind_has_a_stable_code_display_and_in_bounds_span() {
    use chronicle_lexer::{LexError, LexErrorKind};
    let samples: Vec<(String, Syntax)> = [
        "SELECT FROM t",
        "SELECT x FROM",
        "SELECT 'oops",
        "SELECT [a",
        "/* open",
        "SELECT $t$x",
        "SELECT x £ y",
        "WITH select AS (SELECT 1) SELECT x",
        "TRUNCATE t",
        "SELECT 1abc",
        r"SELECT U&'\00zz'",
    ]
    .iter()
    .map(|source| ((*source).to_owned(), ansi::syntax()))
    .collect();
    let mut codes = std::collections::BTreeSet::new();
    for (source, dialect) in &samples {
        let error = parse(source, dialect)
            .into_result()
            .unwrap_err()
            .first()
            .clone();
        let code = error.code().as_str();
        assert!(code.starts_with("chronicle::"), "{source:?}: {code}");
        assert!(!error.to_string().is_empty(), "{source:?}");
        assert!(
            usize::from(error.span().end()) <= source.len(),
            "{source:?}"
        );
        let diagnostic = error.to_diagnostic(source);
        assert_eq!(diagnostic.code.as_str(), code, "{source:?}");
        assert!(diagnostic.primary_span().is_some(), "{source:?}");
        codes.insert(code);
    }
    assert!(codes.contains("chronicle::parse::unexpected_token"));
    assert!(codes.contains("chronicle::parse::unexpected_eof"));
    assert!(codes.contains("chronicle::parse::reserved_word_as_name"));
    assert!(codes.contains("chronicle::lex::unterminated_string"));
    assert!(codes.contains("chronicle::lex::unterminated_block_comment"));
    assert!(codes.contains("chronicle::lex::invalid_name"));
    assert!(codes.contains("chronicle::lex::malformed_number"));
    assert!(codes.contains("chronicle::parse::invalid_unicode_escape"));

    // A lexical error converts without losing its kind or extent.
    let lex = LexError {
        kind: LexErrorKind::UnterminatedString,
        span: text_range(7, 12),
    };
    let error = super::ParseError::from(lex);
    assert_eq!(error.span(), text_range(7, 12));
    assert_eq!(error.to_string(), lex.kind.to_string());
    assert_eq!(error.code().as_str(), "chronicle::lex::unterminated_string");
    assert_eq!(
        super::ParseError::from(chronicle_lexer::SourceTooLarge { len: 9 })
            .code()
            .as_str(),
        "chronicle::source::too_large"
    );
}

#[test]
fn parse_returns_every_error_as_one_error_value() {
    use super::{ParseErrorKind, ParseErrors};
    use chronicle_lexer::LexErrorKind;

    // `£` extends a word (D91), and is no name character in the standard's repertoire.
    let errors = parse("SELECT FROM t £", &ansi::syntax())
        .into_result()
        .unwrap_err();
    assert_eq!(errors.iter().count(), 2);
    assert_eq!(errors.first().expected(), Some(&Expectation::SelectItem));
    let second = errors.iter().nth(1).unwrap();
    assert_eq!(
        second.kind(),
        &ParseErrorKind::Lexical(LexErrorKind::InvalidName)
    );
    assert_eq!(
        errors.to_string(),
        "expected a select item, found keyword `FROM` (and 1 more)"
    );
    let spans: Vec<_> = errors.iter().map(|error| error.span()).collect();
    let by_value: Vec<_> = errors.into_iter().map(|error| error.span()).collect();
    assert_eq!(spans, by_value);

    // A single error has no "and N more" suffix, and an empty list is not an error value.
    let one = parse("SELECT 1 +", &ansi::syntax())
        .into_result()
        .unwrap_err();
    assert!(!one.to_string().contains("more"));
    assert!(ParseErrors::try_from(Vec::new()).is_err());
    fn assert_error<E: std::error::Error + Send + Sync + 'static>() {}
    assert_error::<ParseErrors>();
}

#[test]
fn an_unclosed_parenthesis_points_at_both_places() {
    use super::{ParseErrorKind, error::Delimiter};

    let source = "SELECT x FROM (SELECT y";
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnclosedDelimiter {
            delimiter: Delimiter::Parenthesis
        }
    );
    // Zero-width right after the last token, with the `(` as a related span.
    assert_eq!(error.span(), text_range(source.len(), source.len()));
    let open = source.find('(').unwrap();
    assert_eq!(
        error.related_spans().collect::<Vec<_>>(),
        [text_range(open, open + 1)]
    );
    assert_eq!(error.to_string(), "unclosed parenthesis");
    let diagnostic = error.to_diagnostic(source);
    assert_eq!(diagnostic.labels.len(), 2, "primary and the opening paren");
    assert_eq!(diagnostic.labels[1].span, text_range(open, open + 1));
    let fix = diagnostic.machine_applicable().next().expect("a fix");
    assert_eq!(fix.apply(source).unwrap(), format!("{source})"));
    assert_eq!(
        error.code().as_str(),
        "chronicle::parse::unclosed_delimiter"
    );
}

#[test]
fn a_stray_token_before_the_closing_parenthesis_is_unexpected_and_still_points_at_the_open() {
    let source = "SELECT x FROM (SELECT y AS a junk";
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.expected(), Some(&Expectation::Symbol(Symbol::RParen)));
    assert_eq!(error.found(), Some(&FoundToken::Identifier("junk".into())));
    let open = source.find('(').unwrap();
    assert_eq!(
        error.related_spans().collect::<Vec<_>>(),
        [text_range(open, open + 1)]
    );
}

#[test]
fn missing_syntax_is_a_zero_width_span_at_the_end_of_the_last_token() {
    let source = "SELECT x FROM";
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.span(), text_range(13, 13));
    let diagnostic = error.to_diagnostic(source);
    assert_eq!(diagnostic.primary_span(), Some(text_range(13, 13)));

    // Multi-byte text before the gap keeps the span on a character boundary.
    let source = "SELECT 'é' FROM";
    let error = parse(source, &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert!(source.is_char_boundary(usize::from(error.span().start())));

    // Empty input is a file with no statements, which is valid.
    assert!(parse("", &ansi::syntax()).into_result().is_ok());
    // A statement that ends the input too soon is drawn under the last token before the gap.
    let error = parse("SELECT 1 +", &ansi::syntax())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.span(), text_range(10, 10));
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<super::Parse>();
};

#[test]
fn a_parse_result_crosses_threads_and_rebuilds_its_tree_on_demand() {
    let parse = parse("SELECT x FROM t -- c", &ansi::syntax());
    assert!(parse.errors().is_empty());
    let text = std::thread::spawn(move || parse.syntax().text().to_string())
        .join()
        .unwrap();
    assert_eq!(text, "SELECT x FROM t -- c");
}

#[test]
fn a_parse_result_exposes_errors_and_converts_into_a_result() {
    let good = parse("SELECT x", &ansi::syntax());
    assert_eq!(good.syntax().text().to_string(), "SELECT x");
    assert_eq!(
        good.clone()
            .into_result()
            .unwrap()
            .syntax()
            .text()
            .to_string(),
        "SELECT x"
    );

    let bad = parse("SELECT FROM t £", &ansi::syntax());
    assert_eq!(bad.errors().len(), 2);
    assert_eq!((&bad).into_iter().count(), 2);
    assert_eq!(bad.syntax().text().to_string(), "SELECT FROM t £");
    let errors = bad.into_result().unwrap_err();
    assert_eq!(errors.iter().count(), 2);
}

#[test]
fn every_node_kind_the_grammar_emits_has_exactly_one_owning_module() {
    use super::grammar::NODE_KIND_OWNERS;
    use std::collections::{BTreeMap, BTreeSet};

    let mut owner_of = BTreeMap::new();
    for (module, kinds) in NODE_KIND_OWNERS {
        for kind in *kinds {
            let previous = owner_of.insert(*kind, *module);
            assert!(previous.is_none(), "{kind:?} is owned by two modules");
        }
    }

    // Fixtures that between them exercise every production, including a dialect clause and
    // recovery. A node kind that appears here but is not in the table (or the reverse) fails.
    // A dialect whose table source uses the core `TableSource` role.
    let role_source = TestDialect::builder("role-source", ansi_lexing_with_at())
        .token_form(name!("stage"), Symbol::At)
        .table_source(SourceSpec::new(
            name!("stage"),
            NodeRef::Role(Role::TableSource),
            spec::token(name!("stage")),
        ))
        .build()
        .unwrap();
    // A dialect with a word postfix operator, so every expression node kind is exercised.
    let postfix = TestDialect::builder("postfix", ansi::syntax().lexical().clone())
        .non_reserved([Word::other("ISNULL")])
        .operator_level(
            Level::new(
                name!("post"),
                Assoc::Left,
                [Operator::postfix(Word::other("ISNULL"))],
            ),
            LevelPlacement::TighterThan(AnsiLevel::Cast.into()),
        )
        .build()
        .unwrap();
    let fixtures = [
        ("SELECT -a + (b * c) isnull", &postfix),
        ("SELECT x FROM @stage", &role_source),
        ("SELECT t.*, a AS b, c d FROM s.t u", &ansi::syntax()),
        (
            "CREATE OR REPLACE VIEW s.v (a, b) AS SELECT 1, 2 UNION SELECT 3, 4; ;; SELECT 5",
            &ansi::syntax(),
        ),
        (
            "WITH c (a, b) AS NOT MATERIALIZED (SELECT 1, 2) SELECT a FROM c",
            &ansi::syntax(),
        ),
        (
            "SELECT a FROM t x LEFT OUTER JOIN u ON x.a = u.a JOIN v USING (b, c), w",
            &ansi::syntax(),
        ),
        (
            "SELECT CAST(a AS int), CASE WHEN a THEN 1 ELSE 2 END, EXTRACT(year FROM d)",
            &ansi::syntax(),
        ),
        (
            "SELECT DISTINCT a FROM t WHERE a > 1 GROUP BY a HAVING count(*) > 1 ORDER BY a DESC NULLS LAST, b LIMIT 5 OFFSET 2",
            &ansi::syntax(),
        ),
        (
            "SELECT f(a, 1) BETWEEN 1 AND 2, x::numeric(10, 2), count(*), now()",
            &ansi::syntax(),
        ),
        (
            "WITH c AS (SELECT x) SELECT * FROM (SELECT x) UNION ALL SELECT y FROM t",
            &ansi::syntax(),
        ),
        (
            "SELECT trim(BOTH 'x' FROM a), a = ANY (SELECT 1), sum(a) OVER (PARTITION BY b ORDER BY c ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) FROM t WINDOW w AS (ORDER BY a)",
            &ansi::syntax(),
        ),
        (
            "INSERT INTO t (a, b) VALUES (1, 2), (3, 4) RETURNING a; UPDATE t AS x SET a = 1, b = b + 1 FROM u WHERE x.id = u.id RETURNING a; DELETE FROM t USING u WHERE t.id = u.id; MERGE INTO t USING s ON t.id = s.id WHEN MATCHED AND s.x > 1 THEN UPDATE SET a = s.a WHEN NOT MATCHED THEN INSERT (a) VALUES (s.a) WHEN NOT MATCHED BY SOURCE THEN DELETE",
            &ansi::syntax(),
        ),
        (
            "CREATE TABLE IF NOT EXISTS s.t (id BIGINT NOT NULL PRIMARY KEY, name VARCHAR(20) DEFAULT 'x' UNIQUE, ref INT REFERENCES o (id), CONSTRAINT c CHECK (id > 0), FOREIGN KEY (ref) REFERENCES o (id)); ALTER TABLE t ADD COLUMN c INT, DROP COLUMN IF EXISTS d CASCADE, RENAME COLUMN a TO b, ALTER COLUMN e SET DATA TYPE TEXT; ALTER TABLE t RENAME TO u; DROP TABLE IF EXISTS a, b.c CASCADE",
            &ansi::syntax(),
        ),
        ("SELECT x FROM @stage QUALIFY x", &qualify_and_stage()),
        (
            "SELECT INTERVAL '1' DAY, DATE '2024-01-01', STRUCT(1 AS a)",
            &ansi::syntax(),
        ),
        ("SELECT ARRAY[1, 2]", &subscript_dialect()),
        ("SELECT U&'x' UESCAPE '!'", &ansi::syntax()),
        ("SELECT a IN (SELECT 1)", &ansi::syntax()),
        ("SELECT * EXCEPT (a) REPLACE (1 AS b)", &wildcard_dialect()),
        ("SELECT x FROM )", &ansi::syntax()),
    ];
    let mut emitted = BTreeSet::new();
    for (sql, dialect) in fixtures {
        let input = Input::new(src(sql), dialect);
        let (events, _) = grammar::parse_events(&input);
        for event in events {
            // A dialect's private kinds belong to the dialect, not to a grammar module.
            if let Event::Start(kind) = event
                && kind.is_core()
            {
                emitted.insert(kind);
            }
        }
    }
    let owned: BTreeSet<_> = owner_of.keys().copied().collect();
    assert_eq!(
        emitted, owned,
        "node kinds emitted vs listed in NODE_KIND_OWNERS"
    );
}

#[test]
fn ansi_reserved_words_are_reported_as_keywords_but_not_given_a_tree_kind_by_the_input() {
    let input = Input::new(src("CREATE"), &ansi::syntax());
    let token = input.nth(0).unwrap();
    assert!(input.is_keyword(token, "CREATE"));
    assert_eq!(input.tree_kind(token), TreeKind::Word);
}

#[test]
fn a_dialect_built_at_runtime_changes_what_parses() {
    // `SET` is a clause word under ANSI, so it cannot be a name; a dialect may allow it.
    let source = "SELECT set FROM t";
    assert!(parse(source, &ansi::syntax()).into_result().is_err());
    let lenient = TestDialect::builder("lenient", ansi::syntax().lexical().clone())
        .unreserve([Word::other("set")])
        .build()
        .unwrap();
    let _ = parse(source, &lenient)
        .into_result()
        .expect("SET is a name in this dialect");

    // Reserving a word makes it a keyword but does not give it a clause: the dialect has to
    // declare the clause (see the clause engine tests below).
    let source = "SELECT x FROM t QUALIFY x";
    assert!(parse(source, &ansi::syntax()).into_result().is_err());
    let reserved_only = TestDialect::builder("reserved-only", ansi::syntax().lexical().clone())
        .reserve([Word::other("QUALIFY")])
        .build()
        .unwrap();
    assert!(parse(source, &reserved_only).into_result().is_err());
    // ...and it is reserved there, so it is no longer a name.
    assert!(
        parse("SELECT qualify FROM t", &reserved_only)
            .into_result()
            .is_err()
    );
    let _ = parse(source, &qualify_and_stage())
        .into_result()
        .expect("the POC declares a QUALIFY clause");

    // A word prefix the dialect's lexing declares makes one token with the following word.
    let staged = TestDialect::builder("staged", ansi_lexing_with_at())
        .token_form(name!("stage"), Symbol::At)
        .build()
        .unwrap();
    // ...but a token with no rule that uses it is not a table.
    assert!(
        parse("SELECT x FROM @stage", &staged)
            .into_result()
            .is_err()
    );
    assert!(
        parse("SELECT x FROM @stage", &ansi::syntax())
            .into_result()
            .is_err()
    );
}

#[test]
fn dialect_words_are_owned_so_a_word_computed_at_runtime_can_be_named_in_errors() {
    // Built from runtime data, not a `&'static str`: a builder may compute its words.
    let word = String::from("qualify").to_uppercase();
    let expectation = Expectation::Word(Word::other(&word));
    assert_eq!(expectation.to_string(), "keyword `QUALIFY`");
    assert_eq!(expectation.clone(), expectation);
    assert_ne!(
        expectation,
        Expectation::Keyword(super::keywords::Keyword::As)
    );
}

// Clause engine: clauses come from the dialect's spec, not from the grammar.

fn clause(name: &str, anchor: Anchor, node: NodeRef, rule: Rule) -> ClauseSpec {
    ClauseSpec::new(Name::new(name).unwrap(), anchor, node, rule)
}

fn after(name: &str) -> Anchor {
    Anchor::After(ClauseKey::from(Name::new(name).unwrap()))
}

fn private(name: &str) -> NodeRef {
    NodeRef::Private(NodeName::new(name).unwrap())
}

fn kinds_in(parse: &super::Parse) -> Vec<SyntaxKind> {
    parse
        .syntax()
        .descendants()
        .map(|node| node.kind())
        .collect()
}

fn first_error(source: &str, dialect: &Syntax) -> super::ParseError {
    parse(source, dialect)
        .into_result()
        .unwrap_err()
        .first()
        .clone()
}

#[test]
fn a_declared_role_clause_produces_the_core_kind_and_a_private_clause_a_dialect_kind() {
    let dialect = TestDialect::builder("x", ansi::syntax().lexical().clone())
        .reserve([Word::other("QUALIFY")])
        .non_reserved([Word::other("SAMPLE")])
        .select_clause(clause(
            "qualify",
            after("having"),
            NodeRef::Role(Role::WindowFilter),
            spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
        ))
        .select_clause(clause(
            "sample",
            after("qualify"),
            private("SampleClause"),
            spec::seq([spec::word(Word::other("SAMPLE")), spec::literal()]),
        ))
        .build()
        .unwrap();
    let output = parse("SELECT a FROM t QUALIFY a SAMPLE 10", &dialect)
        .into_result()
        .unwrap();
    let kinds = kinds_in(&output);
    assert!(kinds.contains(&SyntaxKind::WindowFilterClause));
    let sample = SyntaxKind::from_raw(dialect.private_kind("SampleClause").unwrap());
    assert_eq!(kinds.iter().filter(|kind| **kind == sample).count(), 1);
    assert_eq!(
        format!("{sample:?}"),
        format!("Ext({})", chronicle_syntax::SyntaxKind::CORE_END)
    );
    // Lossless, as everything else.
    assert_eq!(
        output.syntax().text().to_string(),
        "SELECT a FROM t QUALIFY a SAMPLE 10"
    );
}

#[test]
fn a_clause_that_appears_twice_is_a_duplicate_with_the_first_as_related_span() {
    let error = first_error("SELECT x FROM t QUALIFY x QUALIFY y", &qualify_and_stage());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::DuplicateClause {
            clause: ClauseKey::from(name!("qualify"))
        }
    );
    assert_eq!(error.span(), TextRange::new(26.into(), 33.into()));
    assert_eq!(
        error.related_spans().collect::<Vec<_>>(),
        [TextRange::new(16.into(), 23.into())]
    );
    assert_eq!(error.related_kind(), Some(super::RelatedKind::FirstClause));
    assert_eq!(error.code().as_str(), "chronicle::parse::duplicate_clause");
    assert_eq!(
        error.to_string(),
        "the `qualify` clause appears more than once"
    );
}

#[test]
fn a_clause_after_one_that_must_follow_it_is_out_of_order() {
    let dialect = TestDialect::builder("x", ansi::syntax().lexical().clone())
        .reserve([Word::other("HINT")])
        .select_clause(clause(
            "hint",
            Anchor::Before(CoreClause::From.into()),
            private("HintClause"),
            spec::seq([spec::word(Word::other("HINT")), spec::name()]),
        ))
        .build()
        .unwrap();
    let error = first_error("SELECT x FROM t HINT h", &dialect);
    assert_eq!(
        error.kind(),
        &ParseErrorKind::ClauseOutOfOrder {
            clause: ClauseKey::from(name!("hint")),
            must_precede: CoreClause::From.into()
        }
    );
    // The related span is the FROM that should have come after.
    assert_eq!(
        error.related_spans().collect::<Vec<_>>(),
        [TextRange::new(9.into(), 13.into())]
    );
    assert_eq!(error.related_kind(), Some(super::RelatedKind::LaterClause));
}

#[test]
fn the_longest_matching_form_is_chosen_by_two_tokens_of_lookahead() {
    let dialect = TestDialect::builder("x", ansi::syntax().lexical().clone())
        .reserve([Word::other("SAMPLE")])
        .non_reserved([Word::other("BY")])
        .select_clause(clause(
            "sample",
            after("from"),
            private("Sample"),
            spec::seq([spec::word(Word::other("SAMPLE")), spec::literal()]),
        ))
        .select_clause(clause(
            "sample_by",
            after("sample"),
            private("SampleBy"),
            spec::seq([
                spec::word(Word::other("SAMPLE")),
                spec::word(Keyword::By),
                spec::name(),
            ]),
        ))
        .build()
        .unwrap();
    let by = SyntaxKind::from_raw(dialect.private_kind("SampleBy").unwrap());
    let plain = SyntaxKind::from_raw(dialect.private_kind("Sample").unwrap());
    let kinds = kinds_in(
        &parse("SELECT x FROM t SAMPLE BY k", &dialect)
            .into_result()
            .unwrap(),
    );
    assert!(kinds.contains(&by) && !kinds.contains(&plain));
    let kinds = kinds_in(
        &parse("SELECT x FROM t SAMPLE 5", &dialect)
            .into_result()
            .unwrap(),
    );
    assert!(kinds.contains(&plain) && !kinds.contains(&by));
}

#[test]
fn rules_are_interpreted_with_optional_alternative_and_list_parts() {
    let dialect = TestDialect::builder("x", ansi::syntax().lexical().clone())
        .reserve([Word::other("FETCH")])
        .non_reserved([
            Word::other("FIRST"),
            Word::other("NEXT"),
            Word::other("ROWS"),
        ])
        .select_clause(clause(
            "fetch",
            after("from"),
            private("FetchClause"),
            spec::seq([
                spec::word(Keyword::Fetch),
                spec::one_of([
                    spec::word(Word::other("FIRST")),
                    spec::word(Word::other("NEXT")),
                ]),
                spec::list(spec::literal(), Symbol::Comma),
                spec::opt(spec::word(Keyword::Rows)),
            ]),
        ))
        .build()
        .unwrap();
    for source in [
        "SELECT x FROM t FETCH FIRST 1",
        "SELECT x FROM t FETCH next 1, 2, 3 ROWS",
    ] {
        let output = parse(source, &dialect)
            .into_result()
            .unwrap_or_else(|e| panic!("{source}: {e:?}"))
            .syntax();
        assert_eq!(output.text().to_string(), source);
    }
    // Typed errors name what the dialect expected.
    let error = first_error("SELECT x FROM t FETCH LAST 1", &dialect);
    assert_eq!(
        error.expected(),
        Some(&Expectation::OneOf(Box::new([
            Terminal::Word(Word::other("FIRST")),
            Terminal::Word(Word::other("NEXT"))
        ])))
    );
    assert_eq!(error.span(), TextRange::new(22.into(), 26.into()));
    let error = first_error("SELECT x FROM t FETCH FIRST", &dialect);
    assert_eq!(error.expected(), Some(&Expectation::Literal));
    let error = first_error("SELECT x FROM t FETCH FIRST 1,", &dialect);
    assert!(matches!(error.kind(), ParseErrorKind::UnexpectedEof { .. }));
}

#[test]
fn a_clause_word_missing_from_a_sequence_is_expected_by_name() {
    let dialect = TestDialect::builder("x", ansi::syntax().lexical().clone())
        .reserve([Word::other("SAMPLE")])
        .non_reserved([Word::other("ROWS")])
        .select_clause(clause(
            "sample",
            after("from"),
            private("Sample"),
            spec::seq([spec::word(Word::other("SAMPLE")), spec::word(Keyword::Rows)]),
        ))
        .build()
        .unwrap();
    let error = first_error("SELECT x FROM t SAMPLE", &dialect);
    assert_eq!(
        error.expected(),
        Some(&Expectation::Word(Word::other("ROWS")))
    );
    assert!(error.to_string().contains("keyword `ROWS`"));
}

#[test]
fn a_dialect_without_clauses_still_rejects_trailing_words() {
    let error = first_error("SELECT x FROM t QUALIFY x", &ansi::syntax());
    assert_eq!(error.expected(), Some(&statement_end()));
}

// Table sources and token forms.

fn stage_dialect(node: NodeRef) -> Syntax {
    TestDialect::builder("stages", ansi_lexing_with_at())
        .token_form(name!("stage"), Symbol::At)
        .table_source(SourceSpec::new(
            name!("stage"),
            node,
            spec::token(name!("stage")),
        ))
        .build()
        .unwrap()
}

#[test]
fn a_declared_table_source_with_a_private_kind_names_its_node_and_token_through_the_dialect() {
    let dialect = stage_dialect(private("StageRef"));
    let output = parse("SELECT x FROM @stage", &dialect);
    assert!(output.errors().is_empty());
    let root = output.syntax();
    let reference = SyntaxKind::from_raw(dialect.private_kind("StageRef").unwrap());
    let stage_name = SyntaxKind::from_raw(dialect.private_kind("StageName").unwrap());
    let node = root.descendants().find(|n| n.kind() == reference).unwrap();
    assert_eq!(node.parent().unwrap().kind(), SyntaxKind::TableReference);
    // The token form's rule gives the token its tree kind: a `StageName` node around the
    // lexer's `PrefixedWord` token (D91).
    let name_node = node.first_child().unwrap();
    assert_eq!(name_node.kind(), stage_name);
    assert_eq!(
        name_node.first_token().unwrap().kind(),
        SyntaxKind::PrefixedWord
    );
    assert_eq!(node.text().to_string(), "@stage");
    // Plain Debug cannot name them; the parse can.
    assert_eq!(
        format!("{reference:?}"),
        format!("Ext({})", chronicle_syntax::SyntaxKind::CORE_END + 1)
    );
    assert_eq!(output.kind_name(reference), "StageRef");
    assert_eq!(output.kind_name(stage_name), "StageName");
    assert_eq!(output.kind_name(SyntaxKind::Root), "Root");
    assert_eq!(output.dialect().to_string(), dialect.label().to_string());
}

#[test]
fn the_table_source_role_is_a_core_kind() {
    let dialect = stage_dialect(NodeRef::Role(Role::TableSource));
    let root = parse("SELECT x FROM @stage", &dialect)
        .into_result()
        .unwrap()
        .syntax();
    assert!(
        root.descendants()
            .any(|node| node.kind() == SyntaxKind::TableSource)
    );
}

#[test]
fn a_table_named_like_a_source_form_is_still_a_name() {
    // `unnest(` begins a source form, but a table called `unnest` is just a name.
    let dialect = TestDialect::builder("unnesting", ansi::syntax().lexical().clone())
        .non_reserved([Word::other("UNNEST")])
        .table_source(SourceSpec::new(
            name!("unnest"),
            private("Unnest"),
            spec::seq([
                spec::word(Keyword::Unnest),
                spec::symbol(Symbol::LParen),
                spec::name(),
                spec::symbol(Symbol::RParen),
            ]),
        ))
        .build()
        .unwrap();
    let unnest = SyntaxKind::from_raw(dialect.private_kind("Unnest").unwrap());
    let kinds = kinds_in(
        &parse("SELECT x FROM unnest(arr)", &dialect)
            .into_result()
            .unwrap(),
    );
    assert!(kinds.contains(&unnest));
    let kinds = kinds_in(
        &parse("SELECT x FROM unnest", &dialect)
            .into_result()
            .unwrap(),
    );
    assert!(!kinds.contains(&unnest));
}

#[test]
fn a_token_form_needs_a_declared_prefix_and_a_clean_word() {
    let dialect = stage_dialect(private("StageRef"));
    // No word after the prefix: not a token, an unexpected character.
    assert!(parse("SELECT x FROM @", &dialect).into_result().is_err());
    // A gap between prefix and word makes two tokens, and no stage.
    for source in ["SELECT x FROM @ stage", "SELECT x FROM @/*x*/stage"] {
        let error = first_error(source, &dialect);
        assert_eq!(error.to_string(), "unexpected character", "{source}");
        let offset = source.find('@').unwrap();
        assert_eq!(error.span(), text_range(offset, offset + 1), "{source}");
    }
    // A different punctuation character is not declared.
    assert!(
        parse("SELECT x FROM #stage", &dialect)
            .into_result()
            .is_err()
    );
    // A prefixed word where it means nothing is reported with its prefix and word, as written:
    // names, not literals (R10).
    let error = first_error("SELECT @stage", &dialect);
    assert_eq!(
        error.found(),
        Some(&FoundToken::PrefixedWord {
            prefix: Symbol::At,
            word: "stage".into()
        })
    );
}

#[test]
fn in_ansi_at_is_an_unexpected_character_covering_only_itself() {
    let source = "SELECT @x";
    let input = Input::new(src(source), &ansi::syntax());
    let at = input.nth(1).unwrap();
    assert_eq!(
        (at.kind(), at.text, at.error()),
        (
            TokenKind::Unknown,
            "@",
            Some(chronicle_lexer::LexErrorKind::UnexpectedCharacter)
        )
    );
    let error = first_error(source, &ansi::syntax());
    assert_eq!(error.to_string(), "unexpected character");
    assert_eq!(error.span(), text_range(7, 8));
}

#[test]
fn the_parser_input_passes_the_lexers_prefixed_word_through_unchanged() {
    let input = Input::new(src("@stage @ stage"), &stage_dialect(private("StageRef")));
    let kinds: Vec<_> = (0..3)
        .map(|n| {
            let token = input.nth(n).unwrap();
            (token.kind(), token.text, input.tree_kind(token))
        })
        .collect();
    assert_eq!(
        kinds,
        [
            (
                TokenKind::PrefixedWord,
                "@stage",
                TreeKind::Fixed(SyntaxKind::PrefixedWord)
            ),
            (TokenKind::Unknown, "@", TreeKind::Fixed(SyntaxKind::Error)),
            (TokenKind::Word, "stage", TreeKind::Word),
        ]
    );
}

#[test]
fn a_successful_parse_keeps_its_dialect_so_private_kinds_can_be_named() {
    let dialect = stage_dialect(private("StageRef"));
    let parsed = parse("SELECT x FROM @stage", &dialect)
        .into_result()
        .unwrap();
    assert_eq!(parsed.dialect().to_string(), dialect.label().to_string());
    assert!(parsed.errors().is_empty());
    let names: Vec<_> = parsed
        .syntax()
        .descendants()
        .map(|node| parsed.kind_name(node.kind()))
        .collect();
    assert!(names.contains(&"StageRef".to_owned()));
}

// Expressions: the Pratt parser reads precedence from the dialect's operator table.

/// An expression as a parenthesised prefix-notation string, showing exactly how it grouped.
/// A `(...)` in the source prints as `[...]`.
fn sexpr(element: SyntaxElement) -> String {
    let SyntaxElement::Node(node) = element else {
        return element.to_string();
    };
    let parts: Vec<SyntaxElement> = node
        .children_with_tokens()
        .filter(|part| {
            !matches!(
                part.kind(),
                SyntaxKind::Whitespace | SyntaxKind::LineComment | SyntaxKind::BlockComment
            )
        })
        .collect();
    let words = |parts: &[SyntaxElement]| {
        parts
            .iter()
            .map(|part| part.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let last = parts.len().saturating_sub(1);
    match node.kind() {
        SyntaxKind::PrefixExpression => {
            format!("({} {})", words(&parts[..last]), sexpr(parts[last].clone()))
        }
        SyntaxKind::PostfixExpression => {
            format!("({} {})", words(&parts[1..]), sexpr(parts[0].clone()))
        }
        SyntaxKind::ParenthesizedExpression => format!(
            "[{}]",
            parts[1..last]
                .iter()
                .filter(|part| part.kind() != SyntaxKind::Comma)
                .map(|part| sexpr(part.clone()))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        // Three operands: the keywords but the last are the operator, the rest are operands.
        SyntaxKind::TernaryExpression => {
            let keywords: Vec<_> = parts
                .iter()
                .filter(|part| part.kind() == SyntaxKind::Keyword)
                .collect();
            let operator = keywords[..keywords.len() - 1]
                .iter()
                .map(|part| part.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            let operands = parts
                .iter()
                .filter(|part| part.kind() != SyntaxKind::Keyword)
                .map(|part| sexpr(part.clone()))
                .collect::<Vec<_>>()
                .join(" ");
            format!("({operator} {operands})")
        }
        // A chain of same-level operators is one flat node (M20-15): `(chain a + b - c)` when it
        // has more than one operator, `(+ a b)` when it has one.
        SyntaxKind::BinaryExpression => {
            let mut operands = Vec::new();
            let mut operators: Vec<Vec<String>> = Vec::new();
            let mut after_operand = false;
            for part in &parts {
                if is_chain_operand(part) {
                    operands.push(sexpr(part.clone()));
                    after_operand = true;
                } else {
                    if after_operand {
                        operators.push(Vec::new());
                        after_operand = false;
                    }
                    if let Some(operator) = operators.last_mut() {
                        operator.push(part.to_string());
                    }
                }
            }
            if let ([left, right], [operator]) = (operands.as_slice(), operators.as_slice()) {
                format!("({} {left} {right})", operator.join(" "))
            } else {
                let mut chain = vec!["(chain".to_owned()];
                for (index, operand) in operands.iter().enumerate() {
                    if index > 0 {
                        chain.push(operators[index - 1].join(" "));
                    }
                    chain.push(operand.clone());
                }
                format!("{})", chain.join(" "))
            }
        }
        // A dialect's private expression kinds, which have the binary shape.
        kind if !kind.is_core() => format!(
            "({} {} {})",
            words(&parts[1..last]),
            sexpr(parts[0].clone()),
            sexpr(parts[last].clone())
        ),
        _ => node.text().to_string(),
    }
}

/// Whether `part` of a binary expression is an operand: a node, or a literal or name token. The
/// rest (operator symbols and words) are its operators.
fn is_chain_operand(part: &SyntaxElement) -> bool {
    match part {
        SyntaxElement::Node(_) => true,
        SyntaxElement::Token(token) => matches!(
            token.kind(),
            SyntaxKind::Number
                | SyntaxKind::String
                | SyntaxKind::Parameter
                | SyntaxKind::QuotedIdentifier
        ),
    }
}

/// How the first select item of `SELECT <expression>` grouped.
fn grouping(expression: &str, dialect: &Syntax) -> String {
    let source = format!("SELECT {expression}");
    let parsed = parse(&source, dialect)
        .into_result()
        .unwrap_or_else(|e| panic!("{source}: {e:?}"));
    assert_eq!(parsed.syntax().text().to_string(), source);
    let item = parsed
        .syntax()
        .descendants()
        .find(|node| node.kind() == SyntaxKind::SelectItem)
        .unwrap();
    sexpr(item.first_child_or_token().unwrap())
}

#[test]
fn ansi_precedence_and_associativity_come_from_the_operator_table() {
    let ansi = ansi::syntax();
    let cases = [
        (
            "a OR b AND c = 1 + 2 * 3",
            "(OR a (AND b (= c (+ 1 (* 2 3)))))",
        ),
        // A chain of one level is one flat node (M20-15).
        ("1 - 2 - 3", "(chain 1 - 2 - 3)"),
        ("1 + 2 * 3 - 4", "(chain 1 + (* 2 3) - 4)"),
        ("a OR b OR c", "(chain a OR b OR c)"),
        ("a * b + c * d + e", "(chain (* a b) + (* c d) + e)"),
        (
            "a IS DISTINCT FROM b IS NOT DISTINCT FROM c",
            "(chain a IS DISTINCT FROM b IS NOT DISTINCT FROM c)",
        ),
        ("NOT a = b", "(NOT (= a b))"),
        ("NOT a AND b", "(AND (NOT a) b)"),
        ("NOT NOT a", "(NOT (NOT a))"),
        ("-a * b", "(* (- a) b)"),
        ("a + -b", "(+ a (- b))"),
        ("a || b || c", "(chain a || b || c)"),
        ("a::int + 1", "(+ (:: a int) 1)"),
        ("(a + b) * c", "(* [(+ a b)] c)"),
        ("a < b AND c <> d", "(AND (< a b) (<> c d))"),
        ("x", "x"),
        ("'s' + 1", "(+ 's' 1)"),
    ];
    for (source, expected) in cases {
        assert_eq!(grouping(source, &ansi), expected, "{source}");
    }
}

#[test]
fn a_subquery_in_an_expression_has_a_kind_of_its_own() {
    // Wherever an expression can stand: an operand, a select item, after `IN`, in a call.
    for (source, text) in [
        ("SELECT (SELECT 1) + 2", "(SELECT 1)"),
        ("SELECT (SELECT 1) AS a", "(SELECT 1)"),
        ("SELECT a FROM t WHERE a IN (SELECT b)", "(SELECT b)"),
        ("SELECT f(1, (SELECT 1))", "(SELECT 1)"),
        ("SELECT ((SELECT 1))", "(SELECT 1)"),
    ] {
        let parsed = parse(source, &ansi::syntax()).into_result().unwrap();
        let subqueries: Vec<_> = parsed
            .syntax()
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::SubqueryExpr)
            .collect();
        let [subquery] = subqueries.as_slice() else {
            panic!("{source}: {subqueries:?}");
        };
        assert_eq!(subquery.text().to_string(), text, "{source}");
        // Its shape: `(`, one `Query`, `)`.
        let children: Vec<_> = subquery
            .children_with_tokens()
            .map(|child| child.kind())
            .collect();
        assert_eq!(
            children,
            [SyntaxKind::LParen, SyntaxKind::Query, SyntaxKind::RParen],
            "{source}"
        );
        assert!(!kinds_in(&parsed).contains(&SyntaxKind::ParenthesizedQuery));
    }
}

#[test]
fn a_bracketed_query_that_is_no_expression_stays_a_parenthesized_query() {
    for source in [
        "(SELECT 1) UNION (SELECT 2)",
        "SELECT a FROM (SELECT 1) t",
        "WITH c AS (SELECT 1) SELECT a FROM c",
    ] {
        let parsed = parse(source, &ansi::syntax()).into_result().unwrap();
        let kinds = kinds_in(&parsed);
        assert!(kinds.contains(&SyntaxKind::ParenthesizedQuery), "{source}");
        assert!(!kinds.contains(&SyntaxKind::SubqueryExpr), "{source}");
    }
}

#[test]
fn a_dialect_adds_levels_operators_and_private_nodes_without_touching_the_parser() {
    let dialect = TestDialect::builder("extra", ansi::syntax().lexical().clone())
        .non_reserved([Word::other("ISNULL")])
        .operator_level(
            Level::new(
                name!("power"),
                Assoc::Right,
                [Operator::infix(Symbol::Caret).node(node_name!("PowExpr"))],
            ),
            LevelPlacement::TighterThan(AnsiLevel::Multiplicative.into()),
        )
        .operator_level(
            Level::new(
                name!("post"),
                Assoc::Left,
                [Operator::postfix(Word::other("ISNULL"))],
            ),
            LevelPlacement::TighterThan(AnsiLevel::Unary.into()),
        )
        .build()
        .unwrap();
    // A right-associative level tighter than `*`.
    assert_eq!(grouping("a ^ b ^ c * d", &dialect), "(* (^ a (^ b c)) d)");
    // A multi-word ANSI operator; the following FROM is not part of it.
    assert_eq!(
        grouping("a IS DISTINCT FROM b AND c", &dialect),
        "(AND (IS DISTINCT FROM a b) c)"
    );
    let parsed = parse("SELECT a IS DISTINCT FROM b FROM t", &dialect)
        .into_result()
        .unwrap();
    assert!(kinds_in(&parsed).contains(&SyntaxKind::FromClause));
    // A postfix operator.
    assert_eq!(grouping("-a isnull", &dialect), "(- (isnull a))");
    // The private node is named by the dialect and the ANSI dialect has no such operator.
    let parsed = parse("SELECT a ^ b", &dialect).into_result().unwrap();
    let pow = SyntaxKind::from_raw(dialect.private_kind("PowExpr").unwrap());
    assert!(kinds_in(&parsed).contains(&pow));
    assert!(
        parse("SELECT a ^ b", &ansi::syntax())
            .into_result()
            .is_err()
    );
}

#[test]
fn chaining_a_non_associative_operator_is_an_error_naming_both() {
    let error = first_error("SELECT a < b < c", &ansi::syntax());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::NonAssociativeOperator {
            operator: Symbol::Lt.into()
        }
    );
    assert_eq!(error.span(), TextRange::new(13.into(), 14.into()));
    assert_eq!(
        error.related_spans().collect::<Vec<_>>(),
        [TextRange::new(9.into(), 10.into())]
    );
    assert_eq!(
        error.related_kind(),
        Some(super::RelatedKind::PreviousOperator)
    );
    assert_eq!(
        error.code().as_str(),
        "chronicle::parse::non_associative_operator"
    );
    // Mixed comparison operators are the same level.
    assert!(
        parse("SELECT a < b = c", &ansi::syntax())
            .into_result()
            .is_err()
    );
    // Parentheses, or an operator of another level between them, are fine.
    assert!(
        parse("SELECT (a < b) < c", &ansi::syntax())
            .into_result()
            .is_ok()
    );
    assert!(
        parse("SELECT a < b + 1 < c", &ansi::syntax())
            .into_result()
            .is_err()
    );
}

#[test]
fn incomplete_expressions_report_what_is_missing_where() {
    let ansi = ansi::syntax();
    let error = first_error("SELECT a +", &ansi);
    assert!(matches!(error.kind(), ParseErrorKind::UnexpectedEof { .. }));
    assert_eq!(error.expected(), Some(&Expectation::Expression));
    let error = first_error("SELECT a + FROM t", &ansi);
    assert_eq!(error.expected(), Some(&Expectation::Expression));
    assert_eq!(
        error.found(),
        Some(&FoundToken::Keyword(Word::other("FROM")))
    );
    let error = first_error("SELECT (a + b", &ansi);
    assert!(matches!(
        error.kind(),
        ParseErrorKind::UnclosedDelimiter { .. }
    ));
    let error = first_error("SELECT NOT", &ansi);
    assert_eq!(error.expected(), Some(&Expectation::Expression));
    // A select list item that cannot begin an expression is still a select item error.
    let error = first_error("SELECT , a", &ansi);
    assert_eq!(error.expected(), Some(&Expectation::SelectItem));
}

#[test]
fn a_failed_expression_still_yields_a_lossless_tree() {
    let source = "SELECT a + (b * ";
    let output = parse(source, &ansi::syntax());
    assert!(!output.errors().is_empty());
    assert_eq!(output.syntax().text().to_string(), source);
}

#[test]
fn dialect_clauses_take_full_expressions() {
    let parsed = parse(
        "SELECT a FROM t QUALIFY a > 1 AND b < 2",
        &qualify_and_stage(),
    )
    .into_result()
    .unwrap();
    let clause = parsed
        .syntax()
        .descendants()
        .find(|node| node.kind() == SyntaxKind::WindowFilterClause)
        .unwrap();
    let expression = clause
        .children()
        .find(|node| node.kind() == SyntaxKind::BinaryExpression)
        .unwrap();
    assert_eq!(sexpr(expression.into()), "(AND (> a 1) (< b 2))");
}

// Nesting depth: the parser follows only so much nesting, so hostile input cannot overflow the stack.

#[test]
fn nesting_past_the_limit_is_a_typed_error_not_a_stack_overflow() {
    let deep = 100_000;
    let sources = [
        format!("SELECT {}1{}", "(".repeat(deep), ")".repeat(deep)),
        format!("SELECT {}1", "NOT ".repeat(deep)),
        format!("SELECT {}1", "- ".repeat(deep)),
        format!("SELECT {}SELECT 1", "(".repeat(deep)),
        format!("{}SELECT 1", "WITH a AS (".repeat(deep)),
    ];
    for source in &sources {
        let output = parse(source, &ansi::syntax());
        assert!(
            output
                .errors()
                .iter()
                .any(|error| matches!(error.kind(), ParseErrorKind::NestingTooDeep { limit: 256 })),
            "{:?}",
            output.errors().first()
        );
        assert_eq!(
            output.syntax().text().to_string(),
            *source,
            "stays lossless"
        );
    }
}

#[test]
fn nesting_within_the_limit_still_parses() {
    let depth = 100;
    let source = format!("SELECT {}1{}", "(".repeat(depth), ")".repeat(depth));
    assert!(
        parse(&source, &ansi::syntax()).into_result().is_ok(),
        "100 nested parentheses is well within the limit"
    );
    let source = format!("SELECT {}1", "NOT ".repeat(200));
    assert!(parse(&source, &ansi::syntax()).into_result().is_ok());
}

#[test]
fn the_nesting_error_has_its_own_code_and_help() {
    let source = format!("SELECT {}1", "NOT ".repeat(300));
    let output = parse(&source, &ansi::syntax());
    let error = &output.errors()[0];
    assert_eq!(
        error.code().to_string(),
        "chronicle::parse::nesting_too_deep"
    );
    assert!(error.to_string().contains("256"), "{error}");
    assert!(error.help().is_some());
}

// Names, paths and aliases.

/// The tree as `Kind(text)` for nodes that matter to name resolution, in source order.
fn names_in(source: &str, dialect: &Syntax) -> Vec<String> {
    let root = parse(source, dialect)
        .into_result()
        .expect("valid")
        .syntax();
    root.descendants()
        .filter(|node| {
            matches!(
                node.kind(),
                SyntaxKind::Path
                    | SyntaxKind::NameRef
                    | SyntaxKind::Name
                    | SyntaxKind::Alias
                    | SyntaxKind::ColumnRef
                    | SyntaxKind::QualifiedStar
            )
        })
        .map(|node| format!("{:?}({})", node.kind(), node.text()))
        .collect()
}

#[test]
fn a_qualified_column_is_a_column_ref_over_a_path_of_name_refs() {
    assert_eq!(
        names_in("SELECT t.a", &ansi::syntax()),
        ["ColumnRef(t.a)", "Path(t.a)", "NameRef(t)", "NameRef(a)"]
    );
    // Up to any depth: schema.table.column.
    let names = names_in("SELECT s.t.c", &ansi::syntax());
    assert_eq!(names.iter().filter(|n| n.starts_with("NameRef")).count(), 3);
}

#[test]
fn a_table_is_a_path_and_an_alias_is_a_defining_name() {
    assert_eq!(
        names_in("SELECT a FROM s.t AS u", &ansi::syntax()),
        [
            "ColumnRef(a)",
            "Path(a)",
            "NameRef(a)",
            "Path(s.t)",
            "NameRef(s)",
            "NameRef(t)",
            "Alias(AS u)",
            "Name(u)"
        ]
    );
}

#[test]
fn aliases_may_omit_as_but_never_swallow_the_next_clause_or_operator() {
    let ansi = ansi::syntax();
    assert!(names_in("SELECT a b FROM t u", &ansi).contains(&"Alias(b)".to_owned()));
    // A reserved word is not a bare alias, so the clause or operator after it still parses.
    assert!(
        parse("SELECT a FROM t UNION SELECT b FROM u", &ansi)
            .into_result()
            .is_ok()
    );
    assert!(parse("SELECT a AND b FROM t", &ansi).into_result().is_ok());
    let names = names_in("SELECT a AND b FROM t", &ansi);
    assert!(!names.iter().any(|n| n.starts_with("Alias")), "{names:?}");
    // A dialect clause word is not an alias either, even where it is not reserved.
    let poc = qualify_and_stage();
    let names = names_in("SELECT a FROM t QUALIFY a", &poc);
    assert!(!names.iter().any(|n| n.starts_with("Alias")), "{names:?}");
    // A quoted name is always an alias.
    assert!(names_in(r#"SELECT a "from""#, &ansi).contains(&r#"Alias("from")"#.to_owned()));
}

#[test]
fn a_qualified_star_is_its_own_node_and_a_plain_star_is_unchanged() {
    assert_eq!(
        names_in("SELECT s.t.*", &ansi::syntax()),
        [
            "QualifiedStar(s.t.*)",
            "Path(s.t)",
            "NameRef(s)",
            "NameRef(t)"
        ]
    );
    assert!(names_in("SELECT *", &ansi::syntax()).is_empty());
}

#[test]
fn a_missing_name_after_a_dot_or_as_is_a_typed_error_with_no_empty_node() {
    let output = parse("SELECT a AS 1 FROM t", &ansi::syntax());
    let error = &output.errors()[0];
    assert_eq!(
        error.expected(),
        Some(&Expectation::Name(super::NamePosition::Alias))
    );
    let empty = output
        .syntax()
        .descendants()
        .any(|node| matches!(node.kind(), SyntaxKind::Name) && node.text().is_empty());
    assert!(!empty, "a failed name leaves no empty Name node");
    assert_eq!(output.syntax().text().to_string(), "SELECT a AS 1 FROM t");
}

#[test]
fn a_duplicate_core_clause_is_reported_now_that_core_clauses_have_dispatch() {
    let error = parse("SELECT a FROM t FROM u", &ansi::syntax())
        .into_result()
        .unwrap_err();
    assert_eq!(
        error.first().code().to_string(),
        "chronicle::parse::duplicate_clause"
    );
}

// Function calls, predicates and data types.

#[test]
fn function_calls_are_call_exprs_with_a_path_and_an_arg_list() {
    let ansi = ansi::syntax();
    for (source, args) in [
        ("SELECT f()", 0),
        ("SELECT f(a)", 1),
        ("SELECT s.f(a, b, c)", 3),
        ("SELECT count(*)", 0),
        ("SELECT count(DISTINCT a)", 1),
    ] {
        let root = parse(source, &ansi).into_result().expect(source).syntax();
        let call = root
            .descendants()
            .find(|node| node.kind() == SyntaxKind::CallExpr)
            .unwrap_or_else(|| panic!("{source} has a CallExpr"));
        let list = call
            .children()
            .find(|node| node.kind() == SyntaxKind::ArgList)
            .unwrap();
        let columns = list
            .children()
            .filter(|node| node.kind() == SyntaxKind::ColumnRef)
            .count();
        assert_eq!(columns, args, "{source}");
        assert!(call.children().any(|node| node.kind() == SyntaxKind::Path));
        assert!(
            !root
                .descendants()
                .any(|node| node.kind() == SyntaxKind::ColumnRef && node.text() == "f"),
            "a function name is not a column: {source}"
        );
    }
    // A function call is an operand like any other, and a subquery is an argument.
    assert!(
        parse("SELECT f(a) + g(b) * 2 FROM t", &ansi)
            .into_result()
            .is_ok()
    );
    assert!(
        parse("SELECT exists (SELECT 1)", &ansi)
            .into_result()
            .is_ok()
    );
}

#[test]
fn an_unclosed_argument_list_points_back_at_the_opening_parenthesis() {
    let error = first_error("SELECT f(a, b", &ansi::syntax());
    assert_eq!(
        error.code().as_str(),
        "chronicle::parse::unclosed_delimiter"
    );
    let error = first_error("SELECT f(a b)", &ansi::syntax());
    assert_eq!(error.expected(), Some(&Expectation::Symbol(Symbol::RParen)));
}

#[test]
fn predicates_group_as_in_common_sql() {
    let d = ansi::syntax();
    // IS NULL and IS NOT NULL are postfix; IS binds looser than comparison, so the comparison
    // is the operand.
    assert_eq!(grouping("a IS NULL", &d), "(IS NULL a)");
    assert_eq!(grouping("a IS NOT NULL", &d), "(IS NOT NULL a)");
    assert_eq!(grouping("a = b IS NULL", &d), "(IS NULL (= a b))");
    assert_eq!(grouping("NOT a IS NULL", &d), "(NOT (IS NULL a))");
    assert_eq!(
        grouping("a IS NOT DISTINCT FROM b", &d),
        "(IS NOT DISTINCT FROM a b)"
    );
    // IN, LIKE and BETWEEN bind tighter than comparison and looser than arithmetic.
    assert_eq!(grouping("a + 1 IN (2, 3)", &d), "(IN (+ a 1) [2, 3])");
    assert_eq!(grouping("a NOT LIKE b || c", &d), "(NOT LIKE a (|| b c))");
    assert_eq!(grouping("a = b LIKE c", &d), "(= a (LIKE b c))");
    // BETWEEN takes a third operand after AND, which is not the logical AND.
    assert_eq!(
        grouping("a BETWEEN 1 + 1 AND 5 AND b", &d),
        "(AND (BETWEEN a (+ 1 1) 5) b)"
    );
    assert_eq!(grouping("a NOT BETWEEN b AND c", &d), "(NOT BETWEEN a b c)");
}

#[test]
fn in_accepts_a_list_a_row_or_a_subquery() {
    let d = ansi::syntax();
    for source in [
        "SELECT a IN (1, 2, 3)",
        "SELECT (a, b) IN ((1, 2), (3, 4))",
        "SELECT a NOT IN (SELECT b FROM t)",
    ] {
        assert!(parse(source, &d).into_result().is_ok(), "{source}");
    }
}

#[test]
fn a_between_without_its_and_is_a_typed_error() {
    let error = first_error("SELECT a BETWEEN 1 OR 2", &ansi::syntax());
    assert_eq!(
        error.expected(),
        Some(&Expectation::Word(Word::other("AND")))
    );
    let error = first_error("SELECT a BETWEEN 1", &ansi::syntax());
    assert_eq!(
        error.expected(),
        Some(&Expectation::Word(Word::other("AND")))
    );
}

#[test]
fn a_between_is_a_ternary_expression_and_a_comparison_is_binary() {
    let root = parse("SELECT a BETWEEN 1 AND 2", &ansi::syntax())
        .into_result()
        .unwrap()
        .syntax();
    let ternary = root
        .descendants()
        .find(|node| node.kind() == SyntaxKind::TernaryExpression)
        .expect("a ternary node");
    assert_eq!(ternary.text().to_string(), "a BETWEEN 1 AND 2");
    assert!(
        !root
            .descendants()
            .any(|n| n.kind() == SyntaxKind::BinaryExpression)
    );
}

#[test]
fn a_cast_takes_a_data_type_with_optional_sizes() {
    let d = ansi::syntax();
    let types = |source: &str| -> Vec<String> {
        parse(source, &d)
            .into_result()
            .expect(source)
            .syntax()
            .descendants()
            .filter(|node| node.kind() == SyntaxKind::DataType)
            .map(|node| node.text().to_string())
            .collect()
    };
    assert_eq!(types("SELECT a::int"), ["int"]);
    assert_eq!(types("SELECT a::numeric(10, 2)"), ["numeric(10, 2)"]);
    assert_eq!(types("SELECT a::s.mood"), ["s.mood"]);
    assert_eq!(types("SELECT a::int::text"), ["int", "text"]);
    // `::` still binds tighter than arithmetic.
    assert_eq!(grouping("a + b::int", &d), "(+ a (:: b int))");
    let error = first_error("SELECT a::numeric(x)", &d);
    assert_eq!(error.expected(), Some(&Expectation::TypeSize));
    let error = first_error("SELECT a::", &d);
    assert_eq!(
        error.expected(),
        Some(&Expectation::Name(super::NamePosition::DataType))
    );
}

#[test]
fn a_dialect_can_declare_a_three_operand_operator_and_a_typed_right_operand() {
    let ok = TestDialect::builder("tern", ansi::syntax().lexical().clone())
        .non_reserved([Word::other("WITHIN"), Word::other("OF")])
        .operator_level(
            Level::new(
                name!("within"),
                Assoc::NonAssoc,
                [Operator::ternary(Word::other("WITHIN"), Word::other("OF"))],
            ),
            LevelPlacement::TighterThan(AnsiLevel::Comparison.into()),
        )
        .build()
        .unwrap();
    let root = parse("SELECT a WITHIN b OF c", &ok)
        .into_result()
        .unwrap()
        .syntax();
    assert!(
        root.descendants()
            .any(|n| n.kind() == SyntaxKind::TernaryExpression)
    );
    // An undeclared word in the continuation is rejected when the dialect is built.
    let bad = TestDialect::builder("bad", ansi::syntax().lexical().clone())
        .operator_level(
            Level::new(
                name!("x"),
                Assoc::Left,
                [Operator::ternary(
                    Symbol::custom("+++").unwrap(),
                    Word::other("NOPE"),
                )],
            ),
            LevelPlacement::TighterThan(AnsiLevel::Comparison.into()),
        )
        .build();
    assert!(matches!(bad, Err(SyntaxError::UndeclaredWord { .. })));
}

// Core clauses from the spec.

/// The clause nodes directly under the select statement, in order, with their text.
fn clauses_of(source: &str) -> Vec<(SyntaxKind, String)> {
    let root = parse(source, &ansi::syntax())
        .into_result()
        .expect(source)
        .syntax();
    let select = root
        .descendants()
        .find(|node| node.kind() == SyntaxKind::Select)
        .unwrap();
    select
        .children()
        .map(|node| (node.kind(), node.text().to_string()))
        .collect()
}

#[test]
fn the_core_clauses_come_from_the_dialect_spec_and_parse_in_order() {
    let clauses = clauses_of(
        "SELECT a FROM t WHERE a > 1 GROUP BY a, b HAVING count(*) > 1 ORDER BY a DESC LIMIT 5 OFFSET 2",
    );
    let kinds: Vec<_> = clauses.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::SelectList,
            SyntaxKind::FromClause,
            SyntaxKind::WhereClause,
            SyntaxKind::GroupByClause,
            SyntaxKind::HavingClause,
            SyntaxKind::OrderByClause,
            SyntaxKind::LimitClause,
        ]
    );
    assert_eq!(clauses[2].1, "WHERE a > 1");
    assert_eq!(clauses[3].1, "GROUP BY a, b");
    assert_eq!(clauses[6].1, "LIMIT 5 OFFSET 2");
}

#[test]
fn order_by_items_are_sort_item_nodes_with_direction_and_null_order() {
    let root = parse(
        "SELECT a FROM t ORDER BY a DESC NULLS LAST, b + 1, c ASC",
        &ansi::syntax(),
    )
    .into_result()
    .unwrap()
    .syntax();
    let items: Vec<_> = root
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::SortItem)
        .map(|node| node.text().to_string())
        .collect();
    assert_eq!(items, ["a DESC NULLS LAST", "b + 1", "c ASC"]);
    // Rule words are keyword tokens in the tree even where the dialect does not reserve them.
    let nulls = root
        .descendants_with_tokens()
        .filter_map(|element| element.into_token())
        .find(|token| token.text() == "NULLS")
        .unwrap();
    assert_eq!(nulls.kind(), SyntaxKind::Keyword);
}

#[test]
fn select_distinct_and_all_are_keyword_tokens_in_the_select_core() {
    for source in ["SELECT DISTINCT a", "SELECT ALL a"] {
        let root = parse(source, &ansi::syntax())
            .into_result()
            .expect(source)
            .syntax();
        let core = root
            .descendants()
            .find(|node| node.kind() == SyntaxKind::Select)
            .unwrap();
        assert!(
            core.children_with_tokens()
                .filter_map(|e| e.into_token())
                .any(|t| t.kind() == SyntaxKind::Keyword && t.text() != "SELECT"),
            "{source}"
        );
    }
}

#[test]
fn core_clauses_out_of_order_or_repeated_are_typed_errors() {
    let ansi = ansi::syntax();
    let error = first_error("SELECT a FROM t ORDER BY a WHERE a > 1", &ansi);
    assert_eq!(
        error.kind(),
        &ParseErrorKind::ClauseOutOfOrder {
            clause: CoreClause::Where.into(),
            must_precede: CoreClause::OrderBy.into()
        }
    );
    let error = first_error("SELECT a FROM t WHERE a WHERE b", &ansi);
    assert_eq!(error.code().as_str(), "chronicle::parse::duplicate_clause");
    let error = first_error("SELECT a FROM t GROUP a", &ansi);
    assert_eq!(
        error.expected(),
        Some(&Expectation::Word(Word::other("BY")))
    );
    let error = first_error("SELECT a FROM t LIMIT", &ansi);
    assert_eq!(error.expected(), Some(&Expectation::Expression));
}

#[test]
fn a_dialect_clause_sits_among_the_core_clauses_and_where_still_parses_in_a_subquery() {
    let poc = qualify_and_stage();
    let clauses = parse(
        "SELECT a FROM t WHERE a > 1 HAVING a QUALIFY a ORDER BY a",
        &poc,
    )
    .into_result()
    .unwrap()
    .syntax();
    let kinds: Vec<_> = clauses
        .descendants()
        .filter(|n| {
            matches!(
                n.kind(),
                SyntaxKind::WhereClause
                    | SyntaxKind::HavingClause
                    | SyntaxKind::WindowFilterClause
                    | SyntaxKind::OrderByClause
            )
        })
        .map(|n| n.kind())
        .collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::WhereClause,
            SyntaxKind::HavingClause,
            SyntaxKind::WindowFilterClause,
            SyntaxKind::OrderByClause
        ]
    );
    assert!(
        parse(
            "SELECT a FROM (SELECT b FROM u WHERE b > 1 LIMIT 3) AS s WHERE a IN (SELECT c FROM v WHERE c IS NOT NULL)",
            &ansi::syntax()
        ).into_result()
        .is_ok()
    );
}

// Rule-described expression forms.

fn kinds_of(source: &str, dialect: &Syntax, wanted: &[SyntaxKind]) -> Vec<(SyntaxKind, String)> {
    parse(source, dialect)
        .into_result()
        .unwrap_or_else(|e| panic!("{source}: {e:?}"))
        .syntax()
        .descendants()
        .filter(|node| wanted.contains(&node.kind()))
        .map(|node| (node.kind(), node.text().to_string()))
        .collect()
}

#[test]
fn cast_case_and_extract_come_from_the_dialect_spec() {
    let d = ansi::syntax();
    let found = kinds_of(
        "SELECT CAST(a + 1 AS numeric(10, 2)), EXTRACT(year FROM d), CASE x WHEN 1 THEN 'a' WHEN 2 THEN 'b' ELSE 'c' END",
        &d,
        &[
            SyntaxKind::CastExpr,
            SyntaxKind::ExtractExpr,
            SyntaxKind::CaseExpr,
            SyntaxKind::WhenBranch,
            SyntaxKind::DataType,
        ],
    );
    let kinds: Vec<_> = found.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::CastExpr,
            SyntaxKind::DataType,
            SyntaxKind::ExtractExpr,
            SyntaxKind::CaseExpr,
            SyntaxKind::WhenBranch,
            SyntaxKind::WhenBranch,
        ]
    );
    assert_eq!(found[0].1, "CAST(a + 1 AS numeric(10, 2))");
    assert_eq!(found[4].1, "WHEN 1 THEN 'a'");
    // A searched CASE has no operand, and a form is an operand like any other.
    assert!(
        parse("SELECT CASE WHEN a > 1 THEN b END + 1 FROM t", &d)
            .into_result()
            .is_ok()
    );
    assert!(
        parse("SELECT CAST(CASE WHEN a THEN 1 END AS int) IS NULL", &d)
            .into_result()
            .is_ok()
    );
}

#[test]
fn a_form_word_without_its_second_token_is_still_a_name() {
    // `cast` and `extract` begin a form only when `(` follows, so they remain usable as names.
    let d = ansi::syntax();
    assert!(
        parse("SELECT cast, extract FROM t", &d)
            .into_result()
            .is_ok()
    );
    // Once `(` follows, the form wins over a call of the same name.
    assert_eq!(
        first_error("SELECT extract(a)", &d).expected(),
        Some(&Expectation::Word(Word::other("FROM")))
    );
}

#[test]
fn incomplete_forms_are_typed_errors_that_say_what_was_expected() {
    let d = ansi::syntax();
    assert_eq!(
        first_error("SELECT CAST(a int)", &d).expected(),
        Some(&Expectation::Word(Word::other("AS")))
    );
    assert_eq!(
        first_error("SELECT CASE WHEN a THEN 1", &d).expected(),
        Some(&Expectation::Word(Word::other("END")))
    );
    assert!(
        parse("SELECT CASE END", &d).into_result().is_err(),
        "a CASE needs a WHEN"
    );
    assert_eq!(
        first_error("SELECT EXTRACT(year d)", &d).expected(),
        Some(&Expectation::Word(Word::other("FROM")))
    );
    // The reserved words of the forms are not names.
    assert_eq!(
        first_error("WITH end AS (SELECT 1) SELECT 1", &d)
            .code()
            .as_str(),
        "chronicle::parse::reserved_word_as_name"
    );
}

#[test]
fn a_dialect_declares_its_own_expression_form_and_repeats_with_many() {
    let dialect = TestDialect::builder("forms", ansi::syntax().lexical().clone())
        .reserve([Word::other("ARRAY"), Word::other("DECODE")])
        .expression_form(FormSpec::new(
            name!("decode"),
            NodeRef::Private(node_name!("DecodeExpr")),
            spec::seq([
                spec::word(Word::other("DECODE")),
                spec::symbol(Symbol::LParen),
                spec::expr(),
                spec::many(spec::seq([spec::symbol(Symbol::Comma), spec::expr()])),
                spec::symbol(Symbol::RParen),
            ]),
        ))
        .build()
        .unwrap();
    let parsed = parse("SELECT DECODE(a, 1, 'x', 2, 'y') + 1", &dialect)
        .into_result()
        .unwrap();
    let decode = SyntaxKind::from_raw(dialect.private_kind("DecodeExpr").unwrap());
    assert!(kinds_in(&parsed).contains(&decode));
    assert_eq!(parsed.kind_name(decode), "DecodeExpr");
    // The ANSI dialect does not have it: `decode(` is a call there.
    assert!(
        !kinds_in(
            &parse("SELECT decode(a, 1)", &ansi::syntax())
                .into_result()
                .unwrap()
        )
        .contains(&decode)
    );
}

#[test]
fn a_repeated_rule_must_begin_with_a_terminal_and_form_names_are_unique() {
    let many_of_expr = TestDialect::builder("x", ansi::syntax().lexical().clone())
        .reserve([Word::other("FOO")])
        .expression_form(FormSpec::new(
            name!("foo"),
            NodeRef::Private(node_name!("Foo")),
            spec::seq([spec::word(Word::other("FOO")), spec::many(spec::expr())]),
        ))
        .build();
    assert!(matches!(
        many_of_expr,
        Err(SyntaxError::RuleMustStartWithTerminal { .. })
    ));
    let duplicate = TestDialect::builder("x", ansi::syntax().lexical().clone())
        .expression_form(FormSpec::new(
            name!("cast"),
            NodeRef::Private(node_name!("Another")),
            spec::seq([
                spec::word(Word::other("TRY_CAST")),
                spec::symbol(Symbol::LParen),
            ]),
        ))
        .build();
    assert!(duplicate.is_err());
}

#[test]
fn like_takes_an_optional_escape_and_is_predicates_cover_true_false_unknown() {
    let d = ansi::syntax();
    assert_eq!(grouping("a LIKE b ESCAPE c", &d), "(LIKE a b c)");
    assert_eq!(grouping("a LIKE b", &d), "(LIKE a b)");
    assert_eq!(
        grouping("a NOT LIKE b ESCAPE c AND d", &d),
        "(AND (NOT LIKE a b c) d)"
    );
    assert_eq!(grouping("a IS TRUE", &d), "(IS TRUE a)");
    assert_eq!(grouping("a IS NOT UNKNOWN", &d), "(IS NOT UNKNOWN a)");
    assert_eq!(grouping("a SIMILAR TO b", &d), "(SIMILAR TO a b)");
    assert_eq!(grouping("a NOT SIMILAR TO b", &d), "(NOT SIMILAR TO a b)");
    // Without ESCAPE the node is binary; with it, ternary.
    let node_kinds = |source: &str| {
        kinds_of(
            source,
            &d,
            &[SyntaxKind::BinaryExpression, SyntaxKind::TernaryExpression],
        )
        .into_iter()
        .map(|(kind, _)| kind)
        .collect::<Vec<_>>()
    };
    assert_eq!(
        node_kinds("SELECT a LIKE b"),
        [SyntaxKind::BinaryExpression]
    );
    assert_eq!(
        node_kinds("SELECT a LIKE b ESCAPE c"),
        [SyntaxKind::TernaryExpression]
    );
}

// Joins and comma-separated tables.

fn from_items(source: &str, dialect: &Syntax) -> Vec<(SyntaxKind, String)> {
    let root = parse(source, dialect)
        .into_result()
        .unwrap_or_else(|e| panic!("{source}: {e:?}"))
        .syntax();
    let from = root
        .descendants()
        .find(|node| node.kind() == SyntaxKind::FromClause)
        .unwrap();
    from.children()
        .map(|node| (node.kind(), node.text().to_string()))
        .collect()
}

#[test]
fn joins_and_comma_separated_tables_are_siblings_in_the_from_clause() {
    let items = from_items(
        "SELECT a FROM t x, u LEFT OUTER JOIN v y ON x.a = y.a NATURAL JOIN w CROSS JOIN z",
        &ansi::syntax(),
    );
    let kinds: Vec<_> = items.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::TableReference,
            SyntaxKind::TableReference,
            SyntaxKind::JoinClause,
            SyntaxKind::JoinClause,
            SyntaxKind::JoinClause,
        ]
    );
    assert_eq!(items[2].1, "LEFT OUTER JOIN v y ON x.a = y.a");
    assert_eq!(items[3].1, "NATURAL JOIN w");
}

#[test]
fn every_ansi_join_kind_parses_with_its_condition() {
    let d = ansi::syntax();
    for kind in [
        "JOIN",
        "INNER JOIN",
        "LEFT JOIN",
        "LEFT OUTER JOIN",
        "RIGHT JOIN",
        "RIGHT OUTER JOIN",
        "FULL JOIN",
        "FULL OUTER JOIN",
        "NATURAL JOIN",
        "NATURAL LEFT JOIN",
        "CROSS JOIN",
    ] {
        let source = format!("SELECT a FROM t {kind} u");
        assert!(parse(&source, &d).into_result().is_ok(), "{source}");
    }
    let on = kinds_of(
        "SELECT a FROM t JOIN u ON t.a = u.a AND t.b > 1",
        &d,
        &[SyntaxKind::JoinOn],
    );
    assert_eq!(on[0].1, "ON t.a = u.a AND t.b > 1");
    let using = kinds_of(
        "SELECT a FROM t JOIN u USING (a, b)",
        &d,
        &[SyntaxKind::JoinUsing],
    );
    assert_eq!(using[0].1, "USING (a, b)");
    // A subquery and an alias on the joined table.
    assert!(
        parse(
            "SELECT a FROM t JOIN (SELECT b FROM u) AS s ON t.a = s.b",
            &d
        )
        .into_result()
        .is_ok()
    );
}

#[test]
fn a_join_word_is_not_taken_as_an_alias_and_a_missing_piece_is_a_typed_error() {
    let d = ansi::syntax();
    let aliases = kinds_of("SELECT a FROM t LEFT JOIN u ON a", &d, &[SyntaxKind::Alias]);
    assert!(aliases.is_empty(), "{aliases:?}");
    assert_eq!(
        first_error("SELECT a FROM t JOIN", &d).expected(),
        Some(&Expectation::TableReference)
    );
    assert_eq!(
        first_error("SELECT a FROM t JOIN u ON", &d).expected(),
        Some(&Expectation::Expression)
    );
    assert_eq!(
        first_error("SELECT a FROM t JOIN u USING a", &d).expected(),
        Some(&Expectation::Symbol(Symbol::LParen))
    );
    assert_eq!(
        first_error("SELECT a FROM t LEFT u", &d).expected(),
        Some(&Expectation::Word(Word::other("JOIN")))
    );
}

#[test]
fn a_dialect_adds_a_join_form_and_its_word_is_not_an_alias() {
    let dialect = TestDialect::builder("asof", ansi::syntax().lexical().clone())
        .non_reserved([Word::other("ASOF")])
        .reserve([Word::other("MATCH_CONDITION")])
        .join_form(FormSpec::new(
            name!("asof_join"),
            NodeRef::Private(node_name!("AsofJoin")),
            spec::seq([
                spec::word(Word::other("ASOF")),
                spec::word(Keyword::Join),
                spec::table_reference(),
                spec::word(Word::other("MATCH_CONDITION")),
                spec::symbol(Symbol::LParen),
                spec::expr(),
                spec::symbol(Symbol::RParen),
            ]),
        ))
        .build()
        .unwrap();
    let source = "SELECT a FROM t ASOF JOIN u MATCH_CONDITION (t.ts >= u.ts)";
    let parsed = parse(source, &dialect).into_result().unwrap();
    let asof = SyntaxKind::from_raw(dialect.private_kind("AsofJoin").unwrap());
    assert!(kinds_in(&parsed).contains(&asof));
    assert!(
        !kinds_in(&parsed).contains(&SyntaxKind::Alias),
        "ASOF is not an alias for t"
    );
    // The ANSI dialect reads the same text differently: `ASOF` is an alias.
    assert!(parse(source, &ansi::syntax()).into_result().is_err());
}

// CTE column lists and materialization hints.

#[test]
fn a_cte_may_name_its_columns_and_carry_a_materialization_hint() {
    let d = ansi::syntax();
    let found = kinds_of(
        "WITH c (a, b) AS MATERIALIZED (SELECT 1, 2), e AS NOT MATERIALIZED (SELECT 3) SELECT 1",
        &d,
        &[SyntaxKind::CteColumnList, SyntaxKind::CommonTableExpression],
    );
    let kinds: Vec<_> = found.iter().map(|(k, _)| *k).collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::CommonTableExpression,
            SyntaxKind::CteColumnList,
            SyntaxKind::CommonTableExpression
        ]
    );
    assert_eq!(found[1].1, "(a, b)");
    // Every column and the CTE itself are definitions.
    let names = kinds_of(
        "WITH c (a, b) AS (SELECT 1, 2) SELECT 1",
        &d,
        &[SyntaxKind::Name],
    );
    assert_eq!(
        names.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(),
        ["c", "a", "b"]
    );
    // The hint words are keyword tokens in the tree.
    let root = parse("WITH c AS NOT MATERIALIZED (SELECT 1) SELECT 1", &d)
        .into_result()
        .unwrap()
        .syntax();
    let keyword_texts: Vec<_> = root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == SyntaxKind::Keyword)
        .map(|t| t.text().to_owned())
        .collect();
    assert!(
        keyword_texts.contains(&"MATERIALIZED".to_owned()),
        "{keyword_texts:?}"
    );
}

#[test]
fn a_cte_column_list_reports_what_is_missing() {
    let d = ansi::syntax();
    assert_eq!(
        first_error("WITH c (a, ) AS (SELECT 1) SELECT 1", &d).expected(),
        Some(&Expectation::Name(super::NamePosition::Column))
    );
    assert_eq!(
        first_error("WITH c (a AS (SELECT 1) SELECT 1", &d).expected(),
        Some(&Expectation::Symbol(Symbol::RParen))
    );
    assert_eq!(
        first_error("WITH c AS NOT (SELECT 1) SELECT 1", &d).expected(),
        Some(&Expectation::Symbol(Symbol::LParen))
    );
}

// Statements, CST shape and recovery.

fn recovered(source: &str) -> super::Parse {
    let parsed = parse(source, &ansi::syntax());
    assert_eq!(parsed.syntax().text().to_string(), source, "stays lossless");
    parsed
}

fn nodes(parsed: &super::Parse, kind: SyntaxKind) -> Vec<String> {
    parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == kind)
        .map(|node| node.text().to_string())
        .collect()
}

#[test]
fn a_file_is_a_list_of_statements_and_semicolons_belong_to_the_root() {
    let source = "SELECT 1; SELECT 2;; ; WITH c AS (SELECT 3) SELECT * FROM c";
    let parsed = parse(source, &ansi::syntax()).into_result().unwrap();
    let root = parsed.syntax();
    let statements: Vec<_> = root
        .children()
        .map(|node| (node.kind(), node.text().to_string()))
        .collect();
    assert_eq!(
        statements,
        [
            (SyntaxKind::Query, "SELECT 1".to_owned()),
            (SyntaxKind::Query, "SELECT 2".to_owned()),
            (
                SyntaxKind::Query,
                "WITH c AS (SELECT 3) SELECT * FROM c".to_owned()
            ),
        ]
    );
    let semicolons = root
        .children_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == SyntaxKind::Semicolon)
        .count();
    assert_eq!(semicolons, 4);
    // An empty file, and a file of only separators, have no statements and no errors.
    for source in ["", "  -- nothing\n", ";;"] {
        assert!(
            parse(source, &ansi::syntax()).into_result().is_ok(),
            "{source:?}"
        );
    }
}

#[test]
fn the_tree_has_no_wrapper_nodes_around_a_lone_select() {
    let root = parse("SELECT x FROM t WHERE x", &ansi::syntax())
        .into_result()
        .unwrap()
        .syntax();
    let query = root.first_child().unwrap();
    assert_eq!(query.kind(), SyntaxKind::Query);
    let body = query.first_child().unwrap();
    assert_eq!(body.kind(), SyntaxKind::Select);
    let inside: Vec<_> = body.children().map(|n| n.kind()).collect();
    assert_eq!(
        inside,
        [
            SyntaxKind::SelectList,
            SyntaxKind::FromClause,
            SyntaxKind::WhereClause
        ]
    );
}

#[test]
fn intersect_binds_tighter_than_union_and_except_and_each_level_is_left_associative() {
    // `(UNION a b)` for one operator; a chain on one level is one flat node (M20-15), written
    // `(chain a UNION b EXCEPT c)`.
    let shape = |source: &str| -> String {
        fn go(node: &SyntaxNode) -> String {
            match node.kind() {
                SyntaxKind::SetOperation => {
                    let operators: Vec<_> = node
                        .children_with_tokens()
                        .filter_map(|e| e.into_token())
                        .filter(|t| t.kind() == SyntaxKind::SetOperator)
                        .map(|t| t.text().to_owned())
                        .collect();
                    let operands: Vec<_> = node.children().map(|c| go(&c)).collect();
                    if let [operator] = operators.as_slice() {
                        return format!("({operator} {})", operands.join(" "));
                    }
                    let mut chain = vec!["(chain".to_owned(), operands[0].clone()];
                    for (operator, operand) in operators.iter().zip(&operands[1..]) {
                        chain.push(operator.clone());
                        chain.push(operand.clone());
                    }
                    format!("{})", chain.join(" "))
                }
                SyntaxKind::Select => node.text().to_string().replace("SELECT ", ""),
                _ => node.children().map(|c| go(&c)).collect::<Vec<_>>().join(""),
            }
        }
        let root = parse(source, &ansi::syntax())
            .into_result()
            .unwrap()
            .syntax();
        go(&root.first_child().unwrap())
    };
    assert_eq!(
        shape("SELECT a UNION SELECT b INTERSECT SELECT c"),
        "(UNION a (INTERSECT b c))"
    );
    assert_eq!(
        shape("SELECT a INTERSECT SELECT b UNION SELECT c"),
        "(UNION (INTERSECT a b) c)"
    );
    assert_eq!(
        shape("SELECT a UNION SELECT b EXCEPT SELECT c"),
        "(chain a UNION b EXCEPT c)"
    );
    assert_eq!(
        shape("SELECT a UNION ALL SELECT b UNION SELECT c"),
        "(chain a UNION b UNION c)"
    );
    assert_eq!(
        shape("SELECT a INTERSECT SELECT b INTERSECT SELECT c"),
        "(chain a INTERSECT b INTERSECT c)"
    );
    // Parentheses override precedence; the parenthesised query is the same node for a subquery.
    assert_eq!(
        shape("(SELECT a UNION SELECT b) INTERSECT SELECT c"),
        "(INTERSECT (UNION a b) c)"
    );
}

#[test]
fn create_statements_come_from_the_dialect_spec_with_defining_names() {
    let d = ansi::syntax();
    let parsed = parse("CREATE OR REPLACE TEMP VIEW s.v (a, b) AS SELECT 1, 2", &d)
        .into_result()
        .unwrap();
    assert_eq!(nodes(&parsed, SyntaxKind::CreateStatement).len(), 1);
    // The new relation and its columns are definitions, the query inside is a normal query.
    let defined: Vec<_> = nodes(&parsed, SyntaxKind::Name);
    assert_eq!(defined, ["s", "v", "a", "b"]);
    assert_eq!(nodes(&parsed, SyntaxKind::Query), ["SELECT 1, 2"]);
    assert!(
        parse("CREATE TABLE t AS WITH c AS (SELECT 1) SELECT * FROM c", &d)
            .into_result()
            .is_ok()
    );
    assert_eq!(
        first_error("CREATE INDEX i", &d).expected(),
        Some(&Expectation::OneOf(Box::new([
            Terminal::Word(Word::other("TABLE")),
            Terminal::Word(Word::other("VIEW"))
        ])))
    );
    assert_eq!(
        first_error("CREATE TABLE t SELECT 1", &d).expected(),
        Some(&Expectation::OneOf(Box::new([
            Terminal::Symbol(Symbol::custom("(").unwrap()),
            Terminal::Word(Word::other("AS"))
        ])))
    );
    assert_eq!(
        first_error("TRUNCATE t", &d).expected(),
        Some(&Expectation::Statement)
    );
}

#[test]
fn a_dialect_declares_its_own_statement() {
    let dialect = TestDialect::builder("pragma", ansi::syntax().lexical().clone())
        .reserve([Word::other("PRAGMA")])
        .statement_form(FormSpec::new(
            name!("pragma"),
            NodeRef::Private(node_name!("PragmaStatement")),
            spec::seq([
                spec::word(Word::other("PRAGMA")),
                spec::name(),
                spec::opt(spec::seq([spec::symbol(Symbol::Eq), spec::literal()])),
            ]),
        ))
        .build()
        .unwrap();
    let parsed = parse(
        "PRAGMA foreign_keys = 1; SELECT 1; PRAGMA user_version",
        &dialect,
    )
    .into_result()
    .unwrap();
    let pragma = SyntaxKind::from_raw(dialect.private_kind("PragmaStatement").unwrap());
    assert_eq!(
        parsed
            .syntax()
            .children()
            .filter(|n| n.kind() == pragma)
            .count(),
        2
    );
    assert!(parse("PRAGMA x", &ansi::syntax()).into_result().is_err());
}

#[test]
fn one_error_does_not_hide_the_statements_around_it() {
    // "SELECT 1; SELECT FROM t; SELECT 2;" -> one error, three queries, the first and last intact.
    let parsed = recovered("SELECT 1; SELECT FROM t; SELECT 2;");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        parsed.errors()[0].expected(),
        Some(&Expectation::SelectItem)
    );
    let queries = nodes(&parsed, SyntaxKind::Query);
    assert_eq!(queries.len(), 3);
    assert_eq!(queries[0], "SELECT 1");
    assert_eq!(queries[2], "SELECT 2");
    // The failed select still has its FROM clause.
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
}

#[test]
fn an_empty_select_item_is_reported_once_and_the_list_goes_on() {
    // "SELECT a,, b FROM t;" -> 1 error at the second comma, FromClause intact.
    let parsed = recovered("SELECT a,, b FROM t;");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(parsed.errors()[0].span(), text_range(9, 10));
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
    let items = nodes(&parsed, SyntaxKind::SelectItem);
    assert!(
        items.contains(&"a".to_owned()) && items.contains(&"b".to_owned()),
        "{items:?}"
    );
}

#[test]
fn a_broken_expression_still_lets_the_from_clause_parse() {
    // "SELECT (1 + FROM t" -> the missing expression is reported and FROM still parses.
    let parsed = recovered("SELECT (1 + FROM t");
    assert!(!parsed.errors().is_empty());
    assert_eq!(
        parsed.errors()[0].expected(),
        Some(&Expectation::Expression)
    );
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
}

#[test]
fn a_clause_that_ends_the_input_is_one_error_and_the_tree_is_intact() {
    // "SELECT x FROM t WHERE" -> 1 error (an expression was expected), tree intact.
    let parsed = recovered("SELECT x FROM t WHERE");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        parsed.errors()[0].expected(),
        Some(&Expectation::Expression)
    );
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
}

#[test]
fn a_bad_clause_is_skipped_and_the_next_clause_still_parses() {
    let parsed = recovered("SELECT a FROM t WHERE ) ORDER BY a LIMIT 3");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::OrderByClause), ["ORDER BY a"]);
    assert_eq!(nodes(&parsed, SyntaxKind::LimitClause), ["LIMIT 3"]);
    // A repeated clause is reported and skipped as a whole.
    let parsed = recovered("SELECT a FROM t WHERE x WHERE y ORDER BY a");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        parsed.errors()[0].code().as_str(),
        "chronicle::parse::duplicate_clause"
    );
    assert_eq!(nodes(&parsed, SyntaxKind::OrderByClause), ["ORDER BY a"]);
}

#[test]
fn an_error_inside_a_subquery_stays_inside_it() {
    let parsed = recovered("SELECT a FROM (SELECT FROM u) AS s WHERE a > 1; SELECT 2");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::WhereClause), ["WHERE a > 1"]);
    assert_eq!(nodes(&parsed, SyntaxKind::Alias), ["AS s"]);
    assert_eq!(
        parsed
            .syntax()
            .children()
            .filter(|n| n.kind() == SyntaxKind::Query)
            .count(),
        2
    );
}

/// A comma or a join inside the brackets of a table or a select item that failed belongs to it.
#[test]
fn a_mistake_in_brackets_does_not_resume_at_the_commas_and_joins_inside_them() {
    for (source, errors) in [
        ("SELECT * FROM (VALUES (1, 'a'), (2, 'b')) AS v (n, s)", 2),
        ("SELECT * FROM (VALUES (1), (2)) v, t", 2),
        ("SELECT * FROM (a, b)", 2),
        ("SELECT * FROM (a JOIN b ON a.x = b.x) JOIN c ON 1", 2),
        ("SELECT f((1 +), 2, 3) FROM t", 1),
        // The bracket the skip closes was the item's, so the comma after it ends the skip.
        ("SELECT f(a b), c +, d FROM t", 2),
        (
            "SELECT * FROM t JOIN u ON ARRAY[a COLLATE b, c] = d WHERE x = 1",
            1,
        ),
        (
            "SELECT * FROM t JOIN u ON a = ARRAY[1 +, 2, 3] WHERE x = 1 +",
            2,
        ),
        // A `[` that is never closed does not hide the end of the subquery it is in.
        ("SELECT * FROM (SELECT ARRAY[1 + FROM u) x WHERE b +", 2),
        ("SELECT * FROM (SELECT ARRAY[a b) x, y z w", 2),
    ] {
        let parsed = recovered(source);
        assert_eq!(
            parsed.errors().len(),
            errors,
            "{source}: {:?}",
            parsed.errors()
        );
    }
}

/// The `)` that closes a subquery ends a skip inside it.
#[test]
fn a_mistake_in_a_subquery_is_skipped_up_to_its_end() {
    let parsed = recovered("SELECT * FROM (SELECT a FROM u LIMIT ALL) x WHERE b +");
    assert_eq!(parsed.errors().len(), 2, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::WhereClause).len(), 1);
}

/// A bracket that is never closed hides no clause after it.
#[test]
fn a_clause_after_an_unclosed_bracket_still_parses() {
    let parsed = recovered("SELECT (a FROM t WHERE x = 1 +");
    assert_eq!(parsed.errors().len(), 2, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::FromClause), ["FROM t"]);
    assert_eq!(parsed.errors()[1].span().start(), TextSize::from(30));
    let parsed = recovered("SELECT a FROM (t, u WHERE x = 1");
    assert_eq!(nodes(&parsed, SyntaxKind::WhereClause), ["WHERE x = 1"]);
}

#[test]
fn stray_punctuation_before_a_statement_is_skipped_up_to_the_next_statement() {
    let parsed = recovered("SELECT 1; ) ) SELECT 2");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(error.expected(), Some(&Expectation::Statement));
    assert_eq!(error.span().start(), TextSize::from(10));
    assert_eq!(nodes(&parsed, SyntaxKind::Query), ["SELECT 1", "SELECT 2"]);
    let errors: Vec<String> = nodes(&parsed, SyntaxKind::Error)
        .iter()
        .map(|text| text.trim_end().to_owned())
        .collect();
    assert_eq!(errors, [") )"]);
}

#[test]
fn an_unknown_statement_is_not_split_at_a_keyword_inside_it() {
    let parsed = recovered("GRANT SELECT ON t TO u; SELECT 2");
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(nodes(&parsed, SyntaxKind::Query), ["SELECT 2"]);
}

#[test]
fn junk_after_a_statement_and_unknown_statements_are_skipped_to_the_next_semicolon() {
    let parsed = recovered("SELECT 1 junk junk2; SELECT 2");
    // `junk` is an alias; `junk2` is not part of the statement.
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(parsed.errors()[0].expected(), Some(&statement_end()));
    assert_eq!(
        parsed
            .syntax()
            .children()
            .filter(|n| n.kind() == SyntaxKind::Query)
            .count(),
        2
    );
    let parsed = recovered("FROB the table; SELECT 2");
    assert_eq!(parsed.errors().len(), 1);
    assert_eq!(parsed.errors()[0].expected(), Some(&Expectation::Statement));
    assert_eq!(nodes(&parsed, SyntaxKind::Query), ["SELECT 2"]);
    let error_nodes = nodes(&parsed, SyntaxKind::Error);
    assert_eq!(error_nodes, ["FROB the table"]);
}

#[test]
fn recovery_always_terminates_and_stays_lossless_on_hostile_input() {
    let pieces = [
        "SELECT", "FROM", "WHERE", "(", ")", ",", ";", "a", "1", "'s", "JOIN", "ON", "UNION",
        "WITH", "AS", "::", "CASE", "END", "\"", "@", "-", "*",
    ];
    // Every pair and triple of pieces, with and without separating spaces.
    let mut count = 0;
    for a in pieces {
        for b in pieces {
            for c in pieces {
                for sep in [" ", ""] {
                    let source = format!("{a}{sep}{b}{sep}{c}");
                    let parsed = parse(&source, &ansi::syntax());
                    assert_eq!(parsed.syntax().text().to_string(), source);
                    count += 1;
                }
            }
        }
    }
    assert!(count > 20_000);
}

#[test]
fn a_name_rule_reports_the_position_the_dialect_gave_it() {
    let dialect = TestDialect::builder("x", ansi::syntax().lexical().clone())
        .reserve([Word::other("PIVOT")])
        .select_clause(clause(
            "pivot",
            after("having"),
            private("PivotClause"),
            spec::seq([
                spec::word(Word::other("PIVOT")),
                spec::name_of(
                    spec::NameShape::Single,
                    spec::NameRole::Use,
                    spec::NamePosition::Schema,
                ),
            ]),
        ))
        .build()
        .unwrap();
    let error = first_error("SELECT a FROM t PIVOT 1", &dialect);
    assert_eq!(
        error.expected(),
        Some(&Expectation::Name(super::NamePosition::Schema))
    );
}

#[test]
fn a_dialect_adds_a_set_operator_that_binds_like_an_existing_one() {
    use crate::operators::SetPlacement;
    let dialect = TestDialect::builder("oracleish", ansi::syntax().lexical().clone())
        .reserve([Word::other("MINUS")])
        .set_operator(
            Word::other("MINUS"),
            SetPlacement::SameLevelAs(Word::other("EXCEPT")),
        )
        .build()
        .unwrap();
    // Without the declaration `MINUS` would be a table alias.
    let output = parse("SELECT a FROM t MINUS SELECT b FROM u", &dialect)
        .into_result()
        .unwrap();
    assert!(
        output
            .syntax()
            .descendants()
            .any(|n| n.kind() == SyntaxKind::SetOperation)
    );
    // It binds like `EXCEPT`: `a MINUS b INTERSECT c` is `a MINUS (b INTERSECT c)`.
    let root = parse("SELECT 1 MINUS SELECT 2 INTERSECT SELECT 3", &dialect)
        .into_result()
        .unwrap()
        .syntax();
    let outer = root
        .descendants()
        .find(|n| n.kind() == SyntaxKind::SetOperation)
        .unwrap();
    let inner = outer
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::SetOperation)
        .count();
    assert_eq!(inner, 2, "the INTERSECT nests inside the MINUS");
    assert!(matches!(
        TestDialect::builder("bad", ansi::syntax().lexical().clone())
            .reserve([Word::other("MINUS")])
            .set_operator(
                Word::other("MINUS"),
                SetPlacement::SameLevelAs(Word::other("NOPE"))
            )
            .build(),
        Err(SyntaxError::UnknownSetOperator { .. })
    ));
}

// Data types from the dialect's type catalog.

fn data_types_in(source: &str, dialect: &Syntax) -> Vec<String> {
    parse(source, dialect)
        .into_result()
        .unwrap()
        .syntax()
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::DataType)
        .map(|n| n.text().to_string())
        .collect()
}

#[test]
fn multi_word_and_parameterised_types_parse_as_one_data_type() {
    let ansi = ansi::syntax();
    assert_eq!(
        data_types_in("SELECT CAST(a AS DOUBLE PRECISION)", &ansi),
        ["DOUBLE PRECISION"]
    );
    assert_eq!(
        data_types_in("SELECT a::numeric(10, 2)", &ansi),
        ["numeric(10, 2)"]
    );
    assert_eq!(
        data_types_in("SELECT CAST(a AS timestamp with time zone)", &ansi),
        ["timestamp with time zone"]
    );
}

#[test]
fn array_and_struct_types_nest() {
    let ansi = ansi::syntax();
    let types = data_types_in(
        "SELECT CAST(a AS ARRAY<STRUCT<id BIGINT, tags ARRAY<TEXT>, DOUBLE PRECISION>>)",
        &ansi,
    );
    // The outer type, then each nested one: outermost first.
    assert_eq!(
        types[0],
        "ARRAY<STRUCT<id BIGINT, tags ARRAY<TEXT>, DOUBLE PRECISION>>"
    );
    assert_eq!(types.len(), 6, "{types:?}");
}

#[test]
fn an_unclosed_angle_bracket_is_an_error_naming_the_missing_token() {
    let error = first_error("SELECT CAST(a AS ARRAY<INT)", &ansi::syntax());
    assert_eq!(error.expected(), Some(&Expectation::Symbol(Symbol::Gt)));
}

#[test]
fn a_type_no_catalog_names_is_still_a_name_and_a_dialect_can_add_spellings() {
    let ansi = ansi::syntax();
    assert_eq!(
        data_types_in("SELECT CAST(a AS my_schema.money)", &ansi),
        ["my_schema.money"]
    );
    let bigquery = TestDialect::builder("bq", ansi::syntax().lexical().clone())
        .data_type(chronicle_language::TypeSpec::new(
            [Word::other("INT64")],
            chronicle_language::TypeForm::Fixed(chronicle_types::DataType::Int(
                chronicle_types::IntWidth::W64,
            )),
        ))
        .build()
        .unwrap();
    assert_eq!(data_types_in("SELECT a::INT64", &bigquery), ["INT64"]);
    // A spelling the base already has is the type data's error, not the parser's.
    assert_eq!(
        chronicle_language::TypeSpellings::builder()
            .extends(&ansi::type_spellings())
            .spelling(chronicle_language::TypeSpec::new(
                [Word::other("int")],
                chronicle_language::TypeForm::Decimal
            ))
            .build(),
        Err(chronicle_language::TypeSpellingsError::DuplicateSpelling {
            spelling: "INT".to_owned()
        })
    );
}

// Window functions, quantified comparisons, special calls, set-operation tails.

fn std_kinds(source: &str) -> Vec<SyntaxKind> {
    kinds_in(&parse(source, &ansi::syntax()).into_result().unwrap())
}

#[test]
fn over_takes_a_name_or_a_window_with_partition_order_and_frame() {
    let kinds = std_kinds(
        "SELECT sum(a) OVER (PARTITION BY b ORDER BY c ROWS BETWEEN 1 PRECEDING AND CURRENT ROW), \
         rank() OVER w FROM t WINDOW w AS (PARTITION BY b)",
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|k| **k == SyntaxKind::WindowCallExpr)
            .count(),
        2
    );
    for kind in [
        SyntaxKind::WindowSpec,
        SyntaxKind::WindowFrame,
        SyntaxKind::WindowClause,
        SyntaxKind::NamedWindow,
        SyntaxKind::OrderByClause,
    ] {
        assert!(kinds.contains(&kind), "{kind:?} missing");
    }
}

#[test]
fn a_window_frame_needs_a_bound() {
    let error = first_error("SELECT sum(a) OVER (ROWS) FROM t", &ansi::syntax());
    assert!(error.expected().is_some(), "{error:?}");
}

#[test]
fn quantified_comparisons_take_a_subquery_or_an_expression() {
    for source in [
        "SELECT 1 WHERE a = ANY (SELECT b FROM t)",
        "SELECT 1 WHERE a > ALL (b)",
        "SELECT 1 WHERE a < SOME (SELECT 1)",
    ] {
        assert!(
            std_kinds(source).contains(&SyntaxKind::QuantifiedExpr),
            "{source}"
        );
    }
    // `UNION ALL` is still a set quantifier, not a quantified expression.
    assert!(!std_kinds("SELECT 1 UNION ALL SELECT 2").contains(&SyntaxKind::QuantifiedExpr));
}

#[test]
fn keyword_argument_calls_are_special_calls_and_plain_names_stay_names() {
    for source in [
        "SELECT trim(a)",
        "SELECT trim(BOTH 'x' FROM a)",
        "SELECT trim(LEADING FROM a)",
        "SELECT substring(a FROM 2 FOR 3)",
        "SELECT substring(a, 2, 3)",
        "SELECT position('x' IN a)",
        "SELECT overlay(a PLACING 'x' FROM 2 FOR 1)",
    ] {
        assert!(
            std_kinds(source).contains(&SyntaxKind::SpecialCallExpr),
            "{source}"
        );
    }
    // Without the parenthesis it is an ordinary column.
    assert!(!std_kinds("SELECT trim FROM t").contains(&SyntaxKind::SpecialCallExpr));
}

#[test]
fn order_by_and_limit_after_a_parenthesised_query_belong_to_the_query() {
    for source in [
        "(SELECT 1 UNION SELECT 2) ORDER BY 1 LIMIT 3",
        "SELECT 1 UNION (SELECT 2) ORDER BY 1",
    ] {
        let tree = parse(source, &ansi::syntax())
            .into_result()
            .unwrap()
            .syntax();
        let query = tree
            .descendants()
            .find(|n| n.kind() == SyntaxKind::Query)
            .unwrap();
        assert!(
            query
                .children()
                .any(|n| n.kind() == SyntaxKind::OrderByClause),
            "{source}"
        );
    }
    // After a bare SELECT the select keeps its clauses, as before.
    let tree = parse("SELECT 1 ORDER BY 1", &ansi::syntax())
        .into_result()
        .unwrap()
        .syntax();
    let select = tree
        .descendants()
        .find(|n| n.kind() == SyntaxKind::Select)
        .unwrap();
    assert!(
        select
            .children()
            .any(|n| n.kind() == SyntaxKind::OrderByClause)
    );
}

// DML and DDL.

fn statement_kinds(source: &str) -> Vec<SyntaxKind> {
    let tree = parse(source, &ansi::syntax())
        .into_result()
        .unwrap()
        .syntax();
    tree.children()
        .map(|n| n.kind())
        .filter(|k| *k != SyntaxKind::Semicolon)
        .collect()
}

#[test]
fn dml_statements_parse_into_their_own_nodes() {
    assert_eq!(
        statement_kinds(
            "INSERT INTO t (a) VALUES (1); INSERT INTO t SELECT 1; INSERT INTO t DEFAULT VALUES; \
             UPDATE t SET a = 1 WHERE b = 2; DELETE FROM t WHERE a = 1; \
             MERGE INTO t USING s ON t.a = s.a WHEN MATCHED THEN DELETE"
        ),
        [
            SyntaxKind::InsertStatement,
            SyntaxKind::InsertStatement,
            SyntaxKind::InsertStatement,
            SyntaxKind::UpdateStatement,
            SyntaxKind::DeleteStatement,
            SyntaxKind::MergeStatement,
        ]
    );
}

#[test]
fn an_update_without_set_names_what_it_needed() {
    let error = first_error("UPDATE t WHERE a = 1", &ansi::syntax());
    assert!(
        matches!(error.expected(), Some(Expectation::Word(word)) if word.text() == "SET")
            || matches!(error.expected(), Some(Expectation::Keyword(_))),
        "{:?}",
        error.expected()
    );
}

#[test]
fn ddl_statements_parse_columns_constraints_and_alterations() {
    let kinds = statement_kinds(
        "CREATE TABLE t (id BIGINT NOT NULL, PRIMARY KEY (id)); CREATE VIEW v (a, b) AS SELECT 1, 2; \
         ALTER TABLE t ADD COLUMN c INT; DROP TABLE IF EXISTS a, b",
    );
    assert_eq!(
        kinds,
        [
            SyntaxKind::CreateStatement,
            SyntaxKind::CreateStatement,
            SyntaxKind::AlterStatement,
            SyntaxKind::DropStatement,
        ]
    );
    let tree = parse(
        "CREATE TABLE t (id BIGINT NOT NULL, PRIMARY KEY (id))",
        &ansi::syntax(),
    )
    .into_result()
    .unwrap()
    .syntax();
    let columns = tree
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::ColumnDef)
        .count();
    let constraints = tree
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::Constraint)
        .count();
    assert_eq!((columns, constraints), (1, 2));
}

#[test]
fn a_bare_create_table_needs_columns_or_a_query() {
    assert!(
        parse("CREATE TABLE t", &ansi::syntax())
            .into_result()
            .is_err()
    );
}

#[test]
fn a_failed_parenthesised_expression_also_reports_the_missing_closer() {
    for source in ["SELECT (1 + FROM t", "SELECT f(1, FROM t"] {
        let parsed = recovered(source);
        let expected: Vec<_> = parsed.errors().iter().map(|e| e.expected()).collect();
        assert!(
            expected.contains(&Some(&Expectation::Symbol(Symbol::RParen))),
            "{source}: {expected:?}"
        );
        assert!(parsed.errors().len() >= 2, "{source}: {expected:?}");
    }
    // A closer that is present is not reported as missing.
    let parsed = recovered("SELECT (1 + ) FROM t");
    assert_eq!(parsed.errors().len(), 1);
}

#[test]
fn the_grammar_limits_of_m2_are_closed() {
    let d = ansi::syntax();
    for source in [
        "CREATE TABLE t (a PRIMARY KEY, b date NOT NULL, c UNIQUE, d int DEFAULT 1)",
        "UPDATE t x SET a = 1 WHERE x.a = 2 RETURNING a",
        "UPDATE t SET a = DEFAULT",
        "DELETE FROM t x USING u WHERE 1 = 1",
        "DELETE FROM t RETURNING a",
        "INSERT INTO t (SELECT 1)",
        "INSERT INTO t (a, b) SELECT 1, 2",
        "INSERT INTO t VALUES (1, DEFAULT)",
        "MERGE INTO t USING u ON t.a = u.a WHEN NOT MATCHED THEN INSERT DEFAULT VALUES",
        "SELECT f(x) OVER w, sum(a) OVER (PARTITION BY b) FROM t",
    ] {
        let parsed = parse(source, &d);
        assert!(
            parsed.errors().is_empty(),
            "{source}: {:?}",
            parsed.errors()
        );
    }
    // `OVER` needs a call on its left.
    let error = first_error("SELECT 1 OVER w", &d);
    assert_eq!(error.to_string(), "`OVER` applies only to a function call");
    assert!(!parse("SELECT a + 1 OVER w FROM t", &d).errors().is_empty());
    // A column def reads a constraint word as a constraint, not a type.
    let parsed = recovered("CREATE TABLE t (a PRIMARY KEY)");
    assert_eq!(nodes(&parsed, SyntaxKind::Constraint).len(), 1);
    assert!(nodes(&parsed, SyntaxKind::DataType).is_empty());
}

#[test]
fn brackets_are_subscripts_unless_the_dialect_quotes_with_them() {
    let pg = TestDialect::builder("pg", ansi::syntax().lexical().clone())
        .extends(ansi::syntax())
        .build()
        .unwrap();
    let parsed = parse(
        "SELECT x::int[], y::text[][], z::numeric(10, 2)[3] FROM t",
        &pg,
    );
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    assert_eq!(
        parsed.syntax().text().to_string(),
        "SELECT x::int[], y::text[][], z::numeric(10, 2)[3] FROM t"
    );
    let types: Vec<String> = parsed
        .syntax()
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::DataType)
        .map(|n| n.text().to_string())
        .collect();
    assert!(
        types.contains(&"int[]".to_owned()) && types.contains(&"text[][]".to_owned()),
        "{types:?}"
    );
    // An unclosed bracket names what is missing.
    let broken = parse("SELECT x::int[ FROM t", &pg);
    assert!(
        broken
            .errors()
            .iter()
            .any(|e| e.expected() == Some(&Expectation::Symbol(Symbol::RBracket)))
    );
    // ANSI SQL has no bracket quoting, so `[a]` is not an identifier there.
    assert!(
        !parse("SELECT [a] FROM t", &ansi::syntax())
            .errors()
            .is_empty()
    );
    // T-SQL quotes with brackets and has no subscripts.
    let tsql = TestDialect::builder(
        "tsql",
        chronicle_lexer::LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::DoubleQuote, IdentifierQuote::Bracket],
            symbols: Vec::new(),
            ..ansi::syntax().lexical().clone()
        },
    )
    .build()
    .unwrap();
    assert!(parse("SELECT [a] FROM [t]", &tsql).errors().is_empty());
    assert!(!parse("SELECT x ] FROM t", &tsql).errors().is_empty());
    // The two are independent declarations, so a dialect may have both: `[` after a type is a
    // subscript and `[` elsewhere quotes.
    let both = TestDialect::builder(
        "both",
        chronicle_lexer::LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::DoubleQuote, IdentifierQuote::Bracket],
            ..ansi::syntax().lexical().clone()
        },
    )
    .build()
    .unwrap();
    let parsed = parse("SELECT [a], x::int[] FROM t", &both);
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
}

fn lexical_dialect() -> Syntax {
    let ansi = ansi::syntax().lexical().clone();
    let lexical = chronicle_lexer::LexicalConfig {
        symbols: [ansi.symbols.clone(), vec![Symbol::LongArrow]].concat(),
        string_escapes: chronicle_lexer::Escapes::DoubledOrBackslash,
        block_comments: chronicle_lexer::BlockComment::Nested,
        string_prefixes: vec![
            chronicle_lexer::StringPrefix::new(
                "E",
                chronicle_lexer::StringContent::Text,
                chronicle_lexer::Escapes::DoubledOrBackslash,
            )
            .unwrap(),
            chronicle_lexer::StringPrefix::new(
                "X",
                chronicle_lexer::StringContent::Hex,
                chronicle_lexer::Escapes::Doubled,
            )
            .unwrap(),
        ],
        parameters: crate::ParameterStyles {
            dollar_number: true,
            colon_name: true,
            question_mark: true,
        },
        ..ansi
    };
    TestDialect::builder("lexical", lexical)
        .extends(ansi::syntax())
        .operator(AnsiLevel::Additive, Operator::infix(Symbol::Arrow))
        .operator(AnsiLevel::Additive, Operator::infix(Symbol::LongArrow))
        .build()
        .unwrap()
}

#[test]
fn dialect_lexical_options_reach_the_parser() {
    let d = lexical_dialect();
    for source in [
        r"SELECT E'it\'s', X'ff', 'plain' FROM t",
        "SELECT /* a /* nested */ b */ 1",
        "SELECT a FROM t WHERE b = $1 AND c = :name AND d = ?",
        "SELECT j -> 'k' ->> 'v' FROM t",
    ] {
        let parsed = parse(source, &d);
        assert!(
            parsed.errors().is_empty(),
            "{source}: {:?}",
            parsed.errors()
        );
        assert_eq!(parsed.syntax().text().to_string(), source);
    }
    // The same text under ANSI is not accepted: the options belong to the dialect.
    assert!(
        !parse(
            "SELECT a FROM t WHERE b = $1 AND c = :name",
            &ansi::syntax()
        )
        .errors()
        .is_empty()
    );
    assert!(
        !parse("SELECT j -> 'k'", &ansi::syntax())
            .errors()
            .is_empty()
    );
}

#[test]
fn bad_lexical_declarations_are_rejected_when_the_dialect_is_built() {
    use chronicle_lexer::{Escapes, StringContent};
    assert!(
        chronicle_lexer::StringPrefix::new("U&&", StringContent::Text, Escapes::Doubled).is_err()
    );
    assert!(
        chronicle_lexer::StringPrefix::new("U&", StringContent::Text, Escapes::Doubled).is_ok()
    );
    assert!(crate::operator_form::Symbol::custom("a>").is_err());
    // An operator may use only a symbol the lexer reads: the common set or a declared one.
    let undeclared = TestDialect::builder("undeclared", ansi::syntax().lexical().clone())
        .operator(AnsiLevel::Additive, Operator::infix(Symbol::LongArrow))
        .build();
    assert_eq!(
        undeclared.err(),
        Some(SyntaxError::UndeclaredSymbol {
            symbol: Symbol::LongArrow,
            used_by: "the operator `->>`".to_owned(),
        })
    );
}

fn subscript_dialect() -> Syntax {
    ansi::syntax()
}

#[test]
fn arrays_parse_where_brackets_are_punctuation() {
    for source in [
        "SELECT ARRAY[1, 2, 3]",
        "SELECT ARRAY[]",
        "SELECT ARRAY[ARRAY[1], ARRAY[2]]",
    ] {
        let output = parse(source, &subscript_dialect());
        assert!(
            output.errors().is_empty(),
            "{source}: {:?}",
            output.errors()
        );
        assert_eq!(output.syntax().to_string(), source);
    }
}

#[test]
fn interval_typed_literals_and_structs_parse_as_one_expression_each() {
    let dialect = ansi::syntax();
    for source in [
        "SELECT INTERVAL '1' DAY",
        "SELECT INTERVAL '1-2' YEAR TO MONTH",
        "SELECT INTERVAL 3 HOUR + x FROM t",
        "SELECT INTERVAL '1 day'",
        "SELECT DATE '2024-01-01', TIMESTAMP '2024-01-01 00:00:00' - x FROM t",
        "SELECT STRUCT(1 AS a, 2, 'x' AS c)",
        "SELECT x FROM t WHERE d > DATE '2024-01-01' + INTERVAL '1' DAY",
    ] {
        let output = parse(source, &dialect);
        assert!(
            output.errors().is_empty(),
            "{source}: {:?}",
            output.errors()
        );
        assert_eq!(output.syntax().to_string(), source);
    }
}

#[test]
fn a_column_named_like_a_literal_word_is_still_a_column() {
    let dialect = ansi::syntax();
    for source in [
        "SELECT date FROM t",
        "SELECT interval, array, struct, time FROM t",
        "SELECT date + 1 FROM t",
    ] {
        let output = parse(source, &dialect);
        assert!(
            output.errors().is_empty(),
            "{source}: {:?}",
            output.errors()
        );
    }
}

#[test]
fn a_malformed_interval_is_reported() {
    let error = parse("SELECT INTERVAL '1' DAY TO", &ansi::syntax())
        .into_result()
        .unwrap_err();
    assert!(!error.first().to_string().is_empty());
}

/// `PRAGMA <name> = <ON | OFF | literal>`: the value is parsed by Rust code.
#[derive(Debug)]
struct PragmaValue;

impl crate::extension::ParserExtension for PragmaValue {
    fn parse(
        &self,
        cx: &mut dyn crate::extension::ExtensionContext,
    ) -> Result<(), crate::extension::ExtensionFailed> {
        if cx.at_word(0, "ON") || cx.at_word(0, "OFF") {
            cx.bump_keyword()
        } else {
            cx.parse(spec::Primitive::Literal)
                .map_err(|_| cx.expected("`ON`, `OFF` or a literal"))
        }
    }
}

fn pragma_dialect() -> Syntax {
    use spec::{extension, name, seq, symbol, word};
    TestDialect::builder("pragma", ansi::syntax().lexical().clone())
        .reserve([Word::other("PRAGMA")])
        .extension(name!("pragma_value"), PragmaValue)
        .statement_form(FormSpec::new(
            name!("pragma"),
            NodeRef::Private(node_name!("Pragma")),
            seq([
                word(Word::other("PRAGMA")),
                name(),
                symbol(Symbol::Eq),
                extension(name!("pragma_value")),
            ]),
        ))
        .build()
        .unwrap()
}

#[test]
fn a_registered_extension_parses_part_of_a_rule() {
    let dialect = pragma_dialect();
    for source in [
        "PRAGMA foreign_keys = ON",
        "PRAGMA cache_size = 2000",
        "PRAGMA x = 'a'",
    ] {
        let output = parse(source, &dialect);
        assert!(
            output.errors().is_empty(),
            "{source}: {:?}",
            output.errors()
        );
        assert_eq!(output.syntax().to_string(), source);
    }
}

#[test]
fn an_extension_failure_is_reported_where_it_happened() {
    let source = "PRAGMA x = FROM";
    let error = parse(source, &pragma_dialect()).into_result().unwrap_err();
    assert_eq!(
        error.first().expected(),
        Some(&Expectation::Named("`ON`, `OFF` or a literal".into()))
    );
    assert_eq!(error.first().span(), text_range(11, 15));
}

#[test]
fn a_rule_naming_an_unregistered_extension_is_rejected_at_build() {
    use spec::{extension, seq, word};
    let result = TestDialect::builder("bad", ansi::syntax().lexical().clone())
        .reserve([Word::other("PRAGMA")])
        .statement_form(FormSpec::new(
            name!("pragma"),
            NodeRef::Private(node_name!("Pragma")),
            seq([word(Word::other("PRAGMA")), extension(name!("missing"))]),
        ))
        .build();
    assert!(matches!(result, Err(SyntaxError::UnknownExtension { .. })));
}

#[test]
fn the_ansi_dialect_adds_no_constructs() {
    assert!(super::added_constructs(&ansi::syntax()).is_empty());
}

#[test]
fn added_constructs_list_what_a_dialect_adds_with_the_kinds_parse_produces() {
    use super::{DialectForm, added_constructs};
    let dialect = qualify_and_stage();
    let added = added_constructs(&dialect);

    let summary: Vec<(&str, DialectForm)> = added
        .iter()
        .map(|construct| (construct.name.as_str(), construct.form))
        .collect();
    assert_eq!(
        summary,
        [
            ("qualify", DialectForm::Clause),
            ("stage_reference", DialectForm::TableSource),
        ]
    );

    let root = parse("SELECT a FROM @stage QUALIFY a > 1", &dialect).syntax();
    for construct in &added {
        assert!(
            root.descendants().any(|node| node.kind() == construct.kind),
            "no {} node for `{}`",
            construct.name,
            construct.name
        );
    }
}

// Unicode literals: `U&'..'` and `U&".."` with an optional `UESCAPE` (SQL:2023 5.2, 5.3).

#[test]
fn a_uescape_clause_follows_a_unicode_name_or_string_in_the_tree() {
    for dialect in [ansi::syntax(), u_ampersand_only_dialect()] {
        let found = kinds_of(
            r#"SELECT U&'a!0062' UESCAPE '!', U&"c\0031" FROM U&"t!+000031" UESCAPE '!'"#,
            &dialect,
            &[
                SyntaxKind::UescapeClause,
                SyntaxKind::Name,
                SyntaxKind::NameRef,
            ],
        );
        assert_eq!(
            found,
            [
                (SyntaxKind::UescapeClause, "UESCAPE '!'".to_owned()),
                (SyntaxKind::NameRef, r#"U&"c\0031""#.to_owned()),
                (
                    SyntaxKind::NameRef,
                    r#"U&"t!+000031" UESCAPE '!'"#.to_owned()
                ),
                (SyntaxKind::UescapeClause, "UESCAPE '!'".to_owned()),
            ]
        );
    }
}

/// A dialect that declares only the `U&` prefixes, unlike `ansi`, which also declares `N` and
/// `X`: the grammar keys on the token, never on the dialect.
fn u_ampersand_only_dialect() -> Syntax {
    use chronicle_lexer::{
        Escapes, IdentifierContent, IdentifierPrefix, LexicalConfig, StringContent, StringPrefix,
    };
    let ansi = ansi::syntax().lexical().clone();
    let lexical = LexicalConfig {
        string_prefixes: vec![
            StringPrefix::new("U&", StringContent::UnicodeEscapes, Escapes::Doubled).unwrap(),
        ],
        identifier_prefixes: vec![
            IdentifierPrefix::new("U&", IdentifierContent::UnicodeEscapes).unwrap(),
        ],
        ..ansi
    };
    TestDialect::builder("unicode", lexical)
        .extends(ansi::syntax())
        .build()
        .unwrap()
}

#[test]
fn a_bad_unicode_escape_is_one_error_at_the_escape() {
    use super::ParseErrorKind;
    use crate::unicode::UnicodeEscapeError;
    for (source, error, at) in [
        (
            r"SELECT U&'ok\00ZZ'",
            UnicodeEscapeError::Malformed,
            r"\00ZZ",
        ),
        (
            r#"SELECT a FROM U&"\+110000""#,
            UnicodeEscapeError::NotACharacter,
            r"\+110000",
        ),
        (
            r"SELECT U&'x!' UESCAPE '!'",
            UnicodeEscapeError::Malformed,
            "!",
        ),
        (
            r"SELECT U&'x' UESCAPE '+'",
            UnicodeEscapeError::InvalidEscapeCharacter,
            "'+'",
        ),
        (
            r"SELECT U&'x' UESCAPE 'ab'",
            UnicodeEscapeError::InvalidEscapeCharacter,
            "'ab'",
        ),
    ] {
        let errors = parse(source, &ansi::syntax()).into_result().unwrap_err();
        assert_eq!(errors.iter().count(), 1, "{source}: {errors:?}");
        let first = errors.first();
        assert_eq!(
            first.kind(),
            &ParseErrorKind::InvalidUnicodeEscape { error },
            "{source}"
        );
        assert_eq!(&source[first.span()], at, "{source}");
        assert_eq!(
            first.code().to_string(),
            "chronicle::parse::invalid_unicode_escape"
        );
    }
}

#[test]
fn escapes_are_read_with_the_named_escape_character_only() {
    // With `!` as the escape, `\0041` is plain text, and `!0041` is an escape.
    for source in [
        r"SELECT U&'\0041' UESCAPE '!'",
        r"SELECT U&'!0041 !!' UESCAPE '!'",
        r"SELECT U&'a\\b'",
        "SELECT U&'a\\0062'\n  'c\\0064'",
    ] {
        assert!(
            parse(source, &ansi::syntax()).errors().is_empty(),
            "{source}"
        );
    }
}

#[test]
fn uescape_needs_a_string_after_it() {
    let errors = parse("SELECT U&'x' UESCAPE", &ansi::syntax())
        .into_result()
        .unwrap_err();
    assert_eq!(errors.first().expected(), Some(&Expectation::Literal));
}

#[test]
fn a_type_size_written_as_a_unicode_string_has_its_escapes_checked() {
    let errors = parse(r"SELECT CAST(a AS VARCHAR(U&'\00zz'))", &ansi::syntax())
        .into_result()
        .unwrap_err();
    assert_eq!(
        errors.first().code().to_string(),
        "chronicle::parse::invalid_unicode_escape"
    );
}

#[test]
fn an_escape_error_beside_non_ascii_text_renders_without_panicking() {
    // The span ends on a character boundary, so the renderer can slice the source with it.
    let source = r"SELECT U&'\0éé'";
    let errors = parse(source, &ansi::syntax()).into_result().unwrap_err();
    let error = errors.first();
    assert_eq!(&source[error.span()], r"\0éé");
    let rendered = chronicle_diagnostics::render(&[error.to_diagnostic(source)], "q.sql", source);
    assert!(rendered.contains("invalid Unicode escape"), "{rendered}");
}

#[test]
fn a_grammar_rule_may_use_only_a_symbol_its_dialect_lexes() {
    // `->>` is outside the common set: a rule that uses it, in a dialect that does not declare
    // it, would build and then never match, so the build fails.
    let pragma = |lexical: chronicle_lexer::LexicalConfig| {
        TestDialect::builder("pragma", lexical)
            .reserve([Word::other("PRAGMA")])
            .statement_form(FormSpec::new(
                name!("pragma"),
                NodeRef::Private(node_name!("PragmaStatement")),
                spec::seq([
                    spec::word(Word::other("PRAGMA")),
                    spec::symbol(Symbol::LongArrow),
                    spec::literal(),
                ]),
            ))
            .build()
    };
    assert_eq!(
        pragma(ansi::syntax().lexical().clone()).err(),
        Some(SyntaxError::UndeclaredSymbol {
            symbol: Symbol::LongArrow,
            used_by: "pragma".to_owned(),
        })
    );
    let ansi = ansi::syntax().lexical().clone();
    let declared = chronicle_lexer::LexicalConfig {
        symbols: [ansi.symbols.clone(), vec![Symbol::LongArrow]].concat(),
        ..ansi
    };
    let dialect = pragma(declared).unwrap();
    assert!(parse("PRAGMA ->> 1", &dialect).errors().is_empty());
}

/// `ansi`'s lexing with the string prefixes `prefixes` (spelling, content, escapes) in place of its
/// own.
fn ansi_with_prefixes(
    prefixes: &[(
        &str,
        chronicle_lexer::StringContent,
        chronicle_lexer::Escapes,
    )],
) -> Syntax {
    let lexical = chronicle_lexer::LexicalConfig {
        string_prefixes: prefixes
            .iter()
            .map(|&(spelling, content, escapes)| {
                chronicle_lexer::StringPrefix::new(spelling, content, escapes).unwrap()
            })
            .collect(),
        ..ansi::syntax().lexical().clone()
    };
    TestDialect::builder("prefixes", lexical)
        .extends(ansi::syntax())
        .build()
        .unwrap()
}

#[test]
fn a_string_is_checked_by_the_content_kind_its_prefix_declares_never_by_its_spelling() {
    use crate::CheckedContent;
    use chronicle_lexer::{Escapes::Doubled, StringContent};
    let dialect = ansi_with_prefixes(&[
        // `Q` is hex and `X` is plain text here: the spelling decides nothing.
        ("Q", StringContent::Hex, Doubled),
        ("X", StringContent::Text, Doubled),
        ("B", StringContent::Bits, Doubled),
    ]);
    for source in [
        "SELECT Q'0F'",
        "SELECT X'zz'",
        "SELECT B'0101'",
        "SELECT B''",
    ] {
        assert!(parse(source, &dialect).errors().is_empty(), "{source}");
    }
    for (source, at, content) in [
        ("SELECT Q'zz'", "Q'zz'", CheckedContent::Hex),
        ("SELECT Q'0F'\n'zz'", "Q'0F'\n'zz'", CheckedContent::Hex),
        ("SELECT B'0102'", "B'0102'", CheckedContent::Bits),
    ] {
        let errors = parse(source, &dialect).into_result().unwrap_err();
        assert_eq!(errors.iter().count(), 1, "{source}: {errors:?}");
        assert_eq!(
            errors.first().kind(),
            &ParseErrorKind::InvalidStringContent { content },
            "{source}"
        );
        assert_eq!(&source[errors.first().span()], at, "{source}");
        assert_eq!(
            errors.first().code().to_string(),
            "chronicle::parse::invalid_string_content"
        );
    }
}

/// `ansi`'s lexing with Unicode escapes spelled `UE`, and `U&` declared as plain text, for strings
/// and for quoted names.
fn ansi_with_unicode_spelled_ue() -> Syntax {
    use chronicle_lexer::{Escapes::Doubled, IdentifierContent, IdentifierPrefix, StringPrefix};
    let lexical = chronicle_lexer::LexicalConfig {
        string_prefixes: vec![
            StringPrefix::new(
                "UE",
                chronicle_lexer::StringContent::UnicodeEscapes,
                Doubled,
            )
            .unwrap(),
            StringPrefix::new("U&", chronicle_lexer::StringContent::Text, Doubled).unwrap(),
        ],
        identifier_prefixes: vec![
            IdentifierPrefix::new("UE", IdentifierContent::UnicodeEscapes).unwrap(),
            IdentifierPrefix::new("U&", IdentifierContent::Text).unwrap(),
        ],
        ..ansi::syntax().lexical().clone()
    };
    TestDialect::builder("unicode-ue", lexical)
        .extends(ansi::syntax())
        .build()
        .unwrap()
}

/// A doubled quote inside a Unicode string is one quote, and the character after it is read as
/// usual. The prefix declares doubled quotes only: with backslash quotes it fails the build (M20-26).
#[test]
fn a_doubled_quote_in_a_unicode_string_decodes_to_one_quote() {
    let dialect = ansi_with_unicode_spelled_ue();
    for (literal, escape, value) in [
        ("UE'it''s!0061'", '!', "it'sa"),
        ("UE'it''s'", '\\', "it's"),
    ] {
        let token = chronicle_lexer::Lexer::new(
            SourceText::try_from(literal).unwrap(),
            dialect.lexical().clone(),
        )
        .next()
        .unwrap();
        assert_eq!(token.kind(), TokenKind::String, "{literal}");
        let decoded =
            crate::unicode::UnicodeLiteral::string(literal, token.shape(), dialect.lexical())
                .unwrap()
                .decode(escape)
                .unwrap();
        assert_eq!(decoded, value, "{literal}");
    }
    let source = "SELECT UE'it''s!0061' UESCAPE '!'";
    let parsed = parse(source, &dialect);
    assert!(
        parsed.errors().is_empty(),
        "{source}: {:?}",
        parsed.errors()
    );
}

#[test]
fn unicode_escapes_are_read_by_the_declared_content_kind_never_by_the_prefix_spelling() {
    let dialect = ansi_with_unicode_spelled_ue();
    for source in [
        r"SELECT UE'\0061'",
        r"SELECT ue'!0061' UESCAPE '!'",
        r#"SELECT a FROM UE"d\0061t\+000061""#,
        "SELECT UE'\\0061'\n  '\\0062'",
        // `U&` is plain text here: what follows is not an escape, and no `UESCAPE` may follow.
        r"SELECT U&'\00zz'",
        r#"SELECT a FROM U&"\00zz""#,
    ] {
        let parsed = parse(source, &dialect);
        assert!(
            parsed.errors().is_empty(),
            "{source}: {:?}",
            parsed.errors()
        );
    }
    for (source, at) in [
        (r"SELECT UE'ok\00zz'", r"\00zz"),
        (r#"SELECT a FROM UE"\00zz""#, r"\00zz"),
        // A continued string: the bad escape is in the second part.
        ("SELECT UE'a'\n  '\\00zz'", r"\00zz"),
    ] {
        let errors = parse(source, &dialect).into_result().unwrap_err();
        assert_eq!(errors.iter().count(), 1, "{source}: {errors:?}");
        assert_eq!(
            errors.first().kind(),
            &ParseErrorKind::InvalidUnicodeEscape {
                error: crate::unicode::UnicodeEscapeError::Malformed
            },
            "{source}"
        );
        assert_eq!(&source[errors.first().span()], at, "{source}");
    }
    let errors = parse(r"SELECT U&'a' UESCAPE '!'", &dialect)
        .into_result()
        .unwrap_err();
    assert!(
        matches!(
            errors.first().kind(),
            ParseErrorKind::UnexpectedToken { .. }
        ),
        "{errors:?}"
    );
}

#[test]
fn a_length_is_the_large_object_size_and_no_value() {
    let dialect = ansi::syntax();
    let parsed = parse("CREATE TABLE t (b BLOB(10K))", &dialect);
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    let source = "SELECT 10K";
    let errors = parse(source, &dialect).into_result().unwrap_err();
    assert_eq!(errors.iter().count(), 1, "{errors:?}");
    assert!(matches!(
        errors.first().kind(),
        ParseErrorKind::UnexpectedToken { .. }
    ));
    assert_eq!(&source[errors.first().span()], "10K");
    // The message says what was found: a length, not a number.
    assert_eq!(errors.first().found(), Some(&FoundToken::Length));
    assert!(errors.first().to_string().contains("large-object length"));
    // The plain number and the radix integer are values.
    assert!(parse("SELECT 10, 0x1F", &dialect).errors().is_empty());
}

/// `TAKE x`: an extension that consumes the next token with plain `bump`, which does not say
/// whether a word is a keyword or a name.
#[derive(Debug)]
struct TakesAnyToken;

impl crate::extension::ParserExtension for TakesAnyToken {
    fn parse(
        &self,
        cx: &mut dyn crate::extension::ExtensionContext,
    ) -> Result<(), crate::extension::ExtensionFailed> {
        cx.bump()
    }
}

fn take_dialect() -> Syntax {
    use spec::{extension, seq, word};
    TestDialect::builder("take", ansi::syntax().lexical().clone())
        .reserve([Word::other("TAKE")])
        .extension(name!("take_any"), TakesAnyToken)
        .statement_form(FormSpec::new(
            name!("take"),
            NodeRef::Private(node_name!("Take")),
            seq([word(Word::other("TAKE")), extension(name!("take_any"))]),
        ))
        .build()
        .unwrap()
}

#[test]
fn an_extension_that_bumps_a_word_fails_and_names_itself() {
    let parsed = parse("TAKE x", &take_dialect());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(
        error.kind(),
        &ParseErrorKind::WordWithoutKind {
            construct: "take_any".into()
        }
    );
    assert_eq!(error.span(), text_range(5, 6));
    assert!(parse("TAKE 1", &take_dialect()).errors().is_empty());
}

#[test]
fn an_extension_that_bumps_at_the_end_of_input_fails() {
    let error = first_error("TAKE ", &take_dialect());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedEof {
            expected: Expectation::AnyToken
        }
    );
    assert_eq!(error.span(), text_range(4, 4));
}

/// `KEY x`: an extension that consumes the next token as a keyword, whatever it is.
#[derive(Debug)]
struct TakesAKeyword;

impl crate::extension::ParserExtension for TakesAKeyword {
    fn parse(
        &self,
        cx: &mut dyn crate::extension::ExtensionContext,
    ) -> Result<(), crate::extension::ExtensionFailed> {
        cx.bump_keyword()
    }
}

fn key_dialect() -> Syntax {
    use spec::{extension, seq, word};
    TestDialect::builder("key", ansi::syntax().lexical().clone())
        .reserve([Word::other("KEY")])
        .extension(name!("key_word"), TakesAKeyword)
        .statement_form(FormSpec::new(
            name!("key"),
            NodeRef::Private(node_name!("Key")),
            seq([word(Word::other("KEY")), extension(name!("key_word"))]),
        ))
        .build()
        .unwrap()
}

#[test]
fn an_extension_that_bumps_a_keyword_at_a_non_word_fails() {
    let error = first_error("KEY (", &key_dialect());
    assert!(
        matches!(
            error.kind(),
            ParseErrorKind::UnexpectedToken {
                expected: Expectation::AnyWord,
                ..
            }
        ),
        "{error:?}"
    );
    assert_eq!(error.span(), text_range(4, 5));
    assert!(parse("KEY x", &key_dialect()).errors().is_empty());
}

#[test]
fn an_extension_that_bumps_a_keyword_at_the_end_of_input_fails() {
    let error = first_error("KEY ", &key_dialect());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedEof {
            expected: Expectation::AnyWord
        }
    );
    assert_eq!(error.span(), text_range(3, 3));
}

// M20-15: a chain of same-level, left-associative operators is one flat node, so a tree's depth
// does not grow with a chain's length; real nesting is bounded by `MAX_DEPTH`.

/// The ranges of the nodes and tokens directly inside `node`, trivia left out.
fn child_ranges(node: &SyntaxNode) -> Vec<(SyntaxKind, TextRange)> {
    node.children_with_tokens()
        .filter(|child| !is_trivia_kind(child.kind()))
        .map(|child| (child.kind(), child.text_range()))
        .collect()
}

#[test]
fn a_left_associative_chain_is_one_flat_node_with_its_operands_at_their_exact_spans() {
    let parsed = parse("SELECT a + b + c", &ansi::syntax())
        .into_result()
        .unwrap();
    let chains: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::BinaryExpression)
        .collect();
    assert_eq!(chains.len(), 1, "one node for the whole chain");
    assert_eq!(chains[0].text_range(), text_range(7, 16));
    assert_eq!(
        child_ranges(&chains[0]),
        [
            (SyntaxKind::ColumnRef, text_range(7, 8)),
            (SyntaxKind::Operator, text_range(9, 10)),
            (SyntaxKind::ColumnRef, text_range(11, 12)),
            (SyntaxKind::Operator, text_range(13, 14)),
            (SyntaxKind::ColumnRef, text_range(15, 16)),
        ]
    );
}

#[test]
fn a_chain_of_set_operations_on_one_level_is_one_flat_node() {
    let source = "SELECT 1 UNION SELECT 2 INTERSECT SELECT 3 EXCEPT ALL SELECT 4";
    let parsed = parse(source, &ansi::syntax()).into_result().unwrap();
    let sets: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::SetOperation)
        .collect();
    // The `UNION ... EXCEPT` chain, and the tighter `INTERSECT` inside it.
    assert_eq!(sets.len(), 2, "{sets:?}");
    assert_eq!(
        child_ranges(&sets[0]),
        [
            (SyntaxKind::Select, text_range(0, 8)),
            (SyntaxKind::SetOperator, text_range(9, 14)),
            (SyntaxKind::SetOperation, text_range(15, 42)),
            (SyntaxKind::SetOperator, text_range(43, 49)),
            (SyntaxKind::Keyword, text_range(50, 53)),
            (SyntaxKind::Select, text_range(54, 62)),
        ]
    );
}

#[test]
fn a_long_chain_builds_a_shallow_tree() {
    let source = format!("SELECT 1{}", " + 1".repeat(10_000));
    let parsed = parse(&source, &ansi::syntax()).into_result().unwrap();
    let deepest = parsed
        .syntax()
        .descendants()
        .map(|node| node.ancestors().count())
        .max()
        .unwrap();
    assert!(deepest < 10, "tree depth {deepest}");
}

#[test]
fn parentheses_past_the_nesting_limit_are_nesting_too_deep_at_the_parenthesis_too_deep() {
    let source = format!("SELECT {}1{}", "(".repeat(300), ")".repeat(300));
    let error = first_error(&source, &ansi::syntax());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::NestingTooDeep {
            limit: crate::parser::MAX_DEPTH
        }
    );
    // The query and the select item's expression take two levels, and each parenthesis two
    // more; the 128th `(` is consumed at the limit, so the next one is too deep.
    assert_eq!(error.span(), text_range(7 + 128, 7 + 129));
}

#[test]
fn a_postfix_chain_past_the_nesting_limit_is_nesting_too_deep_at_the_operator_too_deep() {
    // Each `IS NULL` wraps everything before it: real nesting, though the parse is a loop.
    let source = format!("SELECT 1{}", " IS NULL".repeat(300));
    let error = first_error(&source, &ansi::syntax());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::NestingTooDeep {
            limit: crate::parser::MAX_DEPTH
        }
    );
    // Two levels for the query and the expression, then one per `IS NULL`: the 255th `IS` is
    // the one too deep.
    let start = 8 + 8 * 254 + 1;
    assert_eq!(error.span(), text_range(start, start + 2));
}

#[test]
fn array_brackets_past_the_nesting_limit_are_nesting_too_deep() {
    let source = format!("SELECT CAST(1 AS INTEGER{})", "[]".repeat(300));
    let error = first_error(&source, &ansi::syntax());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::NestingTooDeep {
            limit: crate::parser::MAX_DEPTH
        }
    );
}
