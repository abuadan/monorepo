//! Finding what the writer probably meant.

/// The candidate closest to `word`, if one is close enough to be a likely misspelling.
///
/// Distance is the optimal string alignment distance (insert, delete, substitute, and swap two
/// neighbours), compared without regard to case. A word that already equals a candidate is not a
/// misspelling, so it gets no match. The allowed distance grows with the length of the word: a
/// four-letter word may be one edit away, a longer one two.
pub fn closest_match<'a>(
    word: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let word: Vec<char> = word.chars().flat_map(char::to_lowercase).collect();
    let allowed = (word.len() / 3).clamp(1, 2);
    let mut best: Option<(usize, &'a str)> = None;
    for candidate in candidates {
        let lowered: Vec<char> = candidate.chars().flat_map(char::to_lowercase).collect();
        let distance = distance(&word, &lowered);
        if distance == 0 || distance > allowed || distance >= word.len() {
            continue;
        }
        if best.is_none_or(|(current, _)| distance < current) {
            best = Some((distance, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

fn distance(a: &[char], b: &[char]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut table = vec![vec![0_usize; m + 1]; n + 1];
    for (i, row) in table.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in table[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut value = (table[i - 1][j] + 1)
                .min(table[i][j - 1] + 1)
                .min(table[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                value = value.min(table[i - 2][j - 2] + 1);
            }
            table[i][j] = value;
        }
    }
    table[n][m]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swap_or_a_slip_is_a_likely_misspelling() {
        let words = ["SELECT", "FROM", "WHERE", "GROUP"];
        assert_eq!(closest_match("FORM", words), Some("FROM"));
        assert_eq!(closest_match("selct", words), Some("SELECT"));
        assert_eq!(closest_match("WHRE", words), Some("WHERE"));
        assert_eq!(closest_match("grop", words), Some("GROUP"));
    }

    #[test]
    fn an_exact_or_distant_word_gets_no_suggestion() {
        let words = ["SELECT", "FROM"];
        assert_eq!(closest_match("from", words), None);
        assert_eq!(closest_match("banana", words), None);
        assert_eq!(closest_match("by", ["AS"]), None);
        assert_eq!(closest_match("x", ["y"]), None);
    }

    #[test]
    fn the_nearest_candidate_wins() {
        assert_eq!(
            closest_match("lmit", ["LIMIT", "LIMITS", "LINT"]),
            Some("LIMIT")
        );
    }
}
