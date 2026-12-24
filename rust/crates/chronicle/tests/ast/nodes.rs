//! Every statement `ansi`'s grammar parses lowers to its own node, with its effect (D23).

use super::*;

fn one(sql: &str) -> Statement {
    let parsed = parse(sql, &ansi::dialect());
    assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
    let mut statements = lower(&parsed, ansi::dialect().name_rules(), a_file());
    assert_eq!(statements.len(), 1, "{sql}");
    statements.remove(0)
}

/// The one statement of `sql`, as the node `$variant`.
macro_rules! node {
    ($variant:ident, $sql:expr) => {
        match one($sql) {
            Statement::$variant(node) => node,
            other => panic!("{}: {other:?}", $sql),
        }
    };
}

fn query(sql: &str) -> Query {
    *node!(Query, sql)
}

fn expr(text: &str) -> Expr {
    let QueryBody::Select(select) = query(&format!("SELECT {text}")).body else {
        panic!("{text}");
    };
    match select.items.value.as_slice() {
        [SelectItem::Expr { expr, alias: None }] => expr.clone(),
        other => panic!("{text}: {other:?}"),
    }
}

fn text<'a>(sql: &'a str, loc: &Loc) -> &'a str {
    &sql[usize::from(loc.0.range.start())..usize::from(loc.0.range.end())]
}

fn names(idents: &[Ident]) -> Vec<&str> {
    idents.iter().map(|ident| ident.value.as_str()).collect()
}

fn value(value: &ValueOrDefault) -> Option<&Expr> {
    match value {
        ValueOrDefault::Expr(expr) => Some(expr),
        ValueOrDefault::Default(_) => None,
    }
}

fn tables(items: &[FromItem]) -> Vec<&str> {
    items
        .iter()
        .map(|item| match &item.table.source {
            TableSource::Name(name) => name.written.as_str(),
            other => panic!("{other:?}"),
        })
        .collect()
}

/// The write a statement does: the tables, how, and what feeds them.
fn write_of(statement: &Statement) -> Write<'_> {
    match statement.effect() {
        Effect::Write(write) => write,
        other => panic!("not a write: {other:?}"),
    }
}

#[test]
fn an_insert_keeps_its_columns_rows_and_returning() {
    let sql = "INSERT INTO s.t (a, b) VALUES (1, DEFAULT), (2, c + 1) RETURNING a, b";
    let insert = node!(Insert, sql);
    assert_eq!(insert.target.table.written, "s.t");
    assert_eq!(insert.target.alias, None);
    assert_eq!(names(&insert.columns), ["a", "b"]);
    let InsertSource::Query(source) = &insert.source else {
        panic!("{:?}", insert.source);
    };
    let QueryBody::Values(values) = &source.body else {
        panic!("{:?}", source.body);
    };
    assert_eq!(text(sql, &values.loc), "VALUES (1, DEFAULT), (2, c + 1)");
    let rows: Vec<Vec<_>> = values
        .rows
        .iter()
        .map(|row| row.iter().map(value).collect())
        .collect();
    let (first, second, sum) = (expr("1"), expr("2"), expr("c + 1"));
    assert_eq!(
        rows,
        [vec![Some(&first), None], vec![Some(&second), Some(&sum)]]
    );
    let ValueOrDefault::Default(loc) = &values.rows[0][1] else {
        panic!("{:?}", values.rows);
    };
    assert_eq!(text(sql, loc), "DEFAULT");
    let returning = insert.returning.as_ref().unwrap();
    assert_eq!(text(sql, &returning.loc), "RETURNING a, b");
    assert_eq!(returning.value.len(), 2);
    assert!(insert.not_checked.is_empty());
    assert_eq!(text(sql, &insert.loc), sql);

    let statement = Statement::Insert(insert.clone());
    let write = write_of(&statement);
    assert_eq!(write.kind, WriteKind::Insert);
    assert_eq!(write.targets, [&insert.target.table]);
    assert_eq!(
        write.feeds,
        Feeds::Query {
            columns: &insert.columns,
            query: source,
        }
    );
}

