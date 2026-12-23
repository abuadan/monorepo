//! Numbers: the one rule for where a number ends, shared by the scanner (extent) and the lexer
//! (whether a candidate is exactly one number).
//!
//! In the common set: `1`, `1.5` and `1.5E3`, with `e` in either case. Every other form is declared
//! in [`NumberForms`].

use crate::config::{
    DigitLedRun, DigitSeparators, LengthMultipliers, NumberForms, PointNumbers, RadixIntegers,
};
use crate::shape::{Multiplier, NumberShape, Radix};
use std::fmt;

/// The length in bytes of the longest number `text` starts with, or 0 if it starts with none.
pub(crate) fn number_len(text: &str, forms: NumberForms) -> usize {
    number_scan(text, forms).map_or(0, |scan| scan.len)
}

/// A number at the start of text: its length and which form it is. One reading decides both, so
/// the extent and the shape cannot disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NumberScan {
    pub(crate) len: usize,
    pub(crate) shape: NumberShape,
}

/// The longest number `text` starts with, or `None` if it starts with none.
pub(crate) fn number_scan(text: &str, forms: NumberForms) -> Option<NumberScan> {
    let bytes = text.as_bytes();
    if let Some((len, radix)) = radix_integer_len(bytes, forms) {
        return Some(NumberScan {
            len,
            shape: NumberShape::Radix(radix),
        });
    }
    let integer = digits_len(bytes, 0, Base::Decimal, forms.digit_separators);
    let mut end = integer;
    if integer > 0
        && forms.length_multipliers == LengthMultipliers::Present
        && let Some(multiplier) = bytes.get(end).copied().and_then(Multiplier::from_letter)
    {
        return Some(NumberScan {
            len: end + 1,
            shape: NumberShape::Length(multiplier),
        });
    }
    if bytes.get(end) == Some(&b'.') {
        let fraction = digits_len(bytes, end + 1, Base::Decimal, forms.digit_separators);
        let after_point = bytes.get(end + 1).copied();
        if fraction > 0 && (integer > 0 || forms.leading_point == PointNumbers::Number) {
            end += 1 + fraction;
        } else if fraction == 0
            && integer > 0
            && forms.trailing_point == PointNumbers::Number
            // `1..2` is `1` `..` `2`: a number never takes a point that starts `..`.
            && after_point != Some(b'.')
        {
            end += 1;
        }
    }
    if end == 0 {
        return None;
    }
    if bytes
        .get(end)
        .is_some_and(|byte| byte.eq_ignore_ascii_case(&b'e'))
    {
        let mut exponent = end + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let digits = digits_len(bytes, exponent, Base::Decimal, forms.digit_separators);
        if digits > 0 {
            end = exponent + digits;
        }
    }
    Some(NumberScan {
        len: end,
        shape: NumberShape::Decimal,
    })
}

/// Every number form a dialect can declare. The forms do not clash: text that is one clean number in
/// some dialect is read the same way here.
const EVERY_FORM: NumberForms = NumberForms {
    leading_point: PointNumbers::Number,
    trailing_point: PointNumbers::Number,
    radix_integers: RadixIntegers::HexOctalBinary,
    digit_separators: DigitSeparators::Underscore,
    length_multipliers: LengthMultipliers::Present,
    digit_led_run: DigitLedRun::Error,
};

/// Why text is not a whole number a `u64` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WholeNumberError {
    /// It has a point, an exponent or a length's multiplier, or is no number at all.
    NotWhole,
    /// It is larger than [`u64::MAX`].
    TooLarge,
}

impl fmt::Display for WholeNumberError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotWhole => f.write_str("not a whole number"),
            Self::TooLarge => write!(f, "a whole number larger than {}", u64::MAX),
        }
    }
}

impl std::error::Error for WholeNumberError {}

