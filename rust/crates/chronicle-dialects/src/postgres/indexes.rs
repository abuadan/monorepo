//! Indexes.
//!
//! ```text
//! create_index = "CREATE" [ "UNIQUE" ] "INDEX" [ "CONCURRENTLY" ] [ [ "IF" "NOT" "EXISTS" ] name ]
//!                "ON" [ "ONLY" ] path [ "USING" name ] "(" key { "," key } ")"
//!                [ "INCLUDE" "(" names ")" ] [ "NULLS" [ "NOT" ] "DISTINCT" ]
//!                [ "WITH" parameters ] [ "TABLESPACE" name ] [ where ]
//! key          = expr [ "COLLATE" path ] [ path [ parameters ] ] [ "ASC" | "DESC" ]
//!                [ "NULLS" ( "FIRST" | "LAST" ) ]
//! drop_index_concurrently = "DROP" "INDEX" "CONCURRENTLY" [ "IF" "EXISTS" ] path { "," path }
//!                [ behavior ]
//! alter_index  = "ALTER" "INDEX" [ "IF" "EXISTS" ] path index_action
//! index_action = "ATTACH" "PARTITION" path | "RENAME" "TO" name
//!              | "SET" ( "TABLESPACE" name | parameters ) | "RESET" parameters
//!              | [ "NO" ] "DEPENDS" "ON" "EXTENSION" name
//!              | "ALTER" [ "COLUMN" ] number "SET" "STATISTICS" number
//! ```

use super::parts::{
    at_any, begins, behavior, collation, column_names, define, expect_clause, expect_phrase,
    if_exists, if_not_exists, parameters, refer, refer_path, signed_number, tablespace,
    with_parameters,
};
use super::words::{word, words};
use crate::ansi::parts::{LPAREN, Parsed, eat_any, expect_any, list, where_clause};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::NamePosition;

/// `CREATE [UNIQUE] INDEX`.
#[derive(Debug, Clone, Copy)]
pub struct CreateIndex;

impl SyntaxHook for CreateIndex {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "INDEX"]).or(begins(words!["CREATE", "UNIQUE"]))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("CREATE"))?;
            p.eat(word!("UNIQUE"))?;
            p.expect(word!("INDEX"))?;
            p.eat(word!("CONCURRENTLY"))?;
            if !p.at(word!("ON"))? {
                if_not_exists(p)?;
                define(p, NamePosition::Index)?;
            }
            p.expect(word!("ON"))?;
            p.eat(word!("ONLY"))?;
            p.name_path(NamePosition::Table)?;
            if p.eat(word!("USING"))? {
                refer(p, "an index method")?;
            }
            p.brackets(|p| list(p, key))?;
            if p.eat(word!("INCLUDE"))? {
                column_names(p)?;
            }
            if p.eat(word!("NULLS"))? {
                p.eat(word!("NOT"))?;
                p.expect(word!("DISTINCT"))?;
            }
            with_parameters(p)?;
            tablespace(p)?;
            if p.at(word!("WHERE"))? {
                where_clause(p)?;
            }
            Ok(())
        })
    }
}

/// One key of an index. Postgres wants brackets around an expression that is neither a column nor a
/// call; here they are not asked for.
fn key(p: &mut ParserApi<'_>) -> Parsed {
    p.expr()?;
    collation(p)?;
    // An operator class. `ASC`, `DESC` and `NULLS` can be names, but here they are the key's order.
    if p.at_name_nth(0, NamePosition::Table)? && !at_any(p, words!["ASC", "DESC", "NULLS"])? {
        refer_path(p, "an operator class")?;
        if p.at(&LPAREN)? {
            parameters(p)?;
        }
    }
    eat_any(p, words!["ASC", "DESC"])?;
    if p.eat(word!("NULLS"))? {
        expect_any(p, words!["FIRST", "LAST"])?;
    }
    Ok(())
}

/// `DROP INDEX CONCURRENTLY`. `ansi` drops the others.
#[derive(Debug, Clone, Copy)]
pub struct DropIndexConcurrently;

impl SyntaxHook for DropIndexConcurrently {
    fn first_words(&self) -> FirstWords {
        begins(words!["DROP", "INDEX", "CONCURRENTLY"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["DROP", "INDEX", "CONCURRENTLY"])?;
            if_exists(p)?;
            list(p, |p| refer_path(p, NamePosition::Index))?;
            behavior(p)
        })
    }
}

/// `ALTER INDEX`.
#[derive(Debug, Clone, Copy)]
pub struct AlterIndex;

impl SyntaxHook for AlterIndex {
    fn first_words(&self) -> FirstWords {
        begins(words!["ALTER", "INDEX"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["ALTER", "INDEX"])?;
            if_exists(p)?;
            refer_path(p, NamePosition::Index)?;
            expect_clause(
                p,
                &[
                    (word!("ATTACH"), |p| {
                        p.expect(word!("PARTITION"))?;
                        refer_path(p, NamePosition::Index)
                    }),
                    (word!("RENAME"), |p| {
                        p.expect(word!("TO"))?;
                        define(p, NamePosition::Index)
                    }),
                    (word!("SET"), |p| {
                        if p.at(word!("TABLESPACE"))? {
                            return tablespace(p);
                        }
                        parameters(p)
                    }),
                    (word!("RESET"), parameters),
                    (word!("NO"), |p| {
                        p.expect(word!("DEPENDS"))?;
                        on_extension(p)
                    }),
                    (word!("DEPENDS"), on_extension),
                    (word!("ALTER"), |p| {
                        p.eat(word!("COLUMN"))?;
                        p.expect_number()?;
                        expect_phrase(p, words!["SET", "STATISTICS"])?;
                        signed_number(p)
                    }),
                ],
            )
        })
    }
}

fn on_extension(p: &mut ParserApi<'_>) -> Parsed {
    expect_phrase(p, words!["ON", "EXTENSION"])?;
    refer(p, "an extension name")
}
