# Migrating from PHP

Side-by-side guide for moving code from PHP `genkgo/camt` 2.11.0 to `laravel-rust-camt`, including API equivalents, deliberate differences, and migration traps.

## Before and after

PHP (`genkgo/camt`):

```php
use Genkgo\Camt\Config;
use Genkgo\Camt\Reader;

$config = Config::getDefault();
$reader = new Reader($config);
$message = $reader->readFile('/path/to/statement.xml');

foreach ($message->getRecords() as $record) {
    $accountId = $record->getAccount()->getIdentification();
    foreach ($record->getEntries() as $entry) {
        $cents = $entry->getAmount()->getAmount();
        $ccy = $entry->getAmount()->getCurrency()->getCode();
    }
}
```

Rust (`laravel-rust-camt`):

```rust
use laravel_rust_camt::{CamtError, Config, Reader};

fn import_file(path: &str) -> Result<(), CamtError> {
    let mut reader = Reader::new(Config::default());
    let message = reader.read_file(path)?;

    for record in message.records() {
        let account_id = record.account.identification();
        for entry in &record.entries {
            let minor_units = entry.amount.amount();
            let ccy = entry.amount.currency();
            let _ = (account_id, minor_units, ccy);
        }
    }
    Ok(())
}
```

## API mapping

| PHP `genkgo/camt` | Rust `laravel-rust-camt` |
| --- | --- |
| `Config::getDefault()` | `Config::default()` / `Config::get_default()` |
| `new Config()` | `Config::empty()` |
| `$config->addMessageFormat(new Camt053\MessageFormat\V02())` | `config.add_message_format(MessageFormat::Camt053V02)` |
| `$config->disableXsdValidation()` | `config.disable_xsd_validation()` |
| `$reader = new Reader($config)` | `let mut reader = Reader::new(config);` |
| `$reader->readString($xml)` | `reader.read_string(&xml)` |
| `$reader->readFile($path)` | `reader.read_file(path)` |
| `$reader->getMessageFormat()` | `reader.message_format()` |
| `$message->getGroupHeader()` | `message.group_header()` |
| `$message->getRecords()` | `message.records()` |
| `$message->getEntries()` (`EntryIterator`) | `message.entries()` (`EntryIterator`) |
| `$entry->getRecord()` | `entry_ref.record()` (via `message.entries()`) |
| `$entry->getTransactionDetail()` | `entry.transaction_detail()` |
| `$money->getAmount()` / `getCurrency()->getCode()` | `money.amount()` / `money.amount_string()` / `money.currency()` |
| `new Iban($raw)` / `$iban->equals($other)` | `Iban::parse(raw)` / `iban.equals(other)` |
| `Date::fromFormat($fmt)->decode($v)` | `DateDecoder::from_format(fmt).decode(v)` |
| `ReaderException`, `InvalidMessageException`, `InvalidArgumentException` | `CamtError` (`#[non_exhaustive]`) |

## Deliberate differences from PHP

Every diverged ability from [`parity.toml`](../parity.toml) and each runtime hardening difference is listed here:

