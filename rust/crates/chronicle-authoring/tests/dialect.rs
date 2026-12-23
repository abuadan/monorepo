//! Building a dialect: what the builder adds to its base, and what it refuses.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::names::{ClauseKey, Name, NodeName};
use chronicle_authoring::operator_form::{Form, Symbol, Word};
use chronicle_authoring::operators::{Assoc, Level, LevelPlacement, OpKind, Operator};
use chronicle_authoring::spec::{
    self, Anchor, ClauseSpec, FormSpec, NodeRef, Role, Separator, SourceSpec,
};
use chronicle_authoring::{
    Construct, Dialect, DialectBuilder, DialectError, DollarQuotes, Fold, Keyword, KeywordClass,
    LiteralMeaning, QuotedName, SyntaxKind, name, node_name,
};
use chronicle_dialects::ansi::{self, OperatorLevel};

/// ANSI's lexing with the word prefixes `prefixes`.
fn lexing_with(prefixes: &[Symbol]) -> chronicle_authoring::lexical::LexicalConfig {
    chronicle_authoring::lexical::LexicalConfig {
        word_prefixes: prefixes.to_vec(),
        ..ansi::dialect().lexical().clone()
    }
}

/// `ansi`'s lexing, plus `symbols` declared.
fn declaring(symbols: &[Symbol]) -> chronicle_authoring::lexical::LexicalConfig {
    let ansi = ansi::dialect().lexical().clone();
    chronicle_authoring::lexical::LexicalConfig {
        symbols: [ansi.symbols.clone(), symbols.to_vec()].concat(),
        ..ansi
    }
}

#[test]
fn the_ansi_baseline_matches_the_keyword_tables() {
    let ansi = ansi::dialect();
    assert_eq!(ansi.name(), "ansi");
    assert_eq!(
        ansi.words().keyword_class("select"),
        Some(KeywordClass::Reserved)
    );
    assert_eq!(
        ansi.words().keyword_class("ABSOLUTE"),
        Some(KeywordClass::NonReserved)
    );
    assert_eq!(ansi.words().keyword_class("qualify"), None);
    assert_eq!(ansi.words().keyword_class("frobnicate"), None);
    assert!(ansi.words().is_reserved_as_name("From"));
    // Reserved in SQL:2023 but allowed as a name here, as before.
    assert_eq!(
        ansi.words().keyword_class("date"),
        Some(KeywordClass::Reserved)
    );
    assert!(!ansi.words().is_reserved_as_name("date"));
    assert!(!ansi.words().is_reserved_as_name("qualify"));
    assert!(ansi.syntax().token_forms().is_empty());
}

#[test]
fn a_dialect_states_only_its_differences() {
    let acme = Dialect::builder("acme", lexing_with(&[Symbol::At]))
        .extends(&ansi::dialect())
        .reserve([Word::other("sample")])
        .non_reserved([Word::other("Vector")])
        .unreserve([Word::other("set"), Word::other("user")])
        .token_form(name!("at"), Symbol::At)
        .build()
        .unwrap();
    assert_eq!(
        acme.words().keyword_class("SAMPLE"),
        Some(KeywordClass::Reserved)
    );
    assert!(acme.words().is_reserved_as_name("sample"));
    assert_eq!(
        acme.words().keyword_class("vector"),
        Some(KeywordClass::NonReserved)
    );
    assert!(!acme.words().is_reserved_as_name("vector"));
    // `SET` stays a keyword but may be a name; `USER` is untouched apart from that.
    assert_eq!(
        acme.words().keyword_class("set"),
        Some(KeywordClass::Reserved)
    );
    assert!(!acme.words().is_reserved_as_name("SET"));
    assert_eq!(
        acme.words().keyword_class("user"),
        Some(KeywordClass::Reserved)
    );
    assert!(!acme.words().is_reserved_as_name("user"));
    assert_eq!(acme.syntax().token_forms()[0].prefix, Symbol::At);
    // Everything else is the baseline.
    assert!(acme.words().is_reserved_as_name("select"));
    assert_eq!(acme.words().keyword_class("qualify"), None);
}

/// A dialect states its whole lexing; extending another inherits its syntax, never its lexing
/// (D91).
#[test]
fn lexing_is_stated_by_each_dialect_and_never_inherited() {
    assert_eq!(
        ansi::dialect().lexical().dollar_quotes,
        DollarQuotes::Absent
    );
    let quoting_lexical = chronicle_authoring::lexical::LexicalConfig {
        dollar_quotes: DollarQuotes::Strings,
        ..ansi::dialect().lexical().clone()
    };
    let quoting = Dialect::builder("quoting", quoting_lexical.clone())
        .extends(&ansi::dialect())
        .build()
        .unwrap();
    assert_eq!(quoting.lexical(), &quoting_lexical);
    let child = Dialect::builder("child", ansi::dialect().lexical().clone())
        .extends(&quoting)
        .build()
        .unwrap();
    assert_eq!(child.lexical().dollar_quotes, DollarQuotes::Absent);
}

