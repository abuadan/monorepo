//! A tree of a shape lowering does not expect is counted as not checked, with its reason, and is
//! never mistaken for a syntax error (R15, D10, D78). Only a dialect's hook builds such trees.

use super::*;
use chronicle::binder::{Model, bind};
use chronicle::catalog::{Completeness, InMemoryCatalog};

type Build = fn(&mut ParserApi<'_>) -> Result<(), Reported>;

/// A statement of the word `BUILDX` and whatever `build` does with the tokens from there.
struct Built(Build);

impl std::fmt::Debug for Built {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Built")
    }
}

impl SyntaxHook for Built {
    fn first_words(&self) -> FirstWords {
        FirstWords::word(Word::other("BUILDX"))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        (self.0)(p)
    }
}

fn building(build: Build) -> Dialect {
    over_ansi("built", ansi::dialect().lexical().clone())
        .reserve([Word::other("BUILDX")])
        .statement(Built(build))
        .build()
        .unwrap()
}

fn buildx() -> Terminal {
    Terminal::Word(Word::other("BUILDX"))
}

/// The statements of `sql`, and what the binder says of them.
fn lower_and_bind(sql: &str, dialect: &Dialect) -> (Vec<Statement>, Model) {
    let parsed = parse(sql, dialect);
    let statements = lower(&parsed, dialect.name_rules(), a_file());
    let model = bind(
        &statements,
        &InMemoryCatalog::new(Completeness::Complete),
        dialect.name_rules(),
        dialect.words(),
        dialect.label(),
    );
    (statements, model)
}

fn span_text(sql: &str, span: chronicle::Span) -> &str {
    &sql[usize::from(span.range.start())..usize::from(span.range.end())]
}

fn shape(node: SyntaxKind, expected: ExpectedPart) -> NotCheckedReason {
    NotCheckedReason::UnexpectedShape(UnexpectedShape { node, expected })
}

/// Each parses without an error, but holds a node that is no statement, or an `Error` node.
const NO_STATEMENT: [(&str, Build); 3] = [
    ("a core node that is no statement", |p| {
        p.wrap(SyntaxKind::SetClause, |p| p.expect(&buildx()))
    }),
    ("an error node where a statement stands", |p| {
        p.wrap(SyntaxKind::Error, |p| p.expect(&buildx()))
    }),
    ("an error node inside a statement", |p| {
        p.wrap(SyntaxKind::DropStatement, |p| {
            p.wrap(SyntaxKind::Error, |p| p.expect(&buildx()))
        })
    }),
];

#[test]
fn a_statement_that_parses_is_reported_and_never_a_syntax_error() {
    use ExpectedPart::{Statement as AStatement, Token as AToken};
    let reasons = [
        (SyntaxKind::Root, AStatement),
        (SyntaxKind::Root, AStatement),
        (SyntaxKind::DropStatement, AToken(Keyword::Drop.into())),
    ];
    for ((what, build), reason) in NO_STATEMENT.into_iter().zip(reasons) {
        let dialect = building(build);
        let sql = "SELECT 1; BUILDX ; SELECT 2";
        assert!(parse(sql, &dialect).errors().is_empty(), "{what}");
        let (statements, model) = lower_and_bind(sql, &dialect);
        let [
            Statement::Query(_),
            Statement::NotChecked(part),
            Statement::Query(_),
        ] = statements.as_slice()
        else {
            panic!("{what}: {statements:?}");
        };
        assert_eq!(part.tokens, ["BUILDX"], "{what}");
        assert_eq!(part.reason, shape(reason.0, reason.1), "{what}");
        assert_eq!(
            statements[1].effect(),
            Effect::Unknown(UnknownEffect::NotChecked),
            "{what}"
        );
        let reported: Vec<&str> = model
            .not_checked()
            .iter()
            .map(|part| span_text(sql, part.span))
            .collect();
        assert!(reported.contains(&"BUILDX"), "{what}: {reported:?}");
    }
}

