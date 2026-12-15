//! Domain model types (DTOs) produced by parsing ISO 20022 CAMT messages.
//!
//! Mirrors the `Genkgo\Camt\DTO\*`, `Genkgo\Camt\Camt052\DTO\*`, `Genkgo\Camt\Camt053\DTO\*`,
//! `Genkgo\Camt\Camt054\DTO\*`, and `Genkgo\Camt\Iterator\EntryIterator` types in PHP `genkgo/camt`.

use crate::datetime::CamtDateTime;
use crate::format::MessageFormat;
use crate::iban::Iban;
use crate::money::{CreditDebitIndicator, Money};

/// A parsed ISO 20022 CAMT message (`Genkgo\Camt\DTO\Message`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Message {
    /// The detected CAMT format version.
    pub format: MessageFormat,
    /// Message-level group header (`GrpHdr`).
    pub group_header: GroupHeader,
    /// Statements (`camt.053`), account reports (`camt.052`), or notifications (`camt.054`).
    pub records: Vec<Record>,
}

impl Message {
    /// Returns the detected [`MessageFormat`].
    #[must_use]
    pub fn format(&self) -> MessageFormat {
        self.format
    }

    /// Returns the message [`GroupHeader`] (`Message::getGroupHeader()`).
    #[must_use]
    pub fn group_header(&self) -> &GroupHeader {
        &self.group_header
    }

    /// Returns all records in the message (`Message::getRecords()`).
    #[must_use]
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// Iterates over every [`Entry`] across all records in order, paired with its owning [`Record`]
    /// (`Message::getEntries()` / `Genkgo\Camt\Iterator\EntryIterator`).
    #[must_use]
    pub fn entries(&self) -> EntryIterator<'_> {
        EntryIterator::new(self)
    }
}

/// An entry paired with a reference to the [`Record`] that owns it.
///
/// Mirrors `Entry::getRecord()` during iteration with `Genkgo\Camt\Iterator\EntryIterator`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryRef<'a> {
    record: &'a Record,
    entry: &'a Entry,
}

impl<'a> EntryRef<'a> {
    /// Returns the owning statement, report, or notification (`Entry::getRecord()`).
    #[must_use]
    pub fn record(&self) -> &'a Record {
        self.record
    }

    /// Returns the entry itself.
    #[must_use]
    pub fn entry(&self) -> &'a Entry {
        self.entry
    }
}

/// Flattens entries across all records in a [`Message`] (`Genkgo\Camt\Iterator\EntryIterator`).
#[derive(Debug, Clone)]
pub struct EntryIterator<'a> {
    records: &'a [Record],
    record_idx: usize,
    entry_idx: usize,
}

impl<'a> EntryIterator<'a> {
    /// Creates an iterator over all entries in `message`.
    #[must_use]
    pub fn new(message: &'a Message) -> Self {
        Self {
            records: &message.records,
            record_idx: 0,
            entry_idx: 0,
        }
    }
}

impl<'a> Iterator for EntryIterator<'a> {
    type Item = EntryRef<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.record_idx < self.records.len() {
            let record = &self.records[self.record_idx];
            if self.entry_idx < record.entries.len() {
                let entry = &record.entries[self.entry_idx];
                self.entry_idx += 1;
                return Some(EntryRef { record, entry });
            }
            self.record_idx += 1;
            self.entry_idx = 0;
        }
        None
    }
}

/// Message-level group header (`Genkgo\Camt\DTO\GroupHeader` and `Camt054\DTO\V04\GroupHeader`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct GroupHeader {
    /// Point-to-point message identifier (`MsgId`).
    pub message_id: String,
    /// Message creation date and time (`CreDtTm`).
    pub created_on: CamtDateTime,
    /// Optional additional header information (`AddtlInf`).
    pub additional_information: Option<String>,
    /// Optional message recipient (`MsgRcpt`).
    pub message_recipient: Option<Recipient>,
    /// Optional message pagination (`MsgPgntn`).
    pub pagination: Option<Pagination>,
    /// Optional original business query (`OrgnlBizQry`, `camt.054` v04 and v08).
    pub original_business_query: Option<OriginalBusinessQuery>,
}

