//! The nodes no core grammar builds: each has an effect and is reached by both visitors. They are
//! built here by hand, as a dialect's lowering will build them (M20-07).

use super::*;
use chronicle::Span;

fn loc() -> Loc {
    Loc(Span {
        file: a_file(),
        range: <_>::default(),
    })
}

fn ident(value: &str) -> Ident {
    Ident {
        value: value.to_owned(),
        quote: Quote::Unquoted,
        loc: loc(),
    }
}

fn name(value: &str) -> ObjectName {
    ObjectName {
        qualifiers: Vec::new(),
        name: ident(value),
        written: value.to_owned(),
        loc: loc(),
    }
}

fn column(value: &str) -> Expr {
    Expr {
        kind: ExprKind::Column(name(value)),
        loc: loc(),
    }
}

fn data_type(written: &str) -> TypeName {
    TypeName {
        written: written.to_owned(),
        loc: loc(),
    }
}

fn part(text: &str) -> NotChecked {
    NotChecked {
        reason: NotCheckedReason::UnexpectedShape(UnexpectedShape {
            node: SyntaxKind::Path,
            expected: ExpectedPart::End,
        }),
        tokens: vec![text.to_owned()],
        loc: loc(),
    }
}

fn literal(written: &str) -> Literal {
    Literal {
        kind: LiteralKind::String,
        written: written.to_owned(),
        uescape: None,
    }
}

fn located<T>(value: T) -> Located<T> {
    Located { value, loc: loc() }
}

fn query_of(body: QueryBody) -> Query {
    Query {
        with: None,
        body,
        order_by: None,
        limit: None,
        fetch: None,
        loc: loc(),
    }
}

fn values(columns: &[&str]) -> QueryBody {
    let row = columns
        .iter()
        .map(|value| ValueOrDefault::Expr(column(value)));
    QueryBody::Values(Values {
        rows: vec![row.collect()],
        loc: loc(),
    })
}

fn named(kind: ObjectKind, value: &str) -> ObjectRef {
    ObjectRef::Named {
        kind,
        name: name(value),
    }
}

/// Every leaf the visitor meets, in order, named by the method that met it.
#[derive(Default)]
struct Seen(Vec<String>);

impl Seen {
    fn name(&mut self, method: &str, name: &ObjectName) {
        self.0.push(format!("{method} {}", name.name.value));
    }
}

impl Visit for Seen {
    fn visit_table_name(&mut self, table: &ObjectName) {
        self.name("table", table);
    }
    fn visit_column(&mut self, column: &ObjectName) {
        self.name("column", column);
    }
    fn visit_function_name(&mut self, function: &ObjectName) {
        self.name("function", function);
    }
    fn visit_object_name(&mut self, object: &ObjectName) {
        self.name("object", object);
    }
    fn visit_column_name(&mut self, column: &Ident) {
        self.0.push(format!("column_name {}", column.value));
    }
    fn visit_ident(&mut self, ident: &Ident) {
        self.0.push(format!("ident {}", ident.value));
    }
    fn visit_type_name(&mut self, data_type: &TypeName) {
        self.0.push(format!("type {}", data_type.written));
    }
    fn visit_literal(&mut self, literal: &Literal) {
        self.0.push(format!("literal {}", literal.written));
    }
    fn visit_not_checked(&mut self, part: &NotChecked) {
        self.0.push(format!("part {}", part.tokens[0]));
    }
}

/// Adds a `!` to every leaf.
struct Mark;

impl VisitMut for Mark {
    fn visit_ident(&mut self, ident: &mut Ident) {
        ident.value.push('!');
    }
    fn visit_type_name(&mut self, data_type: &mut TypeName) {
        data_type.written.push('!');
    }
    fn visit_literal(&mut self, literal: &mut Literal) {
        literal.written.push('!');
    }
    fn visit_not_checked(&mut self, part: &mut NotChecked) {
        part.tokens[0].push('!');
    }
}

