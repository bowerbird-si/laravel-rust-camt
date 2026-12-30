# Security

Trust boundaries, XML hardening, resource limits, exact monetary arithmetic, and application responsibilities when parsing untrusted ISO 20022 CAMT bank files.

## Trust boundary

Bank statement XML files arrive from external banks, EBICS/SFTP drops, webhooks, or user uploads and must be treated as untrusted input. `laravel-rust-camt` is marked `security_sensitive = true`, enforces `#![forbid(unsafe_code)]`, denies `clippy::unwrap_used` and `clippy::expect_used`, and includes a [threat model](../design/threat-model.md) and three fuzz targets (`parse_camt`, `parse_iban`, `parse_money_and_date`).

## What the package enforces

- **XXE and DTD blocking:** Every `<!DOCTYPE ...>` declaration is rejected immediately with `CamtError::Xml`. External entities, parameter entities, and custom entity definitions are never resolved.
- **No entity expansion bombs:** Only the five XML 1.0 predefined entities (`&lt;`, `&gt;`, `&amp;`, `&quot;`, `&apos;`) and valid numeric character references are decoded; any unknown entity reference fails immediately. The five are looked up directly, so an HTML entity such as `&nbsp;` stays an error even if another crate in the same build enables quick-xml's `escape-html` feature.
- **XML 1.0 characters only:** A control character, given raw or through a reference such as `&#1;`, is refused in text and in attribute values, as libxml2 refuses it for PHP.
- **Well-formed documents only:** Content outside the root element other than whitespace, a second root element, a repeated attribute name, a raw `<` in an attribute value, two hyphens in a comment, a character XML 1.0 forbids in a comment or a processing instruction, `]]>` in character data, an XML declaration that does not come first and once, a second byte order mark, and a processing instruction whose target is not a name, is `xml` in another spelling, or is not followed by whitespace when there is an instruction are refused, as libxml2 refuses them for PHP. Like PHP with libxml2 2.9.14, the reader accepts an XML 1.1 declaration under XML 1.0 rules. NEL (U+0085) and LS (U+2028) remain ordinary characters. Libxml2 also emits a version warning.
- **No external schema lookups:** Structural ISO 20022 validation runs purely in Rust without libxml2 or network/filesystem schema resolution, so `xsi:schemaLocation` and `xmlns` never trigger I/O.
- **Bounded resource usage:** `ParserLimits` caps input bytes (`max_xml_bytes`, default 10 MiB), nesting depth (`max_depth`, default 64), total XML elements (`max_elements`, default 500,000), text length (`max_text_bytes`, default 65,536), records (`max_records`, default 1,000), balances (`max_balances_per_record`, default 1,000), entries (`max_entries_per_record`, default 50,000; `max_total_entries`, default 100,000), transaction details (`max_transaction_details_per_entry`, default 50,000), and charges (`max_charges_per_block`, default 1,000).
- **Bounded file reads:** `Reader::read_file` reads through `File::take(max_xml_bytes + 1)` so oversized files fail fast without exhausting RAM. `CamtParser::parse_upload` additionally checks `UploadedFile::size()` before spawning blocking work.
- **No recursion on input:** The tree is built with a stack and the models are read iteratively, so nesting is bounded by `max_depth` alone and no input can overflow the stack.
- **Exact decimal money:** `Money` stores signed minor units in `i128` using checked integer arithmetic (`checked_mul`, `checked_add`) and never converts amounts through floating-point numbers.
- **No statement values in error messages:** A `CamtError` names the rule and the element that failed. It never repeats an amount, an IBAN, a date, or a name from the document. The element names and namespaces it does repeat are cut to 120 printable characters and lose every other character, so a crafted document can put neither data nor fake log lines into a message.
- **Work grows with the document:** Reading entries, records, transaction details, unknown elements and namespace declarations is linear in their number; `tests/proportion.rs` parses each at n and 4n and fails when the larger takes more than ten times the smaller.

## What your application must still do

- **Authenticate and authorise uploads:** Restrict bank statement upload endpoints to authorised finance roles and enforce per-tenant ownership before importing entries into accounting ledgers.
- **Deduplicate imported entries:** Use `group_header.message_id`, `record.id`, `entry.account_servicer_reference`, and `tx_detail.reference.uuid_end_to_end_reference` (`UETR`) or `end_to_end_id` with idempotency keys in your database so re-uploaded files never double-post ledger entries.
- **Configure HTTP body limits:** Set reverse-proxy and Laravel upload size limits alongside `CAMT_MAX_XML_BYTES` so oversized requests are rejected at the HTTP layer.
- **Sanitise display output:** Bank remittance text (`Ustrd`, `AddtlNtryInf`, party `Nm`) is untrusted bank-supplied text; escape it before rendering in HTML or CSV exports.
- **Keep schema validation enabled by default:** Only call `disable_xsd_validation()` for specific bank feeds whose deviations you have inspected.
- `Debug` redacts message models, money, dates and IBANs. Explicit access to fields and `Display` can still reveal values.
- The reader accepts UTF-8 by default and declared US-ASCII or ISO-8859-1. The input and the converted UTF-8 document must each fit the byte limit. Pass the original bytes. If you transcode first, update or remove the encoding declaration. Unsupported encodings and malformed XML display `malformed CAMT XML`.

## Reporting a vulnerability

Report suspected vulnerabilities privately through GitHub private vulnerability reporting as described in [SECURITY.md](../SECURITY.md).