1. **Structural schema validation (`config.xsd_validation` — diverged):** PHP `genkgo/camt` validates against bundled ISO 20022 `.xsd` files using `DOMDocument::schemaValidate()` (libxml2). `laravel-rust-camt` runs pure-Rust structural validation of namespaces, root containers, required elements, cardinalities, and value formats across all 12 supported CAMT versions, without shipping ISO XSD files or linking libxml2. It never refuses a document the XSD accepts, except a `camt.052` or `camt.053` record of the `.001.08` formats without `<CreDtTm>`, which PHP's own decoders cannot read; apart from that case it accepts more than the XSD does: it does not check the order of elements, the number of times an element may repeat, maximum lengths of text, the lexical form of codes and dates beyond what the decoders read, or that an amount is not negative. So a document PHP rejects with an XSD error may parse here. If you need to parse non-conformant bank exports, call `config.disable_xsd_validation()`, just as in PHP.
2. **Exact decimal money (`Money`):** Replaces `moneyphp/money` with `i128` minor units and the same amount syntax. PHP's `MoneyFactory::create()` negates a debit through a float (`(string) ((float) $amount * -1)`), which rounds amounts with more than 14 significant digits and fails for very large ones; the port flips the sign exactly. Two differences stay: an empty `<Amt>` is an error where PHP, with validation off, returns a zero `Money`, and an amount is bounded by `i128` where PHP keeps longer ones as strings.
3. **Built-in IBAN validation (`Iban`):** Replaces `jschaedl/iban-validation` with an ISO 13616 validator over the same 89 registry countries (registry release 202609r103), with the same normalisation (a leading `IBAN` or `IIBAN` and any separator are dropped), BBAN structure check, and mod-97 verification.
4. **Dates are ISO 8601 only:** PHP decodes with `new DateTimeImmutable()`, which accepts many formats and moves an impossible date such as `2026-02-30` to a later valid day. The port accepts `YYYY-MM-DD` and `YYYY-MM-DDTHH:MM:SS` with an optional fraction and offset, in the forms PHP reads too (a space or a lower-case `t` for `T`, `±HHMM` for `±HH:MM`), refuses impossible dates such as `2026-02-30` and month 13 and an offset past ±23:59, and takes a time without an offset as UTC where PHP uses the application's default timezone. `DateDecoder::from_format` fills the fields a format leaves out with 1970-01-01T00:00:00Z; PHP's `createFromFormat()` without `!` fills them from the current time. With validation on, PHP's XSD validation is stricter than the port's: it refuses a lower-case `t` or `z`, a space for `T`, an offset without a colon or past ±14:00, a second 60, the hour 24 with anything after it but zeros, and a date where the element wants a date-time. The port's validation reads every date its decoder reads.
5. **Hardened XML parsing and limits:** `<!DOCTYPE ...>` declarations and references other than XML's five predefined entities and character references are always rejected; characters XML 1.0 keeps out of a document and content outside the root element are refused; and `ParserLimits` caps bytes, depth, element counts, text size, records, balances, entries, transaction details, and charges by default. PHP reads any encoding the XML declaration names (`ISO-8859-1`, for example); the port takes UTF-8 only, so convert such files first.
6. **Errors repeat no statement values:** PHP's exceptions carry the value that failed in their message (`Unknown IBAN ...`, `Cannot parse "..." to Money`). `CamtError` names the rule and the element only; see [Security](security.md).
7. **Typed enums instead of inheritance:** `Account`, `Identification`, `RecordKind`, `RelatedPartyRole`, and `RelatedAgentRole` are Rust enums rather than PHP class hierarchies (`instanceof`).

## Migration traps

- **`Entry::getRecord()` in Rust:** Because Rust avoids reference cycles, `Entry` does not hold a back-pointer to `Record`. Iterate via `message.entries()` to receive `EntryRef` with both `.record()` and `.entry()`, or iterate `message.records()` and `record.entries` directly.
- **Optional `CreDtTm` on notifications:** `Record::created_on` is `Option<CamtDateTime>` for every record kind. A report or a statement needs `<CreDtTm>` in every version, as PHP's decoders do; a notification may leave it out with validation off, as PHP's `camt.054` decoder treats it as optional in each version (the XSD requires it before `.001.08`).
- **Empty `additional_info` on `Entry`:** Matches PHP `genkgo/camt` by storing `""` (empty `String`) when `<AddtlNtryInf>` is absent.
- **`camt.054` v04/v08 `MsgRcpt`:** Matches PHP `genkgo/camt` 2.11.0, where `<MsgRcpt>` in `camt.054` v04/v08 group headers is only populated when `<OrgnlBizQry>` is also present.
- **Laravel concurrency:** Do not share a mutable `Reader` across requests; inject `CamtParser` (registered by `CamtServiceProvider`), which is `Send + Sync` and creates an isolated `Reader` per call.
