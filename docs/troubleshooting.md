# Troubleshooting

Diagnose common `CamtError` failures when parsing bank statements, reports, and notifications, plus answers to recurring questions.

## Error symptoms and fixes

| Symptom (`CamtError`) | Cause | Fix |
| --- | --- | --- |
| `UnsupportedFormat { xmlns }` | The XML `<Document>` uses a CAMT version outside the 12 supported versions (for example `camt.053.001.10`) or a restricted `Config` does not include that version | Check `xmlns`; add the `MessageFormat` to `Config` if supported, or convert/upgrade the format upstream |
| `SchemaValidation("camt.053 <Stmt> requires at least one <Bal> element")` | A bank exported a `camt.053` statement without `<Bal>` | Confirm whether the export is actually a `camt.052` report; if the bank omits `<Bal>` intentionally, opt into `config.disable_xsd_validation()` |
| `SchemaValidation("unexpected element <...> in <GrpHdr>")` | The XML contains a non-standard extension tag under `<GrpHdr>` or `<Stmt>` | Inspect the unexpected tag; if it is a known bank extension, disable schema validation on that reader (`config.disable_xsd_validation()`) |
| `Xml("XML DOCTYPE declarations and external entities are forbidden")` | Input XML contains `<!DOCTYPE ...>` | Strip DTD declarations before ingestion or reject the untrusted file; DOCTYPE cannot be enabled |
| `Xml("forbidden or unknown XML entity reference ...")` | Input uses an HTML entity such as `&nbsp;` or a custom entity | Only XML 1.0 predefined entities (`&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;`) and numeric references (`&#160;`) are valid in ISO 20022 XML |
| `InvalidIban` | An `<IBAN>` in `<Acct>`, `<DbtrAcct>`, or `<CdtrAcct>` fails ISO 13616 length, BBAN structure, or mod-97 validation | Verify the bank file's IBAN value; if your test fixture uses placeholder IBANs with check digits `00`, use `<Othr><Id>...</Id></Othr>` instead |
| `LimitExceeded { limit, max }` | A large monthly statement exceeded `max_xml_bytes` (10 MiB) or `max_entries_per_record` (50,000) | Raise the specific bound on `ParserLimits` (or via `CAMT_MAX_XML_BYTES` / `CAMT_MAX_ENTRIES_PER_RECORD`) to match your largest legitimate bank export |
| `UnknownCurrency(code)` | `Ccy` attribute is empty or not one of the 179 active ISO 4217 currency codes | Verify the `<Amt Ccy="...">` attribute in the source XML |
| `InvalidDate(_)` | Malformed timestamp or impossible calendar date (for example `2026-02-29`) | Verify `<CreDtTm>`, `<Dt>`, or `<DtTm>` format (`YYYY-MM-DD` or ISO 8601 date-time) |

## Frequently asked questions

### Why did `Entry.amount` come back negative?

`Money::from_decimal` follows `genkgo/camt` and `moneyphp/money`: when `<CdtDbtInd>` is `DBIT`, the minor-unit integer is negated (`-2750` for `27.50 EUR` debit). `CRDT` entries are positive. Check `entry.credit_debit_indicator` or `entry.amount.is_negative()`.

### Why are my `camt.052.001.01` balances empty?

In `camt.052.001.01`, ISO 20022 places `<Cd>` directly inside `<Bal><Tp>` instead of `<Bal><Tp><CdOrPrtry><Cd>`. To match `genkgo/camt` 2.11.0 parity, `decode_balances` only decodes balances with `<CdOrPrtry>`.

### Why does `Reader::read_string` take `&mut self` while `CamtParser::parse_string` takes `&self`?

`Reader` stores the last detected `MessageFormat` so `reader.message_format()` matches PHP's `$reader->getMessageFormat()`. `CamtParser` is the stateless, `Send + Sync` service intended for Laravel dependency injection and creates a fresh `Reader` on each call.

### Can I use this crate without Laravel or Tokio?

Yes. Depend on `laravel-rust-camt-core` directly. Its only runtime dependencies are `quick-xml` and `thiserror`.
