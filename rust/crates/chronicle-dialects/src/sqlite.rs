//! SQLite, as a dialect built on Chronicle's standard grammar. It is the worked example of what a
//! dialect file looks like: a function returning a [`Dialect`], assembled with the builder from the
//! `chronicle-authoring` public API alone, and a conformance fixture (`tests/sqlite.sql`). Copy it
//! to start your own.
//!
//! What it adds to the standard:
//!
//! - `?` and `:name` parameters,
//! - the `GLOB`, `REGEXP` and `MATCH` operators (and their `NOT` forms) with the precedence of
//!   `LIKE`, and the `->` and `->>` JSON operators with the precedence of `||`,
//! - `PRAGMA [schema.]name [= value | (value)]`, whose value is parsed by a [`ParserExtension`]
//!   because it may be a literal, a signed number or a bare word such as `ON` or `WAL`.
//!
//! It does not claim to cover all of SQLite; each addition above is covered by the fixture.
//!
//! ```
//! let sqlite = chronicle_dialects::sqlite::dialect();
//! let parsed = chronicle_authoring::parse("SELECT a -> '$.x' FROM t WHERE b GLOB 'a*' AND c = ?", &sqlite);
//! assert!(parsed.errors().is_empty());
//! ```

use chronicle_authoring::extension::{ExtensionContext, ExtensionFailed, ParserExtension};
use chronicle_authoring::names::StandardLevel;
use chronicle_authoring::operator_form::{Form, Symbol, Word};
use chronicle_authoring::operators::Operator;
use chronicle_authoring::spec::{self, FormSpec, NodeRef, Primitive};
use chronicle_authoring::{Dialect, IdentifierQuote, Keyword, ParameterStyles, name, node_name};
use std::sync::LazyLock;

/// The SQLite dialect. Cheap to call: it is built once.
pub fn dialect() -> Dialect {
    static SQLITE: LazyLock<Dialect> = LazyLock::new(build);
    SQLITE.clone()
}

fn build() -> Dialect {
    let word = |text: &'static str| Word::other(text);
    let not = Word::from(Keyword::Not);
    let mut builder = Dialect::builder("sqlite")
        .reserve([word("PRAGMA")])
        // `main` is the default database; there is no catalog level above schema.
        .default_schema("main")
        .name_parts(2)
        // SQLite accepts all three quote forms for compatibility, and has no array subscripts.
        .identifier_quotes([
            IdentifierQuote::DoubleQuote,
            IdentifierQuote::Backtick,
            IdentifierQuote::Bracket,
        ])
        .subscripts(false)
        .non_reserved([word("GLOB"), word("REGEXP"), word("MATCH")])
        .parameters(ParameterStyles {
            colon_name: true,
            question_mark: true,
            ..ParameterStyles::default()
        })
        .operator(StandardLevel::Additive, Operator::infix(Symbol::Arrow))
        .operator(StandardLevel::Additive, Operator::infix(Symbol::LongArrow))
        .extension(name!("pragma_value"), PragmaValue)
        .statement_form(FormSpec::new(
            name!("pragma"),
            NodeRef::Private(node_name!("Pragma")),
            spec::seq([
                spec::word(word("PRAGMA")),
                spec::name_of(
                    spec::NameShape::Path,
                    spec::NameRole::Use,
                    spec::NamePosition::Function,
                ),
                spec::opt(spec::one_of([
                    spec::seq([
                        spec::symbol(Symbol::Eq),
                        spec::extension(name!("pragma_value")),
                    ]),
                    spec::seq([
                        spec::symbol(Symbol::LParen),
                        spec::extension(name!("pragma_value")),
                        spec::symbol(Symbol::RParen),
                    ]),
                ])),
            ]),
        ));
    for text in ["GLOB", "REGEXP", "MATCH"] {
        builder = builder
            .operator(StandardLevel::Predicate, Operator::infix(word(text)))
            .operator(
                StandardLevel::Predicate,
                Operator::infix(Form::words([not.clone(), word(text)])),
            );
    }
    builder
        .build()
        .unwrap_or_else(|error| unreachable!("the sqlite dialect is valid: {error}"))
}

/// The value of a `PRAGMA`: a literal, a signed number, or a bare word.
#[derive(Debug)]
struct PragmaValue;

impl ParserExtension for PragmaValue {
    fn parse(&self, cx: &mut dyn ExtensionContext) -> Result<(), ExtensionFailed> {
        if cx.at_symbol(0, &Symbol::Minus) || cx.at_symbol(0, &Symbol::Plus) {
            cx.bump();
            return cx
                .parse(Primitive::Literal)
                .map_err(|_| cx.expected("a number after the sign"));
        }
        if cx.at_end() {
            return Err(cx.expected("a pragma value"));
        }
        match cx.peek_text(0) {
            Some(text) if text.chars().next().is_some_and(char::is_alphabetic) => {
                cx.bump_keyword();
                Ok(())
            }
            _ => cx
                .parse(Primitive::Literal)
                .map_err(|_| cx.expected("a pragma value (a literal or a word)")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::dialect;

    #[test]
    fn unqualified_names_are_in_main_and_names_have_two_parts() {
        assert_eq!(dialect().default_schema(), Some("main"));
        assert_eq!(dialect().name_parts(), 2);
    }
}
