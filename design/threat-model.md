# Threat model: `laravel-rust-camt`

## 1. Assets and trust boundary

`laravel-rust-camt` (and its Go twin `laravel-go-camt`) parses ISO 20022 CAMT XML bank-to-customer
files (`camt.052` account reports, `camt.053` account statements, and `camt.054` debit/credit
notifications) into structured financial records, balances, entries, and transaction details.
Bank XML files arrive over SFTP, EBICS, webhooks, or user uploads and must be treated as untrusted
input.

Assets to protect:

- **Host filesystem and internal network confidentiality** — Malicious XML must never read local
  files, perform SSRF, or trigger external DTD/schema network fetches.
- **Process availability** — No panics, stack overflows, quadratic parsing, entity-expansion bombs,
  or unbounded heap growth when reading malformed or hostile XML files.
- **Monetary and accounting integrity** — Exact minor-unit decimal representation (`i128`) with
  zero floating-point rounding drift, exact `CRDT`/`DBIT` sign handling, and strict ISO 13616 IBAN
  validation.
- **Financial data privacy in logs** — Error messages never echo raw IBANs, counterparty names,
  account numbers, dates, or monetary amounts into logs or error trackers, and cannot be made to
  carry fake log lines.

## 2. Input contract and default resource limits

`ParserLimits` bounds every stage of XML ingestion and decoding before unbounded allocation occurs:

| Limit | Default | Enforcement point |
| --- | --- | --- |
| `max_xml_bytes` | 10 MiB (`10 * 1024 * 1024`) | `Reader::read_bytes` and `Reader::read_file` (bounded `Read::take(max + 1)`) |
| `max_depth` | 64 | Streaming XML element stack push |
| `max_elements` | 500,000 | Streaming XML start/empty element counter |
| `max_text_bytes` | 65,536 | Attribute values and element text accumulation |
| `max_records` | 1,000 | `<Rpt>`, `<Stmt>`, `<Ntfctn>` decoder loop |
| `max_balances_per_record` | 1,000 | `<Bal>` decoder loop |
| `max_entries_per_record` | 50,000 | `<Ntry>` decoder loop per record |
| `max_total_entries` | 100,000 | Total `<Ntry>` across all records in one message |
| `max_transaction_details_per_entry` | 50,000 | `<TxDtls>` decoder loop per entry |
| `max_charges_per_block` | 1,000 | `<Rcrd>` decoder loop per `<Chrgs>` block |

Exceeding any limit returns `CamtError::LimitExceeded { limit, max }`.

## 3. Threats and mitigations

### 3.1 XML External Entity (XXE), SSRF, and Billion Laughs entity expansion

- **Threat:** A crafted bank file includes a `<!DOCTYPE ...>` with `SYSTEM`/`PUBLIC` external
  entities (reading local files or probing internal services) or nested internal entity definitions
  that expand exponentially in memory.
- **Mitigation:**
  - The XML parser built on `quick-xml` unconditionally rejects every `Event::DocType` with
    `CamtError::Xml`.
  - Entity resolution allows only the five XML 1.0 predefined entities (`&lt;`, `&gt;`, `&amp;`,
    `&quot;`, `&apos;`) and valid numeric character references (`&#...;` / `&#x...;`). Any unknown
    or custom general entity reference fails immediately with `CamtError::Xml`. The five are
    resolved through `resolve_xml_entity`, not `resolve_predefined_entity`, so no other crate's
    feature flag can switch HTML entities on.
  - A character reference or raw byte outside XML 1.0's character range (control characters,
    surrogates, U+FFFE and U+FFFF) is refused in text, CDATA sections, attribute values, comments,
    processing instructions and names.
  - What XML 1.0 keeps out of a well-formed document is refused, as libxml2 refuses it: an XML
    declaration that is not first and once, `xml` as a target in another spelling, a processing
    instruction whose target is not a name or is not followed by whitespace, `]]>` in character
    data, a repeated attribute, a raw `<` in an attribute value, `--` in a comment, a tag such as
    `<Amt//>`, and a second byte order mark.
  - Schema validation runs purely in Rust without libxml2 or external schema resolution, so no
    network or filesystem lookup can ever be triggered by `xsi:schemaLocation` or `xmlns`.

