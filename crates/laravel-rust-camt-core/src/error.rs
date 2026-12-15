//! Typed error definitions for `laravel-rust-camt-core`.

use thiserror::Error;

/// Errors returned while parsing, validating, or reading ISO 20022 CAMT messages.
///
/// Replaces `Genkgo\Camt\Exception\ReaderException`,
/// `Genkgo\Camt\Exception\InvalidMessageException`, `InvalidArgumentException`,
/// and `Money\Exception\UnknownCurrencyException` from PHP `genkgo/camt`.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CamtError {
    /// The XML input was empty or had no root element.
    #[error("empty CAMT document")]
    EmptyDocument,

    /// The XML input was malformed, contained a forbidden DTD/external entity, or failed UTF-8 decoding.
    #[error("invalid XML: {0}")]
    Xml(String),

    /// The document namespace did not match any configured [`crate::MessageFormat`].
    #[error("unsupported CAMT message format namespace: {xmlns}")]
    UnsupportedFormat {
        /// The `xmlns` attribute found on the `<Document>` root element (or empty if missing).
        xmlns: String,
    },

    /// Structural ISO 20022 schema validation failed.
    #[error("CAMT schema validation failed: {0}")]
    SchemaValidation(String),

    /// A required CAMT message field was missing or invalid during decoding.
    #[error("invalid CAMT message: {0}")]
    InvalidMessage(String),

    /// An IBAN value failed ISO 13616 length, structure, or mod-97 checksum validation.
    #[error("invalid IBAN")]
    InvalidIban,

    /// A monetary amount string could not be parsed as an exact decimal number.
    #[error("invalid monetary amount: {0}")]
    InvalidMoney(String),

    /// A currency code is not a recognised ISO 4217 currency.
    #[error("unknown ISO 4217 currency code: {0}")]
    UnknownCurrency(String),

    /// A date or date-time string could not be decoded.
    #[error("invalid date or date-time: {0}")]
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
