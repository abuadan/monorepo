//! What a dialect over ANSI adds: clauses, table sources, token forms and expression forms.

use super::*;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};

#[test]
fn a_dialect_built_at_runtime_changes_what_parses() {
    // `SET` is a clause word under ANSI, so it cannot be a name; a dialect may allow it.
    let source = "SELECT set FROM t";
    assert!(parse(source, &ansi::dialect()).into_result().is_err());
    let lenient = over_ansi("lenient", ansi::dialect().lexical().clone())
        .unreserve([Word::other("set")])
        .build()
        .unwrap();
    let _ = parse(source, &lenient)
        .into_result()
        .expect("SET is a name in this dialect");

    // Reserving a word makes it a keyword but does not give it a clause: the dialect has to
    // declare the clause (see the clause engine tests below).
    let source = "SELECT x FROM t QUALIFY x";
    assert!(parse(source, &ansi::dialect()).into_result().is_err());
    let reserved_only = over_ansi("reserved-only", ansi::dialect().lexical().clone())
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
    let staged = over_ansi("staged", ansi_lexing_with_at())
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
        parse("SELECT x FROM @stage", &ansi::dialect())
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
    assert_ne!(expectation, Expectation::Word(Keyword::As.into()));
}

// Clause engine: clauses come from the dialect's spec, not from the grammar.

#[test]
fn a_declared_role_clause_produces_the_core_kind_and_a_private_clause_a_dialect_kind() {
    let dialect = over_ansi("x", ansi::dialect().lexical().clone())
        .reserve([Word::other("QUALIFY")])
        .non_reserved([Word::other("SAMPLE")])
        .select_clause::<ansi::Select>(clause(
            "qualify",
            Anchor::After(ansi::Having.into()),
            NodeRef::Role(Role::WindowFilter),
            spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
        ))
        .select_clause::<ansi::Select>(clause(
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
    let sample = SyntaxKind::from_raw(dialect.syntax().private_kind("SampleClause").unwrap());
    assert_eq!(kinds.iter().filter(|kind| **kind == sample).count(), 1);
    assert_eq!(
        format!("{sample:?}"),
        format!("Ext({})", SyntaxKind::CORE_END)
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
    assert_eq!(
        error.related_kind(),
        Some(chronicle_authoring::RelatedKind::FirstClause)
    );
    assert_eq!(error.code().as_str(), "chronicle::parse::duplicate_clause");
    assert_eq!(
        error.to_string(),
        "the `qualify` clause appears more than once"
    );
}

#[test]
fn a_clause_after_one_that_must_follow_it_is_out_of_order() {
    let dialect = over_ansi("x", ansi::dialect().lexical().clone())
        .reserve([Word::other("HINT")])
        .select_clause::<ansi::Select>(clause(
            "hint",
            Anchor::Before(ansi::From.into()),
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
            must_precede: ansi::From.into()
        }
    );
    // The related span is the FROM that should have come after.
    assert_eq!(
        error.related_spans().collect::<Vec<_>>(),
        [TextRange::new(9.into(), 13.into())]
    );
    assert_eq!(
        error.related_kind(),
        Some(chronicle_authoring::RelatedKind::LaterClause)
    );
}

#[test]
fn the_longest_matching_form_is_chosen_by_two_tokens_of_lookahead() {
    let dialect = over_ansi("x", ansi::dialect().lexical().clone())
        .reserve([Word::other("SAMPLE")])
        .non_reserved([Word::other("BY")])
        .select_clause::<ansi::Select>(clause(
            "sample",
            Anchor::After(ansi::From.into()),
            private("Sample"),
            spec::seq([spec::word(Word::other("SAMPLE")), spec::literal()]),
        ))
        .select_clause::<ansi::Select>(clause(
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
    let by = SyntaxKind::from_raw(dialect.syntax().private_kind("SampleBy").unwrap());
    let plain = SyntaxKind::from_raw(dialect.syntax().private_kind("Sample").unwrap());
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
    let dialect = over_ansi("x", ansi::dialect().lexical().clone())
        .reserve([Word::other("FETCH")])
        .non_reserved([
            Word::other("FIRST"),
            Word::other("NEXT"),
            Word::other("ROWS"),
        ])
        .select_clause::<ansi::Select>(clause(
            "fetch",
            Anchor::After(ansi::From.into()),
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
    let dialect = over_ansi("x", ansi::dialect().lexical().clone())
        .reserve([Word::other("SAMPLE")])
        .non_reserved([Word::other("ROWS")])
        .select_clause::<ansi::Select>(clause(
            "sample",
            Anchor::After(ansi::From.into()),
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
    let error = first_error("SELECT x FROM t QUALIFY x", &ansi::dialect());
    assert_eq!(error.expected(), Some(&statement_end()));
}

// Table sources and token forms.

fn stage_dialect(node: NodeRef) -> Dialect {
    over_ansi("stages", ansi_lexing_with_at())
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
    let reference = SyntaxKind::from_raw(dialect.syntax().private_kind("StageRef").unwrap());
    let stage_name = SyntaxKind::from_raw(dialect.syntax().private_kind("StageName").unwrap());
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
        format!("Ext({})", SyntaxKind::CORE_END + 1)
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
    let dialect = over_ansi("unnesting", ansi::dialect().lexical().clone())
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
    let unnest = SyntaxKind::from_raw(dialect.syntax().private_kind("Unnest").unwrap());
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

/// `SERIES <expr>`: a query term of a dialect over ANSI.
#[derive(Debug)]
struct Series;

impl SyntaxHook for Series {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("SERIES"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Terminal::Word(Word::other("SERIES")))?;
            p.expr()
        })
    }
}

#[test]
fn a_dialects_query_term_stands_wherever_ansi_takes_a_query() {
    let dialect = over_ansi("series", ansi::dialect().lexical().clone())
        .reserve([Word::other("SERIES")])
        .query_term(Series)
        .build()
        .unwrap();
    for source in [
        "SERIES 3",
        "SELECT a FROM t UNION SERIES 3",
        "SERIES 3 UNION SELECT a FROM t ORDER BY 1",
        "(SERIES 3)",
        "WITH s AS (SERIES 3) SELECT a FROM s",
        "SELECT a FROM (SERIES 3) AS s",
        "SELECT a FROM t JOIN (SERIES 3) AS s ON a = b",
        "SELECT (SERIES 3)",
        "SELECT a IN (SERIES 3)",
        "SELECT EXISTS (SERIES 3)",
        "SELECT a = ANY (SERIES 3)",
        "SELECT a > ALL (SERIES 3)",
        "SELECT f(SERIES 3)",
        "INSERT INTO t SERIES 3",
        "INSERT INTO t (a) SERIES 3",
        "CREATE TABLE t AS SERIES 3",
        "CREATE VIEW v AS SERIES 3",
        "MERGE INTO t USING (SERIES 3) AS s ON a = b WHEN MATCHED THEN DELETE",
    ] {
        let parsed = parse(source, &dialect);
        assert!(
            parsed.errors().is_empty(),
            "{source}: {:?}",
            parsed.errors()
        );
        let terms: Vec<String> = parsed
            .syntax()
            .descendants()
            .filter(|node| parsed.kind_name(node.kind()) == "Series")
            .map(|node| node.to_string())
            .collect();
        assert_eq!(terms, ["SERIES 3"], "{source}");
    }
}
