# Cookbook

End-to-end recipes for reconciling bank statements, handling Laravel XML uploads, restricting CAMT versions, extracting remittance references, and processing notifications.

## Recipe 1: Reconcile opening and closing balances on a `camt.053` statement

**Goal:** Verify that a statement's opening balance plus the sum of its entry amounts equals the reported closing balance using exact `i128` minor-unit arithmetic.

**Setup:** Uses `laravel-rust-camt` (or `laravel-rust-camt-core`).

**Complete code:**

```rust
use laravel_rust_camt::{BalanceType, CamtError, Config, Reader};

fn reconcile_statement(xml: &str) -> Result<bool, CamtError> {
    let mut reader = Reader::new(Config::default());
    let message = reader.read_string(xml)?;

    for record in message.records() {
        let opening = record
            .balances
            .iter()
            .find(|b| b.balance_type == BalanceType::Opening);
        let closing = record
            .balances
            .iter()
            .find(|b| b.balance_type == BalanceType::Closing);

        if let (Some(open), Some(close)) = (opening, closing) {
            if open.amount.currency() != close.amount.currency() {
                return Ok(false);
            }
            let delta = record
                .entries
                .iter()
                .filter(|e| e.amount.currency() == open.amount.currency())
                .try_fold(0i128, |acc, e| acc.checked_add(e.amount.amount()))
                .ok_or_else(|| CamtError::InvalidMoney("balance overflow".to_owned()))?;
            let expected = open
                .amount
                .amount()
                .checked_add(delta)
                .ok_or_else(|| CamtError::InvalidMoney("balance overflow".to_owned()))?;
            if expected != close.amount.amount() {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
```

**How it works and pitfalls:** `Money::amount()` returns signed minor units (`DBIT` entries are negative, `CRDT` entries are positive), so summing with `checked_add` avoids floating-point rounding drift. Always verify currencies match before adding minor units from different entries.

## Recipe 2: Accept CAMT uploads in a Laravel for Rust route

**Goal:** Parse an uploaded XML bank statement on Tokio's blocking pool with bounded size limits and structured HTTP error status codes.

**Setup:** Register `CamtServiceProvider` on `laravel::Application` and configure `CamtConfig`. This pattern is tested end to end in [`tests/adapter.rs`](../crates/laravel-rust-camt/tests/adapter.rs).

**Complete code:**

```rust
use laravel::{
    Application,
    container::Inject,
    http::{StatusCode, UploadedFile},
    validation::{Valid, Validate},
};
use laravel_rust_camt::{
    CamtConfig, CamtError, CamtParser, CamtServiceProvider, ParserLimits, parse_upload,
};

#[derive(serde::Deserialize, Validate)]
#[validate(anyone)]
struct ImportForm {
    #[validate(required)]
    statement: UploadedFile,
}

async fn import_statement(
    parser: Inject<CamtParser>,
    Valid(form): Valid<ImportForm>,
) -> (StatusCode, String) {
    match parse_upload(&parser, &form.statement).await {
        Ok(message) => (
            StatusCode::OK,
            format!(
                "imported {} ({} entries)",
                message.group_header().message_id,
                message.entries().count()
            ),
        ),
        Err(CamtError::LimitExceeded { .. }) => (
            StatusCode::PAYLOAD_TOO_LARGE,
            "statement exceeds configured limits".to_owned(),
        ),
        Err(CamtError::UnsupportedFormat { .. }) => (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "unsupported CAMT version".to_owned(),
        ),
        Err(_) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid CAMT XML document".to_owned(),
        ),
    }
}

fn configure_app() {
    let _builder = Application::configure()
        .with_providers(|providers| {
            providers.add(CamtServiceProvider);
        })
        .with_config(|config, _| {
            config.set(
                CamtConfig::default()
                    .with_limits(ParserLimits::new().with_max_xml_bytes(5 * 1024 * 1024)),
            );
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.post("/bank-statements/import", import_statement);
            });
        });
}
```

**How it works and pitfalls:** `parse_upload` checks `file.size()` against `max_xml_bytes` before spawning blocking work, clones the `UploadedFile` handle so the temporary file cannot be removed mid-parse if the client disconnects, and re-enforces the byte cap inside `Reader::read_file`. Return generic HTTP messages rather than exposing internal XML details to untrusted callers.

