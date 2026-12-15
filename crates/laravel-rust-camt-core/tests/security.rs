//! Security and boundary tests for untrusted CAMT XML parsing and exact decimal money.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use laravel_rust_camt_core::{CamtError, Config, CreditDebitIndicator, Money, ParserLimits, Reader};

fn minimal_camt053(body_entries: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02">
  <BkToCstmrStmt>
    <GrpHdr>
      <MsgId>MSG-SEC-01</MsgId>
      <CreDtTm>2026-06-15T10:00:00+00:00</CreDtTm>
    </GrpHdr>
    <Stmt>
      <Id>STMT-SEC-01</Id>
      <CreDtTm>2026-06-15T10:00:00+00:00</CreDtTm>
      <Acct><Id><Othr><Id>EXAMPLE-SEC</Id></Othr></Id></Acct>
      <Bal>
        <Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp>
        <Amt Ccy="EUR">100.00</Amt>
        <CdtDbtInd>CRDT</CdtDbtInd>
        <Dt><Dt>2026-06-15</Dt></Dt>
      </Bal>
      {body_entries}
    </Stmt>
  </BkToCstmrStmt>
</Document>"#
    )
}

#[test]
fn rejects_xxe_external_entity_doctype() {
    let xxe = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE foo [ <!ENTITY xxe SYSTEM "file:///etc/passwd"> ]>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02">
  <BkToCstmrStmt>
    <GrpHdr><MsgId>&xxe;</MsgId><CreDtTm>2026-06-15T10:00:00+00:00</CreDtTm></GrpHdr>
  </BkToCstmrStmt>
</Document>"#;

    let mut reader = Reader::default();
    let err = reader.read_string(xxe).expect_err("XXE must be rejected");
    assert!(matches!(err, CamtError::Xml(_)), "unexpected error: {err}");
}

#[test]
fn rejects_billion_laughs_entity_expansion() {
    let bomb = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE lolz [
  <!ENTITY lol "lol">
  <!ENTITY lol2 "&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;">
]>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02">
  <BkToCstmrStmt><GrpHdr><MsgId>&lol2;</MsgId><CreDtTm>2026-06-15T10:00:00+00:00</CreDtTm></GrpHdr></BkToCstmrStmt>
</Document>"#;

    let mut reader = Reader::default();
    let err = reader
        .read_string(bomb)
        .expect_err("entity bomb must be rejected");
    assert!(matches!(err, CamtError::Xml(_)), "unexpected error: {err}");
}

#[test]
fn rejects_unknown_entity_without_doctype() {
    let xml = minimal_camt053(
        r#"<Ntry>
            <Amt Ccy="EUR">10.00</Amt>
            <CdtDbtInd>CRDT</CdtDbtInd>
            <Sts>BOOK</Sts>
            <BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd>
            <AddtlNtryInf>&customEntity;</AddtlNtryInf>
          </Ntry>"#,
    );

    let mut reader = Reader::default();
    let err = reader
        .read_string(&xml)
        .expect_err("unknown entity must be rejected");
    assert!(matches!(err, CamtError::Xml(_)), "unexpected error: {err}");
}

#[test]
fn allows_predefined_xml_entities_and_numeric_char_refs() {
    let xml = minimal_camt053(
        r#"<Ntry>
            <Amt Ccy="EUR">10.00</Amt>
            <CdtDbtInd>CRDT</CdtDbtInd>
            <Sts>BOOK</Sts>
            <BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd>
            <AddtlNtryInf>A &amp; B &lt;C&gt; &#x20AC;</AddtlNtryInf>
          </Ntry>"#,
    );

    let mut reader = Reader::default();
    let msg = reader.read_string(&xml).expect("predefined entities ok");
    assert_eq!(msg.records()[0].entries[0].additional_info, "A & B <C> \u{20AC}");
}

#[test]
fn enforces_max_xml_bytes_limit_on_string_and_file() {
    let xml = minimal_camt053("");
    let limits = ParserLimits::new().with_max_xml_bytes(64);
    let mut reader = Reader::new(Config::default().with_limits(limits));

    let err = reader.read_string(&xml).expect_err("oversized string");
    assert!(
        matches!(
            err,
            CamtError::LimitExceeded {
                limit: "max_xml_bytes",
                max: 64
            }
        ),
        "unexpected error: {err}"
    );

    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("big.xml");
    std::fs::write(&path, &xml).expect("write");
    let err_file = reader.read_file(&path).expect_err("oversized file");
    assert!(
        matches!(
            err_file,
            CamtError::LimitExceeded {
                limit: "max_xml_bytes",
                max: 64
            }
        ),
        "unexpected error: {err_file}"
    );
}

#[test]
fn enforces_max_depth_limit() {
    let mut nested = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02">"#,
    );
    for _ in 0..20 {
        nested.push_str("<A>");
    }
    for _ in 0..20 {
        nested.push_str("</A>");
    }
    nested.push_str("</Document>");

    let limits = ParserLimits::new().with_max_depth(8);
    let mut reader = Reader::new(Config::default().with_limits(limits));
    let err = reader.read_string(&nested).expect_err("deep XML rejected");
    assert!(
        matches!(
            err,
            CamtError::LimitExceeded {
                limit: "max_depth",
                max: 8
            }
        ),
        "unexpected error: {err}"
    );
}

