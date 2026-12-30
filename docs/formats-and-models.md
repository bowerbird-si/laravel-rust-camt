# Formats and data model

Overview of all 12 supported ISO 20022 CAMT schemas, how `Reader` dispatches by XML namespace, and how statements, entries, money, IBANs, and dates are represented.

## Supported message formats

`Config::default()` registers every version supported by `genkgo/camt` 2.11.0. `Reader` inspects the `xmlns` attribute on `<Document>` and selects the matching `MessageFormat`:

| MessageFormat | ISO 20022 msg ID | Root container | Record kind |
| --- | --- | --- | --- |
| `Camt052V01` | `camt.052.001.01` | `BkToCstmrAcctRptV01` | `RecordKind::Report` |
| `Camt052V02` | `camt.052.001.02` | `BkToCstmrAcctRpt` | `RecordKind::Report` |
| `Camt052V04` | `camt.052.001.04` | `BkToCstmrAcctRpt` | `RecordKind::Report` |
| `Camt052V06` | `camt.052.001.06` | `BkToCstmrAcctRpt` | `RecordKind::Report` |
| `Camt052V08` | `camt.052.001.08` | `BkToCstmrAcctRpt` | `RecordKind::Report` |
| `Camt053V02` | `camt.053.001.02` | `BkToCstmrStmt` | `RecordKind::Statement` |
| `Camt053V03` | `camt.053.001.03` | `BkToCstmrStmt` | `RecordKind::Statement` |
| `Camt053V04` | `camt.053.001.04` | `BkToCstmrStmt` | `RecordKind::Statement` |
| `Camt053V08` | `camt.053.001.08` | `BkToCstmrStmt` | `RecordKind::Statement` |
| `Camt054V02` | `camt.054.001.02` | `BkToCstmrDbtCdtNtfctn` | `RecordKind::Notification` |
| `Camt054V04` | `camt.054.001.04` | `BkToCstmrDbtCdtNtfctn` | `RecordKind::Notification` |
| `Camt054V08` | `camt.054.001.08` | `BkToCstmrDbtCdtNtfctn` | `RecordKind::Notification` |

Each `MessageFormat` exposes `xml_ns()`, `msg_id()`, `name()`, `kind()`, and lookups `from_xml_ns()` / `from_msg_id()`.

## Message hierarchy

A parsed `Message` contains:

- `format: MessageFormat` — the detected schema version.
- `group_header: GroupHeader` — `message_id`, `created_on`, optional `additional_information`, `message_recipient` (`Recipient` with `Address`, `ContactDetails`, and `OrganisationIdentification`), `pagination`, and `original_business_query` (populated for `camt.054` v04 and v08 when `<OrgnlBizQry>` is present).
- `records: Vec<Record>` — one `Record` per `<Rpt>`, `<Stmt>`, or `<Ntfctn>`.
- `message.entries()` — returns an `EntryIterator` that flattens every `Entry` across all records, yielding `EntryRef` with both `.record()` and `.entry()`.

## Accounts

Both record accounts (`<Acct>`) and related-party accounts (`<DbtrAcct>`, `<CdtrAcct>`) decode into `Account`:

- `Account::Iban { iban, name }` — validated, normalised `Iban` and optional `<Nm>`.
- `Account::Other { identification, scheme_name, issuer }` — `<Othr>` with optional `<SchmeNm><Cd|Prtry>` and `<Issr>`.
- `Account::Bban(String)` — `<BBAN>` (`camt.052` and `camt.054`).
- `Account::Upic(String)` — `<UPIC>` (`camt.052` and `camt.054`).
- `Account::Proprietary(String)` — `<PrtryAcct><Id>` (`camt.052` and `camt.054`).

Call `account.identification()` to retrieve the primary identifier string regardless of variant.

## Balances

`camt.052` reports and `camt.053` statements populate `record.balances` with `Balance` values across all 9 supported `BalanceType` variants:

| ISO 20022 code | `BalanceType` | `as_str()` |
| --- | --- | --- |
| `OPBD`, `PRCD` | `BalanceType::Opening` | `"opening"` |
| `OPAV` | `BalanceType::OpeningAvailable` | `"opening_available"` |
| `CLBD` | `BalanceType::Closing` | `"closing"` |
| `CLAV` | `BalanceType::ClosingAvailable` | `"closing_available"` |
| `FWAV` | `BalanceType::ForwardAvailable` | `"forward_available"` |
| `INFO` | `BalanceType::Information` | `"information"` |
| `ITBD` | `BalanceType::Interim` | `"interim"` |
| `ITAV` | `BalanceType::InterimAvailable` | `"interim_available"` |
| `XPCD` | `BalanceType::ExpectedCredit` | `"expected_credit"` |

Unknown or proprietary balance codes are skipped, matching `genkgo/camt`.

## Entries and transaction details

Each `Entry` holds:

