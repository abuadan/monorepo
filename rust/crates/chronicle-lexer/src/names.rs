//! Words: where one ends (extent) and whether it is a name (validity), D91.
//!
//! The scanner ends a word by one rule for every dialect: ASCII letters, digits and `_`, `$` where
//! it is a word character, and every non-ASCII character that is not whitespace. It needs no
//! repertoire. The lexer then checks the whole word against the dialect's [`Names`] once.

use crate::config::{DollarSign, LeadingUnderscore, LexicalConfig, Names, Repertoire, Whitespace};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// Whether `ch` is whitespace under `whitespace`.
pub(crate) fn is_whitespace(ch: char, whitespace: Whitespace) -> bool {
    match whitespace {
        Whitespace::Ascii => ch.is_ascii_whitespace(),
        // `char::is_whitespace` is exactly the Unicode `White_Space` property.
        Whitespace::Unicode => ch.is_whitespace(),
    }
}

/// Whether `ch` continues a word (or a digit-led run) under the extent rule.
pub(crate) fn is_word_char(ch: char, config: &LexicalConfig) -> bool {
    ch.is_ascii_alphanumeric()
        || ch == '_'
        || (ch == '$' && config.dollar_sign == DollarSign::WordCharacter)
        || (!ch.is_ascii() && !is_whitespace(ch, config.whitespace))
}

/// Whether `ch` starts a word candidate. A digit starts a number candidate instead.
pub(crate) fn starts_word(ch: char, config: &LexicalConfig) -> bool {
    !ch.is_ascii_digit() && is_word_char(ch, config)
}

/// Whether the whole `word` is a name under `names`. `$` counts as a name character only where
/// `dollar` says so; it never starts a name.
pub(crate) fn is_name(word: &str, names: Names, dollar: DollarSign) -> bool {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let starts = match first {
        'a'..='z' | 'A'..='Z' => true,
        '_' => names.leading_underscore == LeadingUnderscore::Allowed,
        ch if !ch.is_ascii() => non_ascii_starts(ch, names.repertoire),
        _ => false,
    };
    starts
        && chars.all(|ch| match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' => true,
            '$' => dollar == DollarSign::WordCharacter,
            ch if !ch.is_ascii() => non_ascii_continues(ch, names.repertoire),
            _ => false,
        })
}

fn non_ascii_starts(ch: char, repertoire: Repertoire) -> bool {
    match repertoire {
        Repertoire::Ascii => false,
        Repertoire::UnicodeStandard => is_standard_start(ch),
        Repertoire::AnyNonAscii => true,
    }
}

fn non_ascii_continues(ch: char, repertoire: Repertoire) -> bool {
    match repertoire {
        Repertoire::Ascii => false,
        Repertoire::UnicodeStandard => {
            is_standard_start(ch)
                || ch == '\u{B7}'
                || matches!(
                    ch.general_category(),
                    GeneralCategory::NonspacingMark
                        | GeneralCategory::SpacingMark
                        | GeneralCategory::DecimalNumber
                        | GeneralCategory::ConnectorPunctuation
                        | GeneralCategory::Format
                )
        }
        Repertoire::AnyNonAscii => true,
    }
}

/// SQL:2023 5.2 `<identifier start>`: general category Lu, Ll, Lt, Lm, Lo or Nl.
fn is_standard_start(ch: char) -> bool {
    matches!(
        ch.general_category(),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
            | GeneralCategory::LetterNumber
    )
}

#[cfg(test)]
mod tests {
    use super::is_name;
    use crate::config::{DollarSign, LeadingUnderscore, Names, Repertoire};

    fn names(repertoire: Repertoire, leading_underscore: LeadingUnderscore) -> Names {
        Names {
            repertoire,
            leading_underscore,
        }
    }

    #[test]
    fn the_ascii_part_of_a_name_is_the_same_in_every_repertoire() {
        for repertoire in [
            Repertoire::Ascii,
            Repertoire::UnicodeStandard,
            Repertoire::AnyNonAscii,
        ] {
            let names = names(repertoire, LeadingUnderscore::Rejected);
            assert!(is_name("a1_b", names, DollarSign::Symbol));
            assert!(!is_name("1a", names, DollarSign::Symbol));
            assert!(!is_name("_a", names, DollarSign::Symbol));
            assert!(!is_name("a$b", names, DollarSign::Symbol));
            assert!(is_name("a$b", names, DollarSign::WordCharacter));
            assert!(!is_name("$a", names, DollarSign::WordCharacter));
            assert!(!is_name("", names, DollarSign::Symbol));
        }
        let underscore = names(Repertoire::Ascii, LeadingUnderscore::Allowed);
        assert!(is_name("_a", underscore, DollarSign::Symbol));
    }

    #[test]
    fn the_standard_repertoire_follows_the_general_categories() {
        let standard = names(Repertoire::UnicodeStandard, LeadingUnderscore::Rejected);
        // Starts: Ll, Lo, Nl (Roman numeral one).
        for name in ["é", "日本", "\u{2160}x"] {
            assert!(is_name(name, standard, DollarSign::Symbol), "{name}");
        }
        // Extends: U+00B7, Mn (combining acute), Nd (Arabic-Indic digit), Cf (zero-width joiner).
        for name in ["a\u{B7}b", "e\u{301}", "a\u{661}", "a\u{200D}b"] {
            assert!(is_name(name, standard, DollarSign::Symbol), "{name:?}");
        }
        // Not a start: Mn, Nd. Not anywhere: So (€), Zs (no-break space).
        for name in ["\u{301}a", "\u{661}a", "a€", "a\u{A0}b"] {
            assert!(!is_name(name, standard, DollarSign::Symbol), "{name:?}");
        }
    }

    #[test]
    fn the_other_repertoires_take_no_or_every_non_ascii_character() {
        let ascii = names(Repertoire::Ascii, LeadingUnderscore::Allowed);
        let any = names(Repertoire::AnyNonAscii, LeadingUnderscore::Allowed);
        for name in ["café", "€", "a\u{A0}b"] {
            assert!(!is_name(name, ascii, DollarSign::Symbol), "{name:?}");
            assert!(is_name(name, any, DollarSign::Symbol), "{name:?}");
        }
    }
}
