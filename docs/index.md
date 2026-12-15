# laravel-rust-camt

Rust port of `genkgo/camt` 2.11.0 for parsing ISO 20022 CAMT bank-to-customer XML messages (`camt.052`, `camt.053`, and `camt.054`) on Laravel for Rust.

Community package, not affiliated with Laravel.

`laravel-rust-camt` splits its implementation into two crates:

- `laravel-rust-camt-core`: framework-free CAMT XML parser, exact `Money`, ISO 13616 `Iban`, `CamtDateTime`, structural schema validation, and `ParserLimits`.
- `laravel-rust-camt`: Laravel for Rust 0.3 adapter re-exporting all core types and adding `CamtServiceProvider`, `CamtConfig`, `CamtParser`, and async `parse_upload`.

## Reading order

| If you want to... | Read |
| --- | --- |
| Install the crate and parse your first CAMT file | [Getting started](getting-started.md) |
| Learn all 12 supported CAMT versions and DTO types | [Formats and data model](formats-and-models.md) |
| Copy complete reconciliation and upload recipes | [Cookbook](cookbook.md) |
| Look up options, environment variables, limits, and errors | [Reference](reference.md) |
| Port existing PHP `genkgo/camt` code to Rust | [Migrating from PHP](migrating-from-php.md) |
| Diagnose parse failures and common questions | [Troubleshooting](troubleshooting.md) |
| Review XXE protection, limits, and trust boundaries | [Security](security.md) |
