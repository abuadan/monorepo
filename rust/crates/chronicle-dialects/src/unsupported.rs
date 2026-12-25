//! How a dialect states its list of what it does not read yet (D93): the constructs, grouped by the
//! place where they begin.

use chronicle_authoring::DialectBuilder;
use chronicle_authoring::operator_form::{Form, Part, Symbol, Word};
use chronicle_authoring::spec::{UnsupportedConstruct, UnsupportedPlace};

/// The constructs that begin at one place.
pub(crate) struct At {
    pub(crate) place: UnsupportedPlace,
    pub(crate) constructs: &'static [Construct],
}

/// A construct: the words and symbols it begins with, with a space between each two, what a message
/// calls it if not by them, and a statement that has it.
pub(crate) struct Construct {
    begins: &'static str,
    name: Option<&'static str>,
    example: &'static str,
}

/// The construct that starts with `begins`, as in the statement `example`.
pub(crate) const fn starts(begins: &'static str, example: &'static str) -> Construct {
    Construct {
        begins,
        name: None,
        example,
    }
}

impl Construct {
    /// Call it `name` in a message, which would not be true of its first words: the dialect reads
    /// them elsewhere, or they hold more than the construct. The name quotes its SQL itself.
    pub(crate) const fn named(self, name: &'static str) -> Self {
        Self {
            name: Some(name),
            ..self
        }
    }
}

/// Add `listed` to what the dialect does not read yet.
pub(crate) fn declare(builder: DialectBuilder, listed: &[At]) -> DialectBuilder {
    listed.iter().fold(builder, |builder, at| {
        at.constructs.iter().fold(builder, |builder, construct| {
            let begins = UnsupportedConstruct::from(form(construct.begins));
            let named = match construct.name {
                Some(name) => begins.named(name),
                None => begins,
            };
            builder.not_supported_yet(named, at.place, construct.example)
        })
    })
}

#[allow(
    clippy::expect_used,
    reason = "invariant: `begins` is a literal of a dialect here, and building the dialect tests it"
)]
fn form(begins: &str) -> Form {
    let part = |text: &str| {
        if text.starts_with(|first: char| first.is_ascii_alphabetic()) {
            Part::Word(Word::other(text))
        } else {
            Part::Symbol(Symbol::custom(text).expect("a word or a symbol"))
        }
    };
    Form::from(begins.split(' ').map(part).collect::<Vec<_>>())
}
