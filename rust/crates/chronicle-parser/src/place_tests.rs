//! Every place a dialect adds a hook at (D90), and the guarantees the engine keeps at each: one
//! probing hook misbehaves in every way at every place, and one well-behaved hook per place shows
//! what the building blocks (`p.expr()`, `p.query()`, ...) build there.

use super::{Event, Expectation, Input, NoProgress, ParseErrorKind, Syntax, grammar, parse};
use crate::hook::{After, Before, First, FirstWords, ParserApi, Reported, SyntaxHook};
use crate::operator_form::{Symbol, Word};
use crate::spec::{self, FormSpec, NamePosition, NodeRef, Separator, Terminal};
use crate::test_dialect::TestDialect;
use crate::test_sql as sql;
use crate::{SyntaxError, name, node_name};
use chronicle_language::Keyword;
use chronicle_lexer::{SourceText, TextRange, TextSize};
use chronicle_syntax::{SyntaxKind, SyntaxNode};

fn range(start: usize, end: usize) -> TextRange {
    let at = |offset| TextSize::from(u32::try_from(offset).unwrap());
    TextRange::new(at(start), at(end))
}

fn word(text: &'static str) -> Terminal {
    Terminal::Word(Word::other(text))
}

fn symbol(symbol: Symbol) -> Terminal {
    Terminal::Symbol(symbol)
}

/// Where a hook is registered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    Statement,
    Clause,
    Expression,
    Prefix,
    Infix,
    Postfix,
    TableFactor,
    Join,
    QueryTerm,
    Query,
}

impl At {
    const ALL: [Self; 10] = [
        Self::Statement,
        Self::Clause,
        Self::Expression,
        Self::Prefix,
        Self::Infix,
        Self::Postfix,
        Self::TableFactor,
        Self::Join,
        Self::QueryTerm,
        Self::Query,
    ];

    fn register(self, dialect: TestDialect, hook: impl SyntaxHook) -> TestDialect {
        match self {
            Self::Statement => dialect.statement(hook),
            Self::Clause => dialect.clause::<sql::Select>(hook, After(sql::Having)),
            Self::Expression => dialect.expression(hook),
            Self::Prefix => dialect.prefix(sql::Level::Unary, hook),
            Self::Infix => dialect.infix(sql::Level::Additive, hook),
            Self::Postfix => dialect.postfix(sql::Level::Is, hook),
            Self::TableFactor => dialect.table_factor(hook),
            Self::Join => dialect.join(hook),
            Self::QueryTerm => dialect.query_term(hook),
            Self::Query => dialect.query(hook),
        }
    }

    /// SQL that is valid up to where a construct of this place begins.
    fn before(self) -> &'static str {
        match self {
            Self::Statement | Self::Query => "",
            Self::Clause | Self::Join => "SELECT a FROM t ",
            Self::Expression | Self::Prefix => "SELECT ",
            Self::Infix | Self::Postfix => "SELECT a ",
            Self::TableFactor => "SELECT a FROM ",
            Self::QueryTerm => "SELECT a UNION ",
        }
    }

    /// SQL with one mistake, after which parsing resumes where a construct of this place begins.
    fn after_a_mistake(self) -> &'static str {
        match self {
            Self::Statement | Self::QueryTerm => "SELECT 1; ) ",
            // Every query runs the hook, so there is no `SELECT` to put before it.
            Self::Query => ") ",
            Self::Clause | Self::Join => "SELECT a FROM 1 ",
            Self::Expression | Self::Prefix => "SELECT ), ",
            Self::Infix | Self::Postfix => "SELECT ), a ",
            Self::TableFactor => "SELECT a FROM 1, ",
        }
    }
}

/// What the probe does once it is chosen by its first word, `PROBE`.
#[derive(Debug, Clone, Copy)]
enum Does {
    /// `PROBE literal`, in its own node.
    Well,
    /// `PROBE ( literal )`, the parentheses in a node of their own.
    Nested,
    /// Returns having consumed nothing.
    Stalls,
    /// Peeks for a `)` without end.
    Spins,
    /// Skips tokens up to a `)`.
    SkipsToCloser,
    /// `PROBE { PROBE } literal`, recursing through `wrap`.
    Recurses,
    /// Wraps its literal in the node of a hook type nobody registers.
    BorrowsAnUnregisteredType,
    /// Wraps its literal in a node of a number the dialect did not allocate.
    InventsAKind,
    /// Consumes the word after `PROBE` without saying what it is.
    BumpsAWord,
    /// `PROBE word name`: a keyword, then a name.
    Chooses,
    /// Tries every building block at a token none accepts, ignores the errors, and goes on.
    IgnoresErrors,
    /// `PROBE literal`, in no node.
    OpensNoNode,
    /// `PROBE literal`, only the literal in its node.
    WrapsOnlyTheEnd,
    /// `PROBE literal`, only `PROBE` in its node.
    WrapsOnlyTheStart,
    /// `PROBE literal`, each in a node of its own.
    WrapsInTwo,
    /// `PROBE literal`, in a second node after a first that failed.
    Retries,
}

#[derive(Debug)]
struct Probe(Does);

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

impl SyntaxHook for Probe {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("PROBE"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        match self.0 {
            Does::Stalls => return Ok(()),
            Does::OpensNoNode => {
                p.expect(&word("PROBE"))?;
                return p.expect(&Terminal::Literal);
            }
            Does::WrapsOnlyTheEnd => {
                p.expect(&word("PROBE"))?;
                return p.wrap(p.node_self(), |p| p.expect(&Terminal::Literal));
            }
            Does::WrapsOnlyTheStart => {
                p.wrap(p.node_self(), |p| p.expect(&word("PROBE")))?;
                return p.expect(&Terminal::Literal);
            }
            Does::WrapsInTwo => {
                p.wrap(p.node_self(), |p| p.expect(&word("PROBE")))?;
                return p.wrap(p.node_self(), |p| p.expect(&Terminal::Literal));
            }
            Does::Retries => {
                drop(p.wrap(p.node_self(), |p| p.expect(&word("OTHER"))));
            }
            _ => {}
        }
        p.wrap(p.node_self(), |p| {
            p.expect(&word("PROBE"))?;
            match self.0 {
                Does::Well | Does::Retries => p.expect(&Terminal::Literal),
                Does::Nested => p.wrap(p.node_self(), |p| {
                    p.expect(&symbol(Symbol::LParen))?;
                    p.expect(&Terminal::Literal)?;
                    p.expect(&symbol(Symbol::RParen))
                }),
                Does::Stalls
                | Does::OpensNoNode
                | Does::WrapsOnlyTheEnd
                | Does::WrapsOnlyTheStart
                | Does::WrapsInTwo => Ok(()),
                Does::Spins => {
                    while !p.at(&symbol(Symbol::RParen))? {}
                    Ok(())
                }
                Does::SkipsToCloser => {
                    while !p.at(&symbol(Symbol::RParen))? {
                        p.bump()?;
                    }
                    p.bump()
                }
                Does::Recurses if p.at(&word("PROBE"))? => self.parse(p),
                Does::Recurses => p.expect(&Terminal::Literal),
                Does::BorrowsAnUnregisteredType => {
                    let kind = p.node::<Unregistered>()?;
                    p.wrap(kind, |p| p.expect(&Terminal::Literal))
                }
                Does::InventsAKind => {
                    let kind = SyntaxKind::from_raw(u16::MAX);
                    p.wrap(kind, |p| p.expect(&Terminal::Literal))
                }
                Does::BumpsAWord => p.bump(),
                Does::Chooses => {
                    p.bump_keyword()?;
                    p.bump_name()
                }
                Does::IgnoresErrors => {
                    drop(p.expr());
                    drop(p.operand());
                    drop(p.query());
                    drop(p.data_type());
                    drop(p.table_reference());
                    drop(p.name_path(NamePosition::Table));
                    p.expect(&symbol(Symbol::Comma))
                }
            }
        })
    }
}