/// The value of a whole number as written, in any form a dialect can declare: `10`, `1_000`,
/// `0x1F`.
pub fn whole_number(text: &str) -> Result<u64, WholeNumberError> {
    let scan = number_scan(text, EVERY_FORM).filter(|scan| scan.len == text.len());
    let (digits, base) = match scan.map(|scan| scan.shape) {
        Some(NumberShape::Decimal) => (text, 10),
        Some(NumberShape::Radix(radix)) => (
            &text[2..],
            match radix {
                Radix::Binary => 2,
                Radix::Octal => 8,
                Radix::Hex => 16,
            },
        ),
        Some(NumberShape::Length(_)) | None => return Err(WholeNumberError::NotWhole),
    };
    let mut value: u64 = 0;
    for digit in digits.chars().filter(|ch| *ch != '_') {
        // A point, an exponent or its sign is no digit.
        let digit = digit.to_digit(base).ok_or(WholeNumberError::NotWhole)?;
        value = value
            .checked_mul(base.into())
            .and_then(|value| value.checked_add(digit.into()))
            .ok_or(WholeNumberError::TooLarge)?;
    }
    Ok(value)
}

/// The length and base of a `0x`, `0o` or `0b` integer at the start of `bytes`, if the dialect
/// declares it and digits follow the prefix.
fn radix_integer_len(bytes: &[u8], forms: NumberForms) -> Option<(usize, Radix)> {
    if bytes.first() != Some(&b'0') {
        return None;
    }
    let (radix, shape) = match (forms.radix_integers, bytes.get(1)?.to_ascii_lowercase()) {
        (RadixIntegers::Hex | RadixIntegers::HexOctalBinary, b'x') => (Base::Hex, Radix::Hex),
        (RadixIntegers::HexOctalBinary, b'o') => (Base::Octal, Radix::Octal),
        (RadixIntegers::HexOctalBinary, b'b') => (Base::Binary, Radix::Binary),
        _ => return None,
    };
    // An `_` may follow the prefix directly: `0x_FF`.
    let start = match (forms.digit_separators, bytes.get(2)) {
        (DigitSeparators::Underscore, Some(b'_'))
            if bytes.get(3).is_some_and(|byte| radix.is_digit(*byte)) =>
        {
            3
        }
        _ => 2,
    };
    let digits = digits_len(bytes, start, radix, forms.digit_separators);
    (digits > 0).then_some((start + digits, shape))
}

#[derive(Clone, Copy)]
enum Base {
    Binary,
    Octal,
    Decimal,
    Hex,
}

impl Base {
    fn is_digit(self, byte: u8) -> bool {
        match self {
            Self::Binary => matches!(byte, b'0' | b'1'),
            Self::Octal => matches!(byte, b'0'..=b'7'),
            Self::Decimal => byte.is_ascii_digit(),
            Self::Hex => byte.is_ascii_hexdigit(),
        }
    }
}

/// How many bytes of digits start at `start`, with single `_` between digits where declared.
fn digits_len(bytes: &[u8], start: usize, radix: Base, separators: DigitSeparators) -> usize {
    let mut end = start;
    while let Some(&byte) = bytes.get(end) {
        // An `_` counts only between two digits.
        let separator = byte == b'_'
            && separators == DigitSeparators::Underscore
            && end > start
            && bytes.get(end + 1).is_some_and(|next| radix.is_digit(*next));
        if !radix.is_digit(byte) && !separator {
            break;
        }
        end += 1;
    }
    end - start
}

#[cfg(test)]
mod tests {
    use super::{EVERY_FORM, WholeNumberError, number_len, whole_number};
    use crate::config::{
        DigitLedRun, DigitSeparators, LengthMultipliers, NumberForms, PointNumbers, RadixIntegers,
    };

    const COMMON_ONLY: NumberForms = NumberForms {
        leading_point: PointNumbers::Separate,
        trailing_point: PointNumbers::Separate,
        radix_integers: RadixIntegers::Absent,
        digit_separators: DigitSeparators::Absent,
        length_multipliers: LengthMultipliers::Absent,
        digit_led_run: DigitLedRun::Error,
    };