## Recipe 3: Restrict allowed CAMT versions and tune limits

**Goal:** Accept only `camt.053` v02 and v08 statements in an accounting import job and reject all other formats with `CamtError::UnsupportedFormat`.

**Setup:** Uses `Config::empty()` with explicit format registration.

**Complete code:**

```rust
use laravel_rust_camt::{CamtError, Config, Message, MessageFormat, ParserLimits, Reader};

fn parse_only_camt053(xml: &str) -> Result<Message, CamtError> {
    let config = Config::empty()
        .with_message_format(MessageFormat::Camt053V02)
        .with_message_format(MessageFormat::Camt053V08)
        .with_limits(
            ParserLimits::new()
                .with_max_xml_bytes(2 * 1024 * 1024)
                .with_max_records(50)
                .with_max_entries_per_record(10_000),
        );

    let mut reader = Reader::new(config);
    reader.read_string(xml)
}
```

**How it works and pitfalls:** Unlike `Config::default()`, `Config::empty()` registers zero formats until you add them. Any XML whose `xmlns` is not in the list fails before schema validation or decoding runs.

## Recipe 4: Extract structured and unstructured remittance references across multi-statement files

**Goal:** Iterate over every entry across multiple `<Stmt>` blocks in a single file and collect structured creditor references (`SCOR` / `RF...`) or fall back to unstructured payment lines.

**Setup:** Uses `Message::entries()` (`EntryIterator`).

**Complete code:**

```rust
use laravel_rust_camt::{CamtError, Config, Reader};

fn collect_payment_references(xml: &str) -> Result<Vec<(String, String)>, CamtError> {
    let mut reader = Reader::new(Config::default());
    let message = reader.read_string(xml)?;
    let mut refs = Vec::new();

    for item in message.entries() {
        let statement_id = item.record().id.clone();
        for detail in &item.entry().transaction_details {
            let Some(rmt) = &detail.remittance_information else {
                continue;
            };
            if let Some(strd_ref) = rmt
                .structured_blocks
                .iter()
                .filter_map(|b| b.creditor_reference_information.as_ref())
                .filter_map(|c| c.reference.as_deref())
                .next()
            {
                refs.push((statement_id.clone(), strd_ref.to_owned()));
            } else if let Some(first_ustrd) = rmt.unstructured_block() {
                refs.push((statement_id.clone(), first_ustrd.message.clone()));
            }
        }
    }

    Ok(refs)
}
```

**How it works and pitfalls:** Read `structured_blocks` and `unstructured_blocks` directly instead of relying on the legacy `remittance_information.message` field when a bank sends both `<Ustrd>` and `<Strd>` elements in the same transaction.

## Recipe 5: Parse `camt.054` notifications with optional timestamps and `OrgnlBizQry`

**Goal:** Handle `camt.054` v04/v08 real-time debit/credit notifications where `<Ntfctn><CreDtTm>` may be omitted and `<OrgnlBizQry>` links back to a query message.

**Setup:** Uses `Config::default()`.

**Complete code:**

```rust
use laravel_rust_camt::{CamtError, Config, Reader, RecordKind};

fn inspect_notification(xml: &str) -> Result<(), CamtError> {
    let mut reader = Reader::new(Config::default());
    let message = reader.read_string(xml)?;

    if let Some(query) = &message.group_header().original_business_query {
        println!(
            "Response to query {} ({:?})",
            query.message_id, query.message_name_id
        );
    }

    for record in message.records() {
        if record.kind != RecordKind::Notification {
            continue;
        }
        let timestamp = record
            .created_on
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_else(|| message.group_header().created_on.to_rfc3339());
        println!(
            "Notification {} at {} ({} entries)",
            record.id,
            timestamp,
            record.entries.len()
        );
    }

    Ok(())
}
```

**How it works and pitfalls:** In `camt.054.001.08`, banks are allowed to omit `<CreDtTm>` on `<Ntfctn>`. Always handle `record.created_on` as `Option<CamtDateTime>` and fall back to `message.group_header().created_on` when you need a non-null timestamp.
