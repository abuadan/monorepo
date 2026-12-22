//! A parse as a whole: the tree, words in name positions, and every kind of error.

use super::*;

/// A dialect that spells wildcards the BigQuery way: `* EXCEPT (a) REPLACE (b + 1 AS b)`.
fn wildcard_dialect() -> Dialect {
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
    over_ansi("wildcards", ansi::dialect().lexical().clone())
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
        parse("SELECT * EXCEPT (a) FROM t", &ansi::dialect())
            .into_result()
            .is_err()
    );
}

fn syntax_snapshot(root: &SyntaxNode) -> Vec<String> {
    syntax_snapshot_in(root, &ansi::dialect())
}

/// The tree as text, naming a dialect's private kinds through the dialect.
fn syntax_snapshot_in(root: &SyntaxNode, dialect: &Dialect) -> Vec<String> {
    fn visit(element: SyntaxElement, dialect: &Dialect, snapshot: &mut Vec<String>) {
        let name = |kind: SyntaxKind| match dialect.syntax().private_kind_name(kind.raw()) {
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
    let acme = over_ansi("acme", ansi::dialect().lexical().clone())
        .build()
        .unwrap();
    assert_eq!(parse("SELECT 1", &acme).dialect().to_string(), "acme");
    assert_eq!(
        parse("SELECT 1", &ansi::dialect()).dialect().to_string(),
        "ansi"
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
    let error = parse(source, &ansi::dialect())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    let offset = source.find('@').unwrap();
    assert_eq!(error.span(), text_range(offset, offset + 1));
    assert_eq!(error.to_string(), "unexpected character");
}

#[test]
fn reports_malformed_input_offsets_and_expectations() {
    let error = parse("SELECT FROM t", &ansi::dialect())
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
    let error = parse(source, &ansi::dialect())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.span(), text_range(source.len(), source.len()));
    assert_eq!(error.expected(), Some(&Expectation::TableReference));
    assert_eq!(error.found(), None);

    let source = "SELECT 'oops";
    let error = parse(source, &ansi::dialect())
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
    let error = parse(source, &ansi::dialect())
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
    let error = parse(source, &ansi::dialect())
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
    let root = parse(source, &ansi::dialect())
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
    let root = parse(source, &ansi::dialect())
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
        let root = parse(source, &ansi::dialect())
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
            parse(source, &ansi::dialect()).into_result().is_err(),
            "expected invalid query {source:?} to be rejected"
        );
    }
}

#[test]
fn query_entry_point_rejects_non_query_statement_families() {
    for source in ["TRUNCATE t", "GRANT SELECT ON t TO u"] {
        let error = parse(source, &ansi::dialect())
            .into_result()
            .unwrap_err()
            .first()
            .clone();
        assert_eq!(error.expected(), Some(&statement()), "{source:?}");
        assert_eq!(error.span().start(), TextSize::from(0), "{source:?}");
    }
}

#[test]
fn allows_non_clause_keywords_as_names() {
    let source = "SELECT date, user FROM value";
    let root = parse(source, &ansi::dialect())
        .into_result()
        .expect("non-clause keywords as names")
        .syntax();
    assert_eq!(root.text().to_string(), source);
}