    #[test]
    fn the_common_forms_are_numbers_under_any_declaration() {
        for forms in [COMMON_ONLY, EVERY_FORM] {
            for text in ["1", "12.5", "1e10", "1.5e-3", "2E+4"] {
                assert_eq!(number_len(text, forms), text.len(), "{text}");
            }
            // The longest number, then whatever follows.
            assert_eq!(number_len("1.2.3", forms), 3);
            assert_eq!(number_len("1e", forms), 1);
            assert_eq!(number_len("1e+", forms), 1);
            assert_eq!(number_len("1eg3", forms), 1);
            assert_eq!(number_len("12.5x", forms), 4);
            assert_eq!(number_len("1..2", forms), 1);
            assert_eq!(number_len("x", forms), 0);
        }
    }

    #[test]
    fn declared_forms_extend_the_number() {
        let cases = [
            (".5", 0, 2),
            ("5.", 1, 2),
            ("5.e3", 1, 4),
            ("0x1F", 1, 4),
            ("0X1f", 1, 4),
            ("0o17", 1, 4),
            ("0b101", 1, 5),
            ("0b2", 1, 1),
            ("0x", 1, 1),
            ("0x_FF", 1, 5),
            ("1_000", 1, 5),
            ("1__0", 1, 1),
            ("1_", 1, 1),
            ("1_000.000_1", 1, 11),
            ("10K", 2, 3),
            ("2g", 1, 2),
            ("10Kb", 2, 3),
            ("1.5K", 3, 3),
        ];
        for (text, common, every) in cases {
            assert_eq!(
                number_len(text, COMMON_ONLY),
                common,
                "{text} (common only)"
            );
            assert_eq!(number_len(text, EVERY_FORM), every, "{text} (every form)");
        }
    }

    #[test]
    fn hex_alone_leaves_octal_and_binary_out() {
        let hex = NumberForms {
            radix_integers: RadixIntegers::Hex,
            ..COMMON_ONLY
        };
        assert_eq!(number_len("0x1F", hex), 4);
        assert_eq!(number_len("0o17", hex), 1);
        assert_eq!(number_len("0b1", hex), 1);
    }

    #[test]
    fn a_whole_number_error_says_what_is_wrong_without_the_number() {
        /// Exhaustive, so that a new variant does not compile until it is handled here
        /// (conventions.md R11).
        fn message(error: WholeNumberError) -> &'static str {
            match error {
                WholeNumberError::NotWhole => "not a whole number",
                WholeNumberError::TooLarge => "a whole number larger than 18446744073709551615",
            }
        }
        for text in ["1.5", "18446744073709551616"] {
            let error = whole_number(text).unwrap_err();
            let boxed: Box<dyn std::error::Error + Send + Sync> = Box::new(error);
            assert_eq!(boxed.to_string(), message(error), "{text}");
        }
    }

    #[test]
    fn a_whole_number_is_read_in_every_form() {
        use WholeNumberError::{NotWhole, TooLarge};
        let cases = [
            ("0", Ok(0)),
            ("007", Ok(7)),
            ("1_000", Ok(1_000)),
            ("0x1F", Ok(31)),
            ("0X_f_f", Ok(255)),
            ("0o17", Ok(15)),
            ("0B1_01", Ok(5)),
            ("18446744073709551615", Ok(u64::MAX)),
            ("18446744073709551616", Err(TooLarge)),
            ("0x1_0000_0000_0000_0000", Err(TooLarge)),
            ("1.5", Err(NotWhole)),
            (".5", Err(NotWhole)),
            ("5.", Err(NotWhole)),
            ("1e3", Err(NotWhole)),
            ("10K", Err(NotWhole)),
            ("", Err(NotWhole)),
            ("0x", Err(NotWhole)),
            ("1__0", Err(NotWhole)),
            ("-1", Err(NotWhole)),
            ("'1'", Err(NotWhole)),
        ];
        for (text, value) in cases {
            assert_eq!(whole_number(text), value, "{text}");
        }
    }
}