#[test]
fn enforces_max_elements_and_max_entries_limits() {
    let entry_xml = r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd></Ntry>"#;
    let xml = minimal_camt053(&entry_xml.repeat(5));

    let limits_entries = ParserLimits::new().with_max_entries_per_record(3);
    let mut reader = Reader::new(Config::default().with_limits(limits_entries));
    let err = reader.read_string(&xml).expect_err("too many entries");
    assert!(
        matches!(
            err,
            CamtError::LimitExceeded {
                limit: "max_entries_per_record",
                max: 3
            }
        ),
        "unexpected error: {err}"
    );

    let limits_elems = ParserLimits::new().with_max_elements(10);
    let mut reader_elems = Reader::new(Config::default().with_limits(limits_elems));
    let err_elems = reader_elems.read_string(&xml).expect_err("too many elements");
    assert!(
        matches!(
            err_elems,
            CamtError::LimitExceeded {
                limit: "max_elements",
                max: 10
            }
        ),
        "unexpected error: {err_elems}"
    );
}

#[test]
fn exact_decimal_money_preserves_precision_beyond_f64() {
    // 18 significant digits — would lose precision if negated via IEEE 754 f64.
    let huge = Money::from_decimal("9007199254740993.17", "EUR", Some(CreditDebitIndicator::Debit))
        .expect("exact i128 parse");
    assert_eq!(huge.amount(), -900_719_925_474_099_317i128);
    assert_eq!(huge.format_decimal(), "-9007199254740993.17");
    assert_eq!(huge.to_string(), "-9007199254740993.17 EUR");
}

#[test]
fn rejects_non_utf8_and_multiple_roots() {
    let mut reader = Reader::default();
    let err_utf8 = reader
        .read_bytes(&[0xFF, 0xFE, 0x00])
        .expect_err("non-utf8 must fail");
    assert!(matches!(err_utf8, CamtError::Xml(_)));

    let multi = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02"/><Document/>"#;
    let err_multi = reader.read_string(multi).expect_err("multiple roots must fail");
    assert!(matches!(err_multi, CamtError::Xml(_)));
}

#[test]
fn enforces_max_records_text_bytes_and_tx_details_limits() {
    let stmt = r#"<Stmt><Id>S</Id><CreDtTm>2026-06-15T10:00:00+00:00</CreDtTm><Acct><Id><Othr><Id>EX</Id></Othr></Id></Acct><Bal><Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Dt><Dt>2026-06-15</Dt></Dt></Bal></Stmt>"#;
    let two_stmts = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02"><BkToCstmrStmt><GrpHdr><MsgId>M</MsgId><CreDtTm>2026-06-15T10:00:00+00:00</CreDtTm></GrpHdr>{stmt}{stmt}</BkToCstmrStmt></Document>"#
    );
    let mut reader_rec = Reader::new(Config::default().with_limits(ParserLimits::new().with_max_records(1)));
    assert!(matches!(
        reader_rec.read_string(&two_stmts),
        Err(CamtError::LimitExceeded {
            limit: "max_records",
            max: 1
        })
    ));

    let long_info = "X".repeat(200);
    let long_xml = minimal_camt053(&format!(
        r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><AddtlNtryInf>{long_info}</AddtlNtryInf></Ntry>"#
    ));
    let mut reader_txt =
        Reader::new(Config::default().with_limits(ParserLimits::new().with_max_text_bytes(64)));
    assert!(matches!(
        reader_txt.read_string(&long_xml),
        Err(CamtError::LimitExceeded {
            limit: "max_text_bytes",
            max: 64
        })
    ));

    let tx_xml = minimal_camt053(
        r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><NtryDtls><TxDtls><Refs><EndToEndId>E1</EndToEndId></Refs></TxDtls><TxDtls><Refs><EndToEndId>E2</EndToEndId></Refs></TxDtls></NtryDtls></Ntry>"#,
    );
    let mut reader_tx = Reader::new(
        Config::default().with_limits(ParserLimits::new().with_max_transaction_details_per_entry(1)),
    );
    assert!(matches!(
        reader_tx.read_string(&tx_xml),
        Err(CamtError::LimitExceeded {
            limit: "max_transaction_details_per_entry",
            max: 1
        })
    ));
}

#[test]
fn errors_do_not_echo_sensitive_iban_or_amount_values() {
    let bad_iban = "BE00000000000000";
    let err_iban = laravel_rust_camt_core::Iban::parse(bad_iban).expect_err("invalid iban");
    assert!(!err_iban.to_string().contains(bad_iban));

    let bad_amt = "9999999999999999999999999999999999999999.99";
    let err_amt = Money::from_decimal(bad_amt, "EUR", None).expect_err("overflow");
    assert!(!err_amt.to_string().contains("999999"));
}

#[test]
fn handles_utf8_bom_cdata_and_rejects_impossible_dates() {
    let xml = format!(
        "\u{FEFF}{}",
        minimal_camt053(
            r#"<!-- synthetic comment --><Ntry><Amt Ccy="EUR">5.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><AddtlNtryInf><![CDATA[Ref <EX-1> & Co]]></AddtlNtryInf></Ntry>"#
        )
    );
    let mut reader = Reader::default();
    let msg = reader.read_string(&xml).expect("BOM + CDATA valid");
    assert_eq!(msg.records()[0].entries[0].additional_info, "Ref <EX-1> & Co");

    let decoder = laravel_rust_camt_core::DateDecoder::new();
    assert!(decoder.decode("2026-02-29").is_err());
    assert!(decoder.decode("2024-02-29").is_ok());
}
