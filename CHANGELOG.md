# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.2.0] - 2026-12-27

Requires `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `laravel-rust` 0.7 (was 0.5).

### Migration from 0.1
Update your dependencies in `Cargo.toml`:

```toml
[dependencies]
laravel-rust = "0.7"
laravel-rust-camt = "0.2"
```

If you use only `laravel-rust-camt-core`, update it to `"0.2"`. The core crate remains independent of Laravel.

## [0.1.0] - 2026-12-25

### Added

- `laravel-rust-camt-core`, a framework-free parser for ISO 20022 CAMT bank-to-customer messages:
  `camt.052` account reports, `camt.053` statements and `camt.054` notifications, in the 12 versions
  `genkgo/camt` 2.11.0 reads. `Reader::read_string` and `Reader::read_file` give a `Message` with
  its group header, records, balances, entries and transaction details, as PHP does.
- `Money` in exact `i128` minor units, `Iban` (ISO 13616 registry, BBAN structure and mod-97),
  `CamtDateTime` and `DateDecoder` (ISO 8601, and PHP-style format strings).
- Structural validation in place of the ISO 20022 XSD files: namespaces, root containers, required
  elements and value formats. `Config::disable_xsd_validation()` turns it off, as in PHP.
- `ParserLimits` on XML bytes, nesting depth, element count, text size, records, balances, entries,
  transaction details and charges, for untrusted files.
- `laravel-rust-camt`, the adapter for Laravel for Rust 0.5: `CamtServiceProvider`, `CamtConfig`
  with `CAMT_*` environment variables, and `CamtParser::parse_upload` for uploaded files.
- Errors that name the rule and the element and never repeat a value from the statement.
