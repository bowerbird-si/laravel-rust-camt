//! Work grows with the document: each test parses the same shape at n and at 4n and fails when the
//! larger document takes more than ten times the smaller one. A loop that scans a whole list once
//! per item would take about sixteen times longer.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use laravel_rust_camt_core::{Config, Message, ParserLimits, Reader};

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02"><BkToCstmrStmt><GrpHdr><MsgId>M</MsgId><CreDtTm>2026-06-15T10:00:00Z</CreDtTm></GrpHdr>"#;
const TAIL: &str = "</BkToCstmrStmt></Document>";
const ACCOUNT: &str = r#"<Acct><Id><Othr><Id>EXAMPLE-ACCOUNT</Id></Othr></Id></Acct>"#;
const BALANCE: &str = r#"<Bal><Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Dt><Dt>2026-06-15</Dt></Dt></Bal>"#;
const ENTRY: &str = r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd></Ntry>"#;

fn statement(body: &str) -> String {
    format!(
        "<Stmt><Id>EXAMPLE-STATEMENT</Id><CreDtTm>2026-06-15T10:00:00Z</CreDtTm>{ACCOUNT}{BALANCE}{body}</Stmt>"
    )
}

/// A document with one statement of `entries` entries.
fn entries_document(entries: usize) -> String {
    format!("{HEAD}{}{TAIL}", statement(&ENTRY.repeat(entries)))
}

/// A document with `records` statements of two entries each.
fn records_document(records: usize) -> String {
    let body = statement(&ENTRY.repeat(2)).repeat(records);
    format!("{HEAD}{body}{TAIL}")
}

/// A document with one entry that holds `details` transaction details, each under elements the
/// reader does not look for.
fn details_document(details: usize) -> String {
    let detail = r#"<TxDtls><Refs><EndToEndId>E</EndToEndId></Refs><RltdPties><Cdtr><Nm>Jane Van Placeholder</Nm></Cdtr></RltdPties><RmtInf><Ustrd>Invoice 1</Ustrd></RmtInf></TxDtls>"#;
    let entry = ENTRY.replace(
        "</Ntry>",
        &format!("<NtryDtls>{}</NtryDtls></Ntry>", detail.repeat(details)),
    );
    format!("{HEAD}{}{TAIL}", statement(&entry))
}

/// A document with one entry that holds `extras` elements the reader never asks for, so that
/// every lookup inside the entry scans a longer list.
fn extras_document(extras: usize) -> String {
    let entry = ENTRY.replace("<Amt ", &format!("{}<Amt ", "<X><Y>1</Y></X>".repeat(extras)));
    format!("{HEAD}{}{TAIL}", statement(&entry))
}

/// A document whose root carries `attributes` declarations besides its namespace.
fn attributes_document(attributes: usize) -> String {
    let mut declarations = String::new();
    for i in 0..attributes {
        declarations.push_str(&format!(" xmlns:p{i}=\"urn:example:{i}\""));
    }
    let head = HEAD.replacen(" xmlns=", &format!("{declarations} xmlns="), 1);
    format!("{head}{}{TAIL}", statement(&ENTRY.repeat(50)))
}

fn fastest_of_three(document: &str, config: &Config) -> (Duration, Message) {
    let mut best = Duration::MAX;
    let mut message = None;
    for _ in 0..3 {
        let mut reader = Reader::new(config.clone());
        let start = Instant::now();
        let parsed = reader.read_string(document).expect("well-formed document");
        best = best.min(start.elapsed());
        message = Some(parsed);
    }
    (best, message.expect("parsed"))
}

/// Parses both sizes and fails when the larger one costs more than ten times the smaller one.
fn grows_in_proportion(name: &str, config: &Config, small: &str, large: &str, check: impl Fn(&Message)) {
    let (mut small_time, small_message) = fastest_of_three(small, config);
    let (mut large_time, large_message) = fastest_of_three(large, config);
    check(&small_message);
    check(&large_message);

    let ratio = |small: Duration, large: Duration| large.as_secs_f64() / small.as_secs_f64().max(0.001);
    // A busy machine can slow down one round; real growth shows in every round.
    for _ in 0..4 {
        if ratio(small_time, large_time) < 10.0 {
            break;
        }
        small_time = small_time.min(fastest_of_three(small, config).0);
        large_time = large_time.min(fastest_of_three(large, config).0);
    }
    let ratio = ratio(small_time, large_time);
    assert!(
        ratio < 10.0,
        "{name}: 4n took {large_time:?} against {small_time:?} for n, {ratio:.1} times more"
    );
}

#[test]
fn entries_are_read_in_proportion_to_their_number() {
    let config = Config::default();
    grows_in_proportion(
        "entries",
        &config,
        &entries_document(2_000),
        &entries_document(8_000),
        |m| {
            assert_eq!(m.records()[0].entries.len() % 2_000, 0);
        },
    );
}

#[test]
fn records_are_read_in_proportion_to_their_number() {
    let config = Config::default().with_limits(ParserLimits::new().with_max_records(10_000));
    grows_in_proportion(
        "records",
        &config,
        &records_document(500),
        &records_document(2_000),
        |m| {
            assert_eq!(m.records().len() % 500, 0);
        },
    );
}

#[test]
fn transaction_details_are_read_in_proportion_to_their_number() {
    let config = Config::default();
    grows_in_proportion(
        "details",
        &config,
        &details_document(2_000),
        &details_document(8_000),
        |m| {
            let details = m.records()[0].entries[0].transaction_details.len();
            assert_eq!(details % 2_000, 0);
            assert!(
                m.records()[0].entries[0].transaction_details[details - 1]
                    .remittance_information
                    .is_some()
            );
        },
    );
}

#[test]
fn elements_nobody_reads_are_skipped_in_proportion_to_their_number() {
    // Structural validation refuses an element it does not know, so this runs without it.
    let mut config = Config::default();
    config.disable_xsd_validation();
    grows_in_proportion(
        "extras",
        &config,
        &extras_document(2_000),
        &extras_document(8_000),
        |m| {
            assert_eq!(m.records()[0].entries.len(), 1);
            assert_eq!(m.records()[0].entries[0].amount.amount(), 100);
        },
    );
}

#[test]
fn namespace_declarations_are_read_in_proportion_to_their_number() {
    let config = Config::default();
    grows_in_proportion(
        "attributes",
        &config,
        &attributes_document(500),
        &attributes_document(2_000),
        |m| {
            assert_eq!(m.records()[0].entries.len(), 50);
        },
    );
}
