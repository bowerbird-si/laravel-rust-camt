# Reference

Configuration types, environment variables, default `ParserLimits`, and `CamtError` variants for `laravel-rust-camt` and `laravel-rust-camt-core`.

## Configuration (`Config` and `CamtConfig`)

Core `Config` controls which CAMT namespaces are accepted, whether structural schema validation runs, and which `ParserLimits` apply:

| Method | Default | Effect |
| --- | --- | --- |
| `Config::default()` / `Config::get_default()` | All 12 formats, `xsd_validation = true`, default `ParserLimits` | Matches `Genkgo\Camt\Config::getDefault()` |
| `Config::empty()` | 0 formats, `xsd_validation = true`, default `ParserLimits` | Start with an empty allowlist before calling `add_message_format` |
| `add_message_format(fmt)` / `with_message_format(fmt)` | — | Appends a `MessageFormat` |
| `with_message_formats(iter)` | — | Replaces the allowed format list |
| `disable_xsd_validation()` / `with_xsd_validation(bool)` | `true` | Enables or disables pure-Rust ISO 20022 structural schema validation |
| `with_limits(limits)` | `ParserLimits::default()` | Sets resource limits for untrusted XML input |

In Laravel applications, `CamtConfig` wraps `Config` and is registered by `CamtServiceProvider`. Override it via `.with_config(|config, _| config.set(CamtConfig::default()...))` or via environment variables.

## Environment variables

`CamtServiceProvider` reads the following optional environment variables via `CamtConfig::from_env`:

| Variable | Type | Default | Description |
| --- | --- | --- | --- |
| `CAMT_XSD_VALIDATION` | bool | `true` | Enable or disable structural ISO 20022 schema validation (`true`/`false`/`1`/`0`/`yes`/`no`/`on`/`off`) |
| `CAMT_MAX_XML_BYTES` | usize | `10485760` (10 MiB) | Maximum XML input byte length |
| `CAMT_MAX_DEPTH` | usize | `64` | Maximum XML element nesting depth |
| `CAMT_MAX_ELEMENTS` | usize | `500000` | Maximum total XML elements per document |
| `CAMT_MAX_ENTRIES_PER_RECORD` | usize | `50000` | Maximum `<Ntry>` elements per statement/report/notification |
| `CAMT_MAX_TOTAL_ENTRIES` | usize | `100000` | Maximum `<Ntry>` elements across all records in one message |

Invalid environment values are ignored in favour of the safe default (and recorded on Laravel's `Env` for startup validation).

## `ParserLimits` defaults

| Field | Default | Enforced at |
| --- | --- | --- |
| `max_xml_bytes` | `10_485_760` (10 MiB) | `Reader::read_bytes`, `Reader::read_file`, and `CamtParser::parse_upload` |
| `max_depth` | `64` | XML element open |
| `max_elements` | `500_000` | XML element open / self-closing element |
| `max_text_bytes` | `65_536` (64 KiB) | Attribute values and element text buffers |
| `max_records` | `1_000` | `<Rpt>`, `<Stmt>`, `<Ntfctn>` loop |
| `max_balances_per_record` | `1_000` | `<Bal>` loop |
| `max_entries_per_record` | `50_000` | `<Ntry>` loop per record |
| `max_total_entries` | `100_000` | Cumulative `<Ntry>` across all records |
| `max_transaction_details_per_entry` | `50_000` | `<TxDtls>` loop per entry |
| `max_charges_per_block` | `1_000` | `<Rcrd>` loop inside `<Chrgs>` |

## `CamtError` variants

`CamtError` is `#[non_exhaustive]`. Match specific variants you handle and keep a `_` fallback arm:

| Variant | Trigger | Caller action |
| --- | --- | --- |
| `CamtError::EmptyDocument` | Empty string/bytes or whitespace-only input | Reject upload as empty (HTTP 422) |
| `CamtError::Xml(String)` | Malformed XML, non-UTF-8 bytes, multiple roots, `<!DOCTYPE ...>`, or unknown/custom entity | Reject untrusted payload (HTTP 422); log structural reason |
| `CamtError::UnsupportedFormat { xmlns }` | `<Document xmlns="...">` does not match any format in `Config` | Check configured formats or reject unsupported bank export (HTTP 415/422) |
| `CamtError::SchemaValidation(String)` | Structural ISO 20022 validation failed while `xsd_validation` is enabled | Inspect bank export or retry with `disable_xsd_validation()` only if the bank quirk is understood |
| `CamtError::InvalidMessage(String)` | Missing required container (`GrpHdr`, `Acct`, `Amt`) or empty date string | Reject malformed message |
| `CamtError::InvalidIban` | `<IBAN>` failed ISO 13616 country, length, BBAN structure, or mod-97 check | Reject statement; error message intentionally omits raw IBAN |
| `CamtError::InvalidMoney(String)` | Non-numeric, empty, or overflowing `<Amt>` text | Reject statement; error message omits raw amount |
| `CamtError::UnknownCurrency(String)` | `Ccy` attribute is not one of the 179 ISO 4217 currency codes | Reject statement or verify bank currency mapping |
| `CamtError::InvalidDate(String)` | Malformed ISO 8601 date/time or impossible calendar date (such as `2026-02-29`) | Reject statement |
| `CamtError::LimitExceeded { limit, max }` | Input exceeded a `ParserLimits` ceiling | Return HTTP 413 or raise the specific limit if large batch files are expected |
| `CamtError::Io(std::io::Error)` | Missing file, permission error, or blocking-pool failure | Check path/permissions and retry if transient |
