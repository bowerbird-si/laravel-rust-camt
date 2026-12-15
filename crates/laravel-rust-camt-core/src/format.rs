//! Supported ISO 20022 CAMT message formats (`Genkgo\Camt\MessageFormatInterface`).

use std::fmt;

/// The family of an ISO 20022 CAMT bank-to-customer message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MessageKind {
    /// Bank-to-Customer Account Report (`camt.052`).
    Camt052,
    /// Bank-to-Customer Statement (`camt.053`).
    Camt053,
    /// Bank-to-Customer Debit/Credit Notification (`camt.054`).
    Camt054,
}

/// Supported ISO 20022 CAMT message format versions.
///
/// Covers all 12 message formats registered by `Genkgo\Camt\Config::getDefault()` in
/// `genkgo/camt` 2.11.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum MessageFormat {
    /// `camt.052.001.01` (`BankToCustomerAccountReportV01`).
    Camt052V01,
    /// `camt.052.001.02` (`BankToCustomerAccountReportV02`).
    Camt052V02,
    /// `camt.052.001.04` (`BankToCustomerAccountReportV04`).
    Camt052V04,
    /// `camt.052.001.06` (`BankToCustomerAccountReportV06`).
    Camt052V06,
    /// `camt.052.001.08` (`BankToCustomerAccountReportV08`).
    Camt052V08,
    /// `camt.053.001.02` (`BankToCustomerStatementV02`).
    Camt053V02,
    /// `camt.053.001.03` (`BankToCustomerStatementV03`).
    Camt053V03,
    /// `camt.053.001.04` (`BankToCustomerStatementV04`).
    Camt053V04,
    /// `camt.053.001.08` (`BankToCustomerStatementV08`).
    Camt053V08,
    /// `camt.054.001.02` (`BankToCustomerDebitCreditNotificationV02`).
    Camt054V02,
    /// `camt.054.001.04` (`BankToCustomerDebitCreditNotificationV04`).
    Camt054V04,
    /// `camt.054.001.08` (`BankToCustomerDebitCreditNotificationV08`).
    Camt054V08,
}

