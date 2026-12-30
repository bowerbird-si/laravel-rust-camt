//! Security and boundary tests for untrusted CAMT XML parsing and exact decimal money.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use laravel_rust_camt_core::{
    CamtDateTime, CamtError, Config, CreditDebitIndicator, DateDecoder, Money, ParserLimits, Reader,
};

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

/// Computes a checksum-valid IBAN in memory, so no valid IBAN is ever written to a file.
fn synthetic_iban(country: &str, bban: &str) -> String {
    let mut remainder: u32 = 0;
    for b in bban.bytes().chain(country.bytes()).chain(b"00".iter().copied()) {
        if b.is_ascii_digit() {
            remainder = (remainder * 10 + u32::from(b - b'0')) % 97;
        } else {
            remainder = (remainder * 100 + u32::from(b - b'A') + 10) % 97;
        }
    }
    format!("{country}{:02}{bban}", 98 - remainder)
}

#[test]
fn multibyte_input_never_panics_in_the_date_decoder() {
    // Each value puts a multibyte character exactly where a fixed-width field ends.
    let values = [
        "2026-01-1é",
        "2026-01-é1",
        "2026-01-01T00:00:é",
        "2026-01-01T00:00:0é",
        "2026-01-01T00:é0:00",
        "2026-01-01Té0:00:00",
        "2026-01-01+0é1",
        "2026-01-01Té",
        "2026-01-01T00:00:00.é",
        "2026-01-01T00:00:00+0é:00",
        "é026-01-01",
        "202é-01-01",
        "2026-é1-01",
        "2026-01-01T00:00:00Zé",
        "\u{1F600}",
        "2026-01-01T00:00:00.\u{1F600}",
    ];
    for value in values {
        let result = std::panic::catch_unwind(|| DateDecoder::new().decode(value));
        assert!(
            result.is_ok_and(|r| r.is_err()),
            "`{value}` must be refused, not panic"
        );
        let with_format = std::panic::catch_unwind(|| DateDecoder::from_format("!Ymd").decode(value));
        assert!(
            with_format.is_ok_and(|r| r.is_err()),
            "`{value}` with a format must be refused, not panic"
        );
    }

    // The same values inside a document, on every path that decodes a date.
    for value in values {
        // The first CreDtTm of the document is the group header's.
        let xml = minimal_camt053("").replacen(
            "2026-06-15T10:00:00+00:00</CreDtTm>",
            &format!("{value}</CreDtTm>"),
            1,
        );
        assert!(
            Reader::default().read_string(&xml).is_err(),
            "`{value}` in GrpHdr"
        );
    }
}

