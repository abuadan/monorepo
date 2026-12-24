//! Functions and what runs them. A body is one string that nothing here reads (D80).
//!
//! ```text
//! create_function = "CREATE" [ "OR" "REPLACE" ] "FUNCTION" path "(" [ parameter { "," parameter } ] ")"
//!                   [ "RETURNS" ( "TABLE" "(" attribute { "," attribute } ")" | type ) ]
//!                   { function_option }
//! parameter       = argument [ ( "DEFAULT" | "=" ) expr ]
//! argument        = [ "IN" [ "OUT" ] | "OUT" | "INOUT" | "VARIADIC" ] [ name ] type
//! type            = [ "SETOF" ] data_type [ "%" "TYPE" ]
//! function_option = "AS" string [ "," string ] | "LANGUAGE" language | "WINDOW" | "STRICT"
//!                 | "TRANSFORM" "FOR" "TYPE" data_type { "," "FOR" "TYPE" data_type }
//!                 | "IMMUTABLE" | "STABLE" | "VOLATILE" | [ "NOT" ] "LEAKPROOF"
//!                 | "CALLED" "ON" "NULL" "INPUT" | "RETURNS" "NULL" "ON" "NULL" "INPUT"
//!                 | [ "EXTERNAL" ] "SECURITY" ( "INVOKER" | "DEFINER" )
//!                 | "PARALLEL" ( "SAFE" | "RESTRICTED" | "UNSAFE" )
//!                 | "COST" number | "ROWS" number | "SUPPORT" path
//!                 | "SET" ( path "FROM" "CURRENT" | setting )
//! drop_function   = "DROP" "FUNCTION" [ "IF" "EXISTS" ] signature { "," signature } [ behavior ]
//! signature       = path [ "(" [ argument { "," argument } ] ")" ]
//! do              = "DO" [ "LANGUAGE" language ] string [ "LANGUAGE" language ]
//! call            = "CALL" path "(" [ call_argument { "," call_argument } ] ")"
//! call_argument   = [ "VARIADIC" | name "=>" ] expr
//! language        = string | name
//! ```

use super::parts::{
    EQ, attribute, begins, behavior, bracketed_list, clause_of, eat_phrase, expect_phrase,
    if_exists, refer,
};
use super::settings::setting;
use super::words::{word, words};
use crate::ansi::parts::{COMMA, LPAREN, Parsed, eat_any, eat_string, expect_any, list, string};
use chronicle_authoring::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::spec::{NamePosition, Terminal};

const PERCENT: Terminal = Terminal::Symbol(Symbol::Percent);
const NAMES: Terminal = Terminal::Symbol(Symbol::EqualsGreater);

/// `CREATE [OR REPLACE] FUNCTION`.
#[derive(Debug, Clone, Copy)]
pub struct CreateFunction;

impl SyntaxHook for CreateFunction {
    fn first_words(&self) -> FirstWords {
        begins(words!["CREATE", "FUNCTION"])
            .or(begins(words!["CREATE", "OR", "REPLACE", "FUNCTION"]))
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("CREATE"))?;
            eat_phrase(p, words!["OR", "REPLACE"])?;
            p.expect(word!("FUNCTION"))?;
            p.define_path(NamePosition::Function)?;
            bracketed_list(p, |p| {
                argument(p)?;
                if p.eat(word!("DEFAULT"))? || p.eat(&EQ)? {
                    return p.expr();
                }
                Ok(())
            })?;
            // `RETURNS NULL ON NULL INPUT` is an option.
            if p.at(word!("RETURNS"))? && !p.at_nth(1, word!("NULL"))? {
                returns(p)?;
            }
            while option(p)? {}
            Ok(())
        })
    }
}

fn returns(p: &mut ParserApi<'_>) -> Parsed {
    p.expect(word!("RETURNS"))?;
    if p.eat(word!("TABLE"))? {
        return p.brackets(|p| list(p, |p| attribute(p, NamePosition::Parameter)));
    }
    argument_type(p)
}

/// A parameter: its mode, its name if it has one, and its type.
fn argument(p: &mut ParserApi<'_>) -> Parsed {
    if p.eat(word!("IN"))? {
        p.eat(word!("OUT"))?;
    } else {
        eat_any(p, words!["OUT", "INOUT", "VARIADIC"])?;
    }
    if at_argument_name(p)? {
        p.define_name(NamePosition::Parameter)?;
    }
    argument_type(p)
}

/// Whether a parameter's name comes next, and not its type: another word follows it that is
/// neither part of a type of several words (`double precision`) nor what comes after one. The
/// other types of several words begin with a word that names no parameter (`character varying`).
fn at_argument_name(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    // Any word can be a label.
    let word_follows = p.at_name_nth(1, NamePosition::Label)?;
    Ok(p.at_name_nth(0, NamePosition::Parameter)?
        && word_follows
        && !p.at_nth(1, word!("DEFAULT"))?
        && !p.at_nth(1, word!("PRECISION"))?)
}

