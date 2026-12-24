//! What is done to a whole table: `TRUNCATE`, `ANALYZE` and `COPY`.
//!
//! ```text
//! truncate = "TRUNCATE" [ "TABLE" ] relation { "," relation }
//!            [ ( "RESTART" | "CONTINUE" ) "IDENTITY" ] [ behavior ]
//! relation = [ "ONLY" ] path [ "*" ]
//! analyze  = "ANALYZE" [ "VERBOSE" | options ] [ analyzed { "," analyzed } ]
//! analyzed = relation [ "(" names ")" ]
//! copy     = "COPY" ( path [ "(" names ")" ] ( "FROM" source | "TO" sink ) | "(" copied ")" "TO" sink )
//!            [ "WITH" ] ( options | { old_option } ) [ where ]          a condition after FROM only
//! copied   = query | insert | update | delete | merge
//! source   = string | "PROGRAM" string | "STDIN"
//! sink     = string | "PROGRAM" string | "STDOUT"
//! option   = word [ "*" | "(" names ")" | value ]
//! old_option = "CSV" | "BINARY" | "HEADER" | ( "DELIMITER" | "NULL" | "QUOTE" | "ESCAPE" ) [ "AS" ] string
//!            | "ENCODING" string | "FORCE" ( "QUOTE" ( "*" | names ) | [ "NOT" ] "NULL" names )
//! ```

use super::explain::changes_rows;
use super::parts::{
    STAR, begins, behavior, clause_of, column_names, expect_clause, label, option_value, options,
    utility_options,
};
use super::words::{word, words};
use crate::ansi::parts::{
    LPAREN, Parsed, at_column_names, eat_any, eat_string, list, string, where_clause,
};
use chronicle_authoring::Expectation;
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::{NamePosition, Terminal};

/// `TRUNCATE`.
#[derive(Debug, Clone, Copy)]
pub struct Truncate;

impl SyntaxHook for Truncate {
    fn first_words(&self) -> FirstWords {
        begins(words!["TRUNCATE"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("TRUNCATE"))?;
            p.eat(word!("TABLE"))?;
            list(p, relation)?;
            if eat_any(p, words!["RESTART", "CONTINUE"])? {
                p.expect(word!("IDENTITY"))?;
            }
            behavior(p)
        })
    }
}

/// `[ONLY] table [*]`, which says whether the tables that inherit from it are meant too.
fn relation(p: &mut ParserApi<'_>) -> Parsed {
    p.eat(word!("ONLY"))?;
    p.name_path(NamePosition::Table)?;
    p.eat(&STAR)?;
    Ok(())
}

/// `ANALYZE`: gather the statistics of tables, or of every table.
#[derive(Debug, Clone, Copy)]
pub struct Analyze;

impl SyntaxHook for Analyze {
    fn first_words(&self) -> FirstWords {
        begins(words!["ANALYZE"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("ANALYZE"))?;
            if p.at(&LPAREN)? {
                utility_options(p)?;
            } else {
                p.eat(word!("VERBOSE"))?;
            }
            if !p.at_name_nth(0, NamePosition::Table)? {
                return Ok(());
            }
            list(p, |p| {
                relation(p)?;
                if p.at(&LPAREN)? {
                    column_names(p)?;
                }
                Ok(())
            })
        })
    }
}

/// `COPY`: rows between a table or a query and a file. The rows that follow `FROM STDIN` in a dump
/// are no SQL and are not read here (D87).
#[derive(Debug, Clone, Copy)]
pub struct Copy;

impl SyntaxHook for Copy {
    fn first_words(&self) -> FirstWords {
        begins(words!["COPY"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("COPY"))?;
            if p.at(&LPAREN)? {
                p.brackets(|p| {
                    if changes_rows(p)? {
                        return Ok(());
                    }
                    p.query()
                })?;
                p.expect(word!("TO"))?;
                sink(p)?;
                return copy_options(p);
            }
            p.name_path(NamePosition::Table)?;
            if at_column_names(p)? {
                column_names(p)?;
            }
            expect_clause(
                p,
                &[
                    (word!("FROM"), |p| {
                        source(p)?;
                        copy_options(p)?;
                        if p.at(word!("WHERE"))? {
                            where_clause(p)?;
                        }
                        Ok(())
                    }),
                    (word!("TO"), |p| {
                        sink(p)?;
                        copy_options(p)
                    }),
                ],
            )
        })
    }
}

fn source(p: &mut ParserApi<'_>) -> Parsed {
    file(p, word!("STDIN"), "a file name, `PROGRAM` or `STDIN`")
}

fn sink(p: &mut ParserApi<'_>) -> Parsed {
    file(p, word!("STDOUT"), "a file name, `PROGRAM` or `STDOUT`")
}

fn file(p: &mut ParserApi<'_>, client: &Terminal, what: &str) -> Parsed {
    if p.eat(word!("PROGRAM"))? {
        return string(p);
    }
    if p.eat(client)? || eat_string(p)? {
        return Ok(());
    }
    Err(p.expected(Expectation::Named(what.into())))
}

fn copy_options(p: &mut ParserApi<'_>) -> Parsed {
    p.eat(word!("WITH"))?;
    if p.at(&LPAREN)? {
        return options(p, label, |p| {
            if p.at(&LPAREN)? {
                return column_names(p);
            }
            if p.eat(&STAR)? {
                return Ok(());
            }
            option_value(p)
        });
    }
    while old_option(p)? {}
    Ok(())
}

/// An option as it was written before Postgres 9.0, which every version still reads.
fn old_option(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    fn as_string(p: &mut ParserApi<'_>) -> Parsed {
        p.eat(word!("AS"))?;
        string(p)
    }
    fn names(p: &mut ParserApi<'_>) -> Parsed {
        list(p, |p| p.name(NamePosition::Column))
    }
    clause_of(
        p,
        &[
            (word!("CSV"), |_| Ok(())),
            (word!("BINARY"), |_| Ok(())),
            (word!("HEADER"), |_| Ok(())),
            (word!("DELIMITER"), as_string),
            (word!("NULL"), as_string),
            (word!("QUOTE"), as_string),
            (word!("ESCAPE"), as_string),
            (word!("ENCODING"), string),
            (word!("FORCE"), |p| {
                expect_clause(
                    p,
                    &[
                        (word!("QUOTE"), |p| {
                            if p.eat(&STAR)? {
                                return Ok(());
                            }
                            names(p)
                        }),
                        (word!("NOT"), |p| {
                            p.expect(word!("NULL"))?;
                            names(p)
                        }),
                        (word!("NULL"), names),
                    ],
                )
            }),
        ],
    )
}
