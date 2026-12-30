//! Typed error definitions for `laravel-rust-camt-core`.

use std::fmt::{self, Write as _};

use thiserror::Error;

/// The most characters of the document's own text that one error message repeats.
const ECHO_LIMIT: usize = 120;

/// Repeats a short, printable part of the document in an error message.
///
/// Everything that is not a printable ASCII character becomes `?` and the text stops after
/// [`ECHO_LIMIT`] characters, so a crafted document can put neither statement data nor fake
/// log lines into an error. The rest of a message is the port's own text and is written as it
/// is: an element name, a namespace or a parser's error text goes through here where the
/// message is built, and so does everything a value could hide in.
pub(crate) fn echo(text: &str) -> Echo<'_> {
    Echo(text)
}

/// The bounded view of the document's text that [`echo`] returns.
pub(crate) struct Echo<'a>(&'a str);

impl fmt::Display for Echo<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (position, c) in self.0.chars().enumerate() {
            if position == ECHO_LIMIT {
                return f.write_str("...");
            }
            f.write_char(if c.is_ascii_graphic() { c } else { '?' })?;
        }
        Ok(())
    }
}

/// Errors returned while parsing, validating, or reading ISO 20022 CAMT messages.
///
/// Replaces `Genkgo\Camt\Exception\ReaderException`,
/// `Genkgo\Camt\Exception\InvalidMessageException`, `InvalidArgumentException`,
/// and `Money\Exception\UnknownCurrencyException` from PHP `genkgo/camt`.
///
/// A message names the rule that failed and where. It never repeats a value from the statement
/// (an amount, an IBAN, a date, a name), and the element names and the parser's text it does
/// repeat are cut short and stripped of control characters where the message is built, so the
/// message is safe to log.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CamtError {
    /// The XML input was empty or had no root element.
    #[error("empty CAMT document")]
    EmptyDocument,

    /// The XML input was malformed, contained a forbidden DTD/external entity, or failed character decoding.
    ///
    /// The text names the rule that failed; what it repeats of the document is cut short.
    #[error("malformed CAMT XML")]
    Xml(String),

    /// The document namespace did not match any configured [`crate::MessageFormat`].
    #[error("unsupported CAMT message format namespace: {}", echo(.xmlns))]
    UnsupportedFormat {
        /// The `xmlns` attribute found on the `<Document>` root element (or empty if missing).
        xmlns: String,
    },

    /// Structural ISO 20022 schema validation failed.
    ///
    /// The text is the port's own; an element name it repeats is cut short.
    #[error("CAMT schema validation failed: {}", .0)]
    SchemaValidation(String),

    /// A required CAMT message field was missing or invalid during decoding.
    #[error("invalid CAMT message: {}", .0)]
    InvalidMessage(String),

    /// An IBAN value failed ISO 13616 length, structure, or mod-97 checksum validation.
    #[error("invalid IBAN")]
    InvalidIban,

    /// A monetary amount string could not be parsed as an exact decimal number.
    #[error("invalid monetary amount: {}", .0)]
    InvalidMoney(String),

    /// A currency code is not a recognised ISO 4217 currency.
    ///
    /// The code is in the variant for a caller that matches it; the message leaves it out.
    #[error("unknown ISO 4217 currency code")]
    UnknownCurrency(String),

    /// A date or date-time string could not be decoded.
    #[error("invalid date or date-time: {}", .0)]
    InvalidDate(String),

    /// A configured parser safety limit (bytes, nesting depth, element count, or record/entry count) was exceeded.
    #[error("parser limit exceeded: {limit} (max {max})")]
    LimitExceeded {
        /// The name of the limit that was exceeded.
        limit: &'static str,
        /// The configured maximum value.
        max: usize,
    },

    /// Reading a CAMT file from disk failed.
    #[error("failed to read CAMT file: {0}")]
    Io(#[from] std::io::Error),
}
