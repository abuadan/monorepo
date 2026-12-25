//! Turning parts that are not analysed yet into note-level diagnostics.

use chronicle_ast::{
    Clause, ConstructName, DialectForm, DialectName, ExpectedPart, NotChecked, NotCheckedReason,
    StatementKind, UnexpectedShape,
};
use chronicle_diagnostics::{Code, Diagnostic, Label, Severity};
use chronicle_source::Span;

const NOT_CHECKED: Code = Code::new("chronicle::bind::not_checked");

/// A part of the SQL that binding does not analyse yet, as [`Model::not_checked`] reports it: a
/// part lowering kept as not checked, or a clause that has a place in the AST and is not bound.
///
/// [`Model::not_checked`]: crate::Model::not_checked
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportedPart {
    /// Why the part is not analysed.
    pub reason: NotCheckedReason,
    /// Where the part is.
    pub span: Span,
}

impl From<&NotChecked> for ReportedPart {
    fn from(part: &NotChecked) -> Self {
        Self {
            reason: part.reason.clone(),
            span: part.loc.0,
        }
    }
}

/// A note about `part`: what is not checked. Never an error.
pub fn not_checked_diagnostic(part: &ReportedPart) -> Diagnostic {
    let here = Label::new(part.span.range, "not checked");
    Diagnostic::new(NOT_CHECKED, Severity::Note, message(&part.reason), here)
}

fn message(reason: &NotCheckedReason) -> String {
    match reason {
        NotCheckedReason::Clause(clause) => clause_message(*clause).to_owned(),
        NotCheckedReason::WithClause => "`WITH` queries are not checked yet".to_owned(),
        NotCheckedReason::SetOperation => {
            "set operations (`UNION`, `INTERSECT`, `EXCEPT`) are not checked yet".to_owned()
        }
        NotCheckedReason::SubqueryInFrom => "subqueries in `FROM` are not checked yet".to_owned(),
        NotCheckedReason::SubqueryInExpression => {
            "subqueries outside `FROM` are not checked yet".to_owned()
        }
        NotCheckedReason::Values => "`VALUES` queries are not checked yet".to_owned(),
        NotCheckedReason::StatementKind(kind) => {
            format!("{} statements are not checked yet", statement_word(*kind))
        }
        NotCheckedReason::View => "views are not checked yet".to_owned(),
        NotCheckedReason::ColumnExpression => {
            "expressions in a column list are not checked yet".to_owned()
        }
        NotCheckedReason::FunctionBody => "function bodies are not checked yet".to_owned(),
        NotCheckedReason::Extension { construct } => {
            format!("the dialect's `{construct}` is not checked yet")
        }
        NotCheckedReason::DialectSyntax {
            dialect,
            construct,
            form,
        } => dialect_message(dialect, construct, *form),
        NotCheckedReason::NotSupportedYet {
            dialect, construct, ..
        } => format!(
            "this statement is not checked: {} is not supported yet in the `{dialect}` dialect",
            construct.in_message()
        ),
        NotCheckedReason::UnexpectedShape(shape) => shape_message(*shape),
    }
}

fn clause_message(clause: Clause) -> &'static str {
    match clause {
        Clause::Quantifier => "`DISTINCT` and `ALL` are not checked yet",
        Clause::SelectList => "the select list is not checked yet",
        Clause::TableAlias => "table aliases are not checked yet",
        Clause::Join => "join kinds and conditions are not checked yet",
        Clause::Lateral => "`LATERAL` is not checked yet",
        Clause::Where => "the `WHERE` clause is not checked yet",
        Clause::GroupBy => "the `GROUP BY` clause is not checked yet",
        Clause::Having => "the `HAVING` clause is not checked yet",
        Clause::Window => "the `WINDOW` clause is not checked yet",
        Clause::Qualify => "the `QUALIFY` clause is not checked yet",
        Clause::OrderBy => "the `ORDER BY` clause is not checked yet",
        Clause::Limit => "the `LIMIT` clause is not checked yet",
        Clause::Fetch => "the `OFFSET` and `FETCH` clause is not checked yet",
    }
}

/// "snowflake `QUALIFY` clause is not checked: the dialect declares no lowering for it". The
/// construct is called what the dialect calls it.
fn dialect_message(dialect: &DialectName, construct: &ConstructName, form: DialectForm) -> String {
    let noun = match form {
        DialectForm::Clause => "clause",
        DialectForm::TableSource => "table source",
        DialectForm::Statement => "statement",
        DialectForm::Join => "join",
        DialectForm::Expression => "expression",
        DialectForm::QueryTerm => "query term",
        DialectForm::Query => "query",
    };
    format!(
        "{dialect} `{construct}` {noun} is not checked: the dialect declares no lowering for it"
    )
}

/// "this part of the SQL is not checked: Chronicle does not know this form of `InsertStatement` (it
/// looked for `INTO`)". It says what Chronicle lacks, never that the SQL is wrong.
fn shape_message(UnexpectedShape { node, expected }: UnexpectedShape) -> String {
    let looked_for = match expected {
        ExpectedPart::Token(token) => format!("`{token}`"),
        ExpectedPart::OneOf(words) => {
            let words: Vec<String> = words.iter().map(|word| format!("`{word}`")).collect();
            format!("one of {}", words.join(", "))
        }
        ExpectedPart::AnyKeyword => "a keyword".to_owned(),
        ExpectedPart::AnyWord => "a keyword or symbol".to_owned(),
        ExpectedPart::Node(kind) => format!("a `{kind:?}`"),
        ExpectedPart::OnlyOne(kind) => format!("only one `{kind:?}`"),
        ExpectedPart::Statement => "a statement".to_owned(),
        ExpectedPart::QueryBody => "a query".to_owned(),
        ExpectedPart::Clause => "a clause of a `SELECT`".to_owned(),
        ExpectedPart::Table => "a table or a join".to_owned(),
        ExpectedPart::ColumnOrConstraint => "a column or a constraint".to_owned(),
        ExpectedPart::Expression => "an expression".to_owned(),
        ExpectedPart::Literal => "a number, a string or a parameter".to_owned(),
        ExpectedPart::Name => "a name".to_owned(),
        ExpectedPart::End => "nothing more".to_owned(),
    };
    format!(
        "this part of the SQL is not checked: Chronicle does not know this form of `{node:?}` \
         (it looked for {looked_for})"
    )
}