fn dialect() -> TestDialect {
    TestDialect::builder("places", sql::syntax().lexical().clone())
}

/// The test grammar with `PROBE` a word, and room for a hook at `at`: a dialect has one query hook,
/// so a probe of that place goes where there is none yet.
fn with_room_at(at: At) -> TestDialect {
    let base = match at {
        At::Query => {
            TestDialect::builder("places", sql::lexical()).extends(sql::without_query_hook())
        }
        _ => dialect(),
    };
    base.reserve([Word::other("PROBE")])
}

/// The test grammar plus the probe at `at`.
fn probe(at: At, does: Does) -> Syntax {
    at.register(with_room_at(at), Probe(does)).build().unwrap()
}

/// Parses on a thread with the default stack and fails if it takes longer than the bound; checks
/// that the tree is lossless and the events balance.
fn checked_parse(source: &str, dialect: &Syntax) -> crate::Parse {
    let (sender, receiver) = std::sync::mpsc::channel();
    let (text, syntax) = (source.to_owned(), dialect.clone());
    std::thread::spawn(move || {
        let _ = sender.send((balanced(&text, &syntax), parse(&text, &syntax)));
    });
    let (balanced, parsed) = receiver
        .recv_timeout(std::time::Duration::from_secs(20))
        .unwrap_or_else(|error| panic!("the parse ends within the time bound: {error}"));
    let shown: String = source.chars().take(80).collect();
    assert!(balanced, "{shown}: events do not balance");
    assert_eq!(parsed.syntax().to_string(), source, "stays lossless");
    parsed
}

/// Whether every start has its finish, and every token lies in the root.
fn balanced(source: &str, dialect: &Syntax) -> bool {
    let input = Input::new(SourceText::try_from(source).unwrap(), dialect);
    let (events, _) = grammar::parse_events(&input);
    let mut depth = 0_usize;
    for event in &events {
        match event {
            Event::Start(_) => depth += 1,
            Event::Finish if depth == 0 => return false,
            Event::Finish => depth -= 1,
            Event::Token { .. } if depth == 0 => return false,
            Event::Token { .. } => {}
        }
    }
    depth == 0
}

fn texts(root: &SyntaxNode, kind: SyntaxKind) -> Vec<String> {
    root.descendants()
        .filter(|node| node.kind() == kind)
        .map(|node| node.text().to_string())
        .collect()
}

/// `node` as `Kind(child child ...)`, trivia left out, private kinds by name.
fn outline(node: &SyntaxNode, dialect: &Syntax) -> String {
    use chronicle_syntax::SyntaxElement;
    let name = |kind: SyntaxKind| match dialect.private_kind_name(kind.raw()) {
        Some(name) => name.to_owned(),
        None => format!("{kind:?}"),
    };
    let children: Vec<String> = node
        .children_with_tokens()
        .filter(|child| child.kind() != SyntaxKind::Whitespace)
        .map(|child| match child {
            SyntaxElement::Node(node) => outline(&node, dialect),
            SyntaxElement::Token(token) if token.kind() == SyntaxKind::Keyword => {
                token.text().to_ascii_uppercase()
            }
            SyntaxElement::Token(token) => token.text().to_owned(),
        })
        .collect();
    format!("{}({})", name(node.kind()), children.join(" "))
}

/// The outline of the first node of hook type `H`'s kind, in a parse with no errors.
fn outline_of<H: SyntaxHook>(source: &str, dialect: &Syntax) -> String {
    let kind = dialect.hook_kind::<H>().unwrap();
    outline_of_kind(source, dialect, kind)
}

fn outline_of_kind(source: &str, dialect: &Syntax, kind: SyntaxKind) -> String {
    let parsed = checked_parse(source, dialect);
    assert!(
        parsed.errors().is_empty(),
        "{source}: {:?}",
        parsed.errors()
    );
    let node = parsed
        .syntax()
        .descendants()
        .find(|node| node.kind() == kind)
        .unwrap_or_else(|| panic!("{source}: no such node"));
    outline(&node, dialect)
}

// The guarantees, at every place.

#[test]
fn a_hook_at_every_place_builds_a_node_of_the_kind_allocated_for_its_type() {
    for at in At::ALL {
        let dialect = probe(at, Does::Well);
        let kind = dialect.hook_kind::<Probe>().unwrap();
        assert!(!kind.is_core(), "{at:?}");
        let source = format!("{}PROBE 1", at.before());
        let parsed = checked_parse(&source, &dialect);
        assert!(parsed.errors().is_empty(), "{at:?}: {:?}", parsed.errors());
        // An infix or a postfix form's node holds the operand on its left.
        let expected = match at {
            At::Infix | At::Postfix => "a PROBE 1",
            _ => "PROBE 1",
        };
        assert_eq!(texts(&parsed.syntax(), kind), [expected], "{at:?}");
    }
}

#[test]
fn a_hook_that_consumes_nothing_is_reported_at_every_place_and_the_parse_ends() {
    for at in At::ALL {
        let source = format!("{}PROBE 1; SELECT 2", at.before());
        let parsed = checked_parse(&source, &probe(at, Does::Stalls));
        let error = &parsed.errors()[0];
        assert_eq!(
            error.kind(),
            &ParseErrorKind::HookMadeNoProgress {
                hook: "Probe".into(),
                cause: NoProgress::ConsumedNothing,
            },
            "{at:?}"
        );
        let start = at.before().len();
        assert_eq!(error.span(), range(start, start + 5), "{at:?}");
        match at {
            // The same hook runs for the next query, which is reached and reported too.
            At::Query => assert_eq!(parsed.errors()[1].span(), range(9, 15)),
            _ => assert!(
                texts(&parsed.syntax(), SyntaxKind::Select).contains(&"SELECT 2".to_owned()),
                "{at:?}: the next statement still parses"
            ),
        }
    }
}

/// SQL outside a hook's node would be in no part that lowering reads or reports.
#[test]
fn a_hook_that_leaves_sql_outside_its_node_is_reported_at_every_place() {
    for at in At::ALL {
        for does in [
            Does::OpensNoNode,
            Does::WrapsOnlyTheEnd,
            Does::WrapsOnlyTheStart,
            Does::WrapsInTwo,
        ] {
            let source = format!("{}PROBE 1", at.before());
            let parsed = checked_parse(&source, &probe(at, does));
            let kinds: Vec<_> = parsed
                .errors()
                .iter()
                .map(crate::ParseError::kind)
                .collect();
            assert_eq!(
                kinds,
                [&ParseErrorKind::HookMadeNoNode {
                    hook: "Probe".into()
                }],
                "{at:?} {does:?}"
            );
            let start = at.before().len();
            assert_eq!(
                parsed.errors()[0].span(),
                range(start, start + 5),
                "{at:?} {does:?}"
            );
        }
    }
}

