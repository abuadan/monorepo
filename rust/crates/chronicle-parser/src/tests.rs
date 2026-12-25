//! What the parser holds below its public surface: its input, its events, and which grammar module
//! owns each node kind.

use super::{Event, Input, LiteralMeaning, SourceText, Syntax, grammar, parse};
use crate::input::TreeKind;
use crate::names::NodeName;
use crate::operator_form::{Symbol, Word};
use crate::spec::{self, Anchor, ClauseSpec, NodeRef, Role, SourceSpec};
use crate::test_dialect::TestDialect;
use crate::test_sql as sql;
use crate::{DialectLabel, Keyword, name, node_name};
use chronicle_language::Words;
use chronicle_lexer::{LexicalConfig, TextRange, TextSize, TokenKind};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

fn src(source: &str) -> SourceText<'_> {
    SourceText::try_from(source).unwrap()
}

/// The test grammar's lexing with `@` as a word prefix, so `@stage` is one `PrefixedWord` token.
fn lexing_with_at() -> LexicalConfig {
    LexicalConfig {
        word_prefixes: vec![Symbol::At],
        ..sql::syntax().lexical().clone()
    }
}

fn text_range(start: usize, end: usize) -> TextRange {
    TextRange::new(
        TextSize::from(u32::try_from(start).unwrap()),
        TextSize::from(u32::try_from(end).unwrap()),
    )
}

/// A test dialect with a `QUALIFY` clause after `HAVING` and `@stage` table sources: one clause
/// slot, one token form and one table source, built through the public builder.
fn qualify_and_stage() -> Syntax {
    TestDialect::builder("qualify-and-stage", lexing_with_at())
        .extends(sql::syntax())
        .reserve([Word::other("QUALIFY")])
        .token_form(name!("stage"), Symbol::At)
        .table_source(SourceSpec::new(
            name!("stage_reference"),
            NodeRef::Private(node_name!("StageReference")),
            spec::token(name!("stage")),
        ))
        .select_clause::<sql::Select>(ClauseSpec::new(
            name!("qualify"),
            Anchor::After(sql::Having.into()),
            NodeRef::Role(Role::WindowFilter),
            spec::seq([spec::word(Word::other("QUALIFY")), spec::expr()]),
        ))
        .build()
        .unwrap()
}

