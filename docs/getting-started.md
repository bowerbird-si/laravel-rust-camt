# Getting started

Install `laravel-rust-camt`, parse an ISO 20022 CAMT XML statement in a few lines, and wire the service provider into a Laravel for Rust application.

## Prerequisites

- Rust 1.99 or newer (edition 2024)
- Laravel for Rust `0.5` if you use the adapter crate (omit it by depending on `laravel-rust-camt-core` directly)

## Installation

Add `laravel-rust-camt` from Git while the crate is in pre-release:

```shellscript
cargo add --git https://github.com/bowerbird-si/laravel-rust-camt laravel-rust-camt
```

Or add the dependency to `Cargo.toml`:

```toml
[dependencies]
laravel-rust-camt = { git = "https://github.com/bowerbird-si/laravel-rust-camt" }
```

If you only need the framework-free parser without Laravel or Tokio:

```toml
[dependencies]
laravel-rust-camt-core = { git = "https://github.com/bowerbird-si/laravel-rust-camt" }
```

## Parse a CAMT statement

`Reader::new(Config::default())` registers all 12 supported CAMT formats and enables structural schema validation by default. The following program compiles and runs in CI as [`examples/quickstart.rs`](../crates/laravel-rust-camt/examples/quickstart.rs):

```rust
use laravel_rust_camt::{CamtError, Config, Reader};

fn main() -> Result<(), CamtError> {
    let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02">
  <BkToCstmrStmt>
    <GrpHdr>
      <MsgId>MSG-EXAMPLE-001</MsgId>
      <CreDtTm>2026-06-15T18:00:00+00:00</CreDtTm>
    </GrpHdr>
    <Stmt>
      <Id>STMT-EXAMPLE-001</Id>
      <CreDtTm>2026-06-15T18:00:00+00:00</CreDtTm>
      <Acct>
        <Id>
          <Othr><Id>EXAMPLE-ACCT-001</Id></Othr>
        </Id>
      </Acct>
      <Bal>
        <Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp>
        <Amt Ccy="EUR">1000.00</Amt>
        <CdtDbtInd>CRDT</CdtDbtInd>
        <Dt><Dt>2026-06-14</Dt></Dt>
      </Bal>
      <Bal>
        <Tp><CdOrPrtry><Cd>CLBD</Cd></CdOrPrtry></Tp>
        <Amt Ccy="EUR">1125.50</Amt>
        <CdtDbtInd>CRDT</CdtDbtInd>
        <Dt><Dt>2026-06-15</Dt></Dt>
      </Bal>
      <Ntry>
        <Amt Ccy="EUR">125.50</Amt>
        <CdtDbtInd>CRDT</CdtDbtInd>
        <Sts>BOOK</Sts>
        <BookgDt><Dt>2026-06-15</Dt></BookgDt>
        <ValDt><Dt>2026-06-15</Dt></ValDt>
        <BkTxCd><Prtry><Cd>NTRF</Cd><Issr>EXAMPLE</Issr></Prtry></BkTxCd>
        <NtryDtls>
          <TxDtls>
            <Refs><EndToEndId>E2E-EXAMPLE-001</EndToEndId></Refs>
            <RltdPties><Dbtr><Nm>Jane Van Placeholder</Nm></Dbtr></RltdPties>
            <RmtInf><Ustrd>Invoice EX-2026-001</Ustrd></RmtInf>
          </TxDtls>
        </NtryDtls>
      </Ntry>
    </Stmt>
  </BkToCstmrStmt>
</Document>"#;

    let mut reader = Reader::new(Config::default());
    let message = reader.read_string(xml)?;

    for record in message.records() {
        println!(
            "{} ({}): {} balances, {} entries",
            record.id,
            record.account.identification(),
            record.balances.len(),
            record.entries.len()
        );
    }
    for item in message.entries() {
        let entry = item.entry();
        println!("  entry #{}: {}", entry.index, entry.amount);
    }

    Ok(())
}
```

Output:

```text
STMT-EXAMPLE-001 (EXAMPLE-ACCT-001): 2 balances, 1 entries
  entry #0: 125.50 EUR
```

## Register with Laravel for Rust

Add `CamtServiceProvider` during application bootstrap to load `CamtConfig` from the environment and register a shared `CamtParser` in the container:

```rust
use laravel::Application;
use laravel_rust_camt::{CamtConfig, CamtServiceProvider, ParserLimits};

let _app = Application::configure()
    .with_providers(|providers| {
        providers.add(CamtServiceProvider);
    })
    .with_config(|config, _| {
        config.set(
            CamtConfig::default()
                .with_limits(ParserLimits::new().with_max_xml_bytes(5 * 1024 * 1024)),
        );
    });
```

Handlers inject `laravel::container::Inject<CamtParser>` and call `parse_upload(&parser, &file).await` or `parser.parse_string(xml)`.

## Next

- Explore all 12 supported versions and types in [Formats and data model](formats-and-models.md).
- See end-to-end upload and reconciliation patterns in the [Cookbook](cookbook.md).
- Review security boundaries and limits in [Security](security.md).