/// A `wrap` that failed left its node in the tree, so it is the hook's one node.
#[test]
fn a_hook_that_opens_a_second_node_after_a_failed_one_is_told_to_use_the_first() {
    for at in At::ALL {
        let source = format!("{}PROBE 1", at.before());
        let parsed = checked_parse(&source, &probe(at, Does::Retries));
        let error = &parsed.errors()[0];
        assert_eq!(
            error.kind(),
            &ParseErrorKind::HookMadeNoNode {
                hook: "Probe".into()
            },
            "{at:?}"
        );
        let diagnostic = error.to_diagnostic(&source);
        assert!(
            diagnostic
                .notes
                .iter()
                .any(|note| note.contains("the first node it opens")),
            "{at:?}: {diagnostic:?}"
        );
    }
}

/// A node that a building block opens is the grammar's, so it does not count as the hook's own.
#[test]
fn a_building_blocks_node_does_not_stand_for_the_hooks_own() {
    let dialect = dialect()
        .reserve([Word::other("ECHO")])
        .statement(Echo(Block::Query))
        .build()
        .unwrap();
    let parsed = checked_parse("ECHO SELECT 1", &dialect);
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        parsed.errors()[0].kind(),
        &ParseErrorKind::HookMadeNoNode {
            hook: "Echo".into()
        }
    );
}

#[test]
fn a_hook_that_loops_in_place_ends_at_every_place() {
    for at in At::ALL {
        let source = format!("{}PROBE 1", at.before());
        let parsed = checked_parse(&source, &probe(at, Does::Spins));
        let error = &parsed.errors()[0];
        assert_eq!(
            error.kind(),
            &ParseErrorKind::HookMadeNoProgress {
                hook: "Probe".into(),
                cause: NoProgress::LoopedInPlace,
            },
            "{at:?}"
        );
        let next = at.before().len() + 6;
        assert_eq!(error.span(), range(next, next + 1), "{at:?}");
    }
}

#[test]
fn a_hook_that_skips_to_a_closer_that_never_comes_ends_at_every_place() {
    for at in At::ALL {
        let source = format!("{}PROBE 1 , 2  ", at.before());
        let parsed = checked_parse(&source, &probe(at, Does::SkipsToCloser));
        let error = &parsed.errors()[0];
        assert_eq!(
            error.kind(),
            &ParseErrorKind::UnexpectedEof {
                expected: Expectation::AnyToken
            },
            "{at:?}"
        );
        let end = source.trim_end().len();
        assert_eq!(error.span(), range(end, end), "{at:?}");
    }
}

#[test]
fn a_hook_that_recurses_through_wrap_hits_the_nesting_limit_at_every_place() {
    for at in At::ALL {
        let source = format!("{}{}1", at.before(), "PROBE ".repeat(50_000));
        let parsed = checked_parse(&source, &probe(at, Does::Recurses));
        assert_eq!(
            parsed.errors()[0].kind(),
            &ParseErrorKind::NestingTooDeep {
                limit: crate::parser::MAX_DEPTH
            },
            "{at:?}"
        );
    }
}

#[test]
fn a_hook_cannot_build_a_node_of_a_kind_the_dialect_did_not_allocate_at_any_place() {
    let invented = format!("{:?}", SyntaxKind::from_raw(u16::MAX));
    for at in At::ALL {
        for (does, node) in [
            (Does::BorrowsAnUnregisteredType, "Unregistered"),
            (Does::InventsAKind, invented.as_str()),
        ] {
            let source = format!("{}PROBE 1", at.before());
            let dialect = probe(at, does);
            let parsed = checked_parse(&source, &dialect);
            let error = &parsed.errors()[0];
            assert_eq!(
                error.kind(),
                &ParseErrorKind::HookNodeNotRegistered {
                    hook: "Probe".into(),
                    node: node.into(),
                },
                "{at:?}"
            );
            let next = at.before().len() + 6;
            assert_eq!(error.span(), range(next, next + 1), "{at:?}");
            assert!(
                parsed.syntax().descendants().all(|node| {
                    node.kind().is_core() || dialect.private_kind_name(node.kind().raw()).is_some()
                }),
                "{at:?}: every node has a kind the dialect allocated"
            );
        }
    }
}

#[test]
fn a_hook_chooses_a_words_kind_at_every_place() {
    for at in At::ALL {
        let parsed = checked_parse(
            &format!("{}PROBE x", at.before()),
            &probe(at, Does::BumpsAWord),
        );
        assert_eq!(
            parsed.errors()[0].kind(),
            &ParseErrorKind::WordWithoutKind {
                construct: "Probe".into()
            },
            "{at:?}"
        );
        // `SELECT` is reserved and `x` is not: the hook's choice wins over both.
        let dialect = probe(at, Does::Chooses);
        let parsed = checked_parse(&format!("{}PROBE x SELECT", at.before()), &dialect);
        assert!(parsed.errors().is_empty(), "{at:?}: {:?}", parsed.errors());
        let kind = dialect.hook_kind::<Probe>().unwrap();
        let node = parsed
            .syntax()
            .descendants()
            .find(|node| node.kind() == kind)
            .unwrap();
        let words: Vec<_> = node
            .children_with_tokens()
            .filter_map(chronicle_syntax::SyntaxElement::into_token)
            .filter(|token| token.kind() != SyntaxKind::Whitespace)
            .map(|token| (token.kind(), token.text().to_owned()))
            .collect();
        assert_eq!(
            words,
            [
                (SyntaxKind::Keyword, "PROBE".to_owned()),
                (SyntaxKind::Keyword, "x".to_owned()),
                (SyntaxKind::Identifier, "SELECT".to_owned()),
            ],
            "{at:?}"
        );
    }
}

#[test]
fn a_hooks_errors_carry_exact_spans_and_its_nodes_close_at_every_place() {
    for at in At::ALL {
        let dialect = probe(at, Does::Nested);
        let start = at.before().len();
        // A missing token is zero-width after the last significant one.
        let parsed = checked_parse(&format!("{}PROBE (  \n ", at.before()), &dialect);
        assert_eq!(parsed.errors().len(), 1, "{at:?}: {:?}", parsed.errors());
        assert_eq!(
            parsed.errors()[0].kind(),
            &ParseErrorKind::UnexpectedEof {
                expected: Expectation::Literal
            },
            "{at:?}"
        );
        assert_eq!(
            parsed.errors()[0].span(),
            range(start + 7, start + 7),
            "{at:?}"
        );
        // An unexpected token is covered.
        let parsed = checked_parse(&format!("{}PROBE ( x", at.before()), &dialect);
        assert_eq!(parsed.errors()[0].expected(), Some(&Expectation::Literal));
        assert_eq!(
            parsed.errors()[0].span(),
            range(start + 8, start + 9),
            "{at:?}"
        );
    }
}

#[test]
fn a_building_block_that_fails_leaves_no_node_open_at_any_place() {
    for at in At::ALL {
        let dialect = probe(at, Does::IgnoresErrors);
        let parsed = checked_parse(&format!("{}PROBE ,", at.before()), &dialect);
        assert!(parsed.errors().is_empty(), "{at:?}: {:?}", parsed.errors());
        let kind = dialect.hook_kind::<Probe>().unwrap();
        let node = parsed
            .syntax()
            .descendants()
            .find(|node| node.kind() == kind)
            .unwrap();
        assert!(
            node.children_with_tokens()
                .any(|child| child.kind() == SyntaxKind::Comma),
            "{at:?}: the comma belongs to the hook's own node: {}",
            outline(&node, &dialect)
        );
    }
}