#[test]
fn unquoted_names_fold_to_upper_case_unless_the_dialect_says_otherwise() {
    assert_eq!(ansi::dialect().name_rules().fold(), Fold::Upper);
    let lower = Dialect::builder("lower", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .fold(Fold::Lower)
        .build()
        .unwrap();
    assert_eq!(lower.name_rules().fold(), Fold::Lower);
    let child = Dialect::builder("child", ansi::dialect().lexical().clone())
        .extends(&lower)
        .build()
        .unwrap();
    assert_eq!(child.name_rules().fold(), Fold::Lower);
    let exact = Dialect::builder("exact", ansi::dialect().lexical().clone())
        .extends(&child)
        .fold(Fold::None)
        .build()
        .unwrap();
    assert_eq!(exact.name_rules().fold(), Fold::None);
}

#[test]
fn default_schema_and_name_parts_are_declared_and_inherited() {
    assert_eq!(ansi::dialect().name_rules().default_schema(), None);
    assert_eq!(ansi::dialect().name_rules().name_parts(), 3);
    let base = Dialect::builder("base", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .default_schema("public")
        .name_parts(2)
        .build()
        .unwrap();
    assert_eq!(base.name_rules().default_schema(), Some("public"));
    assert_eq!(base.name_rules().name_parts(), 2);
    let child = Dialect::builder("child", ansi::dialect().lexical().clone())
        .extends(&base)
        .build()
        .unwrap();
    assert_eq!(child.name_rules().default_schema(), Some("public"));
    assert_eq!(child.name_rules().name_parts(), 2);
    let grandchild = Dialect::builder("grandchild", ansi::dialect().lexical().clone())
        .extends(&child)
        .default_schema("main")
        .name_parts(3)
        .build()
        .unwrap();
    assert_eq!(grandchild.name_rules().default_schema(), Some("main"));
    assert_eq!(grandchild.name_rules().name_parts(), 3);
}

#[test]
fn name_parts_outside_one_to_three_is_rejected() {
    for parts in [0, 4, 255] {
        assert_eq!(
            Dialect::builder("d", ansi::dialect().lexical().clone())
                .extends(&ansi::dialect())
                .name_parts(parts)
                .build()
                .unwrap_err(),
            DialectError::InvalidNameParts { parts }
        );
    }
    for parts in 1..=3 {
        assert!(
            Dialect::builder("d", ansi::dialect().lexical().clone())
                .extends(&ansi::dialect())
                .name_parts(parts)
                .build()
                .is_ok()
        );
    }
}

#[test]
fn a_quote_reads_as_one_part_unless_declared_a_path() {
    use chronicle_authoring::lexical::IdentifierQuote::{Backtick, Bracket, DoubleQuote};
    let bigquery = Dialect::builder(
        "bq",
        chronicle_authoring::lexical::LexicalConfig {
            identifier_quotes: vec![Backtick],
            ..ansi::dialect().lexical().clone()
        },
    )
    .extends(&ansi::dialect())
    .quoted_path(Backtick)
    .build()
    .unwrap();
    assert_eq!(
        bigquery.name_rules().quoted_name(Backtick),
        QuotedName::Path
    );
    assert_eq!(
        bigquery.name_rules().quoted_name(DoubleQuote),
        QuotedName::OnePart
    );
    assert_eq!(
        ansi::dialect().name_rules().quoted_name(DoubleQuote),
        QuotedName::OnePart
    );
    let child = Dialect::builder("child", bigquery.lexical().clone())
        .extends(&bigquery)
        .build()
        .unwrap();
    assert_eq!(child.name_rules().quoted_name(Backtick), QuotedName::Path);
    assert_eq!(
        Dialect::builder("d", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .quoted_path(Bracket)
            .build()
            .unwrap_err(),
        DialectError::QuotedPathForUndeclaredQuote { quote: Bracket }
    );
}

#[test]
fn an_inherited_quoted_path_is_dropped_when_the_child_replaces_the_quotes() {
    use chronicle_authoring::lexical::IdentifierQuote::{Backtick, DoubleQuote};
    let base = Dialect::builder(
        "bq",
        chronicle_authoring::lexical::LexicalConfig {
            identifier_quotes: vec![Backtick],
            ..ansi::dialect().lexical().clone()
        },
    )
    .extends(&ansi::dialect())
    .quoted_path(Backtick)
    .build()
    .unwrap();
    let child = Dialect::builder(
        "child",
        chronicle_authoring::lexical::LexicalConfig {
            identifier_quotes: vec![DoubleQuote],
            ..ansi::dialect().lexical().clone()
        },
    )
    .extends(&base)
    .build()
    .unwrap();
    assert_eq!(
        child.name_rules().quoted_name(Backtick),
        QuotedName::OnePart
    );
}

#[test]
fn extends_inherits_a_base_and_later_layers_win() {
    let base = Dialect::builder("base", lexing_with(&[Symbol::At]))
        .extends(&ansi::dialect())
        .reserve([Word::other("QUALIFY")])
        .token_form(name!("at"), Symbol::At)
        .build()
        .unwrap();
    let derived = Dialect::builder(
        "derived",
        lexing_with(&[Symbol::At, Symbol::custom("#").unwrap()]),
    )
    .extends(&base.clone())
    .unreserve([Word::other("qualify")])
    .token_form(name!("hash"), Symbol::custom("#").unwrap())
    .build()
    .unwrap();
    assert!(base.words().is_reserved_as_name("qualify"));
    assert!(!derived.words().is_reserved_as_name("qualify"));
    assert_eq!(
        derived.words().keyword_class("qualify"),
        Some(KeywordClass::Reserved)
    );
    assert_eq!(derived.syntax().token_forms().len(), 2);
}

#[test]
fn build_rejects_mistakes_with_a_message_that_names_them() {
    let err = |builder: DialectBuilder| builder.build().unwrap_err();
    assert_eq!(
        err(Dialect::builder("  ", ansi::dialect().lexical().clone()).extends(&ansi::dialect())),
        DialectError::EmptyName
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .reserve([Word::other("not a word")])),
        DialectError::InvalidWord {
            word: "NOT A WORD".into()
        }
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .reserve([Word::other("1abc")])),
        DialectError::InvalidWord {
            word: "1ABC".into()
        }
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .reserve([Word::other("SAMPLE")])
            .unreserve([Word::other("sample")])),
        DialectError::ConflictingWord {
            word: "SAMPLE".into()
        }
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .reserve([Word::other("A"), Word::other("a")])),
        DialectError::ConflictingWord { word: "A".into() }
    );
    // A token form names a word prefix the lexing declares; otherwise the lexer never makes
    // the token it names.
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .token_form(name!("stage"), Symbol::At)),
        DialectError::UndeclaredWordPrefix {
            prefix: Symbol::At,
            form: name!("stage")
        }
    );
    assert!(
        DialectError::ConflictingWord { word: "w".into() }
            .to_string()
            .contains("`w`")
    );
}

