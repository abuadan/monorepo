//! Which statement a parse error belongs to (D78).

use chronicle_lexer::{TextRange, TextSize};

/// For each of `statements`, whether one of `errors` belongs to it.
///
/// An error belongs to the last statement that starts at or before it, provided it is inside that
/// statement or no token of `significant` (neither whitespace nor a comment) lies between the two.
/// Anything else (a `;` or another token in between) means it belongs to no statement.
///
/// `statements` and `significant` are in source order; `errors` need not be. The tokens are read
/// once, however many errors there are, and not at all if there are none.
pub(super) fn broken_statements(
    statements: &[TextRange],
    significant: impl Iterator<Item = TextRange>,
    errors: impl IntoIterator<Item = TextSize>,
) -> Vec<bool> {
    let mut broken = vec![false; statements.len()];
    let mut errors = errors.into_iter().peekable();
    if errors.peek().is_none() {
        return broken;
    }
    let mut starts = significant
        .filter(|token| !token.is_empty())
        .map(TextRange::start)
        .peekable();
    // Where the first token after each statement starts: the last place its errors can be.
    let reaches: Vec<Option<TextSize>> = statements
        .iter()
        .map(|statement| {
            while starts.next_if(|start| *start < statement.end()).is_some() {}
            starts.peek().copied()
        })
        .collect();
    for at in errors {
        let started = statements.partition_point(|statement| statement.start() <= at);
        let Some(last) = started.checked_sub(1) else {
            continue;
        };
        if let (Some(slot), Some(reach)) = (broken.get_mut(last), reaches.get(last)) {
            *slot |= reach.is_none_or(|reach| at <= reach);
        }
    }
    broken
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(start.into(), end.into())
    }

    /// The rule of D78 read off directly, one error at a time: the last statement that starts at
    /// or before the error, if no significant token lies between its end and the error.
    fn owner(statements: &[TextRange], significant: &[TextRange], at: TextSize) -> Option<usize> {
        let index = statements.iter().rposition(|s| s.start() <= at)?;
        let end = statements[index].end();
        let blocked = |token: &TextRange| {
            !token.is_empty() && token.end() > end && token.start() < at && at > end
        };
        (!significant.iter().any(blocked)).then_some(index)
    }

    #[test]
    fn many_errors_read_each_token_once() {
        // `s ;` over and over, with an error at every `;` and one after it.
        let work = |count: u32| {
            let statements: Vec<_> = (0..count).map(|i| range(4 * i, 4 * i + 1)).collect();
            let tokens =
                (0..count).flat_map(|i| [range(4 * i, 4 * i + 1), range(4 * i + 2, 4 * i + 3)]);
            let errors = (0..count).flat_map(|i| [(4 * i + 2).into(), (4 * i + 3).into()]);
            let read = Cell::new(0_u32);
            let counted = tokens.inspect(|_| read.set(read.get() + 1));
            let broken = broken_statements(&statements, counted, errors);
            assert!(broken.iter().all(|&broken| broken));
            read.get()
        };
        let (once, twice) = (work(500), work(1_000));
        assert!(
            twice <= 2 * once + 2,
            "{once} tokens read for 500 statements, {twice} for 1,000"
        );
    }

    #[test]
    fn every_error_has_the_owner_the_rule_gives_it() {
        // Layouts of statements, tokens between them and gaps, from a fixed generator.
        let mut state = 7_u32;
        let mut below = |bound: u32| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) % bound
        };
        for _ in 0..500 {
            let (mut statements, mut tokens, mut end) = (Vec::new(), Vec::new(), 0);
            for _ in 0..below(9) {
                let start = end + below(3);
                end = start + below(4);
                let token = range(start, end);
                tokens.push(token);
                if below(2) == 0 {
                    statements.push(token);
                }
            }
            for at in (0..end + 3).map(TextSize::from) {
                let mut expected = vec![false; statements.len()];
                if let Some(index) = owner(&statements, &tokens, at) {
                    expected[index] = true;
                }
                let found = broken_statements(&statements, tokens.iter().copied(), [at]);
                assert_eq!(found, expected, "{statements:?} {tokens:?} {at:?}");
            }
            // All at once, last first: the order of the errors does not matter.
            let all: Vec<_> = (0..end + 3).rev().step_by(2).map(TextSize::from).collect();
            let mut expected = vec![false; statements.len()];
            for index in all.iter().filter_map(|&at| owner(&statements, &tokens, at)) {
                expected[index] = true;
            }
            let found = broken_statements(&statements, tokens.iter().copied(), all);
            assert_eq!(found, expected, "{statements:?} {tokens:?}");
        }
    }
}
