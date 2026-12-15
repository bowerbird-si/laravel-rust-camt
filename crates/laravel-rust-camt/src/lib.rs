//! Rust port of genkgo/camt: parse ISO 20022 CAMT bank-to-customer XML messages into statements, reports, notifications, entries, and transaction details.
//!
//! Upstream: <https://github.com/genkgo/camt>
//!
//! ```
//! assert_eq!(laravel_rust_camt::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// The version of this crate.
///
/// ```
/// assert!(!laravel_rust_camt::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