- `index` (zero-based within its record), `amount: Money`, `credit_debit_indicator: Option<CreditDebitIndicator>`
- `booking_date` and `value_date` (decoded from `<Dt>` or `<DtTm>`)
- `status` (supports v02–v04 text `<Sts>BOOK</Sts>` and v08 `<Sts><Cd>BOOK</Cd></Sts>` / `<Sts><Prtry>...</Prtry></Sts>`)
- `reversal_indicator`, `reference` (`<NtryRef>`), `account_servicer_reference` (`<AcctSvcrRef>`), `batch_payment_id` (trimmed), `additional_info`
- `bank_transaction_code` (`Domn`/`Fmly`/`SubFmlyCd` and `Prtry`/`Issr`) and `charges` (`TtlChrgsAndTaxAmt`, `Rcrd`)
- `transaction_details: Vec<EntryTransactionDetail>` (use `entry.transaction_detail()` for the first detail)

Each `EntryTransactionDetail` decodes:

- `reference: Option<Reference>` — all 14 ISO 20022 reference elements (including `uuid_end_to_end_reference` from `<UETR>`) plus repeated `<Prtry>` pairs.
- `related_parties: Vec<RelatedParty>` — `Creditor`, `UltimateCreditor`, `Debtor`, and `UltimateDebtor` (supporting both v02–v04 direct elements and v08 `<Pty>` / `<Agt><FinInstnId>`), with postal `Address`, `OrganisationIdentification` / `PrivateIdentification`, and counterparty `Account`.
- `related_agents: Vec<RelatedAgent>` — `CreditorAgent` and `DebtorAgent` reading `<BIC>` or `<BICFI>` and `<Nm>`.
- `remittance_information: Option<RemittanceInformation>` — all `<Ustrd>` blocks, all `<Strd>` blocks (with `<CdtrRefInf>` and `<AddtlRmtInf>`), and legacy `.message` / `.creditor_reference_information` fallbacks matching `genkgo/camt`.
- `related_dates` (`AccptncDtTm`), `return_information` (`RtrInf`), `additional_transaction_information` (`AddtlTxInf`), `bank_transaction_code`, `charges`, `amount_details` (`AmtDtls.TxAmt.Amt`), and `amount` (`TxDtls.Amt`).

## Exact `Money`, `Iban`, and `CamtDateTime`

- **`Money`:** stores signed minor units as `i128` alongside the uppercase ISO 4217 currency code and subunit scale (`0`, `2`, `3`, or `4`). `Money::from_decimal` accepts the syntax of PHP's `DecimalMoneyParser`: an optional minus sign, digits before the decimal point, the point, and digits after it, where the point and either group of digits may be missing, so `1.`, `.5` and `-.05` are amounts. `+1.00`, `1,00`, `1e5` and an empty text are refused; the currency code is uppercased before it is looked up; digits beyond the subunit scale round half away from zero; a `DBIT` amount is negated exactly. Zero floating-point math is used. An amount that does not fit `i128` is an error. The table holds the 179 codes of `moneyphp/money` v4.10.0.
- **`Iban`:** `Iban::parse` normalises as `jschaedl/iban-validation` does for PHP: a leading `IBAN` or `IIBAN` is dropped, every character that is not a letter or a digit (spaces, dashes, dots) is removed, and letters are uppercased. It then checks the 89-country ISO 13616 registry for the length and the BBAN character classes and verifies `mod 97 == 1`. `Iban::equals` compares after the same normalisation, so a printed form equals the electronic one.
- **`CamtDateTime` and `DateDecoder`:** decodes ISO 8601 dates (`YYYY-MM-DD`), dates with an offset, and date-times `YYYY-MM-DDTHH:MM:SS` with optional fractional seconds and a `Z`, `±HH:MM` or `±HHMM` offset (within ±23:59), plus PHP-style format strings via `DateDecoder::from_format`. A time without an offset is UTC. Impossible dates are refused; the leap second and `24:00:00` that PHP reads are placed on the moment they name. Call `.to_rfc3339()` or `.to_date_string()` to format.

## Text

Element text is read as it is written, without trimming, so `<Nm> Jane </Nm>` gives `" Jane "` as in PHP. Only XML's five predefined entities and character references are decoded, and `CRLF` and `CR` line ends become `LF` as XML 1.0 requires. Text is bounded by `ParserLimits::max_text_bytes` per element and per attribute value.

The XML reader accepts a leading plus on decimal amounts. Standalone money functions keep the PHP syntax and reject it.

## Additional currencies and countries

Add a code to one reader. Built-in codes stay fixed. Currency scales range from 0 to 38.
A BBAN pattern has 11 to 30 positions. Use `n` for a digit, `a` for a letter or `c` for either.
The example uses reserved codes for synthetic data.

```rust
let mut config = Config::default();
config.add_currency("ZZZ", 3)?;
config.add_iban_country("ZZ", "aaaannnnnnnn")?;
let reader = Reader::new(config);
```

Use `reader.config().parse_money` and `reader.config().parse_iban` for individual values.
`Money::from_decimal` and `Iban::parse` use the built-in tables.