#[test]
fn errors_never_repeat_values_from_the_document() {
    let secret = "PRIVATE-VALUE-9182";

    // A currency code is document text: the error names the rule only.
    let err = Money::from_decimal("1.00", secret, None).expect_err("unknown currency");
    // The code stays available in the variant for a caller that wants it; the text leaves it out.
    assert!(matches!(&err, CamtError::UnknownCurrency(code) if code == secret));
    assert_eq!(err.to_string(), "unknown ISO 4217 currency code");
    assert!(!err.to_string().contains(secret));

    // A long or crafted namespace is cut short and loses its control characters.
    let xmlns = format!("\n{}{}", "A".repeat(500), "B".repeat(500));
    let err = CamtError::UnsupportedFormat { xmlns }.to_string();
    assert!(
        err.starts_with("unsupported CAMT message format namespace: ?"),
        "{err}"
    );
    assert!(err.ends_with("...") && err.len() < "unsupported CAMT message format namespace: ".len() + 124);
    let repeated = err
        .strip_prefix("unsupported CAMT message format namespace: ")
        .expect("prefix");
    assert!(repeated.chars().all(|c| c.is_ascii_graphic()), "{err:?}");

    // Everything else a message repeats of the document is cut short the same way where the
    // message is built: an element name, a namespace, a closing tag, the parser's own error
    // text. The rest of a message is the port's text.
    let long = format!("{}{}", "A".repeat(2_000), "\u{301}");
    let header = r#"<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02"><BkToCstmrStmt>"#;
    for document in [
        format!(r#"<Document xmlns="{long}"/>"#),
        format!(r#"<{long} xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02"/>"#),
        format!("{header}<{long}/></BkToCstmrStmt></Document>"),
        format!("{header}<{long}></B></BkToCstmrStmt></Document>"),
        format!("{header}<{long} ={long}></BkToCstmrStmt></Document>"),
    ] {
        let err = Reader::default()
            .read_string(&document)
            .expect_err("refused")
            .to_string();
        assert!(err.len() < 300, "{err}");
        assert!(err.chars().all(|c| c.is_ascii_graphic() || c == ' '), "{err:?}");
    }

    // The port's own text is written as it is.
    let err = Money::from_decimal("+1.00", "EUR", None).expect_err("plus sign");
    assert_eq!(err.to_string(), "invalid monetary amount: not a decimal number");

    // Dates: an impossible date names the field, not the date.
    for (fields, field) in [
        ((2026, 13, 1, 0, 0, 0, 0, 0), "month out of range"),
        ((2026, 2, 30, 0, 0, 0, 0, 0), "day out of range for the month"),
        ((2026, 2, 28, 24, 0, 0, 0, 0), "time out of range"),
        ((2026, 2, 28, 0, 0, 0, 0, 90_000), "UTC offset out of range"),
    ] {
        let err = CamtDateTime::new(
            fields.0, fields.1, fields.2, fields.3, fields.4, fields.5, fields.6, fields.7,
        )
        .expect_err("impossible date");
        assert_eq!(err.to_string(), format!("invalid date or date-time: {field}"));
    }

    // Through the reader: a rejected indicator and currency leave no trace of their value.
    let ind = minimal_camt053(&format!(
        r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>{secret}</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd></Ntry>"#
    ));
    let err = Reader::default()
        .read_string(&ind)
        .expect_err("bad indicator")
        .to_string();
    assert!(err.contains("CdtDbtInd must be CRDT or DBIT"), "{err}");
    assert!(!err.contains(secret), "{err}");

    let ccy = minimal_camt053(&format!(
        r#"<Ntry><Amt Ccy="{secret}">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd></Ntry>"#
    ));
    let err = Reader::default()
        .read_string(&ccy)
        .expect_err("bad currency")
        .to_string();
    assert!(err.contains("is not an ISO 4217 currency"), "{err}");
    assert!(!err.contains(secret), "{err}");

    let amt = minimal_camt053(&format!(
        r#"<Ntry><Amt Ccy="EUR">{secret}</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd></Ntry>"#
    ));
    let err = Reader::default()
        .read_string(&amt)
        .expect_err("bad amount")
        .to_string();
    assert!(err.contains("is not a valid amount"), "{err}");
    assert!(!err.contains(secret), "{err}");

    let entity = minimal_camt053(&format!(
        r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><AddtlNtryInf>&{secret};</AddtlNtryInf></Ntry>"#
    ));
    let err = Reader::default()
        .read_string(&entity)
        .expect_err("entity")
        .to_string();
    assert_eq!(err, "malformed CAMT XML");
    assert!(!err.contains(secret), "{err}");

    let date = minimal_camt053("").replacen("2026-06-15T10:00:00+00:00</CreDtTm>", "1985-02-30</CreDtTm>", 1);
    let err = Reader::default()
        .read_string(&date)
        .expect_err("impossible date in GrpHdr")
        .to_string();
    assert!(err.contains("day out of range"), "{err}");
    assert!(!err.contains("1985") && !err.contains("02-30"), "{err}");
}

#[test]
fn iban_normalises_like_php() {
    use laravel_rust_camt_core::Iban;

    let electronic = synthetic_iban("BE", "000000000000"); // synthetic: all-zero account
    let forms = [
        electronic.clone(),
        format!("IBAN {electronic}"),
        format!("IIBAN{electronic}"),
        format!("iban{electronic}"),
        electronic.to_lowercase(),
        format!("  {}  ", electronic),
        electronic
            .chars()
            .collect::<Vec<_>>()
            .chunks(4)
            .map(|c| c.iter().collect::<String>())
            .collect::<Vec<_>>()
            .join(" "),
        format!(
            "BE{}-{}-{}",
            &electronic[2..6],
            &electronic[6..10],
            &electronic[10..]
        ),
        format!("{}.{}", &electronic[..4], &electronic[4..]),
        format!("IBAN\t{}", electronic.to_lowercase()),
    ];
    for form in &forms {
        let iban = Iban::parse(form).unwrap_or_else(|e| panic!("{form:?}: {e}"));
        assert_eq!(iban.as_str(), electronic, "{form:?}");
        assert!(iban.equals(&forms[6]), "{form:?}");
    }

    // Normalisation is not validation: the checks still apply to what is left.
    assert!(Iban::parse(&format!("IBAN{}", synthetic_iban("BE", "00000000000"))).is_err()); // too short
    assert!(Iban::parse(&format!("IBAN{}", synthetic_iban("BE", "00000000A000"))).is_err()); // letter where a digit belongs
    let belgian = synthetic_iban("BE", "000000000000");
    assert!(Iban::parse(&format!("XX{}", &belgian[2..])).is_err()); // unknown country
    assert!(Iban::parse(&format!("IBAN BR{}", &belgian[4..])).is_err()); // wrong country
}

#[test]
fn money_follows_the_php_amount_syntax() {
    use laravel_rust_camt_core::CreditDebitIndicator;

    let not_a_number = Err("invalid monetary amount: not a decimal number".to_owned());
    let cents = |raw: &str| {
        Money::from_decimal(raw, "EUR", None)
            .map(|m| m.amount())
            .map_err(|e| e.to_string())
    };

    // No plus sign, and a digit in at least one of the two groups of PHP's pattern.
    assert_eq!(cents("+1.00"), not_a_number);
    assert_eq!(cents("1.2.3"), not_a_number);
    assert_eq!(cents("1,00"), not_a_number);
    assert_eq!(cents("1e3"), not_a_number);
    assert_eq!(cents("-"), not_a_number);
    assert_eq!(cents("."), not_a_number);
    assert_eq!(cents("-."), not_a_number);
    assert_eq!(cents("1 000"), not_a_number);
    assert_eq!(cents("\u{205F}1.00"), not_a_number); // a Unicode space is not one of PHP's trim characters
    assert_eq!(cents("000123"), Ok(12_300));
    assert_eq!(cents("1."), Ok(100));
    assert_eq!(cents("-1."), Ok(-100));
    assert_eq!(cents(".5"), Ok(50));
    assert_eq!(cents("-.5"), Ok(-50));
    assert_eq!(cents(".0"), Ok(0));
    assert_eq!(cents("\u{0B} 1.00\r\n"), Ok(100));

    // The syntax is checked before the currency, as in PHP's parser.
    assert!(matches!(
        Money::from_decimal("abc", "ZZZ", None),
        Err(CamtError::InvalidMoney(_))
    ));
    assert_eq!(cents(""), Err("invalid monetary amount: empty amount".to_owned()));

    // `Money\Currency` uppercases the code.
    let m = Money::from_decimal("1.00", "eur", None).expect("lowercase code");
    assert_eq!(m.currency(), "EUR");
    assert_eq!(Money::new(1, "chf").expect("lowercase code").currency(), "CHF");
    assert!(matches!(
        Money::from_decimal("1.00", "zzz", None),
        Err(CamtError::UnknownCurrency(code)) if code == "ZZZ"
    ));

    // Debit negation is exact and rounding is half away from zero, from the sign up.
    assert_eq!(
        Money::from_decimal("9007199254740993.17", "EUR", Some(CreditDebitIndicator::Debit))
            .expect("exact")
            .amount(),
        -900_719_925_474_099_317
    );
    let dbit = Some(CreditDebitIndicator::Debit);
    assert_eq!(
        Money::from_decimal("0.005", "EUR", dbit)
            .expect("half up")
            .amount(),
        -1
    );
    assert_eq!(
        Money::from_decimal("0.004", "EUR", dbit).expect("down").amount(),
        0
    );
    assert_eq!(
        Money::from_decimal("-0.005", "EUR", dbit)
            .expect("flipped")
            .amount(),
        1
    );
    assert_eq!(
        Money::from_decimal("-0.005", "EUR", None)
            .expect("negative half")
            .amount(),
        -1
    );
    assert_eq!(
        Money::from_decimal("1.005", "JPY", None)
            .expect("no subunits")
            .amount(),
        1
    );
    assert_eq!(
        Money::from_decimal("1.5", "JPY", None)
            .expect("no subunits")
            .amount(),
        2
    );
    assert_eq!(
        Money::from_decimal("1.23456", "KWD", None)
            .expect("three")
            .amount(),
        1235
    );
    assert_eq!(
        Money::from_decimal("0.00005", "CLF", None)
            .expect("four")
            .amount(),
        1
    );
}

#[test]
fn accepts_the_two_timestamps_xml_schema_allows_beyond_the_ranges() {
    let decoder = DateDecoder::new();
    // A leap second is the first second of the next minute, midnight `24:00:00` the next day,
    // as PHP's date parser places them.
    let leap = decoder.decode("2026-06-30T23:59:60Z").expect("leap second");
    assert_eq!(leap.to_rfc3339(), "2026-07-01T00:00:00+00:00");
    // PHP allows the leap second at any minute.
    let noon = decoder
        .decode("2026-06-15T12:34:60+01:00")
        .expect("leap second at noon");
    assert_eq!(noon.to_rfc3339(), "2026-06-15T12:35:00+01:00");
    let midnight = decoder.decode("2026-12-31T24:00:00+01:00").expect("hour 24");
    assert_eq!(midnight.to_rfc3339(), "2027-01-01T00:00:00+01:00");
    assert_eq!(
        decoder
            .decode("2024-02-28T24:00:00")
            .expect("hour 24")
            .to_date_string(),
        "2024-02-29"
    );

    // The hour 24 and the second 60 combine with any other field in range, as in PHP.
    for (value, moment) in [
        ("2026-06-15T24:00:00Z", "2026-06-16T00:00:00+00:00"),
        ("2026-06-15T24:30:00Z", "2026-06-16T00:30:00+00:00"),
        ("2026-06-15T24:00:60Z", "2026-06-16T00:01:00+00:00"),
        ("2026-06-15T24:59:60Z", "2026-06-16T01:00:00+00:00"),
        ("2026-06-15T23:59:60Z", "2026-06-16T00:00:00+00:00"),
    ] {
        let read = decoder.decode(value).unwrap_or_else(|e| panic!("{value}: {e}"));
        assert_eq!(read.to_rfc3339(), moment, "{value}");
    }

    // The ranges themselves still hold, field by field: PHP refuses these too. One of them
    // alone does not make the others carry.
    for (value, field) in [
        ("2026-06-30T23:59:61Z", "time out of range"),
        ("2026-06-30T25:00:00Z", "time out of range"),
        ("2026-06-15T25:00:60Z", "time out of range"),
        ("2026-06-15T47:00:60Z", "time out of range"),
        ("2026-06-15T12:75:60Z", "time out of range"),
        ("2026-06-15T24:99:99Z", "time out of range"),
        ("2026-06-15T12:60:00Z", "time out of range"),
        ("2026-02-30T24:00:00Z", "day out of range for the month"),
    ] {
        let err = decoder.decode(value).expect_err(value);
        assert_eq!(
            err.to_string(),
            format!("invalid date or date-time: {field}"),
            "{value}"
        );
    }
}

#[test]
fn refuses_what_is_not_well_formed_xml() {
    let reader = Reader::default;
    let doc = minimal_camt053("");

    // Content after the root element is an error in libxml2, as it is here.
    assert!(reader().read_string(&format!("{doc}\n  ")).is_ok());
    assert!(reader().read_string(&format!("{doc}trailing")).is_err());
    assert!(reader().read_string(&format!("leading{doc}")).is_err());
    assert!(reader().read_string(&format!("{doc}<![CDATA[x]]>")).is_err());
    assert!(reader().read_string(&format!("{doc}&amp;")).is_err());
    assert!(reader().read_string(&format!("{doc}<!-- c -->")).is_ok());
    assert!(reader().read_string(&format!("{doc}<?pi x?>")).is_ok());

    // The XML declaration comes first and once; xml is no target in another spelling; a target
    // is a name followed by whitespace.
    for refused in [
        format!(" {doc}"),
        format!("\t{doc}"),
        format!("<!-- c -->{doc}"),
        format!("{doc}<?xml version=\"1.0\"?>"),
        format!("\u{FEFF}\u{FEFF}{doc}"),
        doc.replacen("<?xml version", "<?XML version", 1),
        doc.replacen("<?xml ", "<?xmlversion=\"1.0\" ", 1),
    ] {
        assert!(
            reader().read_string(&refused).is_err(),
            "read: {}",
            refused.chars().take(44).collect::<String>()
        );
    }
    // A document that declares XML 1.1 is read, as libxml2 reads it for PHP.
    assert!(
        reader()
            .read_string(&doc.replacen(r#"version="1.0""#, r#"version="1.1""#, 1))
            .is_ok()
    );

    // Other markup libxml2 refuses too.
    for malformed in [
        doc.replace("</BkToCstmrStmt>", "<!-- a -- b --></BkToCstmrStmt>"),
        doc.replace("<BkToCstmrStmt>", "<BkToCstmrStmt x=\"a<b\">"),
        doc.replacen("<GrpHdr>", "<Zzz//><GrpHdr>", 1),
    ] {
        assert!(
            reader().read_string(&malformed).is_err(),
            "read: {}",
            malformed.chars().skip(38).take(44).collect::<String>()
        );
    }

    // A repeated attribute name is not well-formed.
    let dup = doc.replacen(
        "xmlns=\"urn:iso",
        "xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.02\" xmlns=\"urn:iso",
        1,
    );
    assert!(reader().read_string(&dup).is_err());

    // XML 1.0 keeps control characters out of a document, given raw or as a reference.
    for raw in ["\u{1}", "\u{B}", "\u{C}", "\u{0}"] {
        let xml = minimal_camt053(&format!(
            r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><AddtlNtryInf>a{raw}b</AddtlNtryInf></Ntry>"#
        ));
        assert!(reader().read_string(&xml).is_err(), "raw {raw:?}");
    }
    for reference in [
        "&#1;",
        "&#x0B;",
        "&#0;",
        "&#xD800;",
        "&#xFFFE;",
        "&#xFFFF;",
        "&#x110000;",
    ] {
        let xml = minimal_camt053(&format!(
            r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><AddtlNtryInf>a{reference}b</AddtlNtryInf></Ntry>"#
        ));
        assert!(reader().read_string(&xml).is_err(), "reference {reference}");
    }
    let cdata = minimal_camt053(&format!(
        r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><AddtlNtryInf><![CDATA[a{control}b]]></AddtlNtryInf></Ntry>"#,
        control = "\u{1}"
    ));
    assert!(reader().read_string(&cdata).is_err());
    let in_attribute = doc.replacen("<BkToCstmrStmt>", "<BkToCstmrStmt x=\"&#1;\">", 1);
    assert!(reader().read_string(&in_attribute).is_err());

    // The allowed ones stay: tab, line feed, carriage return and a character reference to them.
    for allowed in ["\t", "\n", "\r", "&#9;", "&#10;", "&#13;", "&#x20AC;"] {
        let xml = minimal_camt053(&format!(
            r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><AddtlNtryInf>a{allowed}b</AddtlNtryInf></Ntry>"#
        ));
        assert!(reader().read_string(&xml).is_ok(), "{allowed}");
    }

    // Line ends are normalised as XML 1.0 requires: CRLF and CR become LF.
    let text = |info: &str| {
        let xml = minimal_camt053(&format!(
            r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><AddtlNtryInf>{info}</AddtlNtryInf></Ntry>"#
        ));
        reader().read_string(&xml).expect("well-formed").records()[0].entries[0]
            .additional_info
            .clone()
    };
    assert_eq!(text("a\r\nb\rc\nd"), "a\nb\nc\nd");
    assert_eq!(text("a&#13;\nb"), "a\r\nb"); // a reference to CR keeps it

    // Only XML's five entities: an HTML entity is refused whatever the build enables.
    let nbsp = minimal_camt053(
        r#"<Ntry><Amt Ccy="EUR">1.00</Amt><CdtDbtInd>CRDT</CdtDbtInd><Sts>BOOK</Sts><BkTxCd><Prtry><Cd>T</Cd></Prtry></BkTxCd><AddtlNtryInf>&nbsp;&copy;&eacute;</AddtlNtryInf></Ntry>"#,
    );
    assert!(reader().read_string(&nbsp).is_err());

    // The same characters in a comment or a processing instruction, a comment that ends with
    // three hyphens, a target without whitespace after it, `]]>` in character data, and a
    // control character in a name: libxml2 refuses each, wherever it stands.
    let inside = |markup: &str| doc.replacen("<BkToCstmrStmt>", &format!("<BkToCstmrStmt>{markup}"), 1);
    for (name, malformed) in [
        ("comment before the root", format!("<!-- a\u{1}b -->{doc}")),
        ("comment in the root", inside("<!-- a\u{1}b -->")),
        ("comment after the root", format!("{doc}<!-- a\u{1}b -->")),
        ("comment with a unit separator", inside("<!-- a\u{1F}b -->")),
        ("processing instruction in the root", inside("<?pi a\u{1}b?>")),
        (
            "processing instruction after the root",
            format!("{doc}<?pi a\u{1}b?>"),
        ),
        (
            "processing instruction without whitespace after its target",
            inside("<?pi=1?>"),
        ),
        ("comment ending with three hyphens", inside("<!-- a --->")),
        ("]]> in character data", doc.replacen("<MsgId>", "<MsgId>]]>", 1)),
        (
            "]]> at the end of character data",
            doc.replacen("<MsgId>MSG-SEC-01", "<MsgId>MSG-SEC-01]]>", 1),
        ),
        (
            "control character in an element name",
            doc.replacen("<GrpHdr>", "<Gr\u{1}Hdr>", 1),
        ),
        (
            "control character in an attribute name",
            doc.replacen("<Amt Ccy=", "<Amt C\u{1}cy=", 1),
        ),
    ] {
        assert!(reader().read_string(&malformed).is_err(), "read: {name}");
    }
    // What libxml2 reads: DEL in a comment, a comment that starts with a hyphen or holds `]]>`,
    // a processing instruction without an instruction or with markup in it, `]]` in character
    // data, `]]>` in an attribute value, and a CDATA section.
    for read in [
        inside("<!-- a\u{7F}b -->"),
        inside("<!--- a -->"),
        inside("<!-- a]]>b -->"),
        inside("<?pi?>"),
        inside("<?pi a<b&amp;c?>"),
        doc.replacen("<MsgId>", "<MsgId>]]", 1),
        doc.replacen("<BkToCstmrStmt>", "<BkToCstmrStmt x=\"a]]>b\">", 1),
        doc.replacen("<MsgId>", "<MsgId><![CDATA[MSG-SEC-01]]>", 1),
    ] {
        let read = reader().read_string(&read);
        assert!(read.is_ok(), "read: {:?}", read.err().map(|e| e.to_string()));
    }
}

#[test]
fn declared_encoding_and_limits() {
    let doc = minimal_camt053("");
    let latin = doc
        .replace("encoding=\"UTF-8\"", "encoding = 'iso-8859-1'")
        .replace("MSG-SEC-01", "caf@")
        .bytes()
        .map(|b| if b == b'@' { 0xe9 } else { b })
        .collect::<Vec<_>>();
    for max_xml_bytes in [latin.len() - 1, latin.len(), latin.len() + 1] {
        let limits = ParserLimits::default().with_max_xml_bytes(max_xml_bytes);
        let result = Reader::new(Config::default().with_limits(limits)).read_bytes(&latin);
        if max_xml_bytes <= latin.len() {
            assert!(matches!(result, Err(CamtError::LimitExceeded { .. })));
        } else {
            assert_eq!(result.unwrap().group_header.message_id, "café");
        }
    }
    let text = "A\u{85}B\u{2028}C";
    let v11 = doc
        .replace("version=\"1.0\"", "version = '1.1'")
        .replace("MSG-SEC-01", text);
    assert_eq!(
        Reader::default()
            .read_string(&v11)
            .unwrap()
            .group_header
            .message_id,
        text
    );
    for bad in [
        doc.replace("UTF-8", "unknown"),
        format!("<!DOCTYPE x>{doc}"),
        format!("{doc}<"),
    ] {
        assert_eq!(
            Reader::default().read_string(&bad).unwrap_err().to_string(),
            "malformed CAMT XML"
        );
    }
}

#[test]
fn local_registrations_and_debug() {
    let mut config = Config::default();
    config.add_currency("zzz", 3).unwrap();
    config.add_iban_country("zz", "aaaannnnnnnn").unwrap();
    assert!(config.add_currency("EUR", 3).is_err());
    assert!(config.add_iban_country("ZZ", "aaaannnnnnnx").is_err());
    assert!(config.parse_iban(&synthetic_iban("ZZ", "000000000000")).is_err());
    let raw = synthetic_iban("ZZ", "TEST00000000");
    let doc = minimal_camt053("").replace("EUR", "ZZZ").replace(
        "<Othr><Id>EXAMPLE-SEC</Id></Othr>",
        &format!("<IBAN>{raw}</IBAN>"),
    );
    let msg = Reader::new(config).read_string(&doc).unwrap();
    let rec = &msg.records[0];
    let money = &rec.balances[0].amount;
    assert_eq!(money.amount(), 100_000);
    assert!(Config::default().parse_iban(&raw).is_err());
    assert!(Money::from_decimal("1", "ZZZ", None).is_err());
    assert_eq!(format!("{msg:#?}"), "Message { … }");
    assert_eq!(format!("{rec:?}"), "Record { … }");
    assert_eq!(format!("{:?}", rec.account), "Account { … }");
    assert_eq!(format!("{money:?}"), "Money { … }");
}

#[test]
fn header_schema() {
    let doc = minimal_camt053("");
    let original = "2026-06-15T10:00:00+00:00";
    let mut strict = Reader::default();
    let mut relaxed = Reader::new(Config::default().with_xsd_validation(false));
    for bad in [
        doc.replace("MSG-SEC-01", &"é".repeat(36)),
        doc.replace("</GrpHdr>", "<MsgId>extra</MsgId></GrpHdr>"),
        doc.replace("<MsgId>", "<MsgRcpt/><MsgId>"),
        doc.replace("<Bal>", "<CpyDplctInd>OTHER</CpyDplctInd><Bal>"),
    ] {
        assert!(strict.read_string(&bad).is_err());
        relaxed.read_string(&bad).unwrap();
    }
    strict
        .read_string(&doc.replace("MSG-SEC-01", &"é".repeat(35)))
        .unwrap();
    for date in [
        "2026-06-15",
        "2026-06-15t10:00:00Z",
        "2026-06-15T10:00:00z",
        "2026-06-15T10:00:00+1400",
        "2026-06-15T10:00:00+14:01",
        "2026-06-15T23:59:60Z",
        "2026-06-15T24:00:00.01Z",
    ] {
        let bad = doc.replacen(original, date, 1);
        assert!(strict.read_string(&bad).is_err());
        relaxed.read_string(&bad).unwrap();
    }
    strict
        .read_string(&doc.replacen(original, " 2026-06-15T24:00:00.000-14:00 ", 1))
        .unwrap();
}

#[test]
fn xml_decimal_sign_and_optional_record_time() {
    let doc = minimal_camt053("")
        .replace("camt.053.001.02", "camt.053.001.08")
        .replace(
            "      <CreDtTm>2026-06-15T10:00:00+00:00</CreDtTm>\n      <Acct>",
            "      <Acct>",
        );
    let msg = Reader::default()
        .read_string(&doc.replace(">100.00<", ">+100.00<"))
        .unwrap();
    assert_eq!(msg.records[0].balances[0].amount.amount(), 10_000);
    assert!(msg.records[0].created_on.is_none());
    assert!(
        Reader::default()
            .read_string(&doc.replace(">100.00<", ">+-100.00<"))
            .is_err()
    );
}