fn argument_type(p: &mut ParserApi<'_>) -> Parsed {
    p.eat(word!("SETOF"))?;
    p.data_type()?;
    if p.eat(&PERCENT)? {
        p.expect(word!("TYPE"))?;
    }
    Ok(())
}

/// Parse the option of a function that comes next, and say whether there was one.
fn option(p: &mut ParserApi<'_>) -> Result<bool, Reported> {
    clause_of(
        p,
        &[
            (word!("AS"), |p| {
                string(p)?;
                // The library of a function in C, then the symbol in it.
                if p.eat(&COMMA)? {
                    string(p)?;
                }
                Ok(())
            }),
            (word!("LANGUAGE"), language),
            (word!("TRANSFORM"), |p| {
                list(p, |p| {
                    expect_phrase(p, words!["FOR", "TYPE"])?;
                    p.data_type()
                })
            }),
            (word!("WINDOW"), |_| Ok(())),
            (word!("STRICT"), |_| Ok(())),
            (word!("IMMUTABLE"), |_| Ok(())),
            (word!("STABLE"), |_| Ok(())),
            (word!("VOLATILE"), |_| Ok(())),
            (word!("LEAKPROOF"), |_| Ok(())),
            (word!("NOT"), |p| p.expect(word!("LEAKPROOF"))),
            (word!("CALLED"), |p| {
                expect_phrase(p, words!["ON", "NULL", "INPUT"])
            }),
            (word!("RETURNS"), |p| {
                expect_phrase(p, words!["NULL", "ON", "NULL", "INPUT"])
            }),
            (word!("EXTERNAL"), |p| {
                p.expect(word!("SECURITY"))?;
                security(p)
            }),
            (word!("SECURITY"), security),
            (word!("PARALLEL"), |p| {
                expect_any(p, words!["SAFE", "RESTRICTED", "UNSAFE"])
            }),
            (word!("COST"), |p| p.expect_number()),
            (word!("ROWS"), |p| p.expect_number()),
            (word!("SUPPORT"), |p| p.name_path(NamePosition::Function)),
            (word!("SET"), |p| {
                if p.at_path_then(NamePosition::Setting, words!["FROM"])? {
                    p.name_path(NamePosition::Setting)?;
                    return expect_phrase(p, words!["FROM", "CURRENT"]);
                }
                setting(p)
            }),
        ],
    )
}

fn security(p: &mut ParserApi<'_>) -> Parsed {
    expect_any(p, words!["INVOKER", "DEFINER"])
}

fn language(p: &mut ParserApi<'_>) -> Parsed {
    if eat_string(p)? {
        return Ok(());
    }
    refer(p, "a language name")
}

/// A function, with the types of its parameters where they are written.
pub(super) fn signature(p: &mut ParserApi<'_>) -> Parsed {
    p.name_path(NamePosition::Function)?;
    if p.at(&LPAREN)? {
        bracketed_list(p, argument)?;
    }
    Ok(())
}

/// `DROP FUNCTION`.
#[derive(Debug, Clone, Copy)]
pub struct DropFunction;

impl SyntaxHook for DropFunction {
    fn first_words(&self) -> FirstWords {
        begins(words!["DROP", "FUNCTION"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            expect_phrase(p, words!["DROP", "FUNCTION"])?;
            if_exists(p)?;
            list(p, signature)?;
            behavior(p)
        })
    }
}

/// `DO`: a body that runs at once.
#[derive(Debug, Clone, Copy)]
pub struct Do;

impl SyntaxHook for Do {
    fn first_words(&self) -> FirstWords {
        begins(words!["DO"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("DO"))?;
            let language_first = p.eat(word!("LANGUAGE"))?;
            if language_first {
                language(p)?;
            }
            string(p)?;
            if !language_first && p.eat(word!("LANGUAGE"))? {
                language(p)?;
            }
            Ok(())
        })
    }
}

/// `CALL`.
#[derive(Debug, Clone, Copy)]
pub struct Call;

impl SyntaxHook for Call {
    fn first_words(&self) -> FirstWords {
        begins(words!["CALL"])
    }

    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
        p.wrap(p.node_self(), |p| {
            p.expect(word!("CALL"))?;
            p.name_path(NamePosition::Function)?;
            bracketed_list(p, |p| {
                if !p.eat(word!("VARIADIC"))?
                    && p.at_name_nth(0, NamePosition::Parameter)?
                    && p.at_nth(1, &NAMES)?
                {
                    p.name(NamePosition::Parameter)?;
                    p.expect(&NAMES)?;
                }
                p.expr()
            })
        })
    }
}
