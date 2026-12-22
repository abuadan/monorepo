//! The engine's guarantees for syntax hooks (D73; design.md, dialect model): a hook that accepted
//! its first words consumes at least one token, events balance, errors carry exact spans, and
//! recovery synchronises on every hook's first words.

use super::{Event, Expectation, Input, NoProgress, ParseErrorKind, Syntax, grammar, parse};
use crate::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use crate::operator_form::{Symbol, Word};
use crate::spec::Terminal;
use crate::test_dialect::TestDialect;
use crate::test_sql as sql;
use chronicle_lexer::{SourceText, TextRange, TextSize};
use chronicle_syntax::{SyntaxElement, SyntaxKind, SyntaxNode};

fn text_range(start: u32, end: u32) -> TextRange {
    TextRange::new(TextSize::from(start), TextSize::from(end))
}

fn word(text: &'static str) -> Terminal {
    Terminal::Word(Word::other(text))
}

/// Accepts `STALL` and then consumes nothing: a broken hook.
#[derive(Debug)]
struct Stalls;

impl SyntaxHook for Stalls {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("STALL"))
    }

    fn parse(&self, _p: &mut ParserApi<'_>) -> Result<(), Reported> {
        Ok(())
    }
}

/// `NEST ( literal )`, with the parenthesised part in a node of its own nested inside.
#[derive(Debug)]
struct Nested;

impl SyntaxHook for Nested {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("NEST"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("NEST"))?;
            p.wrap(p.node_self(), |p| {
                p.expect(&Terminal::Symbol(Symbol::LParen))?;
                p.expect(&Terminal::Literal)?;
                p.expect(&Terminal::Symbol(Symbol::RParen))
            })
        })
    }
}

/// Records two expectations and fails with the first: the error reported is the one returned.
#[derive(Debug)]
struct ReportsTwice;

impl SyntaxHook for ReportsTwice {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("TWICE"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("TWICE"))?;
            let first = p.expected(Expectation::Literal);
            p.bump_name()?;
            let _ = p.expected(Expectation::Expression);
            Err(first)
        })
    }
}

/// `TRY [ ( literal ) ] [word]`: tries an inner part, and on failure goes on without it. Whatever
/// follows belongs to the outer node, so the inner node must have been closed by the failure.
#[derive(Debug)]
struct Tolerant;

impl SyntaxHook for Tolerant {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("TRY"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("TRY"))?;
            let inner = p.wrap(p.node_self(), |p| {
                p.expect(&Terminal::Symbol(Symbol::LParen))?;
                p.expect(&Terminal::Literal)?;
                p.expect(&Terminal::Symbol(Symbol::RParen))
            });
            // The hook chooses to go on without the inner part; it reports nothing.
            drop(inner);
            p.eat_bare_word()?;
            Ok(())
        })
    }
}

fn hooks() -> Syntax {
    TestDialect::builder("hooks", sql::syntax().lexical().clone())
        .reserve([
            Word::other("STALL"),
            Word::other("NEST"),
            Word::other("TWICE"),
            Word::other("TRY"),
        ])
        .statement(Stalls)
        .statement(Nested)
        .statement(ReportsTwice)
        .statement(Tolerant)
        .build()
        .unwrap()
}

/// The tree as `Kind@range "text"` lines, naming private kinds through the dialect.
fn snapshot(source: &str, dialect: &Syntax) -> Vec<String> {
    fn visit(element: SyntaxElement, dialect: &Syntax, depth: usize, out: &mut Vec<String>) {
        let name = |kind: SyntaxKind| match dialect.private_kind_name(kind.raw()) {
            Some(name) => name.to_owned(),
            None => format!("{kind:?}"),
        };
        let indent = "  ".repeat(depth);
        match element {
            SyntaxElement::Node(node) => {
                out.push(format!(
                    "{indent}{}@{:?}",
                    name(node.kind()),
                    node.text_range()
                ));
                for child in node.children_with_tokens() {
                    visit(child, dialect, depth + 1, out);
                }
            }
            SyntaxElement::Token(token) => out.push(format!(
                "{indent}{}@{:?} {:?}",
                name(token.kind()),
                token.text_range(),
                token.text()
            )),
        }
    }
    let parsed = parse(source, dialect);
    assert_eq!(parsed.syntax().to_string(), source, "stays lossless");
    let mut out = Vec::new();
    visit(SyntaxElement::Node(parsed.syntax()), dialect, 0, &mut out);
    out
}

fn nodes_of(root: &SyntaxNode, kind: SyntaxKind) -> Vec<String> {
    root.descendants()
        .filter(|node| node.kind() == kind)
        .map(|node| node.text().to_string())
        .collect()
}