/// Original business query details in `camt.054` v04/v08 group headers
/// (`Genkgo\Camt\Camt054\DTO\V04\OriginalBusinessQuery`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct OriginalBusinessQuery {
    /// Original query message identifier (`MsgId`).
    pub message_id: String,
    /// Optional original message name identifier (`MsgNmId`).
    pub message_name_id: Option<String>,
    /// Optional original query creation date and time (`CreDtTm`).
    pub created_on: Option<CamtDateTime>,
}

/// Message or record pagination (`Genkgo\Camt\DTO\Pagination`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Pagination {
    /// Page number (`PgNb`).
    pub page_number: String,
    /// Whether this is the final page (`LastPgInd`).
    pub last_page: bool,
}

/// Message recipient (`Genkgo\Camt\DTO\Recipient`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Recipient {
    /// Recipient name (`Nm`).
    pub name: Option<String>,
    /// Postal address (`PstlAdr`).
    pub address: Option<Address>,
    /// Country of residence (`CtryOfRes`).
    pub country_of_residence: Option<String>,
    /// Contact details (`CtctDtls`).
    pub contact_details: Option<ContactDetails>,
    /// Organisation identification (`Id.OrgId`).
    pub identification: Option<Identification>,
}

/// Structured and/or unstructured postal address (`Genkgo\Camt\DTO\Address`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Address {
    /// ISO 3166-1 alpha-2 country code (`Ctry`).
    pub country: Option<String>,
    /// Country sub-division / state / province (`CtrySubDvsn`).
    pub country_sub_division: Option<String>,
    /// Department (`Dept`).
    pub department: Option<String>,
    /// Sub-department (`SubDept`).
    pub sub_department: Option<String>,
    /// Street name (`StrtNm`).
    pub street_name: Option<String>,
    /// Building number (`BldgNb`).
    pub building_number: Option<String>,
    /// Postal code (`PstCd`).
    pub post_code: Option<String>,
    /// Town or city name (`TwnNm`).
    pub town_name: Option<String>,
    /// Unstructured address lines (`AdrLine`).
    pub address_lines: Vec<String>,
}

/// Contact details for a message recipient (`Genkgo\Camt\DTO\ContactDetails`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ContactDetails {
    /// Name prefix (`NmPrfx`).
    pub name_prefix: Option<String>,
    /// Contact name (`Nm`).
    pub name: Option<String>,
    /// Phone number (`PhneNb`).
    pub phone_number: Option<String>,
    /// Mobile number (`MobNb`).
    pub mobile_number: Option<String>,
    /// Fax number (`FaxNb`).
    pub fax_number: Option<String>,
    /// Email address (`EmailAdr`).
    pub email_address: Option<String>,
    /// Other contact channel (`Othr`).
    pub other: Option<String>,
}

/// Party identification (`Genkgo\Camt\DTO\Identification`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Identification {
    /// Organisation identification (`OrgId`).
    Organisation(OrganisationIdentification),
    /// Private individual identification (`PrvtId`).
    Private(PrivateIdentification),
}

impl Identification {
    /// Returns the summary identification string (`Identification::getIdentification()`).
    #[must_use]
    pub fn identification(&self) -> Option<&str> {
        match self {
            Self::Organisation(org) => org.identification.as_deref(),
            Self::Private(priv_id) => priv_id.identification.as_deref(),
        }
    }
}

/// Organisation identification (`Genkgo\Camt\DTO\OrganisationIdentification`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct OrganisationIdentification {
    /// Last-assigned primary identification value (`Identification::getIdentification()`).
    pub identification: Option<String>,
    /// BIC (`BIC`, `BICOrBEI`, or `AnyBIC`).
    pub bic: Option<String>,
    /// IBEI (`IBEI`).
    pub ibei: Option<String>,
    /// BEI (`BICOrBEI` or `BEI`).
    pub bei: Option<String>,
    /// EAN/GLN (`EANGLN`).
    pub eangln: Option<String>,
    /// CHIPS Universal Identifier (`USCHU`).
    pub chips_universal_id: Option<String>,
    /// DUNS number (`DUNS`).
    pub duns: Option<String>,
    /// Bank party identifier (`BkPtyId`).
    pub bank_party_id: Option<String>,
    /// Tax identifier (`TaxIdNb`).
    pub tax_id: Option<String>,
    /// Direct issuer field (`getIssuer()`).
    pub issuer: Option<String>,
    /// Other/proprietary identifier (`Othr.Id` / `PrtryId.Id`).
    pub other_id: Option<String>,
    /// Other/proprietary issuer (`Othr.Issr` / `PrtryId.Issr`).
    pub other_issuer: Option<String>,
    /// Other/proprietary scheme name (`Othr.SchmeNm` / `PrtryId.SchmeNm`).
    pub other_scheme_name: Option<String>,
    /// Other/proprietary type (`Othr.Tp` / `PrtryId.Tp`).
    pub other_type: Option<String>,
}