#[test]
fn recovery_resumes_at_a_hooks_first_words_at_every_place() {
    for at in At::ALL {
        let dialect = probe(at, Does::Well);
        let source = format!("{}PROBE 1", at.after_a_mistake());
        let parsed = checked_parse(&source, &dialect);
        assert_eq!(parsed.errors().len(), 1, "{at:?}: {:?}", parsed.errors());
        let kind = dialect.hook_kind::<Probe>().unwrap();
        assert_eq!(texts(&parsed.syntax(), kind).len(), 1, "{at:?}");
    }
}

// What the builder checks, at every place.

#[test]
fn a_hooks_first_words_must_be_declared_at_every_place() {
    for at in At::ALL {
        assert_eq!(
            at.register(dialect(), Probe(Does::Well)).build(),
            Err(SyntaxError::UndeclaredWord {
                word: Word::other("PROBE"),
                used_by: "Probe".into(),
            }),
            "{at:?}"
        );
    }
}

/// Begins like the probe.
#[derive(Debug)]
struct Rival;

impl SyntaxHook for Rival {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("PROBE"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.expect(&word("PROBE"))
    }
}

#[test]
fn two_hooks_at_one_place_cannot_begin_alike() {
    for at in At::ALL {
        let base = at.register(with_room_at(at), Probe(Does::Well));
        let expected = match at {
            // Both clauses go directly after HAVING, so the later one comes first in the set.
            At::Clause => ambiguous("Rival", "Probe", "PROBE"),
            // There is no second one, whatever it begins with.
            At::Query => Err(SyntaxError::SecondQueryHook {
                first: "Probe".into(),
                second: "Rival".into(),
            }),
            _ => ambiguous("Probe", "Rival", "PROBE"),
        };
        assert_eq!(at.register(base, Rival).build(), expected, "{at:?}");
    }
}

#[test]
fn a_hook_type_is_registered_once_whatever_the_places() {
    for first in At::ALL {
        for second in At::ALL {
            let base = first.register(with_room_at(first), Probe(Does::Well));
            assert_eq!(
                second.register(base, Probe(Does::Well)).build(),
                Err(SyntaxError::DuplicateHook {
                    hook: "Probe".into()
                }),
                "{first:?} then {second:?}"
            );
        }
    }
}

/// A hook with the first words it is given, for the builder's checks.
macro_rules! begins {
    ($name:ident, $first:literal $(, $then:literal)*) => {
        #[derive(Debug)]
        struct $name;

        impl SyntaxHook for $name {
            fn first_words(&self) -> FirstWords {
                FirstWords::word(Word::other($first))$(.then(Word::other($then)))*
            }

            fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
                Err(p.expected(Expectation::Expression))
            }
        }
    };
}

fn ambiguous(first: &str, second: &str, lookahead: &str) -> Result<Syntax, SyntaxError> {
    Err(SyntaxError::AmbiguousForms {
        first: first.into(),
        second: second.into(),
        lookahead: lookahead.into(),
    })
}

#[test]
fn a_hook_cannot_begin_like_what_the_dialects_tables_already_hold_at_its_place() {
    begins!(Wherever, "WHERE");
    assert_eq!(
        dialect()
            .clause::<sql::Select>(Wherever, After(sql::Having))
            .build(),
        ambiguous("Where", "Wherever", "WHERE")
    );
    begins!(Negation, "NOT");
    assert_eq!(
        dialect().prefix(sql::Level::Not, Negation).build(),
        ambiguous("NOT", "Negation", "NOT")
    );
    begins!(NullTest, "IS", "NULL");
    assert_eq!(
        dialect().postfix(sql::Level::Is, NullTest).build(),
        ambiguous("IS NULL", "NullTest", "IS NULL")
    );
    begins!(OneOf, "IN");
    assert_eq!(
        dialect().infix(sql::Level::Predicate, OneOf).build(),
        ambiguous("IN", "OneOf", "IN")
    );
    begins!(Choice, "CASE");
    let case_form = || {
        FormSpec::new(
            name!("bare_case"),
            NodeRef::Private(node_name!("BareCase")),
            spec::word(Word::other("PROBE")),
        )
    };
    assert_eq!(
        dialect()
            .reserve([Word::other("PROBE")])
            .expression_form(case_form())
            .expression(Rival)
            .build(),
        ambiguous("bare_case", "Rival", "PROBE")
    );
    assert_eq!(
        dialect().expression(Choice).build(),
        ambiguous("Case", "Choice", "CASE")
    );
    assert_eq!(
        dialect()
            .reserve([Word::other("PROBE")])
            .join_form(case_form())
            .join(Rival)
            .build(),
        ambiguous("bare_case", "Rival", "PROBE")
    );
}

#[test]
fn a_query_term_cannot_hide_or_be_hidden() {
    begins!(MySelect, "SELECT");
    begins!(SelectTop, "SELECT", "TOP");
    begins!(Creates, "CREATE", "SERIES");
    begins!(Series, "SERIES");
    begins!(SeriesStatement, "SERIES", "TABLE");
    let base = || dialect().reserve(["TOP", "SERIES"].map(Word::other));
    assert_eq!(
        base().query_term(MySelect).build(),
        ambiguous("Select", "MySelect", "SELECT")
    );
    // Among query terms the longest way to begin wins, as it does at every place.
    let top = base().query_term(SelectTop).build().unwrap();
    assert_eq!(parse("SELECT a", &top).errors(), []);
    assert_eq!(
        parse("SELECT TOP", &top).errors()[0].expected(),
        Some(&Expectation::Expression),
        "the longer hook ran"
    );
    // A statement is chosen by its first word alone, so it would hide the query.
    assert_eq!(
        base().query_term(Creates).build(),
        ambiguous("Create", "Creates", "CREATE")
    );
    assert_eq!(
        base().query_term(Series).statement(SeriesStatement).build(),
        ambiguous("SeriesStatement", "Series", "SERIES")
    );
    // `(SERIES ...)` in an expression would be either.
    begins!(SeriesValue, "SERIES");
    assert_eq!(
        base().query_term(Series).expression(SeriesValue).build(),
        ambiguous("Series", "SeriesValue", "SERIES")
    );
}

/// A join, a clause and a set operator can all follow a table, so none may take another's word.
#[test]
fn a_join_or_clause_hook_cannot_take_over_a_clause_or_a_set_operator() {
    begins!(Where, "WHERE");
    begins!(Unites, "UNION");
    begins!(Keeps, "KEEPING", "JOIN");
    assert_eq!(
        dialect().join(Where).build(),
        ambiguous("Where", "Where", "WHERE")
    );
    assert_eq!(
        dialect().join(Unites).build(),
        ambiguous("UNION", "Unites", "UNION")
    );
    assert_eq!(
        dialect()
            .clause::<sql::Select>(Unites, After(sql::Having))
            .build(),
        ambiguous("UNION", "Unites", "UNION")
    );
    // A query term's own clauses are followed by set operators, as `SELECT`'s are.
    assert_eq!(
        dialect()
            .reserve([Word::other("SERIES")])
            .query_term(Series)
            .clause::<Series>(Unites, First)
            .build(),
        ambiguous("UNION", "Unites", "UNION")
    );
    // A dialect's own clause counts too, and sharing the first word is enough.
    assert_eq!(
        dialect()
            .reserve([Word::other("KEEPING")])
            .clause::<sql::Select>(Keeping, After(sql::Having))
            .join(Keeps)
            .build(),
        ambiguous("Keeping", "Keeps", "KEEPING")
    );
}