#[test]
fn a_digit_led_run_in_ansi_is_one_lexical_error_at_its_exact_span() {
    use chronicle_authoring::LexErrorKind;
    use chronicle_authoring::ParseErrorKind;
    // SQL:2011 WD 5.2 SR7: a non-delimiter token is followed by a delimiter or separator, so the
    // whole run is malformed, not a number and a name (D91, R8).
    for (source, run) in [
        ("SELECT 1eg3", "1eg3"),
        ("SELECT 1e+", "1e+"),
        ("SELECT 1abc", "1abc"),
    ] {
        let errors = parse(source, &ansi::dialect()).into_result().unwrap_err();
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
    let output = parse(source, &ansi::dialect());
    assert!(!output.errors().is_empty());
    assert_eq!(output.syntax().text().to_string(), source);
    assert!(
        syntax_snapshot(&output.syntax())
            .iter()
            .any(|entry| entry == "Node(Error)")
    );
}

#[test]
fn error_types_are_send_sync_and_static() {
    fn assert_send_sync_static<T: Send + Sync + 'static>() {}
    assert_send_sync_static::<chronicle_authoring::ParseError>();
    assert_send_sync_static::<chronicle_authoring::LexError>();
    assert_send_sync_static::<chronicle_authoring::LexErrorKind>();
    assert_send_sync_static::<chronicle_authoring::SourceTooLarge>();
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
        let output = parse(source, &ansi::dialect());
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

#[test]
fn trivia_is_not_inside_nodes_at_the_edges() {
    let sources = [
        "  SELECT /*c*/ x ,\n y  -- end",
        "SELECT x FROM t -- keep me",
        "-- lead\nWITH c AS ( SELECT x ) SELECT * FROM c ;  ",
        "SELECT a /* mid */ UNION ALL SELECT b",
    ];
    for source in sources {
        let root = parse(source, &ansi::dialect())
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
    let root = parse(source, &ansi::dialect())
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
    let output = parse("SELECT x FROM", &ansi::dialect());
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
        let output = parse(source, &ansi::dialect());
        let lexical = output
            .errors()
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
    let _ = parse(source, &ansi::dialect())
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
    let root = parse(source, &ansi::dialect())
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
    let dialect = over_ansi(
        "quotes",
        chronicle_authoring::lexical::LexicalConfig {
            identifier_quotes: vec![
                IdentifierQuote::DoubleQuote,
                IdentifierQuote::Backtick,
                IdentifierQuote::Bracket,
            ],
            symbols: Vec::new(),
            ..ansi::dialect().lexical().clone()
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
    use chronicle_authoring::ParseErrorKind;
    let error = parse("SELECT FROM t", &ansi::dialect())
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
    let error = parse("SELECT x AS y t", &ansi::dialect())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.expected(), Some(&statement_end()));
    let error = parse("WITH c SELECT x", &ansi::dialect())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(
        error.expected(),
        Some(&Expectation::Word(Keyword::As.into()))
    );
    assert_eq!(
        error.to_string(),
        "expected keyword `AS`, found keyword `SELECT`"
    );
}

#[test]
fn missing_syntax_is_reported_right_after_the_last_token_not_after_trivia() {
    use chronicle_authoring::ParseErrorKind;
    let error = parse("SELECT x FROM   \n", &ansi::dialect())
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
    let error = parse("SELECT x FROM 'secret@example.com'", &ansi::dialect())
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

    let error = parse("SELECT x FROM t WHERE 12345 +", &ansi::dialect())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert!(!format!("{error:?}").contains("12345"));
}

#[test]
fn a_reserved_word_used_as_a_name_gets_a_quoting_hint() {
    use chronicle_authoring::ParseErrorKind;
    let source = "WITH select AS (SELECT 1) SELECT x";
    let error = parse(source, &ansi::dialect())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(
        error.kind(),
        &ParseErrorKind::ReservedWordAsName {
            word: "SELECT".into(),
            quote: Some(chronicle_authoring::IdentifierQuote::DoubleQuote),
        }
    );
    assert_eq!(error.span(), text_range(5, 11));
    assert_eq!(
        error.help().map(ToString::to_string).as_deref(),
        Some("`SELECT` is a reserved word; quote it to use it as a name")
    );
    let output = parse("WITH \"select\" AS (SELECT 1) SELECT x", &ansi::dialect());
    assert!(output.errors().is_empty(), "{:?}", output.errors());
}

#[test]
fn parse_returns_every_error_as_one_error_value() {
    use chronicle_authoring::LexErrorKind;
    use chronicle_authoring::{ParseErrorKind, ParseErrors};

    // `£` extends a word (D91), and is no name character in the standard's repertoire.
    let errors = parse("SELECT FROM t £", &ansi::dialect())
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
    let one = parse("SELECT 1 +", &ansi::dialect())
        .into_result()
        .unwrap_err();
    assert!(!one.to_string().contains("more"));
    assert!(ParseErrors::try_from(Vec::new()).is_err());
    fn assert_error<E: std::error::Error + Send + Sync + 'static>() {}
    assert_error::<ParseErrors>();
}

#[test]
fn an_unclosed_parenthesis_points_at_both_places() {
    use chronicle_authoring::{Delimiter, ParseErrorKind};

    let source = "SELECT x FROM (SELECT y";
    let error = parse(source, &ansi::dialect())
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
    let error = parse(source, &ansi::dialect())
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
    let error = parse(source, &ansi::dialect())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.span(), text_range(13, 13));
    let diagnostic = error.to_diagnostic(source);
    assert_eq!(diagnostic.primary_span(), Some(text_range(13, 13)));

    // Multi-byte text before the gap keeps the span on a character boundary.
    let source = "SELECT 'é' FROM";
    let error = parse(source, &ansi::dialect())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert!(source.is_char_boundary(usize::from(error.span().start())));

    // Empty input is a file with no statements, which is valid.
    assert!(parse("", &ansi::dialect()).into_result().is_ok());
    // A statement that ends the input too soon is drawn under the last token before the gap.
    let error = parse("SELECT 1 +", &ansi::dialect())
        .into_result()
        .unwrap_err()
        .first()
        .clone();
    assert_eq!(error.span(), text_range(10, 10));
}

#[test]
fn a_parse_result_crosses_threads_and_rebuilds_its_tree_on_demand() {
    let parse = parse("SELECT x FROM t -- c", &ansi::dialect());
    assert!(parse.errors().is_empty());
    let text = std::thread::spawn(move || parse.syntax().text().to_string())
        .join()
        .unwrap();
    assert_eq!(text, "SELECT x FROM t -- c");
}

#[test]
fn a_parse_result_exposes_errors_and_converts_into_a_result() {
    let good = parse("SELECT x", &ansi::dialect());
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

    let bad = parse("SELECT FROM t £", &ansi::dialect());
    assert_eq!(bad.errors().len(), 2);
    assert_eq!((&bad).into_iter().count(), 2);
    assert_eq!(bad.syntax().text().to_string(), "SELECT FROM t £");
    let errors = bad.into_result().unwrap_err();
    assert_eq!(errors.iter().count(), 2);
}