/// Both visitors reach exactly `leaves`, in order.
#[track_caller]
fn assert_reaches(mut statement: Statement, leaves: &[&str]) {
    let mut seen = Seen::default();
    seen.visit_statement(&statement);
    assert_eq!(seen.0, leaves);
    let before = statement.clone();
    Mark.visit_statement(&mut statement);
    assert_ne!(statement, before);
    let mut seen = Seen::default();
    seen.visit_statement(&statement);
    let marked: Vec<String> = leaves.iter().map(|leaf| format!("{leaf}!")).collect();
    assert_eq!(seen.0, marked);
}

#[track_caller]
fn assert_changes_schema(statement: Statement, leaves: &[&str]) {
    assert_eq!(statement.effect(), Effect::SchemaChange);
    assert_reaches(statement, leaves);
}

#[test]
fn a_truncate_writes_every_table() {
    let statement = Statement::Truncate(Truncate {
        tables: vec![name("a"), name("b")],
        behavior: Some(DropBehavior::Cascade),
        not_checked: vec![part("RESTART")],
        loc: loc(),
    });
    let Effect::Write(write) = statement.effect() else {
        panic!("{:?}", statement.effect());
    };
    assert_eq!(write.targets, [&name("a"), &name("b")]);
    assert_eq!(
        (write.kind, write.feeds),
        (WriteKind::Truncate, Feeds::None)
    );
    assert_reaches(statement, &["table a", "table b", "part RESTART"]);
}

#[test]
fn a_materialized_view_changes_the_schema() {
    let statement = Statement::CreateView(Box::new(CreateView {
        materialized: true,
        or_replace: false,
        temporary: false,
        if_not_exists: false,
        name: name("v"),
        columns: Vec::new(),
        query: Box::new(query_of(values(&["a"]))),
        not_checked: vec![part("WITH")],
        loc: loc(),
    }));
    assert_changes_schema(statement, &["table v", "column a", "part WITH"]);
}

#[test]
fn a_schema_an_index_and_a_sequence_change_the_schema() {
    assert_changes_schema(
        Statement::CreateSchema(CreateSchema {
            if_not_exists: true,
            name: name("s"),
            not_checked: vec![part("AUTHORIZATION")],
            loc: loc(),
        }),
        &["object s", "part AUTHORIZATION"],
    );
    assert_changes_schema(
        Statement::CreateIndex(Box::new(CreateIndex {
            unique: true,
            if_not_exists: false,
            name: Some(name("i")),
            table: name("t"),
            method: Some(ident("gin")),
            keys: vec![SortItem {
                expr: column("a"),
                direction: None,
                nulls: None,
            }],
            where_clause: Some(located(column("b"))),
            not_checked: vec![part("INCLUDE")],
            loc: loc(),
        })),
        &[
            "object i",
            "table t",
            "ident gin",
            "column a",
            "column b",
            "part INCLUDE",
        ],
    );
    assert_changes_schema(
        Statement::CreateSequence(CreateSequence {
            temporary: false,
            if_not_exists: false,
            name: name("q"),
            not_checked: vec![part("START")],
            loc: loc(),
        }),
        &["object q", "part START"],
    );
}

fn function(returns: FunctionReturns) -> Statement {
    Statement::CreateFunction(Box::new(CreateFunction {
        or_replace: true,
        name: name("f"),
        parameters: vec![FunctionParameter {
            mode: Some(ParameterMode::In),
            name: Some(ident("x")),
            data_type: data_type("INT"),
            default: Some(column("d")),
        }],
        returns: Some(returns),
        language: Some(ident("sql")),
        body: Some(NotChecked {
            reason: NotCheckedReason::FunctionBody,
            ..part("$$SELECT 1$$")
        }),
        not_checked: vec![part("STABLE")],
        loc: loc(),
    }))
}