/// `(series)` and `f(series)` would be a query, not the column `series`.
#[test]
fn a_query_term_must_begin_with_a_reserved_word() {
    let built = |dialect: TestDialect| dialect.query_term(Series).build();
    assert_eq!(
        built(dialect().non_reserved([Word::other("SERIES")])),
        Err(SyntaxError::QueryTermNotReserved {
            hook: "Series".into(),
            word: Word::other("SERIES"),
        })
    );
    assert!(built(dialect().reserve([Word::other("SERIES")])).is_ok());
}

/// `TABLE name`, a query term on a word the standard reserves and ANSI still allows as a name.
#[derive(Debug)]
struct ExplicitTable;

impl SyntaxHook for ExplicitTable {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::from(Keyword::Table))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&Terminal::Word(Word::from(Keyword::Table)))?;
            p.name_path(NamePosition::Table)
        })
    }
}

/// What counts is whether the word can be a name in this dialect, not whether the standard
/// reserves it: `(table)` is a column in brackets until the dialect reserves `TABLE`.
#[test]
fn a_query_term_cannot_begin_with_a_keyword_that_can_be_a_name() {
    let source = "SELECT (table) FROM t";
    assert_eq!(
        checked_parse(source, &dialect().build().unwrap()).errors(),
        []
    );
    assert_eq!(
        dialect().query_term(ExplicitTable).build(),
        Err(SyntaxError::QueryTermNotReserved {
            hook: "ExplicitTable".into(),
            word: Word::from(Keyword::Table),
        })
    );
    let reserving = dialect()
        .reserve([Word::from(Keyword::Table)])
        .query_term(ExplicitTable)
        .build()
        .unwrap();
    assert_eq!(checked_parse("TABLE t", &reserving).errors(), []);
}

/// A dialect can say that a word a query begins with is a name wherever no query can begin, as
/// SQLite reads `WITH`.
#[test]
fn a_word_a_query_begins_with_can_be_a_name_where_no_query_begins() {
    let syntax = dialect()
        .query_term(ExplicitTable)
        .query_words_as_names([Keyword::Table])
        .build()
        .unwrap();
    for source in [
        "SELECT table FROM t",
        "SELECT a AS table",
        "SELECT table.a, 1 + table FROM table",
        "SELECT f(1, table)",
        "TABLE t",
        "SELECT (TABLE t)",
        "SELECT 1 UNION TABLE table",
    ] {
        assert_eq!(checked_parse(source, &syntax).errors(), [], "{source}");
    }
    // After a bracket and at the start of a statement, the word begins a query. So it does as the
    // argument of a call, because this dialect has query arguments.
    for source in ["SELECT (table) FROM t", "table", "SELECT f(table)"] {
        assert_eq!(checked_parse(source, &syntax).errors().len(), 1, "{source}");
    }
}

#[test]
fn only_a_word_a_query_begins_with_can_be_listed_as_one() {
    assert_eq!(
        dialect().query_words_as_names([Keyword::Table]).build(),
        Err(SyntaxError::NoQueryBeginsWith {
            word: Word::from(Keyword::Table),
        })
    );
}

#[test]
fn a_hook_with_a_level_needs_one_the_dialect_has() {
    let level = || name!("nowhere");
    for built in [
        dialect()
            .reserve([Word::other("PROBE")])
            .prefix(level(), Probe(Does::Well))
            .build(),
        dialect()
            .reserve([Word::other("PROBE")])
            .infix(level(), Probe(Does::Well))
            .build(),
        dialect()
            .reserve([Word::other("PROBE")])
            .postfix(level(), Probe(Does::Well))
            .build(),
    ] {
        assert_eq!(built, Err(SyntaxError::UnknownLevel { level: level() }));
    }
}

// What each place parses, with the building blocks.

/// `KEEPING expr`, a clause.
#[derive(Debug)]
struct Keeping;

impl SyntaxHook for Keeping {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("KEEPING"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        // A dialect's spelling of a core construct: the core's kind.
        p.wrap(SyntaxKind::WindowFilterClause, |p| {
            p.expect(&word("KEEPING"))?;
            p.expr()
        })
    }
}

/// `HINT literal`, a clause that comes before `FROM`.
#[derive(Debug)]
struct Hint;

impl SyntaxHook for Hint {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("HINT"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("HINT"))?;
            p.expect(&Terminal::Literal)
        })
    }
}

/// `TRY ( expr AS type )`, an expression atom.
#[derive(Debug)]
struct Try;

impl SyntaxHook for Try {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("TRY"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("TRY"))?;
            p.expect(&symbol(Symbol::LParen))?;
            p.expr()?;
            p.expect(&word("AS"))?;
            p.data_type()?;
            p.expect(&symbol(Symbol::RParen))
        })
    }
}

/// `PRIOR operand`, a prefix form.
#[derive(Debug)]
struct Prior;

impl SyntaxHook for Prior {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("PRIOR"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("PRIOR"))?;
            p.operand()
        })
    }
}

/// `a WITHIN operand OF operand`, an infix form with two operands on its right.
#[derive(Debug)]
struct Within;

impl SyntaxHook for Within {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("WITHIN"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("WITHIN"))?;
            p.operand()?;
            p.expect(&word("OF"))?;
            p.operand()
        })
    }
}

/// `a STALE [literal]`, a postfix form.
#[derive(Debug)]
struct Stale;

impl SyntaxHook for Stale {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("STALE"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("STALE"))?;
            p.eat(&Terminal::Literal)?;
            Ok(())
        })
    }
}

/// `CHANGES OF table SINCE ( query )`, a table factor.
#[derive(Debug)]
struct Changes;

impl SyntaxHook for Changes {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("CHANGES")).then(Word::other("OF"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("CHANGES"))?;
            p.expect(&word("OF"))?;
            p.name_path(NamePosition::Table)?;
            p.expect(&word("SINCE"))?;
            p.expect(&symbol(Symbol::LParen))?;
            p.query()?;
            p.expect(&symbol(Symbol::RParen))
        })
    }
}

/// `ASOF JOIN table_reference MATCHING expr`, a join that builds the core's node.
#[derive(Debug)]
struct Asof;

impl SyntaxHook for Asof {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("ASOF")).then(Word::other("JOIN"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(SyntaxKind::JoinClause, |p| {
            p.expect(&word("ASOF"))?;
            p.expect(&word("JOIN"))?;
            p.table_reference()?;
            p.wrap(SyntaxKind::JoinOn, |p| {
                p.expect(&word("MATCHING"))?;
                p.expr()
            })
        })
    }
}

/// `SERIES expr`, a query term.
#[derive(Debug)]
struct Series;

impl SyntaxHook for Series {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("SERIES"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("SERIES"))?;
            p.expr()
        })
    }
}

fn flux() -> Syntax {
    dialect()
        .reserve(
            [
                "KEEPING", "HINT", "TRY", "PRIOR", "WITHIN", "OF", "STALE", "CHANGES", "SINCE",
                "ASOF", "MATCHING", "SERIES",
            ]
            .map(Word::other),
        )
        .clause::<sql::Select>(Keeping, After(sql::Having))
        .clause::<sql::Select>(Hint, Before(sql::FromTables))
        .expression(Try)
        .prefix(sql::Level::Unary, Prior)
        .infix(sql::Level::Comparison, Within)
        .postfix(sql::Level::Is, Stale)
        .table_factor(Changes)
        .join(Asof)
        .query_term(Series)
        .build()
        .unwrap()
}