#[test]
fn an_insert_takes_a_query_or_defaults() {
    for sql in [
        "INSERT INTO t SELECT a FROM u",
        "INSERT INTO t (SELECT a FROM u)",
    ] {
        let insert = node!(Insert, sql);
        assert_eq!(
            insert.source,
            InsertSource::Query(Box::new(query("SELECT a FROM u"))),
            "{sql}"
        );
    }
    let statement = one("INSERT INTO t DEFAULT VALUES");
    assert!(
        matches!(&statement, Statement::Insert(insert) if insert.source == InsertSource::DefaultValues)
    );
    assert_eq!(write_of(&statement).feeds, Feeds::None);
}

#[test]
fn an_update_keeps_its_assignments_tables_and_condition() {
    let sql = "UPDATE t AS x SET a = DEFAULT, x.b = b + 1 FROM u, v WHERE x.a = u.a RETURNING a";
    let update = node!(Update, sql);
    assert_eq!(update.target.table.written, "t");
    let alias = update.target.alias.as_ref().unwrap();
    assert_eq!(
        (alias.value.value.as_str(), text(sql, &alias.loc)),
        ("x", "AS x")
    );
    let assigned: Vec<_> = update
        .assignments
        .iter()
        .map(|assignment| {
            (
                assignment.column.written.as_str(),
                value(&assignment.value).cloned(),
                text(sql, &assignment.loc),
            )
        })
        .collect();
    assert_eq!(
        assigned,
        [
            ("a", None, "a = DEFAULT"),
            ("x.b", Some(expr("b + 1")), "x.b = b + 1"),
        ]
    );
    assert_eq!(tables(&update.from), ["u", "v"]);
    assert_eq!(
        update.where_clause.as_ref().unwrap().value,
        expr("x.a = u.a")
    );
    assert_eq!(update.returning.as_ref().unwrap().value.len(), 1);

    let statement = Statement::Update(update.clone());
    let write = write_of(&statement);
    assert_eq!(write.kind, WriteKind::Update);
    assert_eq!(write.targets, [&update.target.table]);
    assert_eq!(
        write.feeds,
        Feeds::Assignments {
            assignments: &update.assignments,
            from: &update.from,
        }
    );
    // An alias needs no `AS`.
    let bare = "UPDATE t x SET a = 1";
    let alias = node!(Update, bare).target.alias.unwrap();
    assert_eq!(text(bare, &alias.loc), "x");
}

#[test]
fn a_delete_keeps_its_tables_and_condition() {
    let sql = "DELETE FROM t x USING u, v WHERE x.a = u.a RETURNING a + 1";
    let delete = node!(Delete, sql);
    assert_eq!(delete.target.table.written, "t");
    assert_eq!(delete.target.alias.as_ref().unwrap().value.value, "x");
    assert_eq!(tables(&delete.using), ["u", "v"]);
    assert_eq!(
        delete.where_clause.as_ref().unwrap().value,
        expr("x.a = u.a")
    );
    assert_eq!(
        delete.returning.as_ref().unwrap().value,
        [SelectItem::Expr {
            expr: expr("a + 1"),
            alias: None
        }]
    );
    let statement = Statement::Delete(delete);
    let write = write_of(&statement);
    assert_eq!((write.kind, write.feeds), (WriteKind::Delete, Feeds::None));
    assert_eq!(write.targets[0].written, "t");
}