/// Private individual identification (`Genkgo\Camt\DTO\PrivateIdentification`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PrivateIdentification {
    /// Summary identification value (`Identification::getIdentification()`).
    pub identification: Option<String>,
    /// Date of birth (`DtAndPlcOfBirth.BirthDt`).
    pub birth_date: Option<CamtDateTime>,
    /// Province of birth (`DtAndPlcOfBirth.PrvcOfBirth`).
    pub province_of_birth: Option<String>,
    /// City of birth (`DtAndPlcOfBirth.CityOfBirth`).
    pub city_of_birth: Option<String>,
    /// Country of birth (`DtAndPlcOfBirth.CtryOfBirth`).
    pub country_of_birth: Option<String>,
    /// Other identifier (`Othr.Id`).
    pub other_id: Option<String>,
    /// Other issuer (`Othr.Issr`).
    pub other_issuer: Option<String>,
    /// Other scheme name (`Othr.SchmeNm.Cd` or `Othr.SchmeNm.Prtry`).
    pub other_scheme_name: Option<String>,
}

/// The kind of record inside a CAMT message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RecordKind {
    /// `camt.052` account report (`Genkgo\Camt\Camt052\DTO\Report`).
    Report,
    /// `camt.053` account statement (`Genkgo\Camt\Camt053\DTO\Statement`).
    Statement,
    /// `camt.054` debit/credit notification (`Genkgo\Camt\Camt054\DTO\Notification`).
    Notification,
}

/// A statement (`Stmt`), report (`Rpt`), or notification (`Ntfctn`)
/// (`Genkgo\Camt\DTO\Record` / `RecordWithBalances`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Record {
    /// Whether this record came from camt.052 (`Report`), camt.053 (`Statement`), or camt.054 (`Notification`).
    pub kind: RecordKind,
    /// Unique record identifier (`Id`).
    pub id: String,
    /// Record creation timestamp (`CreDtTm`, optional in `camt.054`).
    pub created_on: Option<CamtDateTime>,
    /// Account reported by this record (`Acct`).
    pub account: Account,
    /// Optional record-level pagination (`StmtPgntn`, `RptPgntn`, or `NtfctnPgntn`).
    pub pagination: Option<Pagination>,
    /// Optional electronic sequence number (`ElctrncSeqNb`).
    pub electronic_sequence_number: Option<String>,
    /// Optional legal sequence number (`LglSeqNb`).
    pub legal_sequence_number: Option<String>,
    /// Optional copy/duplicate indicator (`CpyDplctInd`).
    pub copy_duplicate_indicator: Option<String>,
    /// Optional period start timestamp (`FrToDt.FrDtTm`).
    pub from_date: Option<CamtDateTime>,
    /// Optional period end timestamp (`FrToDt.ToDtTm`).
    pub to_date: Option<CamtDateTime>,
    /// Optional additional record information (`AddtlStmtInf`, `AddtlRptInf`, or `AddtlNtfctnInf`).
    pub additional_information: Option<String>,
    /// Account balances (`Bal`; empty for `camt.054` notifications).
    pub balances: Vec<Balance>,
    /// Account entries (`Ntry`).
    pub entries: Vec<Entry>,
}

