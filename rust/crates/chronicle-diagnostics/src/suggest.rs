//! Finding what the writer probably meant.

use std::collections::BTreeMap;

/// The candidate closest to `word`, if one is close enough to be a likely misspelling.
///
/// Distance is the optimal string alignment distance (insert, delete, substitute, and swap two
/// neighbours), compared without regard to case. A word that already equals a candidate is not a
/// misspelling, so it gets no match. A word of up to five characters may be one edit away, a longer
/// one two, and a word of one character none.
///
/// It reads every candidate. To look up many words among the same candidates, use [`Spellings`].
pub fn closest_match<'a>(
    word: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let word: Vec<char> = lowered(word).collect();
    let allowed = allowed_distance(&word);
    let mut comparison = Comparison::with(&word);
    let mut best: Option<(usize, &'a str)> = None;
    for candidate in candidates {
        comparison.keep(0);
        if !comparison.read(lowered(candidate), allowed) {
            continue;
        }
        let distance = comparison.distance();
        if distance == 0 || distance > allowed {
            continue;
        }
        if best.is_none_or(|(current, _)| distance < current) {
            best = Some((distance, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// Words to look misspelled words up in, each known by its position in the order they were given.
///
/// [`Spellings::closest`] gives the word [`closest_match`] would, without comparing with every
/// word: the words are sorted, and once the start of one is too far from the word looked up, all
/// words with that start are passed over together.
#[derive(Debug, Clone)]
pub struct Spellings {
    /// By `text`, each text once.
    sorted: Vec<Spelling>,
}

/// The words that are the same but for case.
#[derive(Debug, Clone)]
struct Spelling {
    /// In lower case.
    text: Vec<char>,
    /// Where the words stand, in order.
    positions: Vec<usize>,
}

impl<S: AsRef<str>> FromIterator<S> for Spellings {
    fn from_iter<I: IntoIterator<Item = S>>(words: I) -> Self {
        let mut by_text: BTreeMap<Vec<char>, Vec<usize>> = BTreeMap::new();
        for (position, word) in words.into_iter().enumerate() {
            let text = lowered(word.as_ref()).collect();
            by_text.entry(text).or_default().push(position);
        }
        let sorted = by_text
            .into_iter()
            .map(|(text, positions)| Spelling { text, positions })
            .collect();
        Self { sorted }
    }
}

impl Spellings {
    /// The positions of the words that equal `word` but for case, in order.
    pub fn same(&self, word: &str) -> &[usize] {
        let word: Vec<char> = lowered(word).collect();
        self.sorted
            .binary_search_by(|spelling| spelling.text.cmp(&word))
            .ok()
            .and_then(|index| self.sorted.get(index))
            .map_or(&[], |spelling| &spelling.positions)
    }

    /// The position of the word closest to `word` among those `accept` takes, if one is close
    /// enough (see [`closest_match`]). Of equally close words the first given wins.
    pub fn closest(&self, word: &str, accept: impl Fn(usize) -> bool) -> Option<usize> {
        let word: Vec<char> = lowered(word).collect();
        // Most misspellings are one edit away, and looking no further than that rules out far more.
        (1..=allowed_distance(&word)).find_map(|distance| self.first_at(distance, &word, &accept))
    }

    /// The first position `accept` takes of a word exactly `distance` from `word`.
    fn first_at(
        &self,
        distance: usize,
        word: &[char],
        accept: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let mut comparison = Comparison::with(word);
        let mut first: Option<usize> = None;
        let mut rest = self.sorted.as_slice();
        while let Some((spelling, after)) = rest.split_first() {
            // What it shares with the text before it is compared already.
            let shared = comparison.shared_with(&spelling.text);
            comparison.keep(shared);
            if !comparison.read(spelling.text.iter().skip(shared).copied(), distance) {
                let too_far = &comparison.text;
                let skipped = rest.partition_point(|other| other.text.starts_with(too_far));
                rest = rest.get(skipped..).unwrap_or_default();
                continue;
            }
            rest = after;
            if comparison.distance() != distance {
                continue;
            }
            let earlier = spelling
                .positions
                .iter()
                .copied()
                .take_while(|&position| first.is_none_or(|first| position < first))
                .find(|&position| accept(position));
            first = earlier.or(first);
        }
        first
    }
}

/// `word` as it is compared: without regard to case.
fn lowered(word: &str) -> impl Iterator<Item = char> {
    word.chars().flat_map(char::to_lowercase)
}

/// The most edits a misspelling of any length may have.
const MOST_EDITS: usize = 2;

/// How many edits away a misspelling of `word` may be: one for every three characters, from one
/// to [`MOST_EDITS`], but never the whole word.
fn allowed_distance(word: &[char]) -> usize {
    (word.len() / 3)
        .clamp(1, MOST_EDITS)
        .min(word.len().saturating_sub(1))
}

/// Stands for every distance over [`MOST_EDITS`].
const TOO_FAR: usize = MOST_EDITS + 1;

/// The distances from one start of a text to the starts of the word whose length differs by at
/// most [`MOST_EDITS`]; the others are too far by length alone. Cell `c` of row `r` is for the
/// first `r + c - MOST_EDITS` characters of the word.
type Row = [usize; 2 * MOST_EDITS + 1];

/// The comparison of a word with a text, read one character at a time. It can go back to any start
/// of the text, so that texts with the same start are compared with it once.
struct Comparison<'w> {
    word: &'w [char],
    /// What was read of the text.
    text: Vec<char>,
    /// One row for each start of `text`, the empty one included.
    rows: Vec<Row>,
}

impl<'w> Comparison<'w> {
    fn with(word: &'w [char]) -> Self {
        let empty = std::array::from_fn(|cell| match cell.checked_sub(MOST_EDITS) {
            Some(length) if length <= word.len() => length,
            Some(_) | None => TOO_FAR,
        });
        Self {
            word,
            text: Vec::new(),
            rows: vec![empty],
        }
    }

    /// How many characters `text` starts with that were read already.
    fn shared_with(&self, text: &[char]) -> usize {
        let pairs = self.text.iter().zip(text);
        pairs.take_while(|(read, new)| read == new).count()
    }

    /// Goes back to the first `length` characters of the text.
    fn keep(&mut self, length: usize) {
        self.text.truncate(length);
        self.rows.truncate(length + 1);
    }

    /// Reads on, and stops with `false` after the first character that puts every text with this
    /// start more than `allowed` away.
    fn read(&mut self, characters: impl IntoIterator<Item = char>, allowed: usize) -> bool {
        characters.into_iter().all(|ch| {
            self.push(ch);
            // A row's least distance is never less than the row's before it.
            self.rows[self.rows.len() - 1]
                .iter()
                .any(|&distance| distance <= allowed)
        })
    }

    fn push(&mut self, ch: char) {
        #[cfg(test)]
        CHARACTERS_READ.set(CHARACTERS_READ.get() + 1);
        let previous_ch = self.text.last().copied();
        self.text.push(ch);
        let read = self.text.len();
        let previous = self.rows[read - 1];
        let mut row = [TOO_FAR; 2 * MOST_EDITS + 1];
        for cell in 0..row.len() {
            let Some(length) = (read + cell).checked_sub(MOST_EDITS) else {
                continue;
            };
            if length > self.word.len() {
                break;
            }
            let mut value = previous.get(cell + 1).map_or(TOO_FAR, |above| above + 1);
            if length > 0 {
                let cost = usize::from(self.word[length - 1] != ch);
                value = value.min(previous[cell] + cost);
                if cell > 0 {
                    value = value.min(row[cell - 1] + 1);
                }
            }
            if length > 1
                && read > 1
                && self.word[length - 2] == ch
                && Some(self.word[length - 1]) == previous_ch
            {
                value = value.min(self.rows[read - 2][cell] + 1);
            }
            row[cell] = value.min(TOO_FAR);
        }
        self.rows.push(row);
    }

    /// The distance from the word to the text read so far, up to [`TOO_FAR`].
    fn distance(&self) -> usize {
        (self.word.len() + MOST_EDITS)
            .checked_sub(self.text.len())
            .and_then(|cell| self.rows[self.text.len()].get(cell).copied())
            .unwrap_or(TOO_FAR)
    }
}

#[cfg(test)]
thread_local! {
    /// How many characters of candidates were compared.
    static CHARACTERS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
    fn two_edits_are_allowed_from_six_characters_on() {
        for (word, candidate, expected) in [
            ("a", "b", None),
            ("ab", "ac", Some("ac")),
            ("abcde", "abcdX", Some("abcdX")),
            ("abcde", "abcXY", None),
            ("abcdef", "abcdXY", Some("abcdXY")),
            ("abcdef", "abcXYZ", None),
            ("abcdefghi", "abcdefXYZ", None),
            // Characters are counted, not bytes.
            ("éàüö", "éàXY", None),
        ] {
            assert_eq!(closest_match(word, [candidate]), expected, "{word}");
            let spellings: Spellings = [candidate].into_iter().collect();
            let found = spellings.closest(word, |_| true).map(|_| candidate);
            assert_eq!(found, expected, "{word}");
        }
    }

    #[test]
    fn the_nearest_candidate_wins() {
        assert_eq!(
            closest_match("lmit", ["LIMIT", "LIMITS", "LINT"]),
            Some("LIMIT")
        );
    }

    /// The distance with nothing left out: the full table, for any two words.
    fn full_distance(a: &[char], b: &[char]) -> usize {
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

    /// What [`closest_match`] and [`Spellings::closest`] promise, by comparing with every word.
    fn closest_by_comparing_all(
        word: &str,
        words: &[String],
        accept: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let word: Vec<char> = lowered(word).collect();
        let allowed = (word.len() / 3).clamp(1, 2);
        let distances = words.iter().enumerate().map(|(index, candidate)| {
            let candidate: Vec<char> = lowered(candidate).collect();
            (full_distance(&word, &candidate), index)
        });
        distances
            .filter(|&(distance, _)| distance > 0 && distance <= allowed && distance < word.len())
            .filter(|&(_, index)| accept(index))
            .min()
            .map(|(_, index)| index)
    }

    #[test]
    fn the_same_word_is_found_as_by_comparing_with_every_word() {
        let mut state = 7_u32;
        let mut below = |bound: u32| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) % bound
        };
        // Few letters, so that near, equal and swapped words are common. `İ` is two characters in
        // lower case.
        let mut word = |longest: u32| -> String {
            (0..below(longest + 1))
                .map(|_| ['a', 'B', 'b', '_', 'é', 'İ'][below(6) as usize])
                .collect()
        };
        for round in 0..3_000 {
            let longest = 2 + round % 8;
            let words: Vec<String> = (0..round % 40).map(|_| word(longest)).collect();
            let spellings: Spellings = words.iter().collect();
            let wanted = word(longest);
            let every = closest_by_comparing_all(&wanted, &words, |_| true);
            assert_eq!(
                closest_match(&wanted, words.iter().map(String::as_str)),
                every.map(|index| words[index].as_str()),
                "{wanted:?} in {words:?}"
            );
            assert_eq!(
                spellings.closest(&wanted, |_| true),
                every,
                "{wanted:?} in {words:?}"
            );
            let odd = |index: usize| index % 2 == 1;
            assert_eq!(
                spellings.closest(&wanted, odd),
                closest_by_comparing_all(&wanted, &words, odd),
                "{wanted:?} in {words:?}"
            );
            let same: Vec<usize> = (0..words.len())
                .filter(|&index| lowered(&words[index]).eq(lowered(&wanted)))
                .collect();
            assert_eq!(spellings.same(&wanted), same, "{wanted:?} in {words:?}");
        }
    }

    #[test]
    fn looking_up_twice_the_words_in_twice_the_words_is_about_twice_the_work() {
        // The words have the same few lengths, so length alone rules out little.
        let work = |count: usize| {
            let spellings: Spellings = (0..count).map(|i| format!("tab{i}")).collect();
            let before = CHARACTERS_READ.get();
            for i in 0..count {
                assert_eq!(spellings.closest(&format!("tbb{i}"), |_| true), Some(i));
            }
            CHARACTERS_READ.get() - before
        };
        let (once, twice) = (work(500), work(1_000));
        assert!(
            2 * twice < 5 * once,
            "{once} characters read for 500 words, {twice} for 1,000"
        );
    }
}