#[test]
fn a_merge_keeps_every_branch() {
    let sql = "MERGE INTO t AS x USING u ON x.a = u.a \
               WHEN MATCHED AND u.b > 1 THEN UPDATE SET a = 1 \
               WHEN MATCHED THEN DELETE \
               WHEN NOT MATCHED BY TARGET THEN INSERT (a, b) VALUES (1, DEFAULT) \
               WHEN NOT MATCHED BY SOURCE THEN DELETE \
               WHEN NOT MATCHED THEN INSERT ROW \
               WHEN NOT MATCHED THEN INSERT DEFAULT VALUES";
    let merge = node!(Merge, sql);
    assert_eq!(merge.target.table.written, "t");
    assert_eq!(merge.target.alias.as_ref().unwrap().value.value, "x");
    assert!(matches!(&merge.source.source, TableSource::Name(name) if name.written == "u"));
    assert_eq!(merge.on, expr("x.a = u.a"));
    let matches: Vec<_> = merge.whens.iter().map(|w| (w.negated, w.by)).collect();
    assert_eq!(
        matches,
        [
            (false, None),
            (false, None),
            (true, Some(MergeSide::Target)),
            (true, Some(MergeSide::Source)),
            (true, None),
            (true, None),
        ]
    );
    let conditions: Vec<_> = merge.whens.iter().map(|w| w.condition.clone()).collect();
    assert_eq!(conditions[0], Some(expr("u.b > 1")));
    assert!(conditions[1..].iter().all(Option::is_none));
    let actions: Vec<_> = merge.whens.iter().map(|w| &w.action).collect();
    let [
        MergeAction::Update(assignments),
        MergeAction::Delete,
        MergeAction::Insert { columns, source },
        MergeAction::Delete,
        MergeAction::Insert {
            source: MergeInsertSource::Row,
            ..
        },
        MergeAction::Insert {
            source: MergeInsertSource::DefaultValues,
            ..
        },
    ] = actions.as_slice()
    else {
        panic!("{actions:?}");
    };
    assert_eq!(assignments[0].column.written, "a");
    assert_eq!(names(columns), ["a", "b"]);
    assert!(matches!(source, MergeInsertSource::Values(values) if values.rows[0].len() == 2));

    let statement = Statement::Merge(merge.clone());
    let write = write_of(&statement);
    assert_eq!(write.kind, WriteKind::Merge);
    assert_eq!(write.targets, [&merge.target.table]);
    assert_eq!(
        write.feeds,
        Feeds::Merge {
            source: &merge.source,
            whens: &merge.whens,
        }
    );
}

/// The grammar takes any table reference after `MERGE INTO`; only a named table can be changed.
#[test]
fn a_merge_into_a_subquery_is_kept_whole() {
    let statement = one("MERGE INTO (SELECT 1) x USING u ON a = b WHEN MATCHED THEN DELETE");
    let Statement::NotChecked(part) = &statement else {
        panic!("{statement:?}");
    };
    assert_eq!(
        part.reason,
        NotCheckedReason::UnexpectedShape(UnexpectedShape {
            node: SyntaxKind::MergeStatement,
            expected: ExpectedPart::Node(SyntaxKind::Path),
        })
    );
    assert_eq!(
        statement.effect(),
        Effect::Unknown(UnknownEffect::NotChecked)
    );
}

#[test]
fn a_statement_with_a_syntax_error_has_no_known_effect() {
    let parsed = parse("DELETE FROM", &ansi::dialect());
    let statements = lower(&parsed, ansi::dialect().name_rules(), a_file());
    assert_eq!(
        statements[0].effect(),
        Effect::Unknown(UnknownEffect::SyntaxError)
    );
}

#[test]
fn a_query_reads() {
    assert_eq!(one("SELECT 1").effect(), Effect::Read);
}

