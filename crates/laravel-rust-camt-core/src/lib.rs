//! Framework-free Rust port of `genkgo/camt` 2.11.0 for parsing ISO 20022 CAMT
//! bank-to-customer XML messages (`camt.052`, `camt.053`, and `camt.054`).
//!
//! Community package, not affiliated with Laravel.
//!
//! # Security properties
//!
//! - Rejects `<!DOCTYPE ...>` declarations and non-predefined XML entities to prevent XXE and entity-expansion attacks.
//! - Enforces configurable [`ParserLimits`] on XML bytes, element depth, element count, records, balances, entries, and transaction details.
//! - Uses exact integer minor-unit [`Money`] arithmetic (`i128`) with zero floating-point operations.
//! - Keeps statement values out of its errors: a [`CamtError`] names the rule and the element, never an
//!   amount, an IBAN, a date or a name from the document.
//!
//! The message types derive `Debug`, which prints every field: do not log it for a real statement.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod config;
mod currency;
mod datetime;
mod error;
mod format;
mod iban;
mod limits;
mod model;
mod money;
mod php;
mod reader;
mod schema;
mod xml_tree;

pub use config::Config;
pub use currency::iso_currency_subunit;
pub use datetime::{CamtDateTime, DateDecoder};
pub use error::CamtError;
pub use format::{MessageFormat, MessageKind};
pub use iban::Iban;
pub use limits::ParserLimits;
pub use model::{
    Account, AdditionalTransactionInformation, Address, Balance, BalanceType, BankTransactionCode, Charges,
    ChargesRecord, ContactDetails, CreditorReferenceInformation, DomainBankTransactionCode,
    DomainFamilyBankTransactionCode, Entry, EntryIterator, EntryRef, EntryTransactionDetail, GroupHeader,
    Identification, Message, OrganisationIdentification, OriginalBusinessQuery, Pagination,
    PrivateIdentification, ProprietaryBankTransactionCode, ProprietaryReference, Recipient, Record,
    RecordKind, Reference, RelatedAgent, RelatedAgentRole, RelatedDates, RelatedParty, RelatedPartyRole,
    RemittanceInformation, ReturnInformation, StructuredRemittanceInformation,
    UnstructuredRemittanceInformation,
};
pub use money::{CreditDebitIndicator, Money};
pub use reader::Reader;