#[test]
fn a_dialect_prints_its_name() {
    assert_eq!(ansi::dialect().to_string(), "ansi");
}

fn names(dialect: &Dialect) -> Vec<String> {
    dialect
        .syntax()
        .clauses_of::<ansi::Select>()
        .iter()
        .map(|slot| slot.key().to_string())
        .collect()
}

fn pipe_level() -> Level {
    Level::new(
        name!("pipe"),
        Assoc::Left,
        [Operator::infix(Symbol::PipeForward).node(node_name!("PipeExpr"))],
    )
}

#[test]
fn ansi_has_the_core_clause_order_and_operator_levels_and_nothing_private() {
    let ansi = ansi::dialect();
    assert_eq!(
        names(&ansi),
        [
            "FROM", "WHERE", "GROUP BY", "HAVING", "WINDOW", "ORDER BY", "LIMIT", "OFFSET"
        ]
    );
    assert!(ansi.syntax().table_sources().is_empty());
    assert_eq!(ansi.syntax().private_kind("StageName"), None);
    let levels: Vec<_> = ansi
        .syntax()
        .operators()
        .levels()
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(
        levels,
        [
            "or",
            "and",
            "not",
            "is",
            "comparison",
            "predicate",
            "additive",
            "multiplicative",
            "unary",
            "cast"
        ]
    );
}

#[test]
fn a_dialect_adds_precedence_relative_to_existing_levels_and_operators_to_levels() {
    let flux = Dialect::builder("flux", declaring(&[Symbol::PipeForward]))
        .extends(&ansi::dialect())
        .operator_level(
            pipe_level(),
            LevelPlacement::TighterThan(OperatorLevel::Additive.into()),
        )
        .operator(
            OperatorLevel::Comparison,
            Operator::infix(Form::words([
                Word::other("IS"),
                Word::other("OF"),
                Word::other("TYPE"),
            ])),
        )
        .non_reserved([Word::other("OF"), Word::other("TYPE")])
        .build()
        .unwrap();
    let levels: Vec<_> = flux
        .syntax()
        .operators()
        .levels()
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(levels[6..9], ["additive", "pipe", "multiplicative"]);
    let table = flux.syntax().operators();
    let pipe = table.longest_match(OpKind::Infix, &["|>"]).unwrap().1;
    let plus = table.longest_match(OpKind::Infix, &["+"]).unwrap().1;
    let times = table.longest_match(OpKind::Infix, &["*"]).unwrap().1;
    assert!(plus.right < pipe.left && pipe.right < times.left);
    let (_, _, used) = table
        .longest_match(OpKind::Infix, &["is", "of", "type", "x"])
        .unwrap();
    assert_eq!(used, 3);
    assert_eq!(
        flux.syntax().private_kind("PipeExpr"),
        Some(SyntaxKind::CORE_END)
    );
    // The base is not changed by a derived dialect.
    assert!(
        ansi::dialect()
            .syntax()
            .operators()
            .longest_match(OpKind::Infix, &["|>"])
            .is_none()
    );
}

#[test]
fn levels_placed_against_the_same_level_apply_in_order_and_extension_stacks() {
    let a = Level::new(name!("a"), Assoc::Left, [Operator::infix(Symbol::Contains)]);
    let b = Level::new(
        name!("b"),
        Assoc::Left,
        [Operator::infix(Symbol::ContainedBy)],
    );
    let lexical = declaring(&[Symbol::Contains, Symbol::ContainedBy]);
    let base = Dialect::builder("base", lexical.clone())
        .extends(&ansi::dialect())
        .operator_level(
            a,
            LevelPlacement::TighterThan(OperatorLevel::Additive.into()),
        )
        .operator_level(
            b,
            LevelPlacement::TighterThan(OperatorLevel::Additive.into()),
        )
        .build()
        .unwrap();
    let order = |d: &Dialect| -> Vec<String> {
        d.syntax()
            .operators()
            .levels()
            .iter()
            .map(|l| l.name.to_string())
            .collect()
    };
    // The later declaration sits nearer the anchor.
    assert_eq!(
        order(&base)[6..10],
        ["additive", "b", "a", "multiplicative"]
    );
    let derived = Dialect::builder("derived", lexical)
        .extends(&base)
        .operator_level(
            Level::new(name!("c"), Assoc::Right, [Operator::infix(Symbol::Caret)]),
            LevelPlacement::LooserThan(OperatorLevel::Multiplicative.into()),
        )
        .build()
        .unwrap();
    assert_eq!(
        order(&derived)[6..11],
        ["additive", "b", "a", "c", "multiplicative"]
    );
}