#[test]
fn a_create_table_keeps_its_options_columns_and_constraints() {
    let sql = "CREATE OR REPLACE TEMP TABLE IF NOT EXISTS s.t (\
               a int NOT NULL PRIMARY KEY, b numeric(10,2) NULL UNIQUE DEFAULT (1), c, \
               d int REFERENCES u (x, y) CHECK ((d > 0)), \
               CONSTRAINT pk PRIMARY KEY (a, b), UNIQUE (b), \
               FOREIGN KEY (a, b) REFERENCES s.u (x, y), CHECK (a > 1))";
    let create = node!(CreateTable, sql);
    assert!(create.or_replace && create.temporary && create.if_not_exists);
    assert_eq!(create.name.written, "s.t");
    assert_eq!(create.body, TableBody::Columns);
    assert!(create.not_checked.is_empty());
    let columns: Vec<_> = create
        .columns
        .iter()
        .map(|column| {
            (
                column.name.value.as_str(),
                column.data_type.as_ref().map(|t| t.written.as_str()),
                column.constraints.iter().map(|c| &c.kind).collect(),
            )
        })
        .collect();
    use ColumnConstraintKind as Kind;
    let at = |value, loc: &Loc| Located {
        value,
        loc: loc.clone(),
    };
    let default = Kind::Default(at(expr("1"), &create.loc));
    let check = Kind::Check(at(expr("d > 0"), &create.loc));
    let references = &create.columns[3].constraints[0].kind;
    assert_eq!(
        columns,
        [
            (
                "a",
                Some("INT"),
                Vec::from([&Kind::NotNull, &Kind::PrimaryKey])
            ),
            (
                "b",
                Some("NUMERIC(10, 2)"),
                vec![&Kind::Null, &Kind::Unique, &default]
            ),
            ("c", None, vec![]),
            ("d", Some("INT"), vec![references, &check]),
        ]
    );
    let Kind::References(References { table, columns }) = references else {
        panic!("{references:?}");
    };
    assert_eq!(
        (table.written.as_str(), names(columns)),
        ("u", vec!["x", "y"])
    );
    // The place of an expression is what is written, its own brackets included.
    let (Kind::Default(default), Kind::Check(check)) = (
        &create.columns[1].constraints[2].kind,
        &create.columns[3].constraints[1].kind,
    ) else {
        panic!("{:?}", create.columns);
    };
    assert_eq!(
        (text(sql, &default.loc), text(sql, &check.loc)),
        ("(1)", "(d > 0)")
    );

    let [primary, unique, foreign, check] = create.constraints.as_slice() else {
        panic!("{:?}", create.constraints);
    };
    assert_eq!(
        primary.name.as_ref().map(|name| name.value.as_str()),
        Some("pk")
    );
    assert_eq!(unique.name, None);
    assert!(matches!(&primary.kind, TableConstraintKind::PrimaryKey(c) if names(c) == ["a", "b"]));
    assert!(matches!(&unique.kind, TableConstraintKind::Unique(c) if names(c) == ["b"]));
    assert!(matches!(
        &foreign.kind,
        TableConstraintKind::ForeignKey { columns, references }
            if names(columns) == ["a", "b"]
                && references.table.written == "s.u"
                && names(&references.columns) == ["x", "y"]
    ));
    assert!(
        matches!(&check.kind, TableConstraintKind::Check(condition) if condition.value == expr("a > 1"))
    );
    assert_eq!(
        Statement::CreateTable(create).effect(),
        Effect::SchemaChange
    );
}

#[test]
fn a_create_table_without_options_has_none() {
    let create = node!(CreateTable, "CREATE TABLE t AS SELECT 1");
    assert!(!create.or_replace && !create.temporary && !create.if_not_exists);
    assert_eq!(create.body, TableBody::Query(Box::new(query("SELECT 1"))));
    // The rows it stores do not make it a write: a statement has one effect.
    assert_eq!(
        Statement::CreateTable(create).effect(),
        Effect::SchemaChange
    );
}

#[test]
fn a_views_query_is_the_query_on_its_own() {
    for (sql, select) in [
        ("CREATE VIEW v AS SELECT a FROM t", "SELECT a FROM t"),
        ("CREATE VIEW v AS (SELECT a FROM t)", "SELECT a FROM t"),
        (
            "CREATE VIEW v AS WITH c AS (SELECT 1) SELECT * FROM c ORDER BY 1",
            "WITH c AS (SELECT 1) SELECT * FROM c ORDER BY 1",
        ),
    ] {
        assert_eq!(*node!(CreateView, sql).query, query(select), "{sql}");
    }
    let view = node!(
        CreateView,
        "CREATE OR REPLACE TEMPORARY VIEW IF NOT EXISTS s.v (a, b) AS SELECT 1, 2"
    );
    assert!(view.or_replace && view.temporary && view.if_not_exists && !view.materialized);
    assert_eq!(view.name.written, "s.v");
    let columns: Vec<_> = view.columns.iter().map(|c| c.name.value.as_str()).collect();
    assert_eq!(columns, ["a", "b"]);
    assert_eq!(Statement::CreateView(view).effect(), Effect::SchemaChange);
}

