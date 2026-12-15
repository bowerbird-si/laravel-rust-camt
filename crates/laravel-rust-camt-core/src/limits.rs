//! Configurable resource limits for parsing untrusted CAMT XML documents.

/// Bounds enforced while parsing untrusted CAMT XML input.
///
/// Every limit has a conservative default suitable for typical bank statements while
/// bounding memory and CPU usage against malicious or malformed XML payloads.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParserLimits {
    /// Maximum input XML size in bytes (default: 10 MiB).
    pub max_xml_bytes: usize,
    /// Maximum XML element nesting depth (default: 64).
    pub max_depth: usize,
    /// Maximum total XML elements in one document (default: 500,000).
    pub max_elements: usize,
    /// Maximum text node byte length (default: 65,536).
    pub max_text_bytes: usize,
    /// Maximum statements, reports, or notifications per message (default: 1,000).
    pub max_records: usize,
    /// Maximum balances per record (default: 1,000).
    pub max_balances_per_record: usize,
    /// Maximum entries per record (default: 50,000).
    pub max_entries_per_record: usize,
    /// Maximum entries across all records in one message (default: 100,000).
    pub max_total_entries: usize,
    /// Maximum transaction detail blocks per entry (default: 50,000).
    pub max_transaction_details_per_entry: usize,
    /// Maximum charge records per `<Chrgs>` block (default: 1,000).
    pub max_charges_per_block: usize,
}

impl Default for ParserLimits {
    fn default() -> Self {
        Self {
            max_xml_bytes: 10 * 1024 * 1024,
            max_depth: 64,
            max_elements: 500_000,
            max_text_bytes: 65_536,
            max_records: 1_000,
            max_balances_per_record: 1_000,
            max_entries_per_record: 50_000,
            max_total_entries: 100_000,
            max_transaction_details_per_entry: 50_000,
            max_charges_per_block: 1_000,
        }
    }
}

impl ParserLimits {
    /// Creates a new `ParserLimits` with the default safe bounds.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the maximum XML input size in bytes.
    #[must_use]
    pub fn with_max_xml_bytes(mut self, max_xml_bytes: usize) -> Self {
        self.max_xml_bytes = max_xml_bytes;
        self
    }

    /// Sets the maximum XML element nesting depth.
    #[must_use]
    pub fn with_max_depth(mut self, max_depth: usize) -> Self {
        self.max_depth = max_depth;
        self
    }

    /// Sets the maximum total XML elements in a single document.
    #[must_use]
    pub fn with_max_elements(mut self, max_elements: usize) -> Self {
        self.max_elements = max_elements;
        self
    }

    /// Sets the maximum byte length of a single text node.
    #[must_use]
    pub fn with_max_text_bytes(mut self, max_text_bytes: usize) -> Self {
        self.max_text_bytes = max_text_bytes;
        self
    }

    /// Sets the maximum records (`Stmt`, `Rpt`, or `Ntfctn`) per message.
    #[must_use]
    pub fn with_max_records(mut self, max_records: usize) -> Self {
        self.max_records = max_records;
        self
    }

    /// Sets the maximum entries allowed per record.
    #[must_use]
    pub fn with_max_entries_per_record(mut self, max_entries_per_record: usize) -> Self {
        self.max_entries_per_record = max_entries_per_record;
        self
    }

    /// Sets the maximum total entries across all records in one message.
    #[must_use]
    pub fn with_max_total_entries(mut self, max_total_entries: usize) -> Self {
        self.max_total_entries = max_total_entries;
        self
    }

    /// Sets the maximum transaction details per entry.
    #[must_use]
    pub fn with_max_transaction_details_per_entry(
        mut self,
        max_transaction_details_per_entry: usize,
    ) -> Self {
        self.max_transaction_details_per_entry = max_transaction_details_per_entry;
        self
    }
}
