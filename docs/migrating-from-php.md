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

1. Strict mode checks required fields, group header order and counts, header text lengths, copy codes and the date syntax of creation times, periods, balances and entry dates. It does not validate every nested sequence, length or code list. PHP uses the full ISO 20022 schemas. The .001.08 schemas allow a missing record CreDtTm even for reports and statements, where PHP requires it. The reader follows the schemas. To read a nonstandard feed, use `Config::disable_xsd_validation()`.
2. **Exact decimal money (`Money`):** Replaces `moneyphp/money` with `i128` minor units and the same amount syntax. PHP's `MoneyFactory::create()` negates a debit through a float (`(string) ((float) $amount * -1)`), which rounds amounts with more than 14 significant digits and fails for very large ones; the port flips the sign exactly. Two differences stay: an empty `<Amt>` is an error where PHP, with validation off, returns a zero `Money`, and an amount is bounded by `i128` where PHP keeps longer ones as strings.
3. **Built-in IBAN validation (`Iban`):** Replaces `jschaedl/iban-validation` with an ISO 13616 validator over the same 89 registry countries (registry release 202609r103), with the same normalisation (a leading `IBAN` or `IIBAN` and any separator are dropped), BBAN structure check, and mod-97 verification.
4. **Dates are ISO 8601 only:** PHP decodes with `new DateTimeImmutable()`, which accepts many formats and moves an impossible date such as `2026-02-30` to a later valid day. The standalone decoder accepts `YYYY-MM-DD` and `YYYY-MM-DDTHH:MM:SS` with an optional fraction and offset, in the forms PHP reads too (a space or a lower-case `t` for `T`, `±HHMM` for `±HH:MM`), refuses impossible dates such as `2026-02-30` and month 13 and an offset past ±23:59, and takes a time without an offset as UTC where PHP uses the application's default timezone. `DateDecoder::from_format` fills the fields a format leaves out with 1970-01-01T00:00:00Z; PHP's `createFromFormat()` without `!` fills them from the current time. Strict mode adds the checks described below.
5. **Hardened XML parsing and limits:** `<!DOCTYPE ...>` declarations and references other than XML's five predefined entities and character references are always rejected; characters XML 1.0 keeps out of a document and content outside the root element are refused; and `ParserLimits` caps bytes, depth, element counts, text size, records, balances, entries, transaction details, and charges by default. The reader accepts UTF-8 by default and declared US-ASCII or ISO-8859-1. The input and the converted UTF-8 document must each fit the byte limit.
6. **Errors repeat no statement values:** PHP's exceptions carry the value that failed in their message (`Unknown IBAN ...`, `Cannot parse "..." to Money`). `CamtError` names the rule and the element only; see [Security](security.md).
7. **Typed enums instead of inheritance:** `Account`, `Identification`, `RecordKind`, `RelatedPartyRole`, and `RelatedAgentRole` are Rust enums rather than PHP class hierarchies (`instanceof`).

## Migration traps

- **`Entry::getRecord()` in Rust:** Because Rust avoids reference cycles, `Entry` does not hold a back-pointer to `Record`. Iterate via `message.entries()` to receive `EntryRef` with both `.record()` and `.entry()`, or iterate `message.records()` and `record.entries` directly.
- In .001.08, a missing record creation time gives `None`. Earlier notifications can omit it with validation off. A group header always needs it.
- **Empty `additional_info` on `Entry`:** Matches PHP `genkgo/camt` by storing `""` (empty `String`) when `<AddtlNtryInf>` is absent.
- **`camt.054` v04/v08 `MsgRcpt`:** Matches PHP `genkgo/camt` 2.11.0, where `<MsgRcpt>` in `camt.054` v04/v08 group headers is only populated when `<OrgnlBizQry>` is also present.
- **Laravel concurrency:** Do not share a mutable `Reader` across requests; inject `CamtParser` (registered by `CamtServiceProvider`), which is `Send + Sync` and creates an isolated `Reader` per call.

## Dates in strict mode

Creation and period timestamps need an uppercase `T`. Use uppercase `Z` or an offset with a colon, up to ±14:00, when you include a zone.
Balance and entry date choices distinguish `Dt` from `DtTm`. Second 60 is invalid and hour 24 must be midnight.
The standalone ISO decoder and readers with validation disabled still accept the wider syntax.