#[test]
fn a_clause_hook_parses_its_expression_and_keeps_its_slot() {
    let flux = flux();
    assert_eq!(
        outline_of_kind(
            "SELECT a FROM t WHERE b KEEPING c = 1 ORDER BY d",
            &flux,
            SyntaxKind::WindowFilterClause
        ),
        "WindowFilterClause(KEEPING BinaryExpression(ColumnRef(Path(NameRef(c))) = 1))"
    );
    let errors = |source| checked_parse(source, &flux).errors().to_vec();
    let twice = errors("SELECT a FROM t KEEPING b KEEPING c");
    assert_eq!(twice.len(), 1);
    assert_eq!(
        twice[0].to_string(),
        "the `KEEPING` clause appears more than once"
    );
    assert_eq!(twice[0].span(), range(26, 33));
    let late = errors("SELECT a FROM t KEEPING b WHERE c");
    assert_eq!(late.len(), 1);
    assert_eq!(
        late[0].to_string(),
        "the `WHERE` clause must come before `KEEPING`"
    );
    assert_eq!(late[0].span(), range(26, 31));
}

#[test]
fn a_clause_hook_can_come_before_from() {
    let flux = flux();
    assert_eq!(
        outline_of_kind("SELECT a HINT 'x' FROM t", &flux, SyntaxKind::Select),
        "Select(SELECT SelectList(SelectItem(ColumnRef(Path(NameRef(a))))) Hint(HINT 'x') \
         FromClause(FROM TableReference(Path(NameRef(t)))))"
    );
}

#[test]
fn an_atom_hook_parses_an_expression_and_a_type() {
    assert_eq!(
        outline_of::<Try>("SELECT 1 + TRY(a + 1 AS int) * 2", &flux()),
        "Try(TRY ( BinaryExpression(ColumnRef(Path(NameRef(a))) + 1) AS DataType(INT) ))"
    );
}

#[test]
fn a_prefix_hook_takes_the_operand_its_level_binds() {
    let flux = flux();
    // Unary binds tighter than `+`, so `PRIOR a` is one operand of it.
    assert_eq!(
        outline_of_kind("SELECT PRIOR a + b", &flux, SyntaxKind::BinaryExpression),
        "BinaryExpression(Prior(PRIOR ColumnRef(Path(NameRef(a)))) + ColumnRef(Path(NameRef(b))))"
    );
}

#[test]
fn an_infix_hook_holds_its_left_operand_and_binds_at_its_level() {
    let flux = flux();
    assert_eq!(
        outline_of::<Within>("SELECT a + 1 WITHIN 2 + 3 OF b AND c", &flux),
        "Within(BinaryExpression(ColumnRef(Path(NameRef(a))) + 1) WITHIN BinaryExpression(2 + 3) \
         OF ColumnRef(Path(NameRef(b))))"
    );
    // The level is non-associative for a hook as for an operator of the table, in either order.
    for (source, second) in [
        ("SELECT a WITHIN 1 OF b = c", range(23, 24)),
        ("SELECT a = b WITHIN 1 OF c", range(13, 19)),
    ] {
        let parsed = checked_parse(source, &flux);
        assert_eq!(parsed.errors().len(), 1, "{source}: {:?}", parsed.errors());
        assert!(
            matches!(
                parsed.errors()[0].kind(),
                ParseErrorKind::NonAssociativeOperator { .. }
            ),
            "{source}: {:?}",
            parsed.errors()
        );
        assert_eq!(parsed.errors()[0].span(), second, "{source}");
    }
}

#[test]
fn a_postfix_hook_holds_its_left_operand() {
    let flux = flux();
    assert_eq!(
        outline_of::<Stale>("SELECT a = b STALE 3 AND c", &flux),
        "Stale(BinaryExpression(ColumnRef(Path(NameRef(a))) = ColumnRef(Path(NameRef(b)))) \
         STALE 3)"
    );
}

/// `a LOOSE literal`: an infix form that opens no node.
#[derive(Debug)]
struct Loose;

impl SyntaxHook for Loose {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("LOOSE"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.expect(&word("LOOSE"))?;
        p.expect(&Terminal::Literal)
    }
}

#[test]
fn an_infix_hook_that_opens_no_node_for_its_left_operand_is_an_error() {
    let dialect = dialect()
        .reserve([Word::other("LOOSE")])
        .infix(sql::Level::Additive, Loose)
        .build()
        .unwrap();
    let parsed = checked_parse("SELECT a LOOSE 1", &dialect);
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        parsed.errors()[0].kind(),
        &ParseErrorKind::HookMadeNoNode {
            hook: "Loose".into()
        }
    );
    assert_eq!(parsed.errors()[0].span(), range(9, 14));
    assert_eq!(
        parsed.errors()[0].to_string(),
        "the dialect's `Loose` hook left SQL outside its node"
    );
    assert_eq!(
        parsed.errors()[0].code().as_str(),
        "chronicle::dialect::hook_made_no_node"
    );
}

#[test]
fn a_table_factor_hook_parses_a_name_and_a_query_and_takes_an_alias() {
    let flux = flux();
    let source = "SELECT a FROM CHANGES OF s.t SINCE (SELECT 1) AS c, u";
    assert_eq!(
        outline_of_kind(source, &flux, SyntaxKind::TableReference),
        "TableReference(Changes(CHANGES OF Path(NameRef(s) . NameRef(t)) SINCE ( \
         Query(Select(SELECT SelectList(SelectItem(1)))) )) Alias(AS Name(c)))"
    );
    // Only the full first words choose it: `changes` alone is not one.
    let table = checked_parse("SELECT a FROM changes c", &flux);
    assert_eq!(table.errors().len(), 1);
    assert_eq!(
        table.errors()[0].expected(),
        Some(&Expectation::TableReference),
        "a reserved word is no table name"
    );
}

#[test]
fn a_join_hook_builds_the_core_join_and_its_words_are_no_alias() {
    let flux = dialect()
        .non_reserved(["ASOF", "MATCHING"].map(Word::other))
        .join(Asof)
        .build()
        .unwrap();
    assert_eq!(
        outline_of_kind(
            "SELECT a FROM t ASOF JOIN u AS x MATCHING a > b, w",
            &flux,
            SyntaxKind::FromClause
        ),
        "FromClause(FROM TableReference(Path(NameRef(t))) JoinClause(ASOF JOIN \
         TableReference(Path(NameRef(u)) Alias(AS Name(x))) JoinOn(MATCHING \
         BinaryExpression(ColumnRef(Path(NameRef(a))) > ColumnRef(Path(NameRef(b)))))) , \
         TableReference(Path(NameRef(w))))"
    );
}

#[test]
fn a_query_term_hook_stands_wherever_a_query_does() {
    let flux = flux();
    let series = "Series(SERIES 3)";
    for source in [
        "SERIES 3",
        "SELECT a UNION SERIES 3",
        "SERIES 3 UNION SELECT a ORDER BY 1",
        "(SERIES 3)",
        "SELECT a FROM (SERIES 3) AS s",
        "WITH s AS (SERIES 3) SELECT a FROM s",
        "SELECT a IN (SERIES 3)",
        "SELECT f(SERIES 3)",
        "CREATE TABLE t AS SERIES 3",
    ] {
        assert_eq!(outline_of::<Series>(source, &flux), series, "{source}");
    }
    assert_eq!(
        outline_of_kind("SELECT (SERIES 3)", &flux, SyntaxKind::SubqueryExpr),
        "SubqueryExpr(( Query(Series(SERIES 3)) ))"
    );
}