impl MessageFormat {
    /// All 12 supported message formats in the exact order registered by
    /// `Genkgo\Camt\Config::getDefault()`.
    pub const ALL: &'static [Self] = &[
        Self::Camt052V01,
        Self::Camt052V02,
        Self::Camt052V04,
        Self::Camt052V06,
        Self::Camt052V08,
        Self::Camt053V02,
        Self::Camt053V03,
        Self::Camt053V04,
        Self::Camt053V08,
        Self::Camt054V02,
        Self::Camt054V04,
        Self::Camt054V08,
    ];

    /// Returns the XML namespace URI (`MessageFormatInterface::getXmlNs()`).
    #[must_use]
    pub const fn xml_ns(self) -> &'static str {
        match self {
            Self::Camt052V01 => "urn:iso:std:iso:20022:tech:xsd:camt.052.001.01",
            Self::Camt052V02 => "urn:iso:std:iso:20022:tech:xsd:camt.052.001.02",
            Self::Camt052V04 => "urn:iso:std:iso:20022:tech:xsd:camt.052.001.04",
            Self::Camt052V06 => "urn:iso:std:iso:20022:tech:xsd:camt.052.001.06",
            Self::Camt052V08 => "urn:iso:std:iso:20022:tech:xsd:camt.052.001.08",
            Self::Camt053V02 => "urn:iso:std:iso:20022:tech:xsd:camt.053.001.02",
            Self::Camt053V03 => "urn:iso:std:iso:20022:tech:xsd:camt.053.001.03",
            Self::Camt053V04 => "urn:iso:std:iso:20022:tech:xsd:camt.053.001.04",
            Self::Camt053V08 => "urn:iso:std:iso:20022:tech:xsd:camt.053.001.08",
            Self::Camt054V02 => "urn:iso:std:iso:20022:tech:xsd:camt.054.001.02",
            Self::Camt054V04 => "urn:iso:std:iso:20022:tech:xsd:camt.054.001.04",
            Self::Camt054V08 => "urn:iso:std:iso:20022:tech:xsd:camt.054.001.08",
        }
    }

    /// Returns the ISO 20022 message identifier (`MessageFormatInterface::getMsgId()`).
    #[must_use]
    pub const fn msg_id(self) -> &'static str {
        match self {
            Self::Camt052V01 => "camt.052.001.01",
            Self::Camt052V02 => "camt.052.001.02",
            Self::Camt052V04 => "camt.052.001.04",
            Self::Camt052V06 => "camt.052.001.06",
            Self::Camt052V08 => "camt.052.001.08",
            Self::Camt053V02 => "camt.053.001.02",
            Self::Camt053V03 => "camt.053.001.03",
            Self::Camt053V04 => "camt.053.001.04",
            Self::Camt053V08 => "camt.053.001.08",
            Self::Camt054V02 => "camt.054.001.02",
            Self::Camt054V04 => "camt.054.001.04",
            Self::Camt054V08 => "camt.054.001.08",
        }
    }

    /// Returns the human-readable ISO 20022 format name (`MessageFormatInterface::getName()`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Camt052V01 => "BankToCustomerAccountReportV01",
            Self::Camt052V02 => "BankToCustomerAccountReportV02",
            Self::Camt052V04 => "BankToCustomerAccountReportV04",
            Self::Camt052V06 => "BankToCustomerAccountReportV06",
            Self::Camt052V08 => "BankToCustomerAccountReportV08",
            Self::Camt053V02 => "BankToCustomerStatementV02",
            Self::Camt053V03 => "BankToCustomerStatementV03",
            Self::Camt053V04 => "BankToCustomerStatementV04",
            Self::Camt053V08 => "BankToCustomerStatementV08",
            Self::Camt054V02 => "BankToCustomerDebitCreditNotificationV02",
            Self::Camt054V04 => "BankToCustomerDebitCreditNotificationV04",
            Self::Camt054V08 => "BankToCustomerDebitCreditNotificationV08",
        }
    }

    /// Returns the CAMT message family (`Camt052`, `Camt053`, or `Camt054`).
    #[must_use]
    pub const fn kind(self) -> MessageKind {
        match self {
            Self::Camt052V01 | Self::Camt052V02 | Self::Camt052V04 | Self::Camt052V06 | Self::Camt052V08 => {
                MessageKind::Camt052
            }
            Self::Camt053V02 | Self::Camt053V03 | Self::Camt053V04 | Self::Camt053V08 => MessageKind::Camt053,
            Self::Camt054V02 | Self::Camt054V04 | Self::Camt054V08 => MessageKind::Camt054,
        }
    }

    /// Returns the expected root container element inside `<Document>`.
    #[must_use]
    pub const fn root_element_name(self) -> &'static str {
        match self {
            Self::Camt052V01 => "BkToCstmrAcctRptV01",
            Self::Camt052V02 | Self::Camt052V04 | Self::Camt052V06 | Self::Camt052V08 => "BkToCstmrAcctRpt",
            Self::Camt053V02 | Self::Camt053V03 | Self::Camt053V04 | Self::Camt053V08 => "BkToCstmrStmt",
            Self::Camt054V02 | Self::Camt054V04 | Self::Camt054V08 => "BkToCstmrDbtCdtNtfctn",
        }
    }

    /// Looks up a [`MessageFormat`] by its XML namespace URI (`xmlns`).
    #[must_use]
    pub fn from_xml_ns(xmlns: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|f| f.xml_ns() == xmlns)
    }

    /// Looks up a [`MessageFormat`] by its ISO 20022 message identifier (for example `"camt.053.001.02"`).
    #[must_use]
    pub fn from_msg_id(msg_id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|f| f.msg_id() == msg_id)
    }
}

impl fmt::Display for MessageFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.msg_id())
    }
}