#[test]
fn nodes_inside_a_rule_register_private_kinds_and_check_roles() {
    let grouped = |node: NodeRef| {
        ClauseSpec::new(
            name!("sample"),
            Anchor::After(ansi::Having.into()),
            NodeRef::Private(node_name!("SampleClause")),
            spec::seq([
                spec::word(Word::other("SAMPLE")),
                spec::node(node, spec::expr()),
            ]),
        )
    };
    let ok = Dialect::builder("x", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .reserve([Word::other("SAMPLE")])
        .select_clause::<ansi::Select>(grouped(NodeRef::Private(node_name!("SampleSize"))))
        .build()
        .unwrap();
    assert!(ok.syntax().private_kind("SampleSize").is_some());
    // A clause role cannot be used for a node inside a rule, and a role meant for inside a
    // rule cannot be a clause.
    let bad = Dialect::builder("x", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .reserve([Word::other("SAMPLE")])
        .select_clause::<ansi::Select>(grouped(NodeRef::Role(Role::Where)))
        .build();
    assert!(
        matches!(bad, Err(DialectError::RoleMisused { .. })),
        "{bad:?}"
    );
    let bad = Dialect::builder("x", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .reserve([Word::other("SAMPLE")])
        .select_clause::<ansi::Select>(ClauseSpec::new(
            name!("sample"),
            Anchor::After(ansi::Having.into()),
            NodeRef::Role(Role::SortItem),
            spec::seq([spec::word(Word::other("SAMPLE")), spec::expr()]),
        ))
        .build();
    assert!(
        matches!(bad, Err(DialectError::RoleMisused { .. })),
        "{bad:?}"
    );
    for role in Role::ALL {
        assert_eq!(Role::from_name(role.name()), Some(*role));
    }
}

#[test]
fn a_clause_and_a_source_may_share_a_name_and_a_first_word() {
    // They are chosen in different places, so they never compete.
    let dialect = Dialect::builder("x", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .reserve([Word::other("SAMPLE")])
        .select_clause::<ansi::Select>(ClauseSpec::new(
            name!("sample"),
            Anchor::After(ansi::Having.into()),
            NodeRef::Private(node_name!("SampleClause")),
            spec::seq([spec::word(Word::other("SAMPLE")), spec::expr()]),
        ))
        .table_source(SourceSpec::new(
            name!("sample"),
            NodeRef::Private(node_name!("SampleSource")),
            spec::seq([spec::word(Word::other("SAMPLE")), spec::name()]),
        ))
        .build();
    assert!(dialect.is_ok(), "{dialect:?}");
}

#[test]
fn clauses_are_placed_before_or_after_and_inherited() {
    let clause = |name: &str, anchor| {
        ClauseSpec::new(
            Name::new(name).unwrap(),
            anchor,
            NodeRef::Private(NodeName::new(&format!("{}Clause", name.to_uppercase())).unwrap()),
            spec::seq([spec::word(Word::other(name)), spec::expr()]),
        )
    };
    let dialect = Dialect::builder("x", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .reserve([Word::other("SAMPLE"), Word::other("LOOKUP")])
        .select_clause::<ansi::Select>(clause("sample", Anchor::Before(ansi::Where.into())))
        .select_clause::<ansi::Select>(clause("lookup", Anchor::After(name!("sample").into())))
        .build()
        .unwrap();
    assert_eq!(names(&dialect)[..4], ["FROM", "sample", "lookup", "WHERE"]);
    let derived = Dialect::builder("y", ansi::dialect().lexical().clone())
        .extends(&dialect)
        .build()
        .unwrap();
    assert_eq!(names(&derived)[1], "sample");
    assert_eq!(
        derived.syntax().private_kind("LOOKUPClause"),
        Some(SyntaxKind::CORE_END + 1)
    );
}

#[test]
fn syntax_mistakes_are_rejected_with_a_message_that_names_them() {
    let clause = |name: &str, anchor: Anchor, node: NodeRef, rule: spec::Rule| {
        ClauseSpec::new(Name::new(name).unwrap(), anchor, node, rule)
    };
    let after = |name: &str| Anchor::After(ClauseKey::from(Name::new(name).unwrap()));
    let private = |name: &str| NodeRef::Private(NodeName::new(name).unwrap());
    let err = |b: DialectBuilder| b.build().unwrap_err();
    let sample_rule = || spec::seq([spec::word(Word::other("SAMPLE")), spec::expr()]);
    let sampled = || {
        Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .reserve([Word::other("SAMPLE")])
    };

    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .operator_level(pipe_level(), LevelPlacement::TighterThan(name!("nope")))),
        DialectError::UnknownLevel {
            level: name!("nope")
        }
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .operator(
                name!("nope"),
                Operator::infix(Symbol::custom("??").unwrap())
            )),
        DialectError::UnknownLevel {
            level: name!("nope")
        }
    );
    // An operator may use only a symbol the dialect's lexing reads.
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .operator(
                OperatorLevel::Additive,
                Operator::infix(Symbol::PipeForward)
            )),
        DialectError::UndeclaredSymbol {
            symbol: Symbol::PipeForward,
            used_by: "the operator `|>`".to_owned(),
        }
    );
    assert!(
        Dialect::builder("x", declaring(&[Symbol::PipeForward]))
            .extends(&ansi::dialect())
            .operator(
                OperatorLevel::Additive,
                Operator::infix(Symbol::PipeForward)
            )
            .build()
            .is_ok()
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .operator(OperatorLevel::Additive, Operator::infix(Symbol::Plus))),
        DialectError::DuplicateOperator {
            form: Symbol::Plus.into()
        }
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .operator(
                OperatorLevel::Additive,
                Operator::infix(Word::other("FROBNICATE"))
            )),
        DialectError::UndeclaredWord {
            word: Word::other("FROBNICATE"),
            used_by: "operator `FROBNICATE`".into()
        }
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .operator(
                OperatorLevel::Additive,
                Operator::prefix(Form::words([Keyword::Is, Keyword::Not]))
            )),
        DialectError::InvalidOperator {
            form: Form::words([Keyword::Is, Keyword::Not])
        }
    );
    assert_eq!(
        err(sampled().select_clause::<ansi::Select>(clause(
            "sample",
            after("nope"),
            private("Sample"),
            sample_rule()
        ))),
        DialectError::UnknownClause {
            clause: ClauseKey::from(name!("nope"))
        }
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .select_clause::<ansi::Select>(clause(
                "sample",
                Anchor::After(ansi::Having.into()),
                private("Sample"),
                sample_rule()
            ))),
        DialectError::UndeclaredWord {
            word: Word::other("SAMPLE"),
            used_by: "sample".into()
        }
    );
    assert_eq!(
        err(sampled().select_clause::<ansi::Select>(clause(
            "sample",
            Anchor::After(ansi::Having.into()),
            NodeRef::Role(Role::TableSource),
            sample_rule()
        ))),
        DialectError::RoleMisused {
            role: Role::TableSource,
            construct: "sample".into()
        }
    );
    assert_eq!(
        err(sampled().select_clause::<ansi::Select>(clause(
            "sample",
            Anchor::After(ansi::Having.into()),
            private("Sample"),
            spec::seq([spec::expr(), spec::word(Word::other("SAMPLE"))])
        ))),
        DialectError::RuleMustStartWithTerminal {
            construct: "sample".into()
        }
    );
    assert_eq!(
        err(sampled().select_clause::<ansi::Select>(clause(
            "sample",
            Anchor::After(ansi::Having.into()),
            private("Sample"),
            spec::seq([
                spec::word(Word::other("SAMPLE")),
                spec::token(name!("nope"))
            ])
        ))),
        DialectError::UnknownTokenForm {
            name: name!("nope")
        }
    );
    assert_eq!(
        err(sampled().select_clause::<ansi::Select>(clause(
            "sample",
            Anchor::After(ansi::Having.into()),
            private("Sample"),
            spec::seq([
                spec::word(Word::other("SAMPLE")),
                spec::list(spec::expr(), Symbol::Custom(", ".into()))
            ])
        ))),
        DialectError::InvalidSymbol {
            symbol: ", ".into()
        }
    );
    // A malformed clause or node name cannot be built at all.
    assert!(Name::new("Bad Name").is_err());
    assert!(NodeName::new("sample").is_err());
    // Same private node used twice.
    assert_eq!(
        err(sampled()
            .select_clause::<ansi::Select>(clause(
                "one",
                Anchor::After(ansi::Having.into()),
                private("Sample"),
                sample_rule()
            ))
            .select_clause::<ansi::Select>(clause(
                "two",
                Anchor::After(ansi::Having.into()),
                private("Sample"),
                spec::seq([
                    spec::word(Word::other("SAMPLE")),
                    spec::word(Word::other("TWO"))
                ])
            ))),
        DialectError::DuplicateName {
            what: Construct::Node,
            name: "Sample".into()
        }
    );
    // Two clauses that begin alike within the lookahead.
    assert_eq!(
        err(sampled()
            .select_clause::<ansi::Select>(clause(
                "one",
                Anchor::After(ansi::Having.into()),
                private("One"),
                sample_rule()
            ))
            .select_clause::<ansi::Select>(clause(
                "two",
                Anchor::After(ansi::Having.into()),
                private("Two"),
                sample_rule()
            ))),
        DialectError::AmbiguousForms {
            first: "two".into(),
            second: "one".into(), // slot order: the later clause sits nearer HAVING
            lookahead: "SAMPLE".into()
        }
    );
    // A clause cannot shadow a core clause.
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .select_clause::<ansi::Select>(clause(
                "again",
                Anchor::After(ansi::Having.into()),
                private("Again"),
                spec::seq([
                    spec::word(Keyword::Group),
                    spec::word(Keyword::By),
                    spec::expr()
                ])
            ))),
        DialectError::AmbiguousForms {
            first: "GroupBy".into(),
            second: "again".into(),
            lookahead: "GROUP BY".into()
        }
    );
    // But a longer form beginning with a core word is fine: `LIMIT BY`.
    assert!(
        Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .select_clause::<ansi::Select>(clause(
                "limit_by",
                Anchor::After(ansi::Limit.into()),
                private("LimitBy"),
                spec::seq([
                    spec::word(Word::other("LIMIT")),
                    spec::word(Keyword::By),
                    spec::expr()
                ])
            ))
            .build()
            .is_ok()
    );
    assert_eq!(
        err(Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .table_source(SourceSpec::new(
                name!("s"),
                private("S"),
                spec::token(name!("stage"))
            ))),
        DialectError::UnknownTokenForm {
            name: name!("stage")
        }
    );
    assert_eq!(
        err(Dialect::builder(
            "x",
            lexing_with(&[Symbol::At, Symbol::custom("#").unwrap()])
        )
        .extends(&ansi::dialect())
        .token_form(name!("stage"), Symbol::At)
        .token_form(name!("stage"), Symbol::custom("#").unwrap())),
        DialectError::DuplicateName {
            what: Construct::TokenForm,
            name: "stage".into()
        }
    );
    assert!(
        DialectError::UnknownLevel {
            level: name!("nope")
        }
        .to_string()
        .contains("`nope`")
    );
}

