//! CAMT XML reader and message decoders (`Genkgo\Camt\Reader` and `Genkgo\Camt\Decoder\*`).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::config::Config;
use crate::datetime::{CamtDateTime, DateDecoder};
use crate::error::CamtError;
use crate::format::{MessageFormat, MessageKind};

use crate::model::{
    Account, AdditionalTransactionInformation, Address, Balance, BalanceType, BankTransactionCode, Charges,
    ChargesRecord, ContactDetails, CreditorReferenceInformation, DomainBankTransactionCode,
    DomainFamilyBankTransactionCode, Entry, EntryTransactionDetail, GroupHeader, Identification, Message,
    OrganisationIdentification, OriginalBusinessQuery, Pagination, PrivateIdentification,
    ProprietaryBankTransactionCode, ProprietaryReference, Recipient, Record, RecordKind, Reference,
    RelatedAgent, RelatedAgentRole, RelatedDates, RelatedParty, RelatedPartyRole, RemittanceInformation,
    ReturnInformation, StructuredRemittanceInformation, UnstructuredRemittanceInformation,
};
use crate::money::{CreditDebitIndicator, Money};
use crate::schema::validate_document;
use crate::xml_tree::{XmlElement, parse_xml};

/// Parses ISO 20022 CAMT XML documents into typed Rust models (`Genkgo\Camt\Reader`).
#[derive(Debug, Clone)]
pub struct Reader {
    config: Config,
    message_format: Option<MessageFormat>,
}

impl Default for Reader {
    fn default() -> Self {
        Self::new(Config::default())
    }
}

impl Reader {
    /// Creates a new [`Reader`] with the given [`Config`] (`new Genkgo\Camt\Reader($config)`).
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self {
            config,
            message_format: None,
        }
    }

    /// Returns the active [`Config`].
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Returns the [`MessageFormat`] detected by the most recent successful parse
    /// (`Reader::getMessageFormat()`).
    #[must_use]
    pub fn message_format(&self) -> Option<MessageFormat> {
        self.message_format
    }

    /// Parses a CAMT XML string (`Reader::readString()`).
    ///
    /// # Errors
    ///
    /// Returns [`CamtError`] if the XML is empty, malformed, contains forbidden DTDs/entities,
    /// exceeds configured [`crate::ParserLimits`], uses an unconfigured namespace, fails schema
    /// validation, or contains invalid IBANs, amounts, or dates.
    pub fn read_string(&mut self, xml: &str) -> Result<Message, CamtError> {
        self.read_bytes(xml.as_bytes())
    }

    /// Parses raw CAMT XML bytes.
    ///
    /// # Errors
    ///
    /// Returns [`CamtError`] under the same conditions as [`Reader::read_string`].
    pub fn read_bytes(&mut self, xml: &[u8]) -> Result<Message, CamtError> {
        let limits = self.config.limits();
        let doc = parse_xml(xml, limits)?;

        let xmlns = doc.attr("xmlns").unwrap_or("");
        let format = self.find_message_format(xmlns)?;
        self.message_format = Some(format);

        if self.config.xsd_validation() {
            validate_document(&self.config, &doc, format)?;
        }

        decode_message(&doc, format, &self.config)
    }

    /// Reads a CAMT XML file from disk with bounded size enforcement (`Reader::readFile()`).
    ///
    /// Reads at most `limits.max_xml_bytes + 1` bytes so oversized files fail fast without
    /// exhausting memory.
    ///
    /// # Errors
    ///
    /// Returns [`CamtError::Io`] if the file does not exist or cannot be read,
    /// [`CamtError::LimitExceeded`] if the file exceeds `max_xml_bytes`, or any parsing error.
    pub fn read_file(&mut self, path: impl AsRef<Path>) -> Result<Message, CamtError> {
        let max_bytes = self.config.limits().max_xml_bytes;
        let file = File::open(path)?;
        let cap = max_bytes.saturating_add(1) as u64;
        let mut buf = Vec::new();
        file.take(cap).read_to_end(&mut buf)?;
        if buf.len() > max_bytes {
            return Err(CamtError::LimitExceeded {
                limit: "max_xml_bytes",
                max: max_bytes,
            });
        }
        self.read_bytes(&buf)
    }

    fn find_message_format(&self, xmlns: &str) -> Result<MessageFormat, CamtError> {
        self.config
            .message_formats()
            .iter()
            .copied()
            .find(|f| f.xml_ns() == xmlns)
            .ok_or_else(|| CamtError::UnsupportedFormat {
                xmlns: xmlns.to_owned(),
            })
    }
}