fn syntax_snapshot(root: &SyntaxNode) -> Vec<String> {
    syntax_snapshot_in(root, &sql::syntax())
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

fn private(name: &str) -> NodeRef {
    NodeRef::Private(NodeName::new(name).unwrap())
}

fn stage_dialect(node: NodeRef) -> Syntax {
    TestDialect::builder("stages", lexing_with_at())
        .token_form(name!("stage"), Symbol::At)
        .table_source(SourceSpec::new(
            name!("stage"),
            node,
            spec::token(name!("stage")),
        ))
        .build()
        .unwrap()
}

fn first_error(source: &str, dialect: &Syntax) -> super::ParseError {
    parse(source, dialect)
        .into_result()
        .unwrap_err()
        .first()
        .clone()
}

#[test]
fn parses_a_select_and_preserves_source() {
    let source = "SELECT x";
    let root = parse(source, &sql::syntax())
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
    let root = parse(source, &sql::syntax())
        .into_result()
        .expect("valid subset")
        .syntax();
    assert_eq!(root.text().to_string(), source);
    let input = Input::new(src(source), &sql::syntax());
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
                Some(format!("Token({kind:?}, {:?})", token.text()))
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
fn dialect_keyword_interpretation_is_above_the_raw_lexer() {
    let plain = Input::new(src("QUALIFY"), &sql::syntax());
    let plain_word = plain.nth(0).unwrap();
    assert_eq!(plain_word.kind(), TokenKind::Word);
    assert!(!plain.is_keyword(plain_word, "QUALIFY"));
    // The input reports facts about a word, never its tree kind: the grammar decides that (D91).
    assert_eq!(plain.tree_kind(plain_word), TreeKind::Word);

    let qualify = Input::new(src("QUALIFY"), &qualify_and_stage());
    let qualify_word = qualify.nth(0).unwrap();
    assert_eq!(qualify_word.kind(), TokenKind::Word);
    assert!(qualify.is_keyword(qualify_word, "QUALIFY"));
    assert_eq!(qualify.tree_kind(qualify_word), TreeKind::Word);
}

#[test]
fn oversized_source_yields_an_empty_root_and_one_error_instead_of_panicking() {
    // A real 4 GiB string is never allocated: the output builder is exercised directly.
    let output = super::Parse::source_too_large(
        chronicle_lexer::SourceTooLarge { len: 5_000_000_000 },
        &sql::syntax(),
    );
    assert_eq!(output.syntax().text().to_string(), "");
    assert_eq!(output.errors().len(), 1);
    assert!(output.errors()[0].to_string().contains("5000000000 bytes"));
    assert_eq!(output.errors()[0].span(), text_range(0, 0));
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
    .map(|source| ((*source).to_owned(), sql::syntax()))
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
        assert_eq!(diagnostic.primary.span, error.span(), "{source:?}");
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

    // Fixtures that between them make the parser build every node kind it can, including in recovery.
    // A node kind that appears here but is not in the table (or the reverse) fails.
    let fixtures = [
        "SELECT -a + (b * c) IS NULL, a BETWEEN 1 AND 2",
        "SELECT a AS b, c d FROM s.t u JOIN v ON x = y WHERE a HAVING b ORDER BY c",
        "WITH c AS (SELECT 1) SELECT f(a, 1), x::int FROM (SELECT 2) t UNION SELECT 3",
        "CREATE TABLE s.v AS (SELECT CASE WHEN a THEN 1 END); ;; SELECT (SELECT 5)",
        "SELECT U&'x' UESCAPE '!'",
        "SELECT x FROM )",
    ];
    let mut emitted = BTreeSet::new();
    let plain = sql::syntax();
    let literal_words = literal_words();
    let fixtures = fixtures.map(|source| (source, &plain));
    let literal = ("SELECT NULL, TRUE, FALSE, CURRENT_DATE", &literal_words);
    for (source, dialect) in fixtures.into_iter().chain([literal]) {
        let input = Input::new(src(source), dialect);
        let (events, _) = grammar::parse_events(&input);
        for event in events {
            // The kinds a dialect's hooks build belong to the dialect, not to a grammar module.
            if let Event::Start(kind) = event
                && !sql::NODE_KINDS.contains(&kind)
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
fn reserved_words_are_reported_as_keywords_but_not_given_a_tree_kind_by_the_input() {
    let input = Input::new(src("CREATE"), &sql::syntax());
    let token = input.nth(0).unwrap();
    assert!(input.is_keyword(token, "CREATE"));
    assert_eq!(input.tree_kind(token), TreeKind::Word);
}

#[test]
fn an_undeclared_at_is_an_unexpected_character_covering_only_itself() {
    let source = "SELECT @x";
    let input = Input::new(src(source), &sql::syntax());
    let at = input.nth(1).unwrap();
    assert_eq!(
        (at.kind(), at.text(), at.error()),
        (
            TokenKind::Unknown,
            "@",
            Some(chronicle_lexer::LexErrorKind::UnexpectedCharacter)
        )
    );
    let error = first_error(source, &sql::syntax());
    assert_eq!(error.to_string(), "unexpected character");
    assert_eq!(error.span(), text_range(7, 8));
}

#[test]
fn the_parser_input_passes_the_lexers_prefixed_word_through_unchanged() {
    let input = Input::new(src("@stage @ stage"), &stage_dialect(private("StageRef")));
    let kinds: Vec<_> = (0..3)
        .map(|n| {
            let token = input.nth(n).unwrap();
            (token.kind(), token.text(), input.tree_kind(token))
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

/// The test grammar with a literal word of each meaning.
fn literal_words() -> Syntax {
    literal_words_in(sql::words())
}

fn literal_words_in(words: Words) -> Syntax {
    Syntax::builder(DialectLabel::new("literal-words"), sql::lexical())
        .extends(&sql::syntax())
        .literal_words(LiteralMeaning::Null, [Keyword::Null])
        .literal_words(LiteralMeaning::True, [Keyword::True])
        .literal_words(LiteralMeaning::False, [Keyword::False])
        .literal_words(LiteralMeaning::Call, [Keyword::CurrentDate])
        .build(words, sql::name_rules(), sql::type_spellings())
        .unwrap()
}

/// The nodes that hold `sql`'s select items, by kind and text.
fn items(sql: &str, syntax: &Syntax) -> Vec<String> {
    let parsed = parse(sql, syntax);
    assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
    parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::SelectItem)
        .filter_map(|item| item.first_child())
        .map(|node| format!("{:?}({})", node.kind(), node.text()))
        .collect()
}

#[test]
fn a_literal_word_has_a_node_of_its_meaning_around_one_keyword() {
    let syntax = literal_words();
    assert_eq!(
        items("SELECT null, TRUE, False, current_date", &syntax),
        [
            "NullLiteral(null)",
            "TrueLiteral(TRUE)",
            "FalseLiteral(False)",
            "BareCallExpr(current_date)"
        ]
    );
    let tree = parse("SELECT null", &syntax).syntax();
    let node = tree
        .descendants()
        .find(|node| node.kind() == SyntaxKind::NullLiteral);
    let kinds: Vec<_> = node
        .unwrap()
        .children_with_tokens()
        .map(|child| child.kind())
        .collect();
    assert_eq!(kinds, [SyntaxKind::Keyword]);
}

/// The parser names no SQL word: without a table, each is a name.
#[test]
fn a_dialect_without_literal_words_reads_them_as_columns() {
    assert_eq!(
        items("SELECT NULL, TRUE, CURRENT_DATE", &sql::syntax()),
        [
            "ColumnRef(NULL)",
            "ColumnRef(TRUE)",
            "ColumnRef(CURRENT_DATE)"
        ]
    );
}

#[test]
fn a_literal_word_is_a_name_when_quoted_dotted_or_called_and_wherever_a_name_stands() {
    let syntax = literal_words();
    assert_eq!(
        items(
            "SELECT \"null\", null.a, null /* c */ . a, true(1), true (1), a AS true",
            &syntax
        ),
        [
            "ColumnRef(\"null\")",
            "ColumnRef(null.a)",
            "ColumnRef(null /* c */ . a)",
            "CallExpr(true(1))",
            "CallExpr(true (1))",
            "ColumnRef(a)"
        ]
    );
    assert_eq!(
        items("SELECT a IS NULL, NULL IS NULL, NOT NULL", &syntax),
        [
            "PostfixExpression(a IS NULL)",
            "PostfixExpression(NULL IS NULL)",
            "PrefixExpression(NOT NULL)"
        ]
    );
}

/// Whether a word is reserved says where it may be a name, not whether it is a value.
#[test]
fn a_reserved_literal_word_is_a_value_too() {
    let words = Words::builder().extends(&sql::words());
    let syntax = literal_words_in(words.reserve([Keyword::Null]).build().unwrap());
    assert_eq!(
        items("SELECT NULL, 1 + NULL", &syntax),
        ["NullLiteral(NULL)", "BinaryExpression(1 + NULL)"]
    );
    assert!(!parse("SELECT a AS NULL", &syntax).errors().is_empty());
}