/// A syntax error elsewhere in the file does not make it one either.
#[test]
fn a_node_that_is_no_statement_is_reported_beside_a_syntax_error() {
    let dialect = building(NO_STATEMENT[0].1);
    let (statements, _) = lower_and_bind("BUILDX; SELECT FROM", &dialect);
    assert!(
        matches!(
            statements.as_slice(),
            [Statement::NotChecked(_), Statement::Error(_)]
        ),
        "{statements:?}"
    );
}

/// Every part kept because of its shape, with what lowering looked for.
#[derive(Default)]
struct Shapes(Vec<(SyntaxKind, ExpectedPart, String)>);

impl Visit for Shapes {
    fn visit_not_checked(&mut self, part: &NotChecked) {
        let NotCheckedReason::UnexpectedShape(UnexpectedShape { node, expected }) = part.reason
        else {
            panic!("{part:?}");
        };
        self.0.push((node, expected, part.tokens.join(" ")));
    }
}

/// `BUILDX`, then a node of `kind` that `inner` fills, as the condition of a `SELECT`.
fn in_where(
    p: &mut ParserApi<'_>,
    inner: impl FnOnce(&mut ParserApi<'_>) -> Result<(), Reported>,
) -> Result<(), Reported> {
    p.wrap(SyntaxKind::Query, |p| {
        p.wrap(SyntaxKind::Select, |p| {
            p.wrap(SyntaxKind::WhereClause, |p| {
                p.expect(&buildx())?;
                inner(p)
            })
        })
    })
}

/// The reason names the innermost node of an unknown shape; the part kept is the smallest one
/// lowering can keep whole.
#[test]
fn the_reason_names_the_node_and_what_was_expected() {
    use ExpectedPart as Part;
    use SyntaxKind as Kind;
    type Case = (&'static str, Build, Kind, ExpectedPart, &'static str);
    let cases: [Case; 11] = [
        (
            "BUILDX",
            |p| {
                p.wrap(SyntaxKind::Query, |p| {
                    p.wrap(SyntaxKind::Select, |p| {
                        p.wrap(SyntaxKind::FromClause, |p| p.expect(&buildx()))
                    })
                })
            },
            Kind::FromClause,
            Part::Table,
            "BUILDX",
        ),
        (
            "BUILDX t",
            |p| {
                p.wrap(SyntaxKind::InsertStatement, |p| {
                    p.expect(&buildx())?;
                    p.expr()
                })
            },
            Kind::InsertStatement,
            Part::Token(Keyword::Insert.into()),
            "BUILDX t",
        ),
        (
            "BUILDX a",
            |p| {
                p.wrap(SyntaxKind::MergeStatement, |p| {
                    p.expect(&buildx())?;
                    p.expr()
                })
            },
            Kind::MergeStatement,
            Part::Token(Keyword::Merge.into()),
            "BUILDX a",
        ),
        (
            "BUILDX a",
            |p| in_where(p, |p| p.expr()),
            Kind::WhereClause,
            Part::Token(Keyword::Where.into()),
            "BUILDX a",
        ),
        (
            "BUILDX",
            |p| {
                p.wrap(SyntaxKind::Query, |p| {
                    p.wrap(SyntaxKind::WithClause, |p| p.expect(&buildx()))
                })
            },
            Kind::WithClause,
            Part::Token(Keyword::With.into()),
            "BUILDX",
        ),
        (
            "BUILDX",
            |p| {
                p.wrap(SyntaxKind::Query, |p| {
                    p.wrap(SyntaxKind::Select, |p| p.expect(&buildx()))
                })
            },
            Kind::Select,
            Part::Clause,
            "BUILDX",
        ),
        (
            "BUILDX",
            |p| {
                p.wrap(SyntaxKind::Query, |p| {
                    p.wrap(SyntaxKind::SetClause, |p| p.expect(&buildx()))
                })
            },
            Kind::Query,
            Part::QueryBody,
            "BUILDX",
        ),
        (
            "BUILDX a",
            |p| {
                p.wrap(SyntaxKind::Query, |p| {
                    p.wrap(SyntaxKind::Select, |p| {
                        p.wrap(SyntaxKind::SelectList, |p| {
                            p.wrap(SyntaxKind::SelectItem, |p| {
                                p.wrap(SyntaxKind::CastExpr, |p| {
                                    p.expect(&buildx())?;
                                    p.expr()
                                })
                            })
                        })
                    })
                })
            },
            Kind::CastExpr,
            Part::Token(Keyword::Cast.into()),
            "BUILDX a",
        ),
        (
            "BUILDX a",
            |p| {
                p.wrap(SyntaxKind::Query, |p| {
                    p.wrap(SyntaxKind::Select, |p| {
                        p.wrap(SyntaxKind::FromClause, |p| {
                            p.wrap(SyntaxKind::WhereClause, |p| {
                                p.expect(&buildx())?;
                                p.expr()
                            })
                        })
                    })
                })
            },
            Kind::FromClause,
            Part::Table,
            "BUILDX a",
        ),
        (
            "BUILDX a",
            |p| {
                p.wrap(SyntaxKind::Query, |p| {
                    p.wrap(SyntaxKind::Select, |p| {
                        p.wrap(SyntaxKind::SelectList, |p| {
                            p.wrap(SyntaxKind::SelectItem, |p| {
                                p.wrap(SyntaxKind::CaseExpr, |p| {
                                    p.expect(&buildx())?;
                                    p.expr()
                                })
                            })
                        })
                    })
                })
            },
            Kind::CaseExpr,
            Part::Token(Keyword::Case.into()),
            "BUILDX a",
        ),
        (
            "BUILDX a",
            |p| {
                p.wrap(SyntaxKind::Query, |p| {
                    p.wrap(SyntaxKind::Select, |p| {
                        p.wrap(SyntaxKind::SelectList, |p| {
                            p.wrap(SyntaxKind::WhereClause, |p| {
                                p.expect(&buildx())?;
                                p.expr()
                            })
                        })
                    })
                })
            },
            Kind::SelectList,
            Part::Node(Kind::SelectItem),
            "BUILDX a",
        ),
    ];
    for (sql, build, node, expected, kept) in cases {
        let dialect = building(build);
        assert!(parse(sql, &dialect).errors().is_empty(), "{node:?}");
        let (statements, model) = lower_and_bind(sql, &dialect);
        let mut shapes = Shapes::default();
        statements.iter().for_each(|s| shapes.visit_statement(s));
        assert_eq!(shapes.0, [(node, expected, kept.to_owned())]);
        let reported = model
            .not_checked()
            .iter()
            .filter(|part| part.reason == shape(node, expected))
            .map(|part| span_text(sql, part.span));
        assert_eq!(reported.collect::<Vec<_>>(), [kept], "{node:?}");
    }
}

/// A symbol between the arguments of a keyword call is no keyword of it.
#[test]
fn a_keyword_call_holds_words_and_never_symbols() {
    let dialect = building(|p| {
        p.wrap(SyntaxKind::Query, |p| {
            p.wrap(SyntaxKind::Select, |p| {
                p.wrap(SyntaxKind::SelectList, |p| {
                    p.wrap(SyntaxKind::SelectItem, |p| {
                        p.wrap(SyntaxKind::SpecialCallExpr, |p| {
                            p.expect(&buildx())?;
                            p.expect(&Symbol::LParen.into())?;
                            p.expect(&Symbol::Eq.into())?;
                            p.expr()?;
                            p.expect(&Symbol::RParen.into())
                        })
                    })
                })
            })
        })
    });
    let sql = "BUILDX(= a)";
    assert!(parse(sql, &dialect).errors().is_empty());
    let (statements, _) = lower_and_bind(sql, &dialect);
    let mut shapes = Shapes::default();
    statements.iter().for_each(|s| shapes.visit_statement(s));
    assert_eq!(
        shapes.0,
        [(
            SyntaxKind::SpecialCallExpr,
            ExpectedPart::AnyKeyword,
            "BUILDX ( = a )".to_owned()
        )]
    );
}

/// `MERGE INTO` a subquery, and a second clause of one kind whose own words are kept too.
#[test]
fn a_part_that_can_stand_only_once_or_must_be_a_name_says_so() {
    let sql = "MERGE INTO (SELECT 1) x USING u ON a = b WHEN MATCHED THEN DELETE";
    let (statements, _) = lower_and_bind(sql, &ansi::dialect());
    let [Statement::NotChecked(part)] = statements.as_slice() else {
        panic!("{statements:?}");
    };
    assert_eq!(
        part.reason,
        shape(
            SyntaxKind::MergeStatement,
            ExpectedPart::Node(SyntaxKind::Path)
        )
    );

    let twice = building(|p| {
        p.wrap(SyntaxKind::Query, |p| {
            p.wrap(SyntaxKind::Select, |p| {
                p.wrap(SyntaxKind::SelectList, |p| p.expect(&buildx()))?;
                p.wrap(SyntaxKind::SelectList, |p| p.expect(&buildx()))
            })
        })
    });
    let (statements, _) = lower_and_bind("BUILDX BUILDX", &twice);
    let mut shapes = Shapes::default();
    statements.iter().for_each(|s| shapes.visit_statement(s));
    assert_eq!(
        shapes.0,
        [
            (
                SyntaxKind::SelectList,
                ExpectedPart::Node(SyntaxKind::SelectItem),
                "BUILDX".to_owned()
            ),
            (
                SyntaxKind::Select,
                ExpectedPart::OnlyOne(SyntaxKind::SelectList),
                "BUILDX".to_owned()
            ),
        ]
    );
}

/// `ParserApi::bump_name` takes a quoted name without reading its escapes, so a hook can build one
/// that has no value. It is not checked, and never an unquoted name spelled `U&".."`.
#[test]
fn a_quoted_name_that_cannot_be_decoded_is_not_checked() {
    let name = r#"U&"\00zz""#;
    let cases: [(&str, Build); 2] = [
        ("a table", |p| {
            p.wrap(SyntaxKind::Query, |p| {
                p.wrap(SyntaxKind::Select, |p| {
                    p.wrap(SyntaxKind::FromClause, |p| {
                        p.expect(&buildx())?;
                        p.wrap(SyntaxKind::TableReference, |p| {
                            p.wrap(SyntaxKind::Path, |p| {
                                p.wrap(SyntaxKind::NameRef, |p| p.bump_name())
                            })
                        })
                    })
                })
            })
        }),
        ("a column", |p| {
            p.wrap(SyntaxKind::Query, |p| {
                p.wrap(SyntaxKind::Select, |p| {
                    p.wrap(SyntaxKind::SelectList, |p| {
                        p.expect(&buildx())?;
                        p.wrap(SyntaxKind::SelectItem, |p| {
                            p.wrap(SyntaxKind::ColumnRef, |p| {
                                p.wrap(SyntaxKind::Path, |p| {
                                    p.wrap(SyntaxKind::NameRef, |p| p.bump_name())
                                })
                            })
                        })
                    })
                })
            })
        }),
    ];
    for (what, build) in cases {
        let dialect = building(build);
        let sql = format!("BUILDX {name}");
        assert!(parse(&sql, &dialect).errors().is_empty(), "{what}");
        let (statements, model) = lower_and_bind(&sql, &dialect);
        let mut shapes = Shapes::default();
        statements.iter().for_each(|s| shapes.visit_statement(s));
        let kept = (SyntaxKind::NameRef, ExpectedPart::Name, name.to_owned());
        assert!(shapes.0.contains(&kept), "{what}: {:?}", shapes.0);
        assert_eq!(model.errors(), [], "{what}");
        assert!(model.references().is_empty(), "{what}");
    }
}