fn decode_message(doc: &XmlElement, format: MessageFormat, config: &Config) -> Result<Message, CamtError> {
    let root_name = format.root_element_name();
    let root = doc
        .child(root_name)
        .ok_or_else(|| CamtError::InvalidMessage(format!("missing root container <{root_name}>")))?;

    let date_decoder = DateDecoder::new();
    let group_header = decode_group_header(root, format, &date_decoder)?;
    let records = decode_records(root, format, &date_decoder, config)?;

    Ok(Message {
        format,
        group_header,
        records,
    })
}

fn decode_group_header(
    root: &XmlElement,
    format: MessageFormat,
    date_decoder: &DateDecoder,
) -> Result<GroupHeader, CamtError> {
    let xml_gh = root
        .child("GrpHdr")
        .ok_or_else(|| CamtError::InvalidMessage("missing <GrpHdr>".to_owned()))?;

    let message_id = xml_gh.child_text("MsgId").unwrap_or("").to_owned();
    let cre_str = xml_gh.child_text("CreDtTm").unwrap_or("");
    let created_on = date_decoder.decode(cre_str)?;

    let additional_information = xml_gh.child("AddtlInf").map(|el| el.text.clone());
    let pagination = xml_gh.child("MsgPgntn").map(decode_pagination);

    let is_camt054_v04_plus = matches!(format, MessageFormat::Camt054V04 | MessageFormat::Camt054V08);

    let (message_recipient, original_business_query) = if is_camt054_v04_plus {
        if let Some(xml_q) = xml_gh.child("OrgnlBizQry") {
            let q_msg_id = xml_q.child_text("MsgId").unwrap_or("").to_owned();
            let q_msg_nm_id = xml_q.child("MsgNmId").map(|el| el.text.clone());
            let q_cre = match xml_q.child("CreDtTm") {
                Some(el) => Some(date_decoder.decode(&el.text)?),
                None => None,
            };
            // Matches genkgo/camt Camt054\Decoder\V04\Message: MsgRcpt is decoded alongside OrgnlBizQry.
            let rcpt = xml_gh.child("MsgRcpt").map(decode_recipient);
            (
                rcpt,
                Some(OriginalBusinessQuery {
                    message_id: q_msg_id,
                    message_name_id: q_msg_nm_id,
                    created_on: q_cre,
                }),
            )
        } else {
            (None, None)
        }
    } else {
        (xml_gh.child("MsgRcpt").map(decode_recipient), None)
    };

    Ok(GroupHeader {
        message_id,
        created_on,
        additional_information,
        message_recipient,
        pagination,
        original_business_query,
    })
}

fn decode_pagination(el: &XmlElement) -> Pagination {
    let page_number = el.child_text("PgNb").unwrap_or("").to_owned();
    let last_page = el.child_text("LastPgInd") == Some("true");
    Pagination {
        page_number,
        last_page,
    }
}

fn decode_recipient(el: &XmlElement) -> Recipient {
    let name = el.child("Nm").map(|c| c.text.clone());
    let address = el.child("PstlAdr").map(decode_address);
    let country_of_residence = el.child("CtryOfRes").map(|c| c.text.clone());
    let contact_details = el.child("CtctDtls").map(decode_contact_details);
    let identification = el
        .child("Id")
        .and_then(|id| id.child("OrgId"))
        .map(|org| Identification::Organisation(decode_organisation_identification(org)));

    Recipient {
        name,
        address,
        country_of_residence,
        contact_details,
        identification,
    }
}

fn decode_address(el: &XmlElement) -> Address {
    Address {
        country: el.child("Ctry").map(|c| c.text.clone()),
        country_sub_division: el.child("CtrySubDvsn").map(|c| c.text.clone()),
        department: el.child("Dept").map(|c| c.text.clone()),
        sub_department: el.child("SubDept").map(|c| c.text.clone()),
        street_name: el.child("StrtNm").map(|c| c.text.clone()),
        building_number: el.child("BldgNb").map(|c| c.text.clone()),
        post_code: el.child("PstCd").map(|c| c.text.clone()),
        town_name: el.child("TwnNm").map(|c| c.text.clone()),
        address_lines: el.children_named("AdrLine").map(|c| c.text.clone()).collect(),
    }
}

fn decode_contact_details(el: &XmlElement) -> ContactDetails {
    ContactDetails {
        name_prefix: el.child("NmPrfx").map(|c| c.text.clone()),
        name: el.child("Nm").map(|c| c.text.clone()),
        phone_number: el.child("PhneNb").map(|c| c.text.clone()),
        mobile_number: el.child("MobNb").map(|c| c.text.clone()),
        fax_number: el.child("FaxNb").map(|c| c.text.clone()),
        email_address: el.child("EmailAdr").map(|c| c.text.clone()),
        other: el.child("Othr").map(|c| c.text.clone()),
    }
}