/// `LOAD @stage`: a hook that eats a token form.
#[derive(Debug)]
struct Loads;

impl SyntaxHook for Loads {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("LOAD"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("LOAD"))?;
            p.expect(&Terminal::Token(crate::name!("stage")))
        })
    }
}

#[test]
fn a_token_form_a_hook_eats_gets_the_same_name_node_as_in_a_rule() {
    let lexing = chronicle_lexer::LexicalConfig {
        word_prefixes: vec![Symbol::At],
        ..sql::syntax().lexical().clone()
    };
    let dialect = TestDialect::builder("loads", lexing)
        .reserve([Word::other("LOAD")])
        .token_form(crate::name!("stage"), Symbol::At)
        .statement(Loads)
        .build()
        .unwrap();
    assert_eq!(
        snapshot("LOAD @stage", &dialect),
        [
            "Root@0..11",
            "  Loads@0..11",
            "    Keyword@0..4 \"LOAD\"",
            "    Whitespace@4..5 \" \"",
            "    StageName@5..11",
            "      PrefixedWord@5..11 \"@stage\"",
        ]
    );
}

#[test]
fn a_hook_builds_its_own_nodes_with_the_kind_allocated_for_its_type() {
    assert_eq!(
        snapshot("NEST (1)", &hooks()),
        [
            "Root@0..8",
            "  Nested@0..8",
            "    Keyword@0..4 \"NEST\"",
            "    Whitespace@4..5 \" \"",
            "    Nested@5..8",
            "      LParen@5..6 \"(\"",
            "      Number@6..7 \"1\"",
            "      RParen@7..8 \")\"",
        ]
    );
    let dialect = hooks();
    let kind = dialect.hook_kind::<Nested>().unwrap();
    assert!(!kind.is_core());
    let parsed = parse("NEST (1)", &dialect);
    assert_eq!(nodes_of(&parsed.syntax(), kind), ["NEST (1)", "(1)"]);
}

#[test]
fn a_failed_wrap_closes_its_node_so_what_follows_belongs_to_the_outer_one() {
    assert_eq!(
        snapshot("TRY (x", &hooks()),
        [
            "Root@0..6",
            "  Tolerant@0..6",
            "    Keyword@0..3 \"TRY\"",
            "    Whitespace@3..4 \" \"",
            "    Tolerant@4..5",
            "      LParen@4..5 \"(\"",
            "    Keyword@5..6 \"x\"",
        ]
    );
}

#[test]
fn a_hook_that_accepted_its_first_words_and_consumed_nothing_is_an_error_and_the_parse_moves_on() {
    let source = "STALL; SELECT 1";
    let parsed = parse(source, &hooks());
    assert_eq!(parsed.syntax().to_string(), source);
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(
        error.kind(),
        &ParseErrorKind::HookMadeNoProgress {
            hook: "Stalls".into(),
            cause: NoProgress::ConsumedNothing,
        }
    );
    assert_eq!(error.span(), text_range(0, 5));
    assert_eq!(nodes_of(&parsed.syntax(), SyntaxKind::Query), ["SELECT 1"]);
}

#[test]
fn events_balance_whatever_a_hook_does() {
    let dialect = hooks();
    for source in [
        "NEST (1)",
        "NEST (",
        "NEST ( FROM",
        "NEST (1",
        "NEST (1) NEST (2)",
        "STALL",
        "STALL STALL; NEST",
        "TWICE x y",
        "NEST ( ; TWICE ; STALL ; SELECT 1",
    ] {
        let source_text = SourceText::try_from(source).unwrap();
        let input = Input::new(source_text, &dialect);
        let (events, _) = grammar::parse_events(&input);
        assert_eq!(
            events.first(),
            Some(&Event::Start(SyntaxKind::Root)),
            "{source}"
        );
        let mut depth = 0_usize;
        for event in &events {
            match event {
                Event::Start(_) => depth += 1,
                Event::Finish => {
                    depth = depth
                        .checked_sub(1)
                        .unwrap_or_else(|| panic!("{source}: a Finish with no open node"));
                }
                Event::Token { .. } => assert!(depth > 0, "{source}: a token outside Root"),
            }
        }
        assert_eq!(depth, 0, "{source}: nodes left open");
        assert_eq!(parse(source, &dialect).syntax().to_string(), source);
    }
}

#[test]
fn a_hook_error_for_a_missing_token_is_zero_width_after_the_last_significant_token() {
    for source in ["NEST (", "NEST (  \n  "] {
        let parsed = parse(source, &hooks());
        assert_eq!(parsed.errors().len(), 1, "{source}: {:?}", parsed.errors());
        let error = &parsed.errors()[0];
        assert_eq!(
            error.kind(),
            &ParseErrorKind::UnexpectedEof {
                expected: Expectation::Literal
            },
            "{source}"
        );
        assert_eq!(error.span(), text_range(6, 6), "{source}");
    }
}