fn stage_source(name: &str, node: &str, form: &str) -> SourceSpec {
    SourceSpec::new(
        Name::new(name).unwrap(),
        NodeRef::Private(NodeName::new(node).unwrap()),
        spec::token(Name::new(form).unwrap()),
    )
}

#[test]
fn two_token_forms_with_one_prefix_collide_in_the_same_grammar_position() {
    let both = Dialect::builder("x", lexing_with(&[Symbol::At]))
        .extends(&ansi::dialect())
        .token_form(name!("stage"), Symbol::At)
        .token_form(name!("variable"), Symbol::At)
        .table_source(stage_source("stage_source", "StageSource", "stage"))
        .table_source(stage_source(
            "variable_source",
            "VariableSource",
            "variable",
        ))
        .build();
    // One `@word` token cannot say which; the message names the token, not a form.
    assert_eq!(
        both,
        Err(DialectError::AmbiguousForms {
            first: "stage_source".into(),
            second: "variable_source".into(),
            lookahead: "@<word>".into(),
        })
    );
}

#[test]
fn two_token_forms_with_one_prefix_in_different_positions_do_not_collide() {
    // `@stage` as a table, and `@variable value` as a clause after HAVING (D91).
    let dialect = Dialect::builder("x", lexing_with(&[Symbol::At]))
        .extends(&ansi::dialect())
        .token_form(name!("stage"), Symbol::At)
        .token_form(name!("variable"), Symbol::At)
        .table_source(stage_source("stage_source", "StageSource", "stage"))
        .select_clause::<ansi::Select>(ClauseSpec::new(
            name!("variable_clause"),
            Anchor::After(ansi::Having.into()),
            NodeRef::Private(node_name!("VariableClause")),
            spec::seq([spec::token(name!("variable")), spec::expr()]),
        ))
        .build();
    assert!(dialect.is_ok(), "{dialect:?}");
}