/// `ansi`'s grammar reads a view's columns as a table's, so it takes a view with no query and one
/// with constraints.
#[test]
fn a_view_with_no_query_or_with_constraints_is_kept_whole() {
    for (sql, expected) in [
        ("CREATE VIEW v (a)", ExpectedPart::Token(Keyword::As.into())),
        (
            "CREATE VIEW v (a, PRIMARY KEY (a)) AS SELECT 1",
            ExpectedPart::Node(SyntaxKind::ColumnDef),
        ),
    ] {
        let statement = one(sql);
        let Statement::NotChecked(part) = &statement else {
            panic!("{sql}: {statement:?}");
        };
        let node = SyntaxKind::CreateStatement;
        assert_eq!(
            part.reason,
            NotCheckedReason::UnexpectedShape(UnexpectedShape { node, expected }),
            "{sql}"
        );
    }
}

#[test]
fn an_alter_table_keeps_every_action() {
    let sql = "ALTER TABLE IF EXISTS s.t ADD COLUMN a int NOT NULL, ADD CONSTRAINT pk PRIMARY KEY (a), \
               DROP COLUMN IF EXISTS b CASCADE, DROP c, RENAME TO u, RENAME COLUMN d TO e, \
               RENAME f TO g, ALTER COLUMN h SET DATA TYPE numeric(10,2)";
    let alter = node!(AlterTable, sql);
    assert!(alter.if_exists);
    assert_eq!(alter.name.written, "s.t");
    let [
        AlterAction::AddColumn(column),
        AlterAction::AddConstraint(constraint),
        AlterAction::DropColumn {
            if_exists: true,
            column: b,
            behavior: Some(DropBehavior::Cascade),
        },
        AlterAction::DropColumn {
            if_exists: false,
            column: c,
            behavior: None,
        },
        AlterAction::RenameTable(u),
        AlterAction::RenameColumn { from: d, to: e },
        AlterAction::RenameColumn { from: f, to: g },
        AlterAction::SetColumnType {
            column: h,
            data_type,
        },
    ] = alter.actions.as_slice()
    else {
        panic!("{:?}", alter.actions);
    };
    assert_eq!(column.name.value, "a");
    assert_eq!(column.constraints[0].kind, ColumnConstraintKind::NotNull);
    assert!(matches!(
        constraint.kind,
        TableConstraintKind::PrimaryKey(_)
    ));
    let idents = [b, c, u, d, e, f, g, h].map(|ident| ident.value.as_str());
    assert_eq!(idents, ["b", "c", "u", "d", "e", "f", "g", "h"]);
    assert_eq!(data_type.written, "NUMERIC(10, 2)");
    assert_eq!(Statement::AlterTable(alter).effect(), Effect::SchemaChange);
}