fn statement_word(kind: StatementKind) -> &'static str {
    match kind {
        StatementKind::Insert => "`INSERT`",
        StatementKind::Update => "`UPDATE`",
        StatementKind::Delete => "`DELETE`",
        StatementKind::Merge => "`MERGE`",
        StatementKind::Alter => "`ALTER`",
        StatementKind::Drop => "`DROP`",
        StatementKind::Truncate => "`TRUNCATE`",
        StatementKind::CreateSchema => "`CREATE SCHEMA`",
        StatementKind::CreateIndex => "`CREATE INDEX`",
        StatementKind::CreateSequence => "`CREATE SEQUENCE`",
        StatementKind::CreateFunction => "`CREATE FUNCTION`",
        StatementKind::Set => "`SET`",
        StatementKind::Use => "`USE`",
        StatementKind::Transaction => "transaction control",
        StatementKind::Grant => "`GRANT`",
        StatementKind::Revoke => "`REVOKE`",
        StatementKind::CreatePolicy => "`CREATE POLICY`",
        StatementKind::Comment => "`COMMENT ON`",
        StatementKind::Other => "this kind of",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bind;
    use crate::tests::file;
    use chronicle_catalog::{Completeness, InMemoryCatalog};

    #[test]
    fn a_not_checked_part_is_a_note_that_names_the_part() {
        let dialect = chronicle_dialects::postgres::dialect();
        let sql = "WITH c AS (SELECT 1) SELECT * FROM c";
        let statements = chronicle_ast::lower(
            &chronicle_authoring::parse(sql, &dialect),
            dialect.name_rules(),
            file(0),
        );
        let catalog = InMemoryCatalog::new(Completeness::Complete);
        let model = bind(
            &statements,
            &catalog,
            dialect.name_rules(),
            dialect.words(),
            dialect.label(),
        );
        let diagnostic = not_checked_diagnostic(&model.not_checked()[0]);
        assert_eq!(diagnostic.severity, Severity::Note);
        assert_eq!(diagnostic.code.as_str(), "chronicle::bind::not_checked");
        assert_eq!(diagnostic.message, "`WITH` queries are not checked yet");
    }

    /// `MATCH_RECOGNIZE` is one word, so its name cannot be made from its spelling here.
    #[test]
    fn a_dialects_construct_is_named_as_the_dialect_names_it() {
        for (form, noun) in [
            (DialectForm::Clause, "clause"),
            (DialectForm::TableSource, "table source"),
        ] {
            let reason = NotCheckedReason::DialectSyntax {
                dialect: DialectName::new("acme"),
                construct: ConstructName::new("MATCH_RECOGNIZE"),
                form,
            };
            assert_eq!(
                message(&reason),
                format!(
                    "acme `MATCH_RECOGNIZE` {noun} is not checked: the dialect declares no \
                     lowering for it"
                )
            );
        }
    }

    #[test]
    fn a_statement_not_supported_yet_names_the_construct() {
        let reason = NotCheckedReason::NotSupportedYet {
            dialect: DialectName::new("acme"),
            construct: ConstructName::new("FOR UPDATE"),
            statement: None,
        };
        assert_eq!(
            message(&reason),
            "this statement is not checked: `FOR UPDATE` is not supported yet in the `acme` dialect"
        );
    }

    #[test]
    fn a_statement_not_supported_yet_uses_the_phrase_of_the_dialect() {
        let reason = NotCheckedReason::NotSupportedYet {
            dialect: DialectName::new("acme"),
            construct: ConstructName::phrase("`JOIN` in an `UPDATE`"),
            statement: None,
        };
        assert_eq!(
            message(&reason),
            "this statement is not checked: `JOIN` in an `UPDATE` is not supported yet in the \
             `acme` dialect"
        );
    }

    /// It says what Chronicle lacks, never that the SQL is wrong.
    #[test]
    fn a_part_of_an_unknown_shape_says_what_lowering_looked_for() {
        use chronicle_ast::{Keyword, KnownToken, SyntaxKind};
        let looked_for = |expected| {
            message(&NotCheckedReason::UnexpectedShape(UnexpectedShape {
                node: SyntaxKind::InsertStatement,
                expected,
            }))
        };
        assert_eq!(
            looked_for(ExpectedPart::Token(Keyword::Into.into())),
            "this part of the SQL is not checked: Chronicle does not know this form of \
             `InsertStatement` (it looked for `INTO`)"
        );
        for (expected, text) in [
            (
                ExpectedPart::OneOf(&[
                    KnownToken::Keyword(Keyword::Rows),
                    KnownToken::Keyword(Keyword::Range),
                ]),
                "one of `ROWS`, `RANGE`",
            ),
            (ExpectedPart::Node(SyntaxKind::Path), "a `Path`"),
            (ExpectedPart::End, "nothing more"),
        ] {
            let message = looked_for(expected);
            assert!(
                message.ends_with(&format!("(it looked for {text})")),
                "{message}"
            );
        }
    }
}