#[test]
fn a_token_form_prefix_matches_a_word_prefix_by_spelling() {
    // `Symbol::Custom("@")` and `Symbol::At` are the same spelling, as the lexer reads them.
    let custom_at = Symbol::Custom("@".into());
    assert!(
        Dialect::builder("x", lexing_with(std::slice::from_ref(&custom_at)))
            .extends(&ansi::dialect())
            .token_form(name!("stage"), Symbol::At)
            .build()
            .is_ok()
    );
    let both = Dialect::builder("x", lexing_with(&[Symbol::At]))
        .extends(&ansi::dialect())
        .token_form(name!("stage"), Symbol::At)
        .token_form(name!("variable"), custom_at)
        .table_source(stage_source("stage_source", "StageSource", "stage"))
        .table_source(stage_source(
            "variable_source",
            "VariableSource",
            "variable",
        ))
        .build();
    assert!(
        matches!(both, Err(DialectError::AmbiguousForms { .. })),
        "{both:?}"
    );
}

#[test]
fn a_word_prefix_that_can_never_work_fails_the_build() {
    use chronicle_authoring::lexical::WordPrefixConflict;
    assert_eq!(
        Dialect::builder("x", lexing_with(&[Symbol::Dot]))
            .extends(&ansi::dialect())
            .build(),
        Err(DialectError::InvalidWordPrefix {
            prefix: Symbol::Dot,
            conflict: WordPrefixConflict::CommonSymbol,
        })
    );
    let error = DialectError::InvalidWordPrefix {
        prefix: Symbol::Dot,
        conflict: WordPrefixConflict::CommonSymbol,
    };
    assert!(error.to_string().contains("`.` cannot be a word prefix"));
}

#[test]
fn a_string_prefix_pairing_unicode_escapes_with_backslash_quotes_fails_the_build() {
    use chronicle_authoring::lexical::{
        Escapes, StringContent, StringPrefix, StringPrefixConflict,
    };
    let ue = |escapes| StringPrefix::new("UE", StringContent::UnicodeEscapes, escapes).unwrap();
    let declaring = |prefix: StringPrefix| chronicle_authoring::lexical::LexicalConfig {
        string_prefixes: vec![prefix],
        ..ansi::dialect().lexical().clone()
    };
    let error = Dialect::builder("x", declaring(ue(Escapes::DoubledOrBackslash)))
        .extends(&ansi::dialect())
        .build()
        .unwrap_err();
    assert_eq!(
        error,
        DialectError::InvalidStringPrefix {
            prefix: ue(Escapes::DoubledOrBackslash),
            conflict: StringPrefixConflict::UnicodeEscapesWithBackslashQuotes,
        }
    );
    let message = error.to_string();
    for named in ["`UE`", "UnicodeEscapes", "DoubledOrBackslash"] {
        assert!(message.contains(named), "{message}");
    }
    assert!(
        Dialect::builder("x", declaring(ue(Escapes::Doubled)))
            .extends(&ansi::dialect())
            .build()
            .is_ok()
    );
}