/// Account identifier (`Genkgo\Camt\DTO\Account` and subclasses).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Account {
    /// IBAN account (`Genkgo\Camt\DTO\IbanAccount`).
    Iban {
        /// Validated, normalised IBAN.
        iban: Iban,
        /// Optional account name (`Acct.Nm`).
        name: Option<String>,
    },
    /// Generic other account (`Genkgo\Camt\DTO\OtherAccount`).
    Other {
        /// Account identification (`Othr.Id`).
        identification: String,
        /// Optional scheme name (`Othr.SchmeNm.Cd` or `Othr.SchmeNm.Prtry`).
        scheme_name: Option<String>,
        /// Optional issuer (`Othr.Issr`).
        issuer: Option<String>,
    },
    /// Basic Bank Account Number (`Genkgo\Camt\DTO\BBANAccount`).
    Bban(String),
    /// Universal Payment Identification Code (`Genkgo\Camt\DTO\UPICAccount`).
    Upic(String),
    /// Proprietary account (`Genkgo\Camt\DTO\ProprietaryAccount`).
    Proprietary(String),
}

impl Account {
    /// Returns the primary account identifier string (`Account::getIdentification()`).
    #[must_use]
    pub fn identification(&self) -> &str {
        match self {
            Self::Iban { iban, .. } => iban.as_str(),
            Self::Other { identification, .. } => identification,
            Self::Bban(bban) => bban,
            Self::Upic(upic) => upic,
            Self::Proprietary(id) => id,
        }
    }
}

/// Supported ISO 20022 balance types (`Genkgo\Camt\DTO\Balance::TYPE_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BalanceType {
    /// Opening booked (`OPBD`) or previously closed booked (`PRCD`).
    Opening,
    /// Opening available (`OPAV`).
    OpeningAvailable,
    /// Closing booked (`CLBD`).
    Closing,
    /// Closing available (`CLAV`).
    ClosingAvailable,
    /// Forward available (`FWAV`).
    ForwardAvailable,
    /// Information (`INFO`).
    Information,
    /// Interim booked (`ITBD`).
    Interim,
    /// Interim available (`ITAV`).
    InterimAvailable,
    /// Expected credit (`XPCD`).
    ExpectedCredit,
}

impl BalanceType {
    /// Returns the snake_case string constant matching `Genkgo\Camt\DTO\Balance::TYPE_*`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Opening => "opening",
            Self::OpeningAvailable => "opening_available",
            Self::Closing => "closing",
            Self::ClosingAvailable => "closing_available",
            Self::ForwardAvailable => "forward_available",
            Self::Information => "information",
            Self::Interim => "interim",
            Self::InterimAvailable => "interim_available",
            Self::ExpectedCredit => "expected_credit",
        }
    }

    /// Maps an ISO 20022 `<Bal><Tp><CdOrPrtry><Cd>` code to a [`BalanceType`].
    #[must_use]
    pub fn from_iso_code(code: &str) -> Option<Self> {
        match code {
            "OPBD" | "PRCD" => Some(Self::Opening),
            "OPAV" => Some(Self::OpeningAvailable),
            "CLBD" => Some(Self::Closing),
            "CLAV" => Some(Self::ClosingAvailable),
            "FWAV" => Some(Self::ForwardAvailable),
            "INFO" => Some(Self::Information),
            "ITBD" => Some(Self::Interim),
            "ITAV" => Some(Self::InterimAvailable),
            "XPCD" => Some(Self::ExpectedCredit),
            _ => None,
        }
    }
}

/// An account balance (`Genkgo\Camt\DTO\Balance`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Balance {
    /// Balance category.
    pub balance_type: BalanceType,
    /// Signed exact monetary amount.
    pub amount: Money,
    /// Balance date or timestamp (`Dt.Dt` or `Dt.DtTm`).
    pub date: CamtDateTime,
}

