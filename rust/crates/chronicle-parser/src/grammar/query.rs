//! How this module models SQL queries, and why.
//!
//! ## What SQL calls a query
//!
//! A SQL query describes a table of result rows. In the SQL standard grammar,
//! a *query expression* may begin with a `WITH` clause and is followed by a
//! *query expression body*. That body can combine query terms with set
//! operators such as `UNION`, `INTERSECT`, and `EXCEPT`. A query term/primary
//! supplies the operands: commonly a `SELECT` query specification, or a
//! parenthesized query expression. The `SELECT` specification then has its own
//! rules for the select list and table expression. The exact productions have
//! grown across standard editions; this overview follows the public SQL:1999
//! grammar's structure, not every detail of the current standard
//! ([grammar reference](https://jakewheat.github.io/sql-overview/sql-1999-grammar.html)).
//!
//! A query is only one kind of SQL statement. Commands such as `CREATE`,
//! `ALTER`, and `UPDATE` are statements too, but they are not query expressions
//! and cannot be used as operands of `UNION`, `INTERSECT`, or `EXCEPT`. The
//! parser entry point currently accepts query statements only; it does not yet
//! dispatch among all SQL statement families. In a later grammar, a general
//! statement dispatcher should select query, data-change, or schema-change
//! productions, while this module remains responsible for row-producing query
//! structure.
//!
//! ## Chronicle's current query-statement grammar
//!
//! This module implements a deliberately small slice of that structure:
//!
//! ```text
//! query_statement    = query [";"]
//! query              = [with_clause] query_expression
//! with_clause        = "WITH" ["RECURSIVE"] cte ("," cte)*
//! cte                = name "AS" "(" query ")"
//! query_expression   = query_primary (set_operator ["ALL" | "DISTINCT"] query_primary)*
//! query_primary      = select_statement | parenthesized_query
//! parenthesized_query = "(" query ")"
//! set_operator       = "UNION" | "INTERSECT" | "EXCEPT"
//! ```
//!
//! `parse_query_statement` is the root entry for the supported statement
//! family. It accepts only `WITH`, `SELECT`, or a parenthesized query, then
//! calls `parse_query` with permission to consume the statement's optional
//! trailing semicolon. `CREATE`, `ALTER`, and `UPDATE` therefore fail at this
//! entry point today. Nested queries call `parse_query` without that
//! permission, so a semicolon cannot appear inside a CTE or parenthesized
//! query. `parse_with_clause` and `parse_cte` handle named query inputs.
//! `parse_query_expression` handles set-operation sequences;
//! `parse_query_primary` chooses between a SELECT production in
//! [`super::select`] and `parse_parenthesized_query`, which recursively reuses
//! `parse_query`.
//!
//! ## Why the recursive-descent shape
//!
//! Each function corresponds to a meaningful grammar rule or choice between
//! rules, rather than to an individual keyword. The functions share the
//! parser's one-token lookahead and emit Rowan-building events as they consume
//! tokens. This makes the path from a grammar rule to its CST nodes explicit,
//! and lets nested queries use the same parser state without copying or
//! re-tokenizing input. It also keeps query structure separate from SELECT
//! clauses and from the parser's low-level cursor/event helpers.
//!
//! The tradeoff is that this structure is only clear while each function maps
//! to a real grammar boundary. Adding wrappers for every keyword would obscure
//! the grammar. Also, the current `query_expression` loop is intentionally
//! simpler than the standard's query-term hierarchy: it does not yet encode
//! set-operator precedence or grouping, and the current CTE and SELECT rules
//! omit many standard forms. This parser therefore must not claim full SQL
//! standard conformance. When expression parsing is added, its operator
//! precedence belongs in an expression grammar module; it should not become a
//! function per operator.

use super::{Parser, select};
use crate::{ParseError, TokenSource};
use chronicle_syntax::SyntaxKind;

impl<'src, I: TokenSource<'src>> Parser<'src, I> {
    pub(super) fn parse_query_statement(&mut self) -> Result<(), ParseError> {
        self.bump_trivia()?;
        if !self.at_keyword("WITH")?
            && !self.at_keyword("SELECT")?
            && !self.at_kind(SyntaxKind::LParen)?
        {
            return Err(self.error("a query statement (SELECT, WITH, or parenthesized query)"));
        }
        self.parse_query(true)
    }

    fn parse_query(&mut self, statement_terminator: bool) -> Result<(), ParseError> {
        self.start(SyntaxKind::QueryStatement);
        self.bump_trivia()?;
        if self.at_keyword("WITH")? {
            self.parse_with_clause()?;
        }
        self.parse_query_expression()?;
        self.bump_trivia()?;
        if statement_terminator && self.at_kind(SyntaxKind::Semicolon)? {
            self.bump();
        }
        self.finish();
        Ok(())
    }

    fn parse_with_clause(&mut self) -> Result<(), ParseError> {
        self.start(SyntaxKind::WithClause);
        self.expect_keyword("WITH")?;
        self.bump_trivia()?;
        if self.at_keyword("RECURSIVE")? {
            self.bump();
            self.bump_trivia()?;
        }
        loop {
            self.parse_cte()?;
            self.bump_trivia()?;
            if !self.at_kind(SyntaxKind::Comma)? {
                break;
            }
            self.bump();
            self.bump_trivia()?;
        }
        self.finish();
        Ok(())
    }

    fn parse_cte(&mut self) -> Result<(), ParseError> {
        self.start(SyntaxKind::CommonTableExpression);
        self.expect_name("a common table expression name")?;
        self.bump_trivia()?;
        self.expect_keyword("AS")?;
        self.bump_trivia()?;
        self.start(SyntaxKind::ParenthesizedQuery);
        self.expect_kind(SyntaxKind::LParen, "'('")?;
        self.bump_trivia()?;
        self.parse_query(false)?;
        self.bump_trivia()?;
        self.expect_kind(SyntaxKind::RParen, "')'")?;
        self.finish();
        self.finish();
        Ok(())
    }

    fn parse_query_expression(&mut self) -> Result<(), ParseError> {
        self.start(SyntaxKind::QueryExpression);
        self.parse_query_primary()?;
        loop {
            self.bump_trivia()?;
            let operator = if self.at_keyword("UNION")? {
                Some("UNION")
            } else if self.at_keyword("INTERSECT")? {
                Some("INTERSECT")
            } else if self.at_keyword("EXCEPT")? {
                Some("EXCEPT")
            } else {
                None
            };
            let Some(operator) = operator else { break };
            self.expect_operator_keyword(operator)?;
            self.bump_trivia()?;
            if self.at_keyword("ALL")? || self.at_keyword("DISTINCT")? {
                self.bump();
            }
            self.bump_trivia()?;
            self.parse_query_primary()?;
        }
        self.finish();
        Ok(())
    }

    fn parse_query_primary(&mut self) -> Result<(), ParseError> {
        self.start(SyntaxKind::QueryPrimary);
        self.bump_trivia()?;
        if self.at_kind(SyntaxKind::LParen)? {
            self.parse_parenthesized_query()?;
        } else {
            select::parse_select_statement(self)?;
        }
        self.finish();
        Ok(())
    }

    pub(super) fn parse_parenthesized_query(&mut self) -> Result<(), ParseError> {
        self.start(SyntaxKind::ParenthesizedQuery);
        self.expect_kind(SyntaxKind::LParen, "'('")?;
        self.bump_trivia()?;
        self.parse_query(false)?;
        self.bump_trivia()?;
        self.expect_kind(SyntaxKind::RParen, "')'")?;
        self.finish();
        Ok(())
    }
}