#[test]
fn a_hook_error_for_an_unexpected_token_covers_that_token() {
    let parsed = parse("NEST ( FROM", &hooks());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert!(
        matches!(error.kind(), ParseErrorKind::UnexpectedToken { .. }),
        "{error:?}"
    );
    assert_eq!(error.expected(), Some(&Expectation::Literal));
    assert_eq!(error.span(), text_range(7, 11));
}

#[test]
fn the_error_a_hook_fails_with_is_the_one_reported() {
    let parsed = parse("TWICE x y", &hooks());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(error.expected(), Some(&Expectation::Literal));
    assert_eq!(error.span(), text_range(6, 7));
}

#[test]
fn recovery_synchronises_on_a_hooks_first_words() {
    let source = "SELECT 1; ) NEST (1)";
    let parsed = parse(source, &hooks());
    assert_eq!(parsed.syntax().to_string(), source);
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        parsed.errors()[0].expected(),
        Some(&Expectation::Statement(
            ["SELECT", "WITH", "CREATE"].map(Word::other).into()
        ))
    );
    assert_eq!(parsed.errors()[0].span(), text_range(10, 11));
    let nested = hooks().hook_kind::<Nested>().unwrap();
    assert_eq!(nodes_of(&parsed.syntax(), nested), ["NEST (1)", "(1)"]);
}

#[test]
fn a_dialect_without_the_hook_does_not_know_its_words() {
    assert!(parse("NEST (1)", &sql::syntax()).into_result().is_err());
}

#[test]
fn a_literal_a_hook_expects_takes_its_uescape_clause_and_has_its_escapes_checked() {
    let dialect = hooks();
    assert!(
        parse("NEST (U&'!0041' UESCAPE '!')", &dialect)
            .errors()
            .is_empty()
    );
    let errors = parse(r"NEST (U&'\00zz')", &dialect)
        .into_result()
        .unwrap_err();
    assert_eq!(
        errors.first().code().to_string(),
        "chronicle::parse::invalid_unicode_escape"
    );
}

// M20-16: a hook written carelessly still cannot hang the parser, give a node a silent kind,
// overflow the stack or leave a word's kind to a guess.

/// Runs `parse` on a thread with the default stack and fails if it takes longer than the bound,
/// so a hook that loops forever fails the test instead of hanging it.
fn within_time_bound(source: String, dialect: Syntax) -> crate::Parse {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(parse(&source, &dialect));
    });
    receiver
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("the parse ends within the time bound")
}

/// `SKIP ( ... )`: skips every token up to the closer, the loop a careless hook writes.
#[derive(Debug)]
struct SkipsToCloser;

impl SyntaxHook for SkipsToCloser {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("SKIP"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("SKIP"))?;
            p.expect(&Terminal::Symbol(Symbol::LParen))?;
            while !p.at(&Terminal::Symbol(Symbol::RParen))? {
                p.bump()?;
            }
            p.expect(&Terminal::Symbol(Symbol::RParen))
        })
    }
}

/// `SPIN ...`: looks for a `)` forever without consuming anything.
#[derive(Debug)]
struct Spins;

impl SyntaxHook for Spins {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("SPIN"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("SPIN"))?;
            while !p.at(&Terminal::Symbol(Symbol::RParen))? {}
            Ok(())
        })
    }
}

/// A hook type no dialect registers.
#[derive(Debug)]
struct Unregistered;

impl SyntaxHook for Unregistered {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("NEVER"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        Err(p.expected(Expectation::Literal))
    }
}

/// `BORROW literal`: wraps its literal in the node of a hook type the dialect does not register.
#[derive(Debug)]
struct Borrows;

impl SyntaxHook for Borrows {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("BORROW"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("BORROW"))?;
            let other = p.node::<Unregistered>()?;
            p.wrap(other, |p| p.expect(&Terminal::Literal))
        })
    }
}

/// `DEEP { DEEP } literal`: recurses into itself once per `DEEP`, each level in its own node.
#[derive(Debug)]
struct Deep;

impl SyntaxHook for Deep {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("DEEP"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("DEEP"))?;
            if p.at(&word("DEEP"))? {
                self.parse(p)
            } else {
                p.expect(&Terminal::Literal)
            }
        })
    }
}

/// `BUMP x`: consumes the word after it with plain `bump`, which does not say what the word is.
#[derive(Debug)]
struct BumpsAWord;

impl SyntaxHook for BumpsAWord {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("BUMP"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("BUMP"))?;
            p.bump()
        })
    }
}

/// `CHOOSE word word`: consumes a keyword then a name, each as the hook chooses.
#[derive(Debug)]
struct Chooses;