#[test]
fn a_drop_keeps_its_kind_objects_and_behavior() {
    for (sql, kind) in [
        ("DROP TABLE a, s.b", ObjectKind::Table),
        ("DROP VIEW a, s.b", ObjectKind::View),
        ("DROP SCHEMA a, s.b", ObjectKind::Schema),
        ("DROP INDEX a, s.b", ObjectKind::Index),
    ] {
        let drop = node!(Drop, sql);
        let objects: Vec<_> = drop
            .objects
            .iter()
            .map(|object| match object {
                ObjectRef::Named { kind, name } => (kind.clone(), name.written.as_str()),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(objects, [(kind.clone(), "a"), (kind, "s.b")], "{sql}");
        assert!(!drop.if_exists);
        assert_eq!(drop.behavior, None);
        assert_eq!(Statement::Drop(drop).effect(), Effect::SchemaChange);
    }
    let drop = node!(Drop, "DROP TABLE IF EXISTS a RESTRICT");
    assert!(drop.if_exists);
    assert_eq!(drop.behavior, Some(DropBehavior::Restrict));
}

/// An option a dialect's hook adds to a core statement or constraint is kept beside what is known.
#[test]
fn what_a_dialect_adds_to_a_core_statement_is_kept_beside_it() {
    /// `CREATE FASTX TABLE t (a REFERENCES u SOMEHOWX) OPTIONX EXTRAX`, as the core node.
    #[derive(Debug)]
    struct Make;
    impl SyntaxHook for Make {
        fn first_words(&self) -> FirstWords {
            FirstWords::word(Keyword::Create).then(Terminal::Word(Word::other("FASTX")))
        }
        fn core_kind(&self) -> Option<SyntaxKind> {
            Some(SyntaxKind::CreateStatement)
        }
        fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
            use chronicle::spec::NamePosition;
            let word = |text| Terminal::Word(Word::other(text));
            p.wrap(SyntaxKind::CreateStatement, |p| {
                p.expect(&Keyword::Create.into())?;
                p.expect(&word("FASTX"))?;
                p.expect(&Keyword::Table.into())?;
                p.define_path(NamePosition::Table)?;
                p.expect(&Terminal::Symbol(Symbol::LParen))?;
                p.wrap(SyntaxKind::ColumnDef, |p| {
                    p.define_name(NamePosition::Column)?;
                    p.wrap(SyntaxKind::Constraint, |p| {
                        p.expect(&Keyword::References.into())?;
                        p.name_path(NamePosition::Table)?;
                        p.expect(&word("SOMEHOWX"))
                    })
                })?;
                p.expect(&Terminal::Symbol(Symbol::RParen))?;
                p.expect(&word("OPTIONX"))?;
                p.expect(&word("EXTRAX"))
            })
        }
    }
    let dialect = over_ansi("made", ansi::dialect().lexical().clone())
        .reserve(["FASTX", "SOMEHOWX", "OPTIONX", "EXTRAX"].map(Word::other))
        .statement(Make)
        .build()
        .unwrap();
    let sql = "CREATE FASTX TABLE t (a REFERENCES u SOMEHOWX) OPTIONX EXTRAX";
    let parsed = parse(sql, &dialect);
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    let statements = lower(&parsed, dialect.name_rules(), a_file());
    let [Statement::CreateTable(create)] = statements.as_slice() else {
        panic!("{statements:?}");
    };
    let kept = |parts: &[NotChecked]| -> Vec<String> {
        parts.iter().map(|p| text(sql, &p.loc).to_owned()).collect()
    };
    assert_eq!(kept(&create.not_checked), ["FASTX", "OPTIONX EXTRAX"]);
    let constraint = &create.columns[0].constraints[0];
    assert!(
        matches!(&constraint.kind, ColumnConstraintKind::References(r) if r.table.written == "u")
    );
    assert_eq!(kept(&constraint.not_checked), ["SOMEHOWX"]);
    let looked_for = |part: &NotChecked| match part.reason {
        NotCheckedReason::UnexpectedShape(shape) => (shape.node, shape.expected),
        _ => panic!("{part:?}"),
    };
    let makes = ExpectedPart::OneOf(&[
        KnownToken::Keyword(Keyword::Table),
        KnownToken::Word(KnownWord::View),
    ]);
    assert_eq!(
        looked_for(&create.not_checked[0]),
        (SyntaxKind::CreateStatement, makes)
    );
    assert_eq!(
        looked_for(&create.not_checked[1]),
        (SyntaxKind::CreateStatement, ExpectedPart::End)
    );
    assert_eq!(
        looked_for(&constraint.not_checked[0]),
        (SyntaxKind::Constraint, ExpectedPart::End)
    );
}

/// A core node without a part its kind needs is kept whole as that kind of statement.
#[test]
fn a_create_table_without_a_name_is_kept_whole_as_not_checked() {
    /// `CREATE NAMELESSX TABLE`, as the core node.
    #[derive(Debug)]
    struct Nameless;
    impl SyntaxHook for Nameless {
        fn first_words(&self) -> FirstWords {
            FirstWords::word(Keyword::Create).then(Terminal::Word(Word::other("NAMELESSX")))
        }
        fn core_kind(&self) -> Option<SyntaxKind> {
            Some(SyntaxKind::CreateStatement)
        }
        fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
            p.wrap(SyntaxKind::CreateStatement, |p| {
                p.expect(&Keyword::Create.into())?;
                p.expect(&Terminal::Word(Word::other("NAMELESSX")))?;
                p.expect(&Keyword::Table.into())
            })
        }
    }
    let dialect = over_ansi("nameless", ansi::dialect().lexical().clone())
        .reserve([Word::other("NAMELESSX")])
        .statement(Nameless)
        .build()
        .unwrap();
    let sql = "CREATE NAMELESSX TABLE";
    let parsed = parse(sql, &dialect);
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    let statements = lower(&parsed, dialect.name_rules(), a_file());
    let [Statement::NotChecked(part)] = statements.as_slice() else {
        panic!("{statements:?}");
    };
    assert_eq!(
        part.reason,
        NotCheckedReason::UnexpectedShape(UnexpectedShape {
            node: SyntaxKind::CreateStatement,
            expected: ExpectedPart::Node(SyntaxKind::Path),
        })
    );
    assert_eq!(text(sql, &part.loc), sql);
    assert_eq!(part.tokens, ["CREATE", "NAMELESSX", "TABLE"]);
}