#[test]
fn a_derived_dialect_keeps_its_bases_hooks_at_every_place() {
    let derived = TestDialect::builder("derived", sql::syntax().lexical().clone())
        .extends(flux())
        .reserve([Word::other("PROBE")])
        .clause::<sql::Select>(Probe(Does::Well), After(Keeping))
        .build()
        .unwrap();
    for source in [
        "SELECT TRY(PRIOR a AS int) FROM t ASOF JOIN u MATCHING a STALE KEEPING b PROBE 1",
        "SELECT a WITHIN 1 OF 2 FROM CHANGES OF t SINCE (SERIES 1)",
    ] {
        let parsed = checked_parse(source, &derived);
        assert!(
            parsed.errors().is_empty(),
            "{source}: {:?}",
            parsed.errors()
        );
    }
    let late = checked_parse("SELECT a FROM t PROBE 1 KEEPING b", &derived);
    assert_eq!(
        late.errors()[0].to_string(),
        "the `KEEPING` clause must come before `PROBE`"
    );
}

// Recursion through the building blocks.

/// Recurses through one building block without opening a node, so only the block counts.
#[derive(Debug)]
struct Echo(Block);

#[derive(Debug, Clone, Copy)]
enum Block {
    Expr,
    Operand,
    Query,
    TableReference,
}

impl SyntaxHook for Echo {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("ECHO"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.expect(&word("ECHO"))?;
        match self.0 {
            Block::Expr => p.expr(),
            Block::Operand => p.operand(),
            Block::Query => p.query(),
            Block::TableReference => p.table_reference(),
        }
    }
}

#[test]
fn a_hook_that_recurses_through_a_building_block_ends_with_the_nesting_error() {
    let echo = |at: At, block| {
        at.register(dialect().reserve([Word::other("ECHO")]), Echo(block))
            .build()
            .unwrap()
    };
    for (at, block) in [
        (At::Expression, Block::Expr),
        (At::Prefix, Block::Operand),
        (At::QueryTerm, Block::Query),
        (At::TableFactor, Block::TableReference),
    ] {
        let source = format!("{}{}1", at.before(), "ECHO ".repeat(100_000));
        let parsed = checked_parse(&source, &echo(at, block));
        assert_eq!(
            parsed.errors()[0].kind(),
            &ParseErrorKind::NestingTooDeep {
                limit: crate::parser::MAX_DEPTH
            },
            "{at:?}"
        );
    }
}

#[test]
fn an_expression_hook_nested_through_its_node_and_parentheses_ends_with_the_nesting_error() {
    // The ordinary shape: each level is a node, a parenthesis and a `p.expr()`.
    let source = format!("SELECT {}1", "TRY(".repeat(100_000));
    let parsed = checked_parse(&source, &flux());
    assert_eq!(
        parsed.errors()[0].kind(),
        &ParseErrorKind::NestingTooDeep {
            limit: crate::parser::MAX_DEPTH
        }
    );
}

#[test]
fn a_chain_of_infix_hooks_counts_against_the_nesting_limit() {
    // Each hook's node holds the one before it, so the tree would be as deep as the chain.
    let dialect = At::Infix
        .register(dialect().reserve([Word::other("PROBE")]), Probe(Does::Well))
        .build()
        .unwrap();
    let source = format!("SELECT a{}", " PROBE 1".repeat(50_000));
    let parsed = checked_parse(&source, &dialect);
    assert_eq!(
        parsed.errors()[0].kind(),
        &ParseErrorKind::NestingTooDeep {
            limit: crate::parser::MAX_DEPTH
        }
    );
}

// A slot set a hook owns.

/// `EXPORT name { clause }`, a statement whose clauses are its own slot set.
#[derive(Debug)]
struct Export;

impl SyntaxHook for Export {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("EXPORT"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&word("EXPORT"))?;
            p.name_path(NamePosition::Table)?;
            p.clauses()
        })
    }
}

macro_rules! export_clause {
    ($name:ident, $first:literal) => {
        #[derive(Debug)]
        struct $name;

        impl SyntaxHook for $name {
            fn first_words(&self) -> FirstWords {
                FirstWords::word(Word::other($first))
            }

            fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
                p.wrap(p.node_self(), |p| {
                    p.expect(&word($first))?;
                    p.expect(&Terminal::Literal)
                })
            }
        }
    };
}

export_clause!(Target, "TARGET");
export_clause!(Format, "FORMAT");

fn exporting() -> TestDialect {
    dialect().reserve(["EXPORT", "TARGET", "FORMAT"].map(Word::other))
}

