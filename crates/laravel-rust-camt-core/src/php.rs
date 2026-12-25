//! Small pieces of PHP's behaviour that the port needs.

/// The characters PHP's `trim()` removes by default: ASCII whitespace and the NUL byte.
const TRIM: &[char] = &[' ', '\t', '\n', '\r', '\0', '\x0B'];

/// Trims like PHP's `trim()`: only [`TRIM`], where Rust's `str::trim` also removes Unicode spaces.
pub(crate) fn trim(value: &str) -> &str {
    value.trim_matches(TRIM)
}

/// What PHP's date parser skips before and after a value: the ASCII whitespace characters, the NUL
/// byte and a no-break space. Other Unicode spaces are an error there.
const DATE_SPACE: &[char] = &[' ', '\t', '\n', '\r', '\x0B', '\x0C', '\0', '\u{A0}'];

/// Trims like PHP's date parser: only [`DATE_SPACE`], where [`trim`] leaves the form feed and the
/// no-break space.
pub(crate) fn date_trim(value: &str) -> &str {
    value.trim_matches(DATE_SPACE)
}