/// A single account entry (`Genkgo\Camt\DTO\Entry`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Entry {
    /// Zero-based position of this entry within its owning record (`Entry::getIndex()`).
    pub index: usize,
    /// Signed exact monetary amount (`Amt` + `CdtDbtInd`).
    pub amount: Money,
    /// Credit/debit indicator (`CdtDbtInd`), if present and `"CRDT"` or `"DBIT"`.
    pub credit_debit_indicator: Option<CreditDebitIndicator>,
    /// Optional booking date or timestamp (`BookgDt`).
    pub booking_date: Option<CamtDateTime>,
    /// Optional value date or timestamp (`ValDt`).
    pub value_date: Option<CamtDateTime>,
    /// Additional entry information (`AddtlNtryInf`; empty string when absent in XML, matching PHP).
    pub additional_info: String,
    /// Whether the entry is a reversal (`RvslInd == "true"`).
    pub reversal_indicator: bool,
    /// Optional entry reference (`NtryRef`).
    pub reference: Option<String>,
    /// Optional account servicer reference (`AcctSvcrRef`).
    pub account_servicer_reference: Option<String>,
    /// Optional trimmed batch payment ID (`NtryDtls.Btch.PmtInfId` or `NtryDtls.TxDtls.Refs.PmtInfId`).
    pub batch_payment_id: Option<String>,
    /// Optional entry status code or proprietary status (`Sts`, `Sts.Cd`, or `Sts.Prtry`).
    pub status: Option<String>,
    /// Optional bank transaction code (`BkTxCd`).
    pub bank_transaction_code: Option<BankTransactionCode>,
    /// Optional entry-level charges (`Chrgs`).
    pub charges: Option<Charges>,
    /// Underlying transaction details (`NtryDtls.TxDtls`).
    pub transaction_details: Vec<EntryTransactionDetail>,
}

impl Entry {
    /// Returns the first transaction detail, if any (`Entry::getTransactionDetail()`).
    #[must_use]
    pub fn transaction_detail(&self) -> Option<&EntryTransactionDetail> {
        self.transaction_details.first()
    }
}

/// Bank transaction code (`Genkgo\Camt\DTO\BankTransactionCode`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct BankTransactionCode {
    /// ISO 20022 structured domain code (`Domn`).
    pub domain: Option<DomainBankTransactionCode>,
    /// Proprietary bank transaction code (`Prtry`).
    pub proprietary: Option<ProprietaryBankTransactionCode>,
}

/// Structured domain bank transaction code (`Genkgo\Camt\DTO\DomainBankTransactionCode`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DomainBankTransactionCode {
    /// Domain code (`Domn.Cd`).
    pub code: String,
    /// Optional family and sub-family code (`Domn.Fmly`).
    pub family: Option<DomainFamilyBankTransactionCode>,
}

/// Domain family and sub-family code (`Genkgo\Camt\DTO\DomainFamilyBankTransactionCode`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DomainFamilyBankTransactionCode {
    /// Family code (`Fmly.Cd`).
    pub code: String,
    /// Sub-family code (`Fmly.SubFmlyCd`).
    pub sub_family_code: String,
}

/// Proprietary bank transaction code (`Genkgo\Camt\DTO\ProprietaryBankTransactionCode`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProprietaryBankTransactionCode {
    /// Proprietary code (`Prtry.Cd`).
    pub code: String,
    /// Issuer (`Prtry.Issr`; empty string when absent).
    pub issuer: String,
}

/// Charges container (`Genkgo\Camt\DTO\Charges`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Charges {
    /// Optional total charges and tax amount (`TtlChrgsAndTaxAmt`).
    pub total_charges_and_tax_amount: Option<Money>,
    /// Individual charge records (`Rcrd`).
    pub records: Vec<ChargesRecord>,
}

impl Charges {
    /// Returns the first charge record, if any (`Charges::getRecord()`).
    #[must_use]
    pub fn record(&self) -> Option<&ChargesRecord> {
        self.records.first()
    }
}

/// Individual charge record (`Genkgo\Camt\DTO\ChargesRecord`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ChargesRecord {
    /// Charge amount (`Amt` + `CdtDbtInd`).
    pub amount: Option<Money>,
    /// Whether charges are included (`ChrgInclInd == "true"` or PHP's `CdtDbtInd == "true"` quirk).
    pub charges_included_indicator: bool,
    /// Optional proprietary charge identification (`Tp.Prtry.Id`).
    pub identification: Option<String>,
}

