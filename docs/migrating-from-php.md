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

1. **Structural schema validation (`config.xsd_validation` — diverged):** PHP `genkgo/camt` validates against bundled ISO 20022 `.xsd` files using `DOMDocument::schemaValidate()` (libxml2). `laravel-rust-camt` performs pure-Rust structural validation of namespaces, root containers, required elements, cardinalities, and value formats across all 12 supported CAMT versions without shipping ISO XSD files or linking libxml2. Exotic XSD facet constraints outside those core rules may differ. If you need to parse non-conformant bank exports, call `config.disable_xsd_validation()`, just as in PHP.
2. **Exact decimal money (`Money`):** Replaces `moneyphp/money` with `i128` minor units and exact ASCII decimal parsing. Debit negation flips the sign directly instead of converting through a floating-point number, preventing rounding loss on amounts with 16+ digits.
3. **Built-in IBAN validation (`Iban`):** Replaces `jschaedl/iban-validation` with an internal ISO 13616 validator covering all 89 registry countries, BBAN structure patterns, and mod-97 verification.
4. **Hardened XML parsing and limits:** `<!DOCTYPE ...>` declarations and non-predefined XML entities are always rejected, and `ParserLimits` caps bytes, depth, element counts, text size, records, balances, entries, transaction details, and charges by default.
5. **Typed enums instead of inheritance:** `Account`, `Identification`, `RecordKind`, `RelatedPartyRole`, and `RelatedAgentRole` are Rust enums rather than PHP class hierarchies (`instanceof`).

## Migration traps

- **`Entry::getRecord()` in Rust:** Because Rust avoids reference cycles, `Entry` does not hold a back-pointer to `Record`. Iterate via `message.entries()` to receive `EntryRef` with both `.record()` and `.entry()`, or iterate `message.records()` and `record.entries` directly.
- **`camt.054` optional `CreDtTm`:** `Record::created_on` is `Option<CamtDateTime>` across all record kinds because `camt.054.001.08` notifications can omit `<CreDtTm>`.
- **Empty `additional_info` on `Entry`:** Matches PHP `genkgo/camt` by storing `""` (empty `String`) when `<AddtlNtryInf>` is absent.
- **`camt.054` v04/v08 `MsgRcpt`:** Matches PHP `genkgo/camt` 2.11.0, where `<MsgRcpt>` in `camt.054` v04/v08 group headers is only populated when `<OrgnlBizQry>` is also present.
- **Laravel concurrency:** Do not share a mutable `Reader` across requests; inject `CamtParser` (registered by `CamtServiceProvider`), which is `Send + Sync` and creates an isolated `Reader` per call.