impl SyntaxHook for Chooses {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("CHOOSE"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("CHOOSE"))?;
            p.bump_keyword()?;
            p.bump_name()
        })
    }
}

fn careless() -> Syntax {
    TestDialect::builder("careless", sql::syntax().lexical().clone())
        .reserve(["SKIP", "SPIN", "BORROW", "DEEP", "BUMP", "CHOOSE"].map(Word::other))
        .statement(SkipsToCloser)
        .statement(Spins)
        .statement(Borrows)
        .statement(Deep)
        .statement(BumpsAWord)
        .statement(Chooses)
        .build()
        .unwrap()
}

#[test]
fn a_hook_skipping_to_a_closer_that_never_comes_ends_at_the_end_of_input() {
    let parsed = within_time_bound("SKIP ( 1 , 2  ".to_owned(), careless());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedEof {
            expected: Expectation::AnyToken
        }
    );
    assert_eq!(error.span(), text_range(12, 12));
}

#[test]
fn a_hook_that_peeks_without_consuming_ends_with_no_progress() {
    let parsed = within_time_bound("SPIN 1".to_owned(), careless());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(
        error.kind(),
        &ParseErrorKind::HookMadeNoProgress {
            hook: "Spins".into(),
            cause: NoProgress::LoopedInPlace,
        }
    );
    assert_eq!(error.span(), text_range(5, 6));
}

#[test]
fn a_hook_that_peeks_at_the_end_of_input_without_consuming_ends_with_no_progress() {
    let parsed = within_time_bound("SPIN  ".to_owned(), careless());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(
        error.kind(),
        &ParseErrorKind::HookMadeNoProgress {
            hook: "Spins".into(),
            cause: NoProgress::LoopedInPlace,
        }
    );
    assert_eq!(error.span(), text_range(4, 4));
}

#[test]
fn the_node_of_a_hook_type_the_dialect_does_not_register_is_an_error() {
    let parsed = parse("BORROW 1", &careless());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(
        error.kind(),
        &ParseErrorKind::HookNodeNotRegistered {
            hook: "Borrows".into(),
            node: "Unregistered".into(),
        }
    );
    assert_eq!(error.span(), text_range(7, 8));
    assert!(
        parsed
            .syntax()
            .descendants()
            .all(|node| node.kind() != SyntaxKind::Error || node.text() == "1"),
        "no node takes a silent `Error` kind for the unregistered type"
    );
}

#[test]
fn a_self_recursive_hook_on_deeply_nested_input_gives_the_nesting_error() {
    let source = format!("{}1", "DEEP ".repeat(100_000));
    let parsed = within_time_bound(source, careless());
    let error = &parsed.errors()[0];
    assert_eq!(
        error.kind(),
        &ParseErrorKind::NestingTooDeep {
            limit: crate::parser::MAX_DEPTH
        }
    );
    // The hook opened MAX_DEPTH nodes past the ones not counted; the next `DEEP` is the one too deep.
    let opened = crate::parser::MAX_DEPTH + crate::hook::UNCOUNTED_NODES;
    let start = 5 * u32::try_from(opened).unwrap();
    assert_eq!(error.span(), text_range(start, start + 4));
}

#[test]
fn bump_on_a_word_is_an_error_that_names_the_hook() {
    let parsed = parse("BUMP x", &careless());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(
        error.kind(),
        &ParseErrorKind::WordWithoutKind {
            construct: "BumpsAWord".into()
        }
    );
    assert_eq!(error.span(), text_range(5, 6));
}

#[test]
fn a_hook_chooses_whether_a_word_is_a_keyword_or_a_name() {
    // `SELECT` is reserved and `x` is not: the hook's choice wins over both.
    assert_eq!(
        snapshot("CHOOSE x SELECT", &careless()),
        [
            "Root@0..15",
            "  Chooses@0..15",
            "    Keyword@0..6 \"CHOOSE\"",
            "    Whitespace@6..7 \" \"",
            "    Keyword@7..8 \"x\"",
            "    Whitespace@8..9 \" \"",
            "    Identifier@9..15 \"SELECT\"",
        ]
    );
}

#[test]
fn bump_name_at_a_non_word_expects_a_word_or_a_quoted_name() {
    let parsed = parse("CHOOSE x (", &careless());
    let error = &parsed.errors()[0];
    assert!(
        matches!(
            error.kind(),
            ParseErrorKind::UnexpectedToken {
                expected: Expectation::AnyName,
                ..
            }
        ),
        "{error:?}"
    );
    assert_eq!(error.span(), text_range(9, 10));
    assert!(
        error
            .to_string()
            .starts_with("expected a word or a quoted name, found"),
        "{error}"
    );
}