#[test]
fn a_function_changes_the_schema() {
    for (returns, leaves) in [
        (FunctionReturns::Type(data_type("TEXT")), vec!["type TEXT"]),
        (FunctionReturns::SetOf(data_type("TEXT")), vec!["type TEXT"]),
        (
            FunctionReturns::Table(vec![ColumnDef {
                name: ident("a"),
                data_type: Some(data_type("DATE")),
                constraints: Vec::new(),
                not_checked: Vec::new(),
                loc: loc(),
            }]),
            vec!["ident a", "type DATE"],
        ),
    ] {
        let expected = [
            vec!["function f", "ident x", "type INT", "column d"],
            leaves,
            vec!["ident sql", "part $$SELECT 1$$", "part STABLE"],
        ]
        .concat();
        assert_changes_schema(function(returns), &expected);
    }
}

#[test]
fn a_set_and_a_use_change_the_session() {
    for (value, leaves) in [
        (
            SetValue::Values(vec![column("analytics"), column("raw")]),
            vec![
                "object search_path",
                "column analytics",
                "column raw",
                "part X",
            ],
        ),
        (SetValue::Default, vec!["object search_path", "part X"]),
    ] {
        let statement = Statement::Set(Box::new(Set {
            scope: Some(SetScope::Local),
            name: name("search_path"),
            value,
            not_checked: vec![part("X")],
            loc: loc(),
        }));
        assert_eq!(statement.effect(), Effect::SessionChange);
        assert_reaches(statement, &leaves);
    }
    let statement = Statement::Use(Use {
        level: Some(UseLevel::Schema),
        name: name("s"),
        not_checked: vec![part("X")],
        loc: loc(),
    });
    assert_eq!(statement.effect(), Effect::SessionChange);
    assert_reaches(statement, &["object s", "part X"]);
}

#[test]
fn transaction_control_has_no_effect() {
    for (action, leaves) in [
        (TransactionAction::Begin, vec!["part X"]),
        (TransactionAction::Commit, vec!["part X"]),
        (TransactionAction::Rollback { to: None }, vec!["part X"]),
        (
            TransactionAction::Rollback {
                to: Some(ident("p")),
            },
            vec!["ident p", "part X"],
        ),
        (
            TransactionAction::Savepoint(ident("p")),
            vec!["ident p", "part X"],
        ),
    ] {
        let statement = Statement::Transaction(Transaction {
            action,
            not_checked: vec![part("X")],
            loc: loc(),
        });
        assert_eq!(statement.effect(), Effect::None);
        assert_reaches(statement, &leaves);
    }
}

#[test]
fn access_statements_change_the_schema() {
    let on_tables = || Access::Privileges {
        privileges: Privileges::Listed(vec![Privilege {
            kind: PrivilegeKind::Select,
            columns: vec![ident("a")],
        }]),
        on: PrivilegeTarget::Objects(vec![
            named(ObjectKind::Table, "t"),
            named(ObjectKind::Schema, "s"),
            ObjectRef::Function {
                name: name("f"),
                arguments: Some(vec![data_type("INT")]),
            },
        ]),
    };
    assert_changes_schema(
        Statement::Grant(Box::new(Grant {
            access: on_tables(),
            to: vec![Grantee::Role(ident("r")), Grantee::Public],
            with_option: true,
            not_checked: vec![part("X")],
            loc: loc(),
        })),
        &[
            "column_name a",
            "table t",
            "object s",
            "function f",
            "type INT",
            "ident r",
            "part X",
        ],
    );
    let revoke = |access| {
        Statement::Revoke(Box::new(Revoke {
            option_only: false,
            access,
            from: vec![Grantee::Role(ident("r"))],
            behavior: None,
            not_checked: vec![part("X")],
            loc: loc(),
        }))
    };
    assert_changes_schema(
        revoke(Access::Privileges {
            privileges: Privileges::All,
            on: PrivilegeTarget::AllInSchemas {
                contents: SchemaContents::Tables,
                schemas: vec![name("s")],
            },
        }),
        &["object s", "ident r", "part X"],
    );
    assert_changes_schema(
        revoke(Access::Roles(vec![ident("admin")])),
        &["ident admin", "ident r", "part X"],
    );
    assert_changes_schema(
        Statement::CreatePolicy(Box::new(CreatePolicy {
            name: ident("p"),
            table: name("t"),
            mode: Some(PolicyMode::Permissive),
            command: Some(PolicyCommand::Select),
            roles: vec![Grantee::Role(ident("r"))],
            using: Some(column("a")),
            with_check: Some(column("b")),
            not_checked: vec![part("X")],
            loc: loc(),
        })),
        &[
            "ident p", "table t", "ident r", "column a", "column b", "part X",
        ],
    );
}