/// Transaction-level details inside an entry (`Genkgo\Camt\DTO\EntryTransactionDetail`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct EntryTransactionDetail {
    /// Inherited credit/debit indicator from the parent entry (`CdtDbtInd`).
    pub credit_debit_indicator: Option<CreditDebitIndicator>,
    /// Transaction references (`Refs`).
    pub reference: Option<Reference>,
    /// Related parties (`RltdPties`).
    pub related_parties: Vec<RelatedParty>,
    /// Related financial institution agents (`RltdAgts`).
    pub related_agents: Vec<RelatedAgent>,
    /// Remittance information (`RmtInf`).
    pub remittance_information: Option<RemittanceInformation>,
    /// Related dates (`RltdDts`).
    pub related_dates: Option<RelatedDates>,
    /// Return information (`RtrInf`).
    pub return_information: Option<ReturnInformation>,
    /// Additional transaction information (`AddtlTxInf`).
    pub additional_transaction_information: Option<AdditionalTransactionInformation>,
    /// Bank transaction code (`BkTxCd`; always present as an object in PHP, possibly empty).
    pub bank_transaction_code: Option<BankTransactionCode>,
    /// Transaction-level charges (`Chrgs`).
    pub charges: Option<Charges>,
    /// Transaction amount from `AmtDtls.TxAmt.Amt`.
    pub amount_details: Option<Money>,
    /// Direct transaction amount (`TxDtls.Amt`).
    pub amount: Option<Money>,
}

impl EntryTransactionDetail {
    /// Returns the first related party, if any (`EntryTransactionDetail::getRelatedParty()`).
    #[must_use]
    pub fn related_party(&self) -> Option<&RelatedParty> {
        self.related_parties.first()
    }

    /// Returns the first related agent, if any (`EntryTransactionDetail::getRelatedAgent()`).
    #[must_use]
    pub fn related_agent(&self) -> Option<&RelatedAgent> {
        self.related_agents.first()
    }
}

/// Transaction references (`Genkgo\Camt\DTO\Reference`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Reference {
    /// Message ID (`MsgId`).
    pub message_id: Option<String>,
    /// Account servicer reference (`AcctSvcrRef`).
    pub account_servicer_reference: Option<String>,
    /// Payment information ID (`PmtInfId`).
    pub payment_information_id: Option<String>,
    /// Instruction ID (`InstrId`).
    pub instruction_id: Option<String>,
    /// End-to-end ID (`EndToEndId`).
    pub end_to_end_id: Option<String>,
    /// Unique End-to-End Transaction Reference (`UETR`).
    pub uuid_end_to_end_reference: Option<String>,
    /// Transaction ID (`TxId`).
    pub transaction_id: Option<String>,
    /// Direct debit mandate ID (`MndtId`).
    pub mandate_id: Option<String>,
    /// Cheque number (`ChqNb`).
    pub cheque_number: Option<String>,
    /// Clearing system reference (`ClrSysRef`).
    pub clearing_system_reference: Option<String>,
    /// Account owner transaction ID (`AcctOwnrTxId`).
    pub account_owner_transaction_id: Option<String>,
    /// Account servicer transaction ID (`AcctSvcrTxId`).
    pub account_servicer_transaction_id: Option<String>,
    /// Market infrastructure transaction ID (`MktInfrstrctrTxId`).
    pub market_infrastructure_transaction_id: Option<String>,
    /// Processing ID (`PrcgId`).
    pub processing_id: Option<String>,
    /// Proprietary references (`Prtry`).
    pub proprietaries: Vec<ProprietaryReference>,
}

/// Proprietary transaction reference (`Genkgo\Camt\DTO\ProprietaryReference`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProprietaryReference {
    /// Reference type (`Tp`).
    pub reference_type: Option<String>,
    /// Reference value (`Ref`).
    pub reference: Option<String>,
}

/// Role of a related party in a transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RelatedPartyRole {
    /// Creditor (`Cdtr`).
    Creditor,
    /// Ultimate creditor (`UltmtCdtr`).
    UltimateCreditor,
    /// Debtor (`Dbtr`).
    Debtor,
    /// Ultimate debtor (`UltmtDbtr`).
    UltimateDebtor,
}

