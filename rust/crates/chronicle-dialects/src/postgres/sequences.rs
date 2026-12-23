//! Sequences.
//!
//! ```text
//! create_sequence = "CREATE" [ "TEMPORARY" | "TEMP" | "UNLOGGED" ] "SEQUENCE"
//!                   [ "IF" "NOT" "EXISTS" ] path { sequence_option }
//! alter_sequence  = "ALTER" "SEQUENCE" [ "IF" "EXISTS" ] path
//!                   ( "RENAME" "TO" name | "OWNER" "TO" role
//!                   | "SET" ( "SCHEMA" name | "LOGGED" | "UNLOGGED" )
//!                   | change { change } )
//! change          = sequence_option | "RESTART" [ [ "WITH" ] number ]
//! sequence_option = "AS" data_type | "INCREMENT" [ "BY" ] number | "START" [ "WITH" ] number
//!                 | "MINVALUE" number | "MAXVALUE" number | "CACHE" number | "CYCLE"
//!                 | "NO" ( "MINVALUE" | "MAXVALUE" | "CYCLE" ) | "OWNED" "BY" ( "NONE" | path )
//! ```

use super::parts::{
    Clause, at_number, begins, clause_of, define, define_path, expect_clause, expect_phrase,
    if_exists, if_not_exists, refer_path, role, signed_number,
};
use super::words::{word, words};
use crate::ansi::parts::{eat_any, expect_any};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::spec::NamePosition;

/// `CREATE SEQUENCE`.
#[derive(Debug, Clone, Copy)]
pub struct CreateSequence;

impl SyntaxHook for CreateSequence {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "SEQUENCE"])
            .or(begins(words!["CREATE", "TEMPORARY", "SEQUENCE"]))
            .or(begins(words!["CREATE", "TEMP", "SEQUENCE"]))
            .or(begins(words!["CREATE", "UNLOGGED", "SEQUENCE"]))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("CREATE"))?;
            eat_any(p, words!["TEMPORARY", "TEMP", "UNLOGGED"])?;
            p.expect(word!("SEQUENCE"))?;
            if_not_exists(p)?;
            define_path(p, "a sequence name")?;
            while clause_of(p, &options())? {}
            Ok(())
        })
    }
}

/// `ALTER SEQUENCE`.
#[derive(Debug, Clone, Copy)]
pub struct AlterSequence;

impl SyntaxHook for AlterSequence {
    fn first_words(&self) -> FirstWords {
        begins(words!["ALTER", "SEQUENCE"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["ALTER", "SEQUENCE"])?;
            if_exists(p)?;
            refer_path(p, "a sequence name")?;
            let whole: [Clause; 3] = [
                (word!("RENAME"), |p| {
                    p.expect(word!("TO"))?;
                    define(p, "a sequence name")
                }),
                (word!("OWNER"), |p| {
                    p.expect(word!("TO"))?;
                    role(p)
                }),
                (word!("SET"), |p| {
                    expect_clause(
                        p,
                        &[
                            (word!("SCHEMA"), |p| p.name(NamePosition::Schema)),
                            (word!("LOGGED"), |_| Ok(())),
                            (word!("UNLOGGED"), |_| Ok(())),
                        ],
                    )
                }),
            ];
            if clause_of(p, &whole)? {
                return Ok(());
            }
            let restart: Clause = (word!("RESTART"), |p| {
                if p.eat(word!("WITH"))? || at_number(p)? {
                    return signed_number(p);
                }
                Ok(())
            });
            let changes: Vec<Clause> = std::iter::once(restart).chain(options()).collect();
            if !clause_of(p, &changes)? {
                return expect_clause(p, &[&whole[..], &changes].concat());
            }
            while clause_of(p, &changes)? {}
            Ok(())
        })
    }
}

fn options() -> [Clause; 9] {
    [
        (word!("AS"), |p| p.data_type()),
        (word!("INCREMENT"), |p| {
            p.eat(word!("BY"))?;
            signed_number(p)
        }),
        (word!("MINVALUE"), signed_number),
        (word!("MAXVALUE"), signed_number),
        (word!("START"), |p| {
            p.eat(word!("WITH"))?;
            signed_number(p)
        }),
        (word!("CACHE"), signed_number),
        (word!("NO"), |p| {
            expect_any(p, words!["MINVALUE", "MAXVALUE", "CYCLE"])
        }),
        (word!("CYCLE"), |_| Ok(())),
        (word!("OWNED"), |p| {
            p.expect(word!("BY"))?;
            if p.eat(word!("NONE"))? {
                return Ok(());
            }
            p.name_path(NamePosition::Column)
        }),
    ]
}