#[test]
fn a_comment_changes_the_schema() {
    let comment = |object, text| {
        Statement::Comment(Box::new(Comment {
            object,
            text,
            not_checked: vec![part("X")],
            loc: loc(),
        }))
    };
    for (object, leaves) in [
        (named(ObjectKind::Table, "t"), vec!["table t"]),
        (named(ObjectKind::View, "t"), vec!["table t"]),
        (named(ObjectKind::MaterializedView, "t"), vec!["table t"]),
        (named(ObjectKind::Index, "i"), vec!["object i"]),
        (named(ObjectKind::Sequence, "q"), vec!["object q"]),
        (
            named(ObjectKind::Dialect("EXTENSION".to_owned()), "e"),
            vec!["object e"],
        ),
        (ObjectRef::Column(name("c")), vec!["column c"]),
        (
            ObjectRef::OnTable {
                kind: TableObjectKind::Constraint,
                name: ident("k"),
                table: name("t"),
            },
            vec!["ident k", "table t"],
        ),
    ] {
        let expected = [leaves, vec!["literal 'x'", "part X"]].concat();
        assert_changes_schema(comment(object, Some(literal("'x'"))), &expected);
    }
    // `IS NULL` removes the description.
    assert_changes_schema(
        comment(named(ObjectKind::Table, "t"), None),
        &["table t", "part X"],
    );
}

fn extension(construct: &str) -> Extension {
    Extension {
        construct: ConstructName::new(construct),
        tokens: vec![construct.to_owned()],
        parts: vec![
            ExtensionPart::Expr(column("a")),
            ExtensionPart::Query(Box::new(query_of(values(&["b"])))),
            ExtensionPart::Table(name("t")),
            ExtensionPart::NotChecked(part("X")),
        ],
        loc: loc(),
    }
}

const EXTENSION_LEAVES: [&str; 4] = ["column a", "column b", "table t", "part X"];

#[test]
fn an_extension_statement_has_the_effect_its_dialect_declares() {
    let statement = |effect| {
        Statement::Extension(Box::new(ExtensionStatement {
            extension: extension("copy"),
            effect,
        }))
    };
    for (declared, effect) in [
        (Some(DeclaredEffect::Read), Effect::Read),
        (Some(DeclaredEffect::SchemaChange), Effect::SchemaChange),
        (Some(DeclaredEffect::SessionChange), Effect::SessionChange),
        (Some(DeclaredEffect::None), Effect::None),
        // Undeclared is unknown, not "none".
        (None, Effect::Unknown(UnknownEffect::NotChecked)),
    ] {
        let statement = statement(declared);
        assert_eq!(statement.effect(), effect);
        assert_reaches(statement, &EXTENSION_LEAVES);
    }
    let write = statement(Some(DeclaredEffect::Write {
        targets: vec![name("into")],
        kind: WriteKind::Insert,
    }));
    assert_eq!(
        write.effect(),
        Effect::Write(Write {
            targets: vec![&name("into")],
            feeds: Feeds::Extension(&extension("copy")),
            kind: WriteKind::Insert,
        })
    );
    let leaves = [&["table into"][..], &EXTENSION_LEAVES].concat();
    assert_reaches(write, &leaves);
}

/// A `SELECT` of nothing but what `change` puts in it.
fn select(change: impl FnOnce(&mut Select)) -> Statement {
    let mut select = Select {
        quantifier: None,
        items: located(Vec::new()),
        from: Vec::new(),
        where_clause: None,
        group_by: None,
        having: None,
        windows: None,
        qualify: None,
        extensions: Vec::new(),
        not_checked: Vec::new(),
        loc: loc(),
    };
    change(&mut select);
    query(QueryBody::Select(Box::new(select)))
}