/// `VACUUM [schema]`: a statement hook that needs one word.
#[derive(Debug)]
struct Vacuum;

impl chronicle_parser::hook::SyntaxHook for Vacuum {
    fn first_words(&self) -> chronicle_parser::hook::FirstWords {
        chronicle_parser::hook::FirstWords::word(Word::other("VACUUM"))
    }

    fn parse(
        &self,
        p: &mut chronicle_parser::hook::ParserApi<'_>,
    ) -> Result<(), chronicle_parser::hook::Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(&spec::Terminal::Word(Word::other("VACUUM")))
        })
    }
}

/// A dialect that extends nothing holds only what it registers (D74): its one word and its
/// one statement, and none of ANSI's words, operator levels or statement forms.
#[test]
fn a_dialect_with_no_base_holds_only_what_it_registers() {
    let vacuum = Dialect::builder("vacuum", ansi::dialect().lexical().clone())
        .non_reserved([Word::other("VACUUM")])
        .statement(Vacuum)
        .build()
        .unwrap();
    assert!(vacuum.words().is_declared("vacuum"));
    assert!(!vacuum.words().is_declared("select"));
    assert_eq!(vacuum.words().keyword_class("from"), None);
    assert!(vacuum.syntax().operators().levels().is_empty());
    assert!(vacuum.syntax().statement_forms().is_empty());
    assert!(vacuum.syntax().clauses_of::<ansi::Select>().is_empty());
    assert_eq!(vacuum.syntax().hooks().len(), 1);
    assert!(vacuum.parse("VACUUM").errors().is_empty());
    let queries = [
        "SELECT 1",
        "(SELECT 1)",
        "WITH a AS (SELECT 1) SELECT 2",
        "VACUUM; SELECT 1",
    ];
    for query in queries {
        assert!(!vacuum.parse(query).errors().is_empty(), "{query}");
    }
    // The same dialect over `ansi` parses them all.
    let extended = Dialect::builder("vacuum", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .non_reserved([Word::other("VACUUM")])
        .statement(Vacuum)
        .build()
        .unwrap();
    for source in queries.into_iter().chain(["VACUUM"]) {
        assert_eq!(extended.parse(source).errors(), [], "{source}");
    }
}

/// Every place's builder method registers the hook at that place.
#[test]
fn a_hook_is_registered_at_the_place_its_method_names() {
    use chronicle_parser::hook::{After, HookPlace, HookType};
    let base = || {
        Dialect::builder("vacuum", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .reserve([Word::other("VACUUM")])
    };
    let level = || Name::from(OperatorLevel::Unary);
    let having = || After(ansi::Having);
    let is_clause = |place: &HookPlace| {
        matches!(place, HookPlace::Clause { owner, at }
            if HookType::name(owner) == "Select" && *at == having().into())
    };
    let place = |builder: DialectBuilder| {
        let dialect = builder.build().unwrap();
        let registered = dialect
            .syntax()
            .hooks()
            .iter()
            .find(|slot| slot.name() == "Vacuum");
        registered.unwrap().place().clone()
    };
    assert!(is_clause(&place(
        base().clause::<ansi::Select>(Vacuum, having())
    )));
    for (builder, expected) in [
        (base().statement(Vacuum), HookPlace::Statement),
        (base().expression(Vacuum), HookPlace::Expression),
        (base().prefix(level(), Vacuum), HookPlace::Prefix(level())),
        (base().infix(level(), Vacuum), HookPlace::Infix(level())),
        (base().postfix(level(), Vacuum), HookPlace::Postfix(level())),
        (base().table_factor(Vacuum), HookPlace::TableFactor),
        (base().join(Vacuum), HookPlace::Join),
        (base().query_term(Vacuum), HookPlace::QueryTerm),
    ] {
        assert_eq!(place(builder), expected);
    }
    let batches = base()
        .separator(Separator::BatchLine(Word::other("VACUUM")))
        .build()
        .unwrap();
    assert_eq!(batches.syntax().separators().len(), 2);
}

/// A dialect whose node kinds do not fit the numbers above the core's fails `build()` with
/// `DialectError::TooManyNodeKinds`, never a saturated kind (M20-16).
#[test]
fn a_dialect_with_more_node_kinds_than_fit_fails_to_build() {
    let free = usize::from(u16::MAX - SyntaxKind::CORE_END) + 1;
    // `Big` and the `free - 1` nodes inside it take every number, so the hook does not fit.
    let nodes = (0..free - 1).map(|index| {
        let node = NodeName::new(&format!("N{index}")).unwrap();
        spec::node(NodeRef::Private(node), spec::word(Word::other("BIG")))
    });
    let big = FormSpec::new(
        name!("big"),
        NodeRef::Private(node_name!("Big")),
        spec::seq(std::iter::once(spec::word(Word::other("BIG"))).chain(nodes)),
    );
    let built = Dialect::builder("big", ansi::dialect().lexical().clone())
        .reserve([Word::other("BIG"), Word::other("VACUUM")])
        .statement_form(big)
        .statement(Vacuum)
        .build();
    assert!(
        matches!(built, Err(DialectError::TooManyNodeKinds { max }) if max == free),
        "{built:?}"
    );
}

/// The same dialect extending ANSI has ANSI's words, levels and statements too.
#[test]
fn a_dialect_that_extends_ansi_has_ansi_too() {
    let vacuum = Dialect::builder("vacuum", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .non_reserved([Word::other("VACUUM")])
        .statement(Vacuum)
        .build()
        .unwrap();
    assert!(vacuum.words().is_declared("vacuum"));
    assert_eq!(
        vacuum.words().keyword_class("select"),
        Some(KeywordClass::Reserved)
    );
    assert_eq!(
        vacuum.syntax().operators().levels().len(),
        ansi::dialect().syntax().operators().levels().len()
    );
    assert_eq!(
        vacuum.syntax().statement_forms().len(),
        ansi::dialect().syntax().statement_forms().len()
    );
    assert!(vacuum.parse("VACUUM").errors().is_empty());
    assert!(vacuum.parse("SELECT 1").errors().is_empty());
}

/// A dialect that extends nothing and registers no statement has nothing to parse (D74).
#[test]
fn a_dialect_with_no_base_and_no_statement_fails_to_build() {
    let empty = Dialect::builder("empty", ansi::dialect().lexical().clone())
        .non_reserved([Word::other("VACUUM")])
        .build();
    assert_eq!(empty, Err(DialectError::NoStatements));
    assert_eq!(
        DialectError::NoStatements.to_string(),
        "a dialect that extends no other dialect must register a statement or a query term"
    );
}

/// Each layer's validation comes out as a variant of the one `DialectError` (R3): the parser's
/// (a duplicate hook), the lexer's (an invalid word prefix) and authoring's own.
#[test]
fn every_layer_s_error_is_a_variant_of_dialect_error() {
    let parser = Dialect::builder("x", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .non_reserved([Word::other("VACUUM")])
        .statement(Vacuum)
        .statement(Vacuum)
        .build();
    assert!(
        matches!(&parser, Err(DialectError::DuplicateHook { hook }) if hook == "Vacuum"),
        "{parser:?}"
    );
    let lexer = Dialect::builder("x", lexing_with(&[Symbol::Dot]))
        .extends(&ansi::dialect())
        .build();
    assert_eq!(
        lexer,
        Err(DialectError::InvalidWordPrefix {
            prefix: Symbol::Dot,
            conflict: chronicle_authoring::lexical::WordPrefixConflict::CommonSymbol,
        })
    );
    let authoring = Dialect::builder(" ", ansi::dialect().lexical().clone())
        .extends(&ansi::dialect())
        .build();
    assert_eq!(authoring, Err(DialectError::EmptyName));
}

#[test]
fn a_dialect_is_cheap_to_clone_and_crosses_threads() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Dialect>();
    assert_send_sync::<DialectBuilder>();
    assert_send_sync::<DialectError>();
    let dialect = ansi::dialect();
    let name = std::thread::spawn({
        let dialect = dialect.clone();
        move || dialect.name().to_owned()
    })
    .join()
    .unwrap();
    assert_eq!(name, "ansi");
}

/// A dialect that extends `ansi` has its literal words, and says of each what it means or drops it.
#[test]
fn literal_word_mistakes_are_rejected_with_a_message_that_names_them() {
    let over_ansi = |change: fn(DialectBuilder) -> DialectBuilder| {
        let ansi = ansi::dialect();
        change(Dialect::builder("x", ansi.lexical().clone()).extends(&ansi)).build()
    };
    let error = |change| over_ansi(change).unwrap_err();

    let undeclared = error(|b| b.literal_words(LiteralMeaning::Null, [Word::other("NOTHING")]));
    assert_eq!(
        undeclared,
        DialectError::UndeclaredWord {
            word: Word::other("NOTHING"),
            used_by: "a literal word".to_owned(),
        }
    );
    let conflict = error(|b| b.literal_words(LiteralMeaning::Call, [Keyword::Null]));
    assert_eq!(
        conflict,
        DialectError::ConflictingLiteralWord {
            word: Keyword::Null.into(),
            first: LiteralMeaning::Null,
            second: LiteralMeaning::Call,
        }
    );
    assert!(conflict.to_string().contains("`NULL`"), "{conflict}");
    let unknown = error(|b| b.without_literal_words([Keyword::User]));
    assert_eq!(
        unknown,
        DialectError::UnknownLiteralWord {
            word: Keyword::User.into(),
        }
    );
    assert!(unknown.to_string().contains("`USER`"), "{unknown}");

    assert!(over_ansi(|b| b.without_literal_words([Keyword::CurrentPath])).is_ok());
}

#[test]
fn a_dialect_replaces_a_hook_it_inherits_and_no_other() {
    let start = || {
        Dialect::builder("x", ansi::dialect().lexical().clone())
            .extends(&ansi::dialect())
            .non_reserved([Word::other("VACUUM")])
    };
    let dialect = start().replace::<ansi::Drop>(Vacuum).build().unwrap();
    assert!(!dialect.parse("DROP TABLE t").errors().is_empty());
    assert!(ansi::dialect().parse("DROP TABLE t").errors().is_empty());

    let absent = start().replace::<Vacuum>(ansi::Drop).build();
    assert_eq!(
        absent,
        Err(DialectError::NothingToReplace {
            replaced: std::any::type_name::<Vacuum>().into(),
            by: std::any::type_name::<ansi::Drop>().into(),
        })
    );
    let alone = Dialect::builder("x", ansi::dialect().lexical().clone())
        .non_reserved([Word::other("VACUUM")])
        .replace::<ansi::Drop>(Vacuum)
        .build();
    assert!(
        matches!(&alone, Err(DialectError::NothingToReplace { .. })),
        "{alone:?}"
    );
}