### 3.2 Memory exhaustion and stack overflow via deeply nested or oversized XML

- **Threat:** An attacker uploads a multi-gigabyte file, a 100,000-level deep XML tree, or a
  statement with millions of empty `<Ntry>` or `<TxDtls>` elements to exhaust RAM or crash the
  worker stack.
- **Mitigation:**
  - `Reader::read_file` reads through `File::take(max_xml_bytes + 1)` so oversized files are
    rejected without loading the full file into memory.
  - Element tree construction is iterative (explicit `Vec` stack, never recursive), preventing
    call-stack overflow regardless of input nesting, and enforces `max_depth`, `max_elements`, and
    `max_text_bytes` before pushing or appending. The models are read iteratively too, and a
    document holds one tree whose size grows with its element count.
  - Record, balance, entry, transaction-detail, and charge-record counts are each capped by
    `ParserLimits`.
  - Work grows with the document: `tests/proportion.rs` parses entries, records, transaction
    details, unknown elements and namespace declarations at n and 4n and fails when the larger
    takes more than ten times the smaller, so a lookup that scans a whole list per item cannot
    come back unnoticed.

### 3.3 Floating-point precision loss in financial amounts

- **Threat:** Parsing or negating monetary amounts through IEEE 754 `f64` introduces silent rounding
  errors on large balances or high-precision decimal values.
- **Mitigation:**
  - `Money::from_decimal` parses ASCII digits directly into `u128`/`i128` minor units using checked
    integer arithmetic (`checked_mul`, `checked_add`), performs exact half-away-from-zero rounding
    to the ISO 4217 currency's subunit scale (`0`, `2`, `3`, or `4`), and negates `DBIT` amounts by
    flipping the boolean sign rather than multiplying floats.
  - Unknown currency codes are rejected with `CamtError::UnknownCurrency`.

### 3.4 Invalid or spoofed IBANs

- **Threat:** Malformed, truncated, or mistyped IBANs pass silently into reconciliation pipelines.
- **Mitigation:**
  - `Iban::parse` normalises exactly as PHP's `jschaedl/iban-validation` does (drop a leading
    `IBAN`/`IIBAN` and every character that is not a letter or a digit, uppercase), then enforces
    exact country-code lookup against the 89-country ISO 13616 IBAN Registry, total length, BBAN
    character-class structure (`n`/`a`/`c`), and mod-97 checksum (`rem == 1`).
  - `CamtError::InvalidIban` never includes the raw IBAN text in error messages.
  - The currency table is the 179-code list of `moneyphp/money` v4.10.0; a code outside it is
    `CamtError::UnknownCurrency`, as it is an exception in PHP.

### 3.5 Panics, unsafe code, and data leakage in error paths

- **Threat:** Unexpected XML structures, invalid UTF-8, or malformed dates trigger panics or leak
  sensitive banking identifiers into logs.
- **Mitigation:**
  - Every library crate enforces `#![forbid(unsafe_code)]`, `clippy::unwrap_used = "deny"`, and
    `clippy::expect_used = "deny"`.
  - All errors are typed, `#[non_exhaustive]` `CamtError` variants that report structural reasons
    without echoing raw IBANs, amounts, dates or names. Element names, namespaces and codes a
    message does repeat pass through one `Display` filter that keeps at most 120 printable ASCII
    characters and replaces every other character with `?`, which also covers what `quick-xml`
    itself puts in a syntax error (a tag name can be as long as the document).
  - The date decoder takes fixed-width fields out of untrusted text with `str::get`, never with
    slicing, so a multibyte character at a field boundary cannot panic;
    `tests/security.rs::multibyte_input_never_panics_in_the_date_decoder` pins it.
  - Three `cargo-fuzz` targets (`parse_camt`, `parse_iban`, `parse_money_and_date`) with committed
    synthetic corpora exercise the untrusted parsers on arbitrary byte streams.
  - Model `Debug` implementations show the type and an ellipsis. Explicit fields and display strings still contain statement data.

## Reader configuration

The reader accepts UTF-8 by default and declared US-ASCII or ISO-8859-1. The input and the converted UTF-8 document must each fit the byte limit. Additional currencies and BBAN patterns belong to one reader. They cannot replace built-in codes. Account checks still include the checksum.