fn query(body: QueryBody) -> Statement {
    Statement::Query(Box::new(query_of(body)))
}

fn from(source: TableSource, lateral: bool) -> Vec<FromItem> {
    vec![FromItem {
        table: TableRef {
            lateral,
            source,
            alias: None,
            loc: loc(),
        },
        joins: Vec::new(),
    }]
}

#[track_caller]
fn assert_reads(statement: Statement, leaves: &[&str]) {
    assert_eq!(statement.effect(), Effect::Read);
    assert_reaches(statement, leaves);
}

#[test]
fn qualify_and_a_clause_extension_have_a_place_in_a_select() {
    assert_reads(
        select(|select| select.qualify = Some(located(column("a")))),
        &["column a"],
    );
    // A clause core does not read can write, so the query's effect is not known.
    let statement = select(|select| select.extensions = vec![extension("connect by")]);
    assert_eq!(
        statement.effect(),
        Effect::Unknown(UnknownEffect::NotChecked)
    );
    assert_reaches(statement, &EXTENSION_LEAVES);
}

#[test]
fn lateral_is_kept_and_tells_two_tables_apart() {
    let table = |lateral| {
        select(|select| {
            let source = TableSource::Subquery(Box::new(query_of(values(&["a"]))));
            select.from = from(source, lateral);
        })
    };
    assert_ne!(table(true), table(false));
    assert_reads(table(true), &["column a"]);
}

/// `VALUES` and `TABLE t` stand wherever a query does: alone, in `FROM` and in a set operation.
#[test]
fn values_and_table_stand_wherever_a_query_does() {
    for (body, leaf) in [
        (values(&["a"]), "column a"),
        (QueryBody::Table(name("t")), "table t"),
    ] {
        let body = || body.clone();
        assert_reads(query(body()), &[leaf]);
        assert_reads(
            select(|select| {
                select.from = from(TableSource::Subquery(Box::new(query_of(body()))), false);
            }),
            &[leaf],
        );
        let union = |first, second| {
            let operator = SetOperator {
                kind: SetOperatorKind::Union,
                quantifier: None,
            };
            let second = Link {
                operator,
                operand: second,
            };
            query(QueryBody::SetOperation(Chain::new(first, second, [])))
        };
        assert_reads(union(body(), values(&["z"])), &[leaf, "column z"]);
        assert_reads(union(values(&["z"]), body()), &["column z", leaf]);
    }
}

/// The nodes `ansi`'s grammar builds are reached too.
#[test]
fn visitors_reach_every_part_of_ansis_statements() {
    let one = |sql: &str| {
        let parsed = parse(sql, &ansi::dialect());
        assert!(parsed.errors().is_empty(), "{sql}: {:?}", parsed.errors());
        lower(&parsed, ansi::dialect().name_rules(), a_file()).remove(0)
    };
    for (sql, leaves) in [
        (
            "INSERT INTO t (a) VALUES (b, DEFAULT) RETURNING c",
            vec!["table t", "column_name a", "column b", "column c"],
        ),
        (
            "UPDATE t AS x SET a = b FROM u WHERE c RETURNING d",
            vec![
                "table t", "ident x", "column a", "column b", "table u", "column c", "column d",
            ],
        ),
        (
            "DELETE FROM t AS x USING u WHERE c RETURNING d",
            vec!["table t", "ident x", "table u", "column c", "column d"],
        ),
        (
            "MERGE INTO t AS x USING u ON a WHEN MATCHED AND b THEN UPDATE SET c = d \
             WHEN NOT MATCHED THEN INSERT (e) VALUES (f)",
            vec![
                "table t",
                "ident x",
                "table u",
                "column a",
                "column b",
                "column c",
                "column d",
                "column_name e",
                "column f",
            ],
        ),
        (
            "CREATE TABLE t (a int DEFAULT b CHECK (c) REFERENCES u (d), \
             CONSTRAINT p PRIMARY KEY (e), UNIQUE (f), FOREIGN KEY (g) REFERENCES v (h), \
             CHECK (i)) AS SELECT j",
            vec![
                "table t",
                "ident a",
                "type INT",
                "column b",
                "column c",
                "table u",
                "column_name d",
                "ident p",
                "column_name e",
                "column_name f",
                "column_name g",
                "table v",
                "column_name h",
                "column i",
                "column j",
            ],
        ),
        (
            "CREATE VIEW v (a) AS SELECT b",
            vec!["table v", "ident a", "column b"],
        ),
        (
            "ALTER TABLE t ADD a int, ADD UNIQUE (b), DROP c, RENAME TO d, RENAME e TO f, \
             ALTER g TYPE date",
            vec![
                "table t",
                "ident a",
                "type INT",
                "column_name b",
                "column_name c",
                "ident d",
                "column_name e",
                "ident f",
                "column_name g",
                "type DATE",
            ],
        ),
        ("DROP TABLE a, b", vec!["table a", "table b"]),
        ("DROP SCHEMA s", vec!["object s"]),
    ] {
        assert_reaches(one(sql), &leaves);
    }
}