/// Related party (`Genkgo\Camt\DTO\RelatedParty` + `Creditor`/`Debtor`/`Ultimate*`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RelatedParty {
    /// Party role.
    pub role: RelatedPartyRole,
    /// Party name (`Nm`).
    pub name: Option<String>,
    /// Party postal address (`PstlAdr`).
    pub address: Option<Address>,
    /// Party organisation or private identification (`Id`).
    pub identification: Option<Identification>,
    /// Associated account (`DbtrAcct` / `CdtrAcct`), if present.
    pub account: Option<Account>,
}

/// Role of a related financial institution agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RelatedAgentRole {
    /// Creditor agent (`CdtrAgt`).
    CreditorAgent,
    /// Debtor agent (`DbtrAgt`).
    DebtorAgent,
}

/// Related financial institution agent (`Genkgo\Camt\DTO\RelatedAgent` + `CreditorAgent`/`DebtorAgent`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RelatedAgent {
    /// Agent role.
    pub role: RelatedAgentRole,
    /// Financial institution name (`FinInstnId.Nm`; empty string if absent).
    pub name: String,
    /// Financial institution BIC (`FinInstnId.BIC` or `FinInstnId.BICFI`; empty string if absent).
    pub bic: String,
}

/// Remittance information (`Genkgo\Camt\DTO\RemittanceInformation`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RemittanceInformation {
    /// Legacy summary message: first unstructured block, or first structured creditor reference when no unstructured block exists.
    pub message: Option<String>,
    /// Legacy creditor reference information: first structured `CdtrRefInf` when no unstructured block exists.
    pub creditor_reference_information: Option<CreditorReferenceInformation>,
    /// All unstructured remittance blocks (`Ustrd`).
    pub unstructured_blocks: Vec<UnstructuredRemittanceInformation>,
    /// All structured remittance blocks (`Strd`).
    pub structured_blocks: Vec<StructuredRemittanceInformation>,
}

impl RemittanceInformation {
    /// Returns the first unstructured block, if any (`RemittanceInformation::getUnstructuredBlock()`).
    #[must_use]
    pub fn unstructured_block(&self) -> Option<&UnstructuredRemittanceInformation> {
        self.unstructured_blocks.first()
    }

    /// Returns the first structured block, if any (`RemittanceInformation::getStructuredBlock()`).
    #[must_use]
    pub fn structured_block(&self) -> Option<&StructuredRemittanceInformation> {
        self.structured_blocks.first()
    }
}

/// Unstructured remittance block (`Genkgo\Camt\DTO\UnstructuredRemittanceInformation`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct UnstructuredRemittanceInformation {
    /// Free-form remittance text (`Ustrd`).
    pub message: String,
}

/// Structured remittance block (`Genkgo\Camt\DTO\StructuredRemittanceInformation`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct StructuredRemittanceInformation {
    /// Creditor reference information (`CdtrRefInf`).
    pub creditor_reference_information: Option<CreditorReferenceInformation>,
    /// Additional structured remittance text (`AddtlRmtInf`).
    pub additional_remittance_information: Option<String>,
}

/// Creditor reference information (`Genkgo\Camt\DTO\CreditorReferenceInformation`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CreditorReferenceInformation {
    /// Structured payment reference (`Ref`).
    pub reference: Option<String>,
    /// Standard code (`Tp.CdOrPrtry.Cd`).
    pub code: Option<String>,
    /// Proprietary code (`Tp.CdOrPrtry.Prtry`).
    pub proprietary: Option<String>,
}

/// Related transaction dates (`Genkgo\Camt\DTO\RelatedDates`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RelatedDates {
    /// Acceptance date and time (`AccptncDtTm`).
    pub acceptance_date_time: CamtDateTime,
}

/// Return reason and additional details (`Genkgo\Camt\DTO\ReturnInformation`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReturnInformation {
    /// ISO 20022 return reason code (`Rsn.Cd`).
    pub code: String,
    /// Additional return information (`AddtlInf`; empty string if absent).
    pub additional_information: String,
}

/// Additional transaction information (`Genkgo\Camt\DTO\AdditionalTransactionInformation`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AdditionalTransactionInformation {
    /// Text content (`AddtlTxInf`).
    pub information: String,
}

impl std::fmt::Display for AdditionalTransactionInformation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.information)
    }
}