fn decode_organisation_identification(el: &XmlElement) -> OrganisationIdentification {
    let mut org = OrganisationIdentification::default();

    // Matches exact mapping order in Genkgo\Camt\Decoder\Factory\DTO\OrganisationIdentification.
    if let Some(v) = el.child("BIC") {
        org.bic = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("BICOrBEI") {
        org.bic = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("AnyBIC") {
        org.bic = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("BICOrBEI") {
        org.bei = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("IBEI") {
        org.ibei = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("BEI") {
        org.bei = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("EANGLN") {
        org.eangln = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("USCHU") {
        org.chips_universal_id = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("DUNS") {
        org.duns = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("BkPtyId") {
        org.bank_party_id = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }
    if let Some(v) = el.child("TaxIdNb") {
        org.tax_id = Some(v.text.clone());
        org.identification = Some(v.text.clone());
    }

    let other = el.child("Othr").or_else(|| el.child("PrtryId"));
    if let Some(o) = other {
        if let Some(v) = o.child("Id") {
            org.other_id = Some(v.text.clone());
            org.identification = Some(v.text.clone());
        }
        if let Some(v) = o.child("Issr") {
            org.other_issuer = Some(v.text.clone());
        }
        if let Some(v) = o.child("Tp") {
            org.other_type = Some(v.text.clone());
        }
        if let Some(v) = o.child("SchmeNm") {
            org.other_scheme_name = Some(v.text.clone());
        }
    }

    org
}

fn decode_private_identification(
    el: &XmlElement,
    date_decoder: &DateDecoder,
) -> Result<PrivateIdentification, CamtError> {
    let mut priv_id = PrivateIdentification::default();

    if let Some(birth) = el.child("DtAndPlcOfBirth") {
        if let Some(v) = birth.child("BirthDt") {
            priv_id.birth_date = Some(date_decoder.decode(&v.text)?);
        }
        if let Some(v) = birth.child("PrvcOfBirth") {
            priv_id.province_of_birth = Some(v.text.clone());
        }
        if let Some(v) = birth.child("CityOfBirth") {
            priv_id.city_of_birth = Some(v.text.clone());
        }
        if let Some(v) = birth.child("CtryOfBirth") {
            priv_id.country_of_birth = Some(v.text.clone());
        }
    }

    if let Some(o) = el.child("Othr") {
        if let Some(v) = o.child("Id") {
            priv_id.other_id = Some(v.text.clone());
        }
        if let Some(sch) = o.child("SchmeNm") {
            if let Some(cd) = sch.child("Cd") {
                priv_id.other_scheme_name = Some(cd.text.clone());
            }
            if let Some(prtry) = sch.child("Prtry") {
                priv_id.other_scheme_name = Some(prtry.text.clone());
            }
        }
        if let Some(v) = o.child("Issr") {
            priv_id.other_issuer = Some(v.text.clone());
        }
    }

    Ok(priv_id)
}

fn decode_records(
    root: &XmlElement,
    format: MessageFormat,
    date_decoder: &DateDecoder,
    config: &Config,
) -> Result<Vec<Record>, CamtError> {
    let (record_tag, record_kind, pg_tag, addtl_tag, has_balances) = match format.kind() {
        MessageKind::Camt052 => ("Rpt", RecordKind::Report, "RptPgntn", "AddtlRptInf", true),
        MessageKind::Camt053 => ("Stmt", RecordKind::Statement, "StmtPgntn", "AddtlStmtInf", true),
        MessageKind::Camt054 => (
            "Ntfctn",
            RecordKind::Notification,
            "NtfctnPgntn",
            "AddtlNtfctnInf",
            false,
        ),
    };

    let mut records = Vec::new();
    let mut total_entries = 0usize;

    for xml_rec in root.children_named(record_tag) {
        if records.len() >= config.limits().max_records {
            return Err(CamtError::LimitExceeded {
                limit: "max_records",
                max: config.limits().max_records,
            });
        }

        let id = xml_rec.child_text("Id").unwrap_or("").to_owned();
        let created_on = if matches!(format, MessageFormat::Camt052V08 | MessageFormat::Camt053V08)
            && xml_rec.child("CreDtTm").is_none()
        {
            None
        } else if record_kind == RecordKind::Notification {
            let raw = xml_rec.child_text("CreDtTm").unwrap_or("");
            if raw.is_empty() {
                None
            } else {
                Some(date_decoder.decode(raw)?)
            }
        } else {
            let raw = xml_rec.child_text("CreDtTm").unwrap_or("");
            Some(date_decoder.decode(raw)?)
        };

        let account = decode_record_account(config, xml_rec, format)?;
        let pagination = xml_rec.child(pg_tag).map(decode_pagination);
        let additional_information = xml_rec.child(addtl_tag).map(|c| c.text.clone());
        let electronic_sequence_number = xml_rec.child("ElctrncSeqNb").map(|c| c.text.clone());
        let legal_sequence_number = xml_rec.child("LglSeqNb").map(|c| c.text.clone());
        let copy_duplicate_indicator = xml_rec.child("CpyDplctInd").map(|c| c.text.clone());

        let (from_date, to_date) = if let Some(fr_to) = xml_rec.child("FrToDt") {
            let fr = date_decoder.decode(fr_to.child_text("FrDtTm").unwrap_or(""))?;
            let to = date_decoder.decode(fr_to.child_text("ToDtTm").unwrap_or(""))?;
            (Some(fr), Some(to))
        } else {
            (None, None)
        };

        let balances = if has_balances {
            decode_balances(xml_rec, date_decoder, config)?
        } else {
            Vec::new()
        };

        let entries = decode_entries(xml_rec, format, date_decoder, config, &mut total_entries)?;

        records.push(Record {
            kind: record_kind,
            id,
            created_on,
            account,
            pagination,
            electronic_sequence_number,
            legal_sequence_number,
            copy_duplicate_indicator,
            from_date,
            to_date,
            additional_information,
            balances,
            entries,
        });
    }

    Ok(records)
}

fn decode_record_account(
    config: &Config,
    xml_rec: &XmlElement,
    format: MessageFormat,
) -> Result<Account, CamtError> {
    let acct = xml_rec.child("Acct");
    let id = acct.and_then(|acct| acct.child("Id"));

    if let Some(iban_el) = id.and_then(|id| id.child("IBAN")) {
        let name = acct.and_then(|acct| acct.child("Nm")).map(|c| c.text.clone());
        let iban = config.parse_iban(&iban_el.text)?;
        return Ok(Account::Iban { iban, name });
    }

    if format.kind() != MessageKind::Camt053 {
        if let Some(bban) = id.and_then(|id| id.child("BBAN")) {
            return Ok(Account::Bban(bban.text.clone()));
        }
        if let Some(upic) = id.and_then(|id| id.child("UPIC")) {
            return Ok(Account::Upic(upic.text.clone()));
        }
        if let Some(prtry) = id.and_then(|id| id.child("PrtryAcct")) {
            let val = prtry.child_text("Id").unwrap_or("").to_owned();
            return Ok(Account::Proprietary(val));
        }
    }

    if let Some(othr) = id.and_then(|id| id.child("Othr")) {
        return Ok(decode_other_account(othr));
    }

    if format.kind() == MessageKind::Camt053 {
        // Camt053\Decoder\Message::getAccount reads `Othr` whether or not it is there and
        // returns an OtherAccount with an empty identification for a statement that has no
        // other account element (an error from the XSD when validation is on).
        return Ok(Account::Other {
            identification: String::new(),
            scheme_name: None,
            issuer: None,
        });
    }

    Err(CamtError::InvalidMessage("cannot decode account".to_owned()))
}

fn decode_related_party_account(
    config: &Config,
    xml_acct: Option<&XmlElement>,
    format: MessageFormat,
) -> Result<Option<Account>, CamtError> {
    let Some(acct) = xml_acct else {
        return Ok(None);
    };
    let Some(id) = acct.child("Id") else {
        return Ok(None);
    };

    if let Some(iban_el) = id.child("IBAN") {
        // In camt.053 PHP skips empty <IBAN></IBAN> and checks <Othr>.
        if format.kind() != MessageKind::Camt053 || !iban_el.text.is_empty() {
            let name = acct.child("Nm").map(|c| c.text.clone());
            let iban = config.parse_iban(&iban_el.text)?;
            return Ok(Some(Account::Iban { iban, name }));
        }
    }

    if format.kind() != MessageKind::Camt053 {
        if let Some(bban) = id.child("BBAN") {
            return Ok(Some(Account::Bban(bban.text.clone())));
        }
        if let Some(upic) = id.child("UPIC") {
            return Ok(Some(Account::Upic(upic.text.clone())));
        }
        if let Some(prtry) = id.child("PrtryAcct") {
            let val = prtry.child_text("Id").unwrap_or("").to_owned();
            return Ok(Some(Account::Proprietary(val)));
        }
    }

    if let Some(othr) = id.child("Othr") {
        return Ok(Some(decode_other_account(othr)));
    }

    Ok(None)
}

fn decode_other_account(othr: &XmlElement) -> Account {
    let identification = othr.child_text("Id").unwrap_or("").to_owned();
    let mut scheme_name = None;
    if let Some(sch) = othr.child("SchmeNm") {
        if let Some(cd) = sch.child("Cd") {
            scheme_name = Some(cd.text.clone());
        }
        if let Some(prtry) = sch.child("Prtry") {
            scheme_name = Some(prtry.text.clone());
        }
    }
    let issuer = othr.child("Issr").map(|c| c.text.clone());

    Account::Other {
        identification,
        scheme_name,
        issuer,
    }
}

fn decode_balances(
    xml_rec: &XmlElement,
    date_decoder: &DateDecoder,
    config: &Config,
) -> Result<Vec<Balance>, CamtError> {
    let mut balances = Vec::new();
    for xml_bal in xml_rec.children_named("Bal") {
        if balances.len() >= config.limits().max_balances_per_record {
            return Err(CamtError::LimitExceeded {
                limit: "max_balances_per_record",
                max: config.limits().max_balances_per_record,
            });
        }
        let amt_el = xml_bal
            .child("Amt")
            .ok_or_else(|| CamtError::InvalidMessage("missing <Amt> in <Bal>".to_owned()))?;
        let ind = xml_bal
            .child_text("CdtDbtInd")
            .and_then(CreditDebitIndicator::from_code);
        let amount = decode_money(config, amt_el, ind)?;

        let dt_el = xml_bal
            .child("Dt")
            .ok_or_else(|| CamtError::InvalidMessage("missing <Dt> in <Bal>".to_owned()))?;
        let date = decode_date_choice(dt_el, date_decoder)?;

        let Some(cd_or_prtry) = xml_bal.child("Tp").and_then(|tp| tp.child("CdOrPrtry")) else {
            continue;
        };
        let code = cd_or_prtry.child_text("Cd").unwrap_or("");
        if let Some(balance_type) = BalanceType::from_iso_code(code) {
            balances.push(Balance {
                balance_type,
                amount,
                date,
            });
        }
    }
    Ok(balances)
}

fn decode_entries(
    xml_rec: &XmlElement,
    format: MessageFormat,
    date_decoder: &DateDecoder,
    config: &Config,
    total_entries: &mut usize,
) -> Result<Vec<Entry>, CamtError> {
    let mut entries = Vec::new();

    for (index, xml_entry) in xml_rec.children_named("Ntry").enumerate() {
        if entries.len() >= config.limits().max_entries_per_record {
            return Err(CamtError::LimitExceeded {
                limit: "max_entries_per_record",
                max: config.limits().max_entries_per_record,
            });
        }
        if *total_entries >= config.limits().max_total_entries {
            return Err(CamtError::LimitExceeded {
                limit: "max_total_entries",
                max: config.limits().max_total_entries,
            });
        }
        *total_entries += 1;

        let amt_el = xml_entry
            .child("Amt")
            .ok_or_else(|| CamtError::InvalidMessage("missing <Amt> in <Ntry>".to_owned()))?;
        let cdt_dbt = xml_entry
            .child_text("CdtDbtInd")
            .and_then(CreditDebitIndicator::from_code);
        let amount = decode_money(config, amt_el, cdt_dbt)?;

        let booking_date = match xml_entry.child("BookgDt") {
            Some(el) => Some(decode_date_choice(el, date_decoder)?),
            None => None,
        };
        let value_date = match xml_entry.child("ValDt") {
            Some(el) => Some(decode_date_choice(el, date_decoder)?),
            None => None,
        };

        let additional_info = xml_entry.child_text("AddtlNtryInf").unwrap_or("").to_owned();
        let reversal_indicator = xml_entry.child_text("RvslInd") == Some("true");
        let reference = xml_entry
            .child_text("NtryRef")
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let account_servicer_reference = xml_entry
            .child_text("AcctSvcrRef")
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let mut batch_payment_id: Option<String> = None;
        if let Some(ntry_dtls) = xml_entry.child("NtryDtls") {
            if let Some(pmt) = ntry_dtls
                .child("Btch")
                .and_then(|b| b.child_text("PmtInfId"))
                .filter(|s| !s.is_empty())
            {
                batch_payment_id = Some(crate::php::trim(pmt).to_owned());
            }
            if let Some(pmt) = ntry_dtls
                .child("TxDtls")
                .and_then(|t| t.child("Refs"))
                .and_then(|r| r.child_text("PmtInfId"))
                .filter(|s| !s.is_empty())
            {
                batch_payment_id = Some(crate::php::trim(pmt).to_owned());
            }
        }

        let status = read_status(xml_entry);
        let bank_transaction_code = xml_entry.child("BkTxCd").map(decode_bank_transaction_code);
        let charges = match xml_entry.child("Chrgs") {
            Some(el) => Some(decode_charges(el, config)?),
            None => None,
        };

        let transaction_details =
            decode_transaction_details(xml_entry, cdt_dbt, format, date_decoder, config)?;

        entries.push(Entry {
            index,
            amount,
            credit_debit_indicator: cdt_dbt,
            booking_date,
            value_date,
            additional_info,
            reversal_indicator,
            reference,
            account_servicer_reference,
            batch_payment_id,
            status,
            bank_transaction_code,
            charges,
            transaction_details,
        });
    }

    Ok(entries)
}

fn read_status(xml_entry: &XmlElement) -> Option<String> {
    let sts = xml_entry.child("Sts")?;
    if let Some(cd) = sts.child_text("Cd").filter(|s| !s.is_empty()) {
        return Some(cd.to_owned());
    }
    if let Some(prtry) = sts.child_text("Prtry").filter(|s| !s.is_empty()) {
        return Some(prtry.to_owned());
    }
    if !sts.text.is_empty() {
        return Some(sts.text.clone());
    }
    None
}

fn decode_bank_transaction_code(el: &XmlElement) -> BankTransactionCode {
    let proprietary = el.child("Prtry").map(|p| ProprietaryBankTransactionCode {
        code: p.child_text("Cd").unwrap_or("").to_owned(),
        issuer: p.child_text("Issr").unwrap_or("").to_owned(),
    });

    let domain = el.child("Domn").map(|d| {
        let family = d.child("Fmly").map(|f| DomainFamilyBankTransactionCode {
            code: f.child_text("Cd").unwrap_or("").to_owned(),
            sub_family_code: f.child_text("SubFmlyCd").unwrap_or("").to_owned(),
        });
        DomainBankTransactionCode {
            code: d.child_text("Cd").unwrap_or("").to_owned(),
            family,
        }
    });

    BankTransactionCode { domain, proprietary }
}

fn decode_charges(el: &XmlElement, config: &Config) -> Result<Charges, CamtError> {
    let total_charges_and_tax_amount = match el.child("TtlChrgsAndTaxAmt") {
        Some(amt) => Some(decode_money(config, amt, None)?),
        None => None,
    };

    let mut records = Vec::new();
    for rcrd in el.children_named("Rcrd") {
        if records.len() >= config.limits().max_charges_per_block {
            return Err(CamtError::LimitExceeded {
                limit: "max_charges_per_block",
                max: config.limits().max_charges_per_block,
            });
        }
        let ind_raw = rcrd.child_text("CdtDbtInd");
        let ind = ind_raw.and_then(CreditDebitIndicator::from_code);
        let amount = match rcrd.child("Amt") {
            Some(amt) => Some(decode_money(config, amt, ind)?),
            None => None,
        };
        let charges_included_indicator = ind_raw == Some("true");
        let identification = rcrd
            .child("Tp")
            .and_then(|tp| tp.child("Prtry"))
            .and_then(|p| p.child_text("Id"))
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        records.push(ChargesRecord {
            amount,
            charges_included_indicator,
            identification,
        });
    }

    Ok(Charges {
        total_charges_and_tax_amount,
        records,
    })
}

fn decode_transaction_details(
    xml_entry: &XmlElement,
    entry_cdt_dbt: Option<CreditDebitIndicator>,
    format: MessageFormat,
    date_decoder: &DateDecoder,
    config: &Config,
) -> Result<Vec<EntryTransactionDetail>, CamtError> {
    let mut details = Vec::new();
    let Some(ntry_dtls) = xml_entry.child("NtryDtls") else {
        return Ok(details);
    };

    for xml_detail in ntry_dtls.children_named("TxDtls") {
        if details.len() >= config.limits().max_transaction_details_per_entry {
            return Err(CamtError::LimitExceeded {
                limit: "max_transaction_details_per_entry",
                max: config.limits().max_transaction_details_per_entry,
            });
        }

        let reference = xml_detail.child("Refs").map(decode_reference);
        let related_parties = decode_related_parties(config, xml_detail, format, date_decoder)?;
        let related_agents = decode_related_agents(xml_detail, format);
        let remittance_information = xml_detail.child("RmtInf").map(decode_remittance_info);
        let related_dates = match xml_detail.child("RltdDts").and_then(|rd| rd.child("AccptncDtTm")) {
            Some(dt) => Some(RelatedDates {
                acceptance_date_time: date_decoder.decode(&dt.text)?,
            }),
            None => None,
        };
        let return_information = xml_detail.child("RtrInf").and_then(|ri| {
            let cd = ri.child("Rsn")?.child("Cd")?;
            let addtl = ri.child_text("AddtlInf").unwrap_or("").to_owned();
            Some(ReturnInformation {
                code: cd.text.clone(),
                additional_information: addtl,
            })
        });
        let additional_transaction_information =
            xml_detail
                .child("AddtlTxInf")
                .map(|el| AdditionalTransactionInformation {
                    information: el.text.clone(),
                });

        // Matches Genkgo\Camt\Decoder\EntryTransactionDetail::addBankTransactionCode:
        // always sets a BankTransactionCode DTO (empty if <BkTxCd> is absent).
        let bank_transaction_code = Some(
            xml_detail
                .child("BkTxCd")
                .map(decode_bank_transaction_code)
                .unwrap_or_default(),
        );

        let charges = match xml_detail.child("Chrgs") {
            Some(el) => Some(decode_charges(el, config)?),
            None => None,
        };

        let amount_details = match xml_detail
            .child("AmtDtls")
            .and_then(|ad| ad.child("TxAmt"))
            .and_then(|ta| ta.child("Amt"))
        {
            Some(amt) => Some(decode_money(config, amt, entry_cdt_dbt)?),
            None => None,
        };

        let amount = match xml_detail.child("Amt") {
            Some(amt) => Some(decode_money(config, amt, entry_cdt_dbt)?),
            None => None,
        };

        details.push(EntryTransactionDetail {
            credit_debit_indicator: entry_cdt_dbt,
            reference,
            related_parties,
            related_agents,
            remittance_information,
            related_dates,
            return_information,
            additional_transaction_information,
            bank_transaction_code,
            charges,
            amount_details,
            amount,
        });
    }

    Ok(details)
}

fn decode_reference(refs: &XmlElement) -> Reference {
    let proprietaries = refs
        .children_named("Prtry")
        .map(|p| ProprietaryReference {
            reference_type: p.child("Tp").map(|c| c.text.clone()),
            reference: p.child("Ref").map(|c| c.text.clone()),
        })
        .collect();

    Reference {
        message_id: refs.child("MsgId").map(|c| c.text.clone()),
        account_servicer_reference: refs.child("AcctSvcrRef").map(|c| c.text.clone()),
        payment_information_id: refs.child("PmtInfId").map(|c| c.text.clone()),
        instruction_id: refs.child("InstrId").map(|c| c.text.clone()),
        end_to_end_id: refs.child("EndToEndId").map(|c| c.text.clone()),
        uuid_end_to_end_reference: refs.child("UETR").map(|c| c.text.clone()),
        transaction_id: refs.child("TxId").map(|c| c.text.clone()),
        mandate_id: refs.child("MndtId").map(|c| c.text.clone()),
        cheque_number: refs.child("ChqNb").map(|c| c.text.clone()),
        clearing_system_reference: refs.child("ClrSysRef").map(|c| c.text.clone()),
        account_owner_transaction_id: refs.child("AcctOwnrTxId").map(|c| c.text.clone()),
        account_servicer_transaction_id: refs.child("AcctSvcrTxId").map(|c| c.text.clone()),
        market_infrastructure_transaction_id: refs.child("MktInfrstrctrTxId").map(|c| c.text.clone()),
        processing_id: refs.child("PrcgId").map(|c| c.text.clone()),
        proprietaries,
    }
}

fn decode_related_parties(
    config: &Config,
    xml_detail: &XmlElement,
    format: MessageFormat,
    date_decoder: &DateDecoder,
) -> Result<Vec<RelatedParty>, CamtError> {
    let mut parties = Vec::new();
    for rp in xml_detail.children_named("RltdPties") {
        // Order matches Genkgo\Camt\Decoder\EntryTransactionDetail::addRelatedParties:
        // Cdtr, UltmtCdtr, Dbtr, UltmtDbtr.
        if let Some(cdtr) = rp.child("Cdtr") {
            parties.push(decode_single_related_party(
                config,
                cdtr,
                RelatedPartyRole::Creditor,
                rp.child("CdtrAcct"),
                format,
                date_decoder,
            )?);
        }
        if let Some(ult_cdtr) = rp.child("UltmtCdtr") {
            parties.push(decode_single_related_party(
                config,
                ult_cdtr,
                RelatedPartyRole::UltimateCreditor,
                None,
                format,
                date_decoder,
            )?);
        }
        if let Some(dbtr) = rp.child("Dbtr") {
            parties.push(decode_single_related_party(
                config,
                dbtr,
                RelatedPartyRole::Debtor,
                rp.child("DbtrAcct"),
                format,
                date_decoder,
            )?);
        }
        if let Some(ult_dbtr) = rp.child("UltmtDbtr") {
            parties.push(decode_single_related_party(
                config,
                ult_dbtr,
                RelatedPartyRole::UltimateDebtor,
                None,
                format,
                date_decoder,
            )?);
        }
    }
    Ok(parties)
}

fn decode_single_related_party(
    config: &Config,
    xml_party: &XmlElement,
    role: RelatedPartyRole,
    xml_account: Option<&XmlElement>,
    format: MessageFormat,
    date_decoder: &DateDecoder,
) -> Result<RelatedParty, CamtError> {
    let detail = xml_party
        .child("Pty")
        .or_else(|| xml_party.child("Agt").and_then(|a| a.child("FinInstnId")))
        .unwrap_or(xml_party);

    let name = detail.child("Nm").map(|c| c.text.clone());
    let address = detail.child("PstlAdr").map(decode_address);
    let identification = if let Some(id_el) = detail.child("Id") {
        if let Some(prvt) = id_el.child("PrvtId") {
            Some(Identification::Private(decode_private_identification(
                prvt,
                date_decoder,
            )?))
        } else {
            id_el
                .child("OrgId")
                .map(|org| Identification::Organisation(decode_organisation_identification(org)))
        }
    } else {
        None
    };

    let account = decode_related_party_account(config, xml_account, format)?;

    Ok(RelatedParty {
        role,
        name,
        address,
        identification,
        account,
    })
}

fn decode_related_agents(xml_detail: &XmlElement, format: MessageFormat) -> Vec<RelatedAgent> {
    let mut agents = Vec::new();
    for ra in xml_detail.children_named("RltdAgts") {
        if let Some(cdtr_agt) = ra.child("CdtrAgt") {
            let (name, bic) = extract_agent_fields(cdtr_agt, format);
            agents.push(RelatedAgent {
                role: RelatedAgentRole::CreditorAgent,
                name,
                bic,
            });
        }
        if let Some(dbtr_agt) = ra.child("DbtrAgt") {
            let (name, bic) = extract_agent_fields(dbtr_agt, format);
            agents.push(RelatedAgent {
                role: RelatedAgentRole::DebtorAgent,
                name,
                bic,
            });
        }
    }
    agents
}

fn extract_agent_fields(agent_el: &XmlElement, format: MessageFormat) -> (String, String) {
    let Some(fi) = agent_el.child("FinInstnId") else {
        return (String::new(), String::new());
    };
    let name = fi.child_text("Nm").unwrap_or("").to_owned();
    let bic = if format.kind() == MessageKind::Camt054 {
        // Matches Camt054\Decoder\EntryTransactionDetail::getAgentBic (checks BICFI).
        fi.child_text("BICFI").unwrap_or("").to_owned()
    } else {
        fi.child_text("BIC")
            .or_else(|| fi.child_text("BICFI"))
            .unwrap_or("")
            .to_owned()
    };
    (name, bic)
}

fn decode_remittance_info(rmt: &XmlElement) -> RemittanceInformation {
    let mut info = RemittanceInformation::default();
    let mut unstructured_exists = false;

    for ustrd in rmt.children_named("Ustrd") {
        info.unstructured_blocks.push(UnstructuredRemittanceInformation {
            message: ustrd.text.clone(),
        });
        if info.message.is_none() {
            unstructured_exists = true;
            info.message = Some(ustrd.text.clone());
        }
    }

    for strd in rmt.children_named("Strd") {
        let mut block = StructuredRemittanceInformation {
            additional_remittance_information: strd.child("AddtlRmtInf").map(|c| c.text.clone()),
            creditor_reference_information: None,
        };
        if let Some(cri_el) = strd.child("CdtrRefInf") {
            let cd_or_prtry = cri_el.child("Tp").and_then(|tp| tp.child("CdOrPrtry"));
            let cri = CreditorReferenceInformation {
                reference: cri_el.child("Ref").map(|c| c.text.clone()),
                code: cd_or_prtry.and_then(|c| c.child("Cd")).map(|c| c.text.clone()),
                proprietary: cd_or_prtry.and_then(|c| c.child("Prtry")).map(|c| c.text.clone()),
            };
            if !unstructured_exists && info.creditor_reference_information.is_none() {
                info.message = cri.reference.clone();
                info.creditor_reference_information = Some(cri.clone());
            }
            block.creditor_reference_information = Some(cri);
        }
        info.structured_blocks.push(block);
    }

    info
}

fn decode_money(
    config: &Config,
    amt_el: &XmlElement,
    indicator: Option<CreditDebitIndicator>,
) -> Result<Money, CamtError> {
    let ccy = amt_el.attr("Ccy").unwrap_or("");
    config.xml_money(&amt_el.text, ccy, indicator)
}

fn decode_date_choice(el: &XmlElement, date_decoder: &DateDecoder) -> Result<CamtDateTime, CamtError> {
    let val = el
        .child_text("Dt")
        .filter(|s| !s.is_empty())
        .or_else(|| el.child_text("DtTm"))
        .unwrap_or("");
    date_decoder.decode(val)
}