/// `ansi` leaves these places empty; a dialect's option on a core statement goes into them.
#[test]
fn visitors_reach_what_a_dialect_adds_to_ansis_statements() {
    let one = |sql: &str| {
        let parsed = parse(sql, &ansi::dialect());
        lower(&parsed, ansi::dialect().name_rules(), a_file()).remove(0)
    };
    for sql in [
        "INSERT INTO t DEFAULT VALUES",
        "UPDATE t SET t = DEFAULT",
        "DELETE FROM t",
        "MERGE INTO t USING t ON t WHEN MATCHED THEN DELETE",
        "CREATE VIEW t AS SELECT t",
        "ALTER TABLE t DROP t",
        "DROP TABLE t",
    ] {
        let mut statement = one(sql);
        match &mut statement {
            Statement::Insert(insert) => insert.not_checked.push(part("X")),
            Statement::Update(update) => update.not_checked.push(part("X")),
            Statement::Delete(delete) => delete.not_checked.push(part("X")),
            Statement::Merge(merge) => merge.not_checked.push(part("X")),
            Statement::CreateView(create) => create.not_checked.push(part("X")),
            Statement::AlterTable(alter) => alter.not_checked.push(part("X")),
            Statement::Drop(drop) => drop.not_checked.push(part("X")),
            other => panic!("{other:?}"),
        }
        let mut seen = Seen::default();
        seen.visit_statement(&statement);
        assert_eq!(seen.0.last().map(String::as_str), Some("part X"), "{sql}");
    }

    let Statement::AlterTable(mut alter) = one("ALTER TABLE t DROP t") else {
        panic!("not an alter");
    };
    alter.actions = vec![AlterAction::NotChecked(part("X"))];
    assert_reaches(Statement::AlterTable(alter), &["table t", "part X"]);

    let Statement::CreateTable(mut create) = one("CREATE TABLE t (a UNIQUE, UNIQUE (b))") else {
        panic!("not a table");
    };
    create.not_checked.push(part("TABLE"));
    let column = &mut create.columns[0];
    column.not_checked.push(part("COLUMN"));
    let constraint = &mut column.constraints[0];
    constraint.name = Some(ident("n"));
    constraint.kind = ColumnConstraintKind::NotChecked(part("KIND"));
    constraint.not_checked.push(part("OPTION"));
    let constraint = &mut create.constraints[0];
    constraint.kind = TableConstraintKind::NotChecked(part("KIND2"));
    constraint.not_checked.push(part("OPTION2"));
    assert_reaches(
        Statement::CreateTable(create),
        &[
            "table t",
            "ident a",
            "ident n",
            "part KIND",
            "part OPTION",
            "part COLUMN",
            "part KIND2",
            "part OPTION2",
            "part TABLE",
        ],
    );
}
