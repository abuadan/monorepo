//! What rules a hook out before its first words are compared with the next tokens.

use crate::hook::{FirstWords, HookPlace, HookSlot, ParserApi, Reported, SyntaxHook};
use crate::name;
use crate::operator_form::{Symbol, Word};
use crate::spec::Terminal;

#[derive(Debug)]
struct Begins(FirstWords);

impl SyntaxHook for Begins {
    fn first_words(&self) -> FirstWords {
        self.0.clone()
    }

    fn parse(&self, _: &mut ParserApi<'_>) -> Result<(), Reported> {
        Ok(())
    }
}

fn slot(words: FirstWords) -> HookSlot {
    HookSlot::new(Begins(words), HookPlace::Expression)
}

fn word(text: &str) -> FirstWords {
    FirstWords::word(Word::other(text))
}

/// Ruling out a hook that does begin would change what is parsed, so each way must stay.
#[test]
fn a_hook_is_never_ruled_out_by_a_token_it_begins_with() {
    let hook = slot(
        word("Coalesce")
            .or(word("no_2").then(Symbol::LParen))
            .or(FirstWords::symbol(Symbol::Arrow)),
    );
    for text in ["COALESCE", "coalesce", "cOALESCE", "NO_2", "no_2", "->"] {
        assert_eq!(hook.dispatch_at(text), hook.dispatch(), "{text}");
    }
    // The text does not tell a literal or a prefixed word, so nothing rules these out.
    let literal = slot(word("a").or(FirstWords::token_form(name!("stage"))));
    for text in ["@stage", "'x'", "", "é"] {
        assert_eq!(literal.dispatch_at(text), literal.dispatch(), "{text}");
    }
    assert!(matches!(literal.dispatch()[1][0], Terminal::Token(_)));
}

#[test]
fn a_hook_is_ruled_out_by_most_other_tokens() {
    let hook = slot(word("COALESCE").or(FirstWords::symbol(Symbol::LParen)));
    for text in ["", "a", "coalesc", "'x'", "é", ")"] {
        assert!(hook.dispatch_at(text).is_empty(), "{text}");
    }
}