#[test]
fn a_hook_owns_a_slot_set_with_its_own_order_and_duplicates() {
    let dialect = exporting()
        .statement(Export)
        .clause::<Export>(Target, First)
        .clause::<Export>(Format, After(Target))
        .build()
        .unwrap();
    assert_eq!(
        outline_of::<Export>("EXPORT t TARGET 'x' FORMAT 'csv'", &dialect),
        "Export(EXPORT Path(NameRef(t)) Target(TARGET 'x') Format(FORMAT 'csv'))"
    );
    let errors = |source| -> Vec<String> {
        checked_parse(source, &dialect)
            .errors()
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    assert_eq!(
        errors("EXPORT t FORMAT 'csv' TARGET 'x'"),
        ["the `TARGET` clause must come before `FORMAT`"]
    );
    assert_eq!(
        errors("EXPORT t TARGET 'x' TARGET 'y' FORMAT 'csv'"),
        ["the `TARGET` clause appears more than once"]
    );
    // A clause that fails is skipped up to the next clause of the set.
    assert_eq!(
        errors("EXPORT t TARGET x y FORMAT 'csv'"),
        ["expected a literal, found `x`"]
    );
    // The set is the hook's: SELECT does not know its clauses.
    assert!(!errors("SELECT a FROM t TARGET 'x'").is_empty());
}

#[test]
fn a_slot_sets_owner_and_anchors_are_checked_when_the_dialect_is_built() {
    assert_eq!(
        exporting().clause::<Export>(Target, First).build(),
        Err(SyntaxError::UnknownSlotOwner {
            owner: "Export".into()
        })
    );
    // A clause of another set is no anchor.
    let built = exporting()
        .statement(Export)
        .clause::<sql::Select>(Target, After(sql::FromTables))
        .clause::<Export>(Format, After(Target))
        .build();
    assert!(
        matches!(built, Err(SyntaxError::UnknownClause { .. })),
        "{built:?}"
    );
}

// Separators.

fn batches() -> Syntax {
    dialect()
        .non_reserved([Word::other("GO")])
        .separator(Separator::BatchLine(Word::other("GO")))
        .build()
        .unwrap()
}

#[test]
fn a_batch_separator_stands_between_statements() {
    let source = "SELECT 1\ngo\nSELECT 2; SELECT 3\nGO -- done\n";
    let parsed = checked_parse(source, &batches());
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    assert_eq!(
        outline(&parsed.syntax(), &batches()),
        "Root(Query(Select(SELECT SelectList(SelectItem(1)))) GO \
         Query(Select(SELECT SelectList(SelectItem(2)))) ; \
         Query(Select(SELECT SelectList(SelectItem(3)))) GO -- done)"
    );
}

#[test]
fn recovery_stops_at_a_batch_separator() {
    let dialect = batches();
    for (source, span) in [
        // An unknown statement, a clause with nothing in it, and an unclosed parenthesis: none
        // swallows the batch after it.
        ("FROB x y z\nGO\nSELECT 2", range(0, 4)),
        ("SELECT a FROM t WHERE\nGO\nSELECT 2", range(21, 21)),
        ("SELECT (1 +\nGO\nSELECT 2", range(11, 11)),
    ] {
        let parsed = checked_parse(source, &dialect);
        assert_eq!(parsed.errors()[0].span(), span, "{source}");
        assert!(
            texts(&parsed.syntax(), SyntaxKind::Query).contains(&"SELECT 2".to_owned()),
            "{source}"
        );
        assert!(
            parsed
                .syntax()
                .children_with_tokens()
                .any(|child| { child.kind() == SyntaxKind::Keyword && child.to_string() == "GO" }),
            "{source}: the separator is the root's"
        );
    }
}

#[test]
fn a_batch_word_is_a_name_unless_it_is_alone_on_its_line() {
    let parsed = checked_parse("SELECT go\nFROM go go\nGO", &batches());
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    assert_eq!(
        texts(&parsed.syntax(), SyntaxKind::ColumnRef),
        ["go"],
        "a column named `go`"
    );
}

#[test]
fn a_hook_cannot_run_past_a_batch_separator() {
    let dialect = dialect()
        .reserve([Word::other("PROBE")])
        .non_reserved([Word::other("GO")])
        .separator(Separator::BatchLine(Word::other("GO")))
        .statement(Probe(Does::SkipsToCloser))
        .build()
        .unwrap();
    let parsed = checked_parse("PROBE 1\nGO\nSELECT 2", &dialect);
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(
        texts(&parsed.syntax(), SyntaxKind::Query),
        ["SELECT 2".to_owned()]
    );
}

#[test]
fn a_dialect_separates_statements_only_with_what_it_enables() {
    // No base: no `;` unless the dialect enables one.
    let bare = |separators: &[Separator]| {
        let words = chronicle_language::WordsBuilder::default()
            .reserve([Word::other("PROBE")])
            .build()
            .unwrap();
        let types = chronicle_language::TypeSpellingsBuilder::default()
            .build()
            .unwrap();
        let builder = Syntax::builder(
            chronicle_language::DialectLabel::new("bare"),
            sql::syntax().lexical().clone(),
        )
        .statement(Probe(Does::Well));
        separators
            .iter()
            .cloned()
            .fold(builder, crate::SyntaxBuilder::separator)
            .build(words, sql::name_rules(), types)
            .unwrap()
    };
    let source = "PROBE 1; PROBE 2";
    let without = checked_parse(source, &bare(&[]));
    assert_eq!(
        without.errors()[0].to_string(),
        "expected end of input, found `;`"
    );
    let with = checked_parse(source, &bare(&[Separator::Terminator(Symbol::Semicolon)]));
    assert!(with.errors().is_empty(), "{:?}", with.errors());
}

#[test]
fn the_separators_a_statement_may_end_with_are_named() {
    let message = |dialect: &Syntax| parse("SELECT a FROM t )", dialect).errors()[0].to_string();
    assert_eq!(
        message(&sql::syntax()),
        "expected `;` or end of input, found `)`"
    );
    assert_eq!(
        message(&batches()),
        "expected `;`, `GO` on its own line or end of input, found `)`"
    );
}

#[test]
fn separators_are_checked_when_the_dialect_is_built() {
    let undeclared = Separator::BatchLine(Word::other("FLUSHBATCH"));
    assert_eq!(
        dialect().separator(undeclared).build(),
        Err(SyntaxError::UndeclaredWord {
            word: Word::other("FLUSHBATCH"),
            used_by: "a batch separator".into(),
        })
    );
    assert_eq!(
        dialect()
            .separator(Separator::Terminator(Symbol::custom("~~").unwrap()))
            .build(),
        Err(SyntaxError::UndeclaredSymbol {
            symbol: Symbol::custom("~~").unwrap(),
            used_by: "a statement terminator".into(),
        })
    );
    assert_eq!(
        dialect()
            .separator(Separator::Terminator(Symbol::Semicolon))
            .build(),
        Err(SyntaxError::DuplicateName {
            what: crate::Construct::Separator,
            name: ";".into(),
        })
    );
}

#[test]
fn operators_of_the_table_and_longer_hooks_choose_the_longest_form() {
    begins!(NotNull, "NOT", "NULL");
    // `NOT` is a prefix operator; the hook's two words are longer, so it is chosen.
    let dialect = dialect().expression(NotNull).build().unwrap();
    assert_eq!(
        parse("SELECT NOT NULL", &dialect).errors()[0].span(),
        range(7, 10),
        "the hook ran and failed at its first word"
    );
    assert!(parse("SELECT NOT a", &dialect).errors().is_empty());
}

// Nesting is counted where a hook could come back to itself, by every way there is.

/// `$name` begins with `$first`, repeats through `$again`, and opens no node.
macro_rules! repeats {
    ($name:ident, $first:literal, $again:expr) => {
        #[derive(Debug)]
        struct $name;

        impl SyntaxHook for $name {
            fn first_words(&self) -> FirstWords {
                FirstWords::word(Word::other($first))
            }

            fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
                p.expect(&word($first))?;
                let again: fn(&mut ParserApi<'_>) -> Result<(), Reported> = $again;
                again(p)
            }
        }
    };
}

repeats!(Again, "AGAIN", |p| p.query());
repeats!(Listed, "LISTED", |p| p.table_references());
repeats!(Itself, "ITSELF", |p| {
    let clause = p.node::<Itself>()?;
    p.clause_of(clause).map(|_| ())
});
// Each owns the slot set the other stands in.
repeats!(Ping, "PING", |p| p.clauses());
repeats!(Pong, "PONG", |p| p.clauses());
repeats!(Rally, "RALLY", |p| {
    let clause = p.node::<Ping>()?;
    p.clause_of(clause).map(|_| ())
});
// Out of the brackets and in again, through a clause, a table and a query term.
repeats!(Bare, "BARE", |p| p.query());

#[test]
fn no_way_for_hooks_to_recurse_escapes_the_nesting_limit() {
    let words = ["AGAIN", "LISTED", "ITSELF", "PING", "PONG", "RALLY", "BARE"].map(Word::other);
    let around_queries = TestDialect::builder("again", sql::lexical())
        .extends(sql::without_query_hook())
        .reserve(words.clone())
        .query(Again)
        .build()
        .unwrap();
    let everywhere = dialect()
        .reserve(words)
        .table_factor(Listed)
        .table_factor(Bare)
        .clause::<sql::Select>(Itself, First)
        .statement(Rally)
        .clause::<Ping>(Pong, First)
        .clause::<Pong>(Ping, First)
        .build()
        .unwrap();
    for (start, again, syntax) in [
        ("", "AGAIN ", &around_queries),
        ("SELECT a FROM ", "LISTED ", &everywhere),
        ("SELECT a ", "ITSELF ", &everywhere),
        ("RALLY ", "PING PONG ", &everywhere),
        ("", "SELECT a FROM BARE ", &everywhere),
    ] {
        let source = format!("{start}{}", again.repeat(50_000));
        let parsed = checked_parse(&source, syntax);
        assert!(
            parsed
                .errors()
                .iter()
                .any(|error| matches!(error.kind(), ParseErrorKind::NestingTooDeep { .. })),
            "{again}: {:?}",
            parsed.errors().first()
        );
    }
}