#[test]
fn a_dialects_materialized_view_is_a_materialized_view() {
    /// `CREATE MATERIALIZED VIEW v AS <query>`, or `... TABLE t`, as the core node.
    #[derive(Debug)]
    struct Materialize;
    impl SyntaxHook for Materialize {
        fn first_words(&self) -> FirstWords {
            FirstWords::word(Keyword::Create).then(Terminal::Word(Word::other("MATERIALIZED")))
        }
        fn core_kind(&self) -> Option<SyntaxKind> {
            Some(SyntaxKind::CreateStatement)
        }
        fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
            use chronicle::spec::NamePosition;
            p.wrap(SyntaxKind::CreateStatement, |p| {
                p.expect(&Keyword::Create.into())?;
                p.expect(&Terminal::Word(Word::other("MATERIALIZED")))?;
                if p.eat(&Keyword::Table.into())? {
                    return p.define_path(NamePosition::Table);
                }
                p.expect(&Terminal::Word(Word::other("VIEW")))?;
                p.define_path(NamePosition::Table)?;
                p.expect(&Keyword::As.into())?;
                p.query()
            })
        }
    }
    let dialect = over_ansi("materialize", ansi::dialect().lexical().clone())
        .reserve([Word::other("MATERIALIZED")])
        .statement(Materialize)
        .build()
        .unwrap();
    let lowered = |sql: &str| {
        let parsed = parse(sql, &dialect);
        assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
        lower(&parsed, dialect.name_rules(), a_file()).remove(0)
    };

    let Statement::CreateView(view) = lowered("CREATE MATERIALIZED VIEW v AS SELECT a") else {
        panic!("not a view");
    };
    assert!(view.materialized);
    assert!(view.not_checked.is_empty(), "{:?}", view.not_checked);

    // Before anything else the word means nothing known, so it is kept.
    let Statement::CreateTable(table) = lowered("CREATE MATERIALIZED TABLE t") else {
        panic!("not a table");
    };
    assert_eq!(table.not_checked[0].tokens, ["MATERIALIZED"]);
}
