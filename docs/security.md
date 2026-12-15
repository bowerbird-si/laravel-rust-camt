# Security

Trust boundaries, XML hardening, resource limits, exact monetary arithmetic, and application responsibilities when parsing untrusted ISO 20022 CAMT bank files.

## Trust boundary

Bank statement XML files arrive from external banks, EBICS/SFTP drops, webhooks, or user uploads and must be treated as untrusted input. `laravel-rust-camt` is marked `security_sensitive = true`, enforces `#![forbid(unsafe_code)]`, denies `clippy::unwrap_used` and `clippy::expect_used`, and includes a [threat model](../design/threat-model.md) and three fuzz targets (`parse_camt`, `parse_iban`, `parse_money_and_date`).

## What the package enforces

- **XXE and DTD blocking:** Every `<!DOCTYPE ...>` declaration is rejected immediately with `CamtError::Xml`. External entities, parameter entities, and custom entity definitions are never resolved.
- **No entity expansion bombs:** Only the five XML 1.0 predefined entities (`&lt;`, `&gt;`, `&amp;`, `&quot;`, `&apos;`) and valid numeric character references are decoded; any unknown entity reference fails immediately.
- **No external schema lookups:** Structural ISO 20022 validation runs purely in Rust without libxml2 or network/filesystem schema resolution, so `xsi:schemaLocation` and `xmlns` never trigger I/O.
- **Bounded resource usage:** `ParserLimits` caps input bytes (`max_xml_bytes`, default 10 MiB), nesting depth (`max_depth`, default 64), total XML elements (`max_elements`, default 500,000), text length (`max_text_bytes`, default 65,536), records (`max_records`, default 1,000), balances (`max_balances_per_record`, default 1,000), entries (`max_entries_per_record`, default 50,000; `max_total_entries`, default 100,000), transaction details (`max_transaction_details_per_entry`, default 50,000), and charges (`max_charges_per_block`, default 1,000).
- **Bounded file reads:** `Reader::read_file` reads through `File::take(max_xml_bytes + 1)` so oversized files fail fast without exhausting RAM. `CamtParser::parse_upload` additionally checks `UploadedFile::size()` before spawning blocking work.
- **Exact decimal money:** `Money` stores signed minor units in `i128` using checked integer arithmetic (`checked_mul`, `checked_add`) and never converts amounts through floating-point numbers.
- **Privacy in error messages:** `CamtError::InvalidIban`, `CamtError::InvalidMoney`, and `CamtError::InvalidDate` never echo raw IBANs, monetary amounts, or counterparty details in their error text.

## What your application must still do

- **Authenticate and authorise uploads:** Restrict bank statement upload endpoints to authorised finance roles and enforce per-tenant ownership before importing entries into accounting ledgers.
- **Deduplicate imported entries:** Use `group_header.message_id`, `record.id`, `entry.account_servicer_reference`, and `tx_detail.reference.uuid_end_to_end_reference` (`UETR`) or `end_to_end_id` with idempotency keys in your database so re-uploaded files never double-post ledger entries.
- **Configure HTTP body limits:** Set reverse-proxy and Laravel upload size limits alongside `CAMT_MAX_XML_BYTES` so oversized requests are rejected at the HTTP layer.
- **Sanitise display output:** Bank remittance text (`Ustrd`, `AddtlNtryInf`, party `Nm`) is untrusted bank-supplied text; escape it before rendering in HTML or CSV exports.
- **Keep schema validation enabled by default:** Only call `disable_xsd_validation()` for specific bank feeds whose deviations you have inspected.

## Reporting a vulnerability

Report suspected vulnerabilities privately through GitHub private vulnerability reporting as described in [SECURITY.md](../SECURITY.md).
