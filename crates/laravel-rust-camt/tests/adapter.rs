//! Integration tests for the `laravel-rust-camt` Laravel adapter.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use laravel::{
    Application,
    config::Env,
    container::Inject,
    http::{StatusCode, UploadedFile, client::Attachment},
    testing::MakesHttpRequests,
    validation::{Valid, Validate},
};
use laravel_rust_camt::{
    CamtConfig, CamtError, CamtParser, CamtServiceProvider, MessageFormat, ParserLimits, parse_upload,
};

const SYNTHETIC_CAMT053: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Document xmlns="urn:iso:std:iso:20022:tech:xsd:camt.053.001.02">
  <BkToCstmrStmt>
    <GrpHdr>
      <MsgId>MSG-ADAPTER-01</MsgId>
      <CreDtTm>2026-06-15T18:00:00+00:00</CreDtTm>
    </GrpHdr>
    <Stmt>
      <Id>STMT-ADAPTER-01</Id>
      <CreDtTm>2026-06-15T18:00:00+00:00</CreDtTm>
      <Acct><Id><Othr><Id>EXAMPLE-ADAPTER</Id></Othr></Id></Acct>
      <Bal>
        <Tp><CdOrPrtry><Cd>OPBD</Cd></CdOrPrtry></Tp>
        <Amt Ccy="EUR">100.00</Amt>
        <CdtDbtInd>CRDT</CdtDbtInd>
        <Dt><Dt>2026-06-15</Dt></Dt>
      </Bal>
      <Ntry>
        <Amt Ccy="EUR">42.50</Amt>
        <CdtDbtInd>CRDT</CdtDbtInd>
        <Sts>BOOK</Sts>
        <BkTxCd><Prtry><Cd>EX</Cd></Prtry></BkTxCd>
      </Ntry>
    </Stmt>
  </BkToCstmrStmt>
</Document>"#;

#[derive(serde::Deserialize, Validate)]
#[validate(anyone)]
struct ImportForm {
    #[validate(required)]
    statement: UploadedFile,
}

async fn import_handler(parser: Inject<CamtParser>, Valid(form): Valid<ImportForm>) -> (StatusCode, String) {
    match parse_upload(&parser, &form.statement).await {
        Ok(msg) => (
            StatusCode::OK,
            format!(
                "{}|{}|{}",
                msg.format().msg_id(),
                msg.group_header().message_id,
                msg.entries().count()
            ),
        ),
        Err(CamtError::LimitExceeded { .. }) => (StatusCode::PAYLOAD_TOO_LARGE, "too_large".to_owned()),
        Err(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid".to_owned()),
    }
}

#[test]
fn types_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<CamtConfig>();
    assert_send_sync::<CamtParser>();
    assert_send_sync::<CamtServiceProvider>();
}

#[test]
fn config_from_env_applies_overrides_and_leaves_the_default_for_an_invalid_value() {
    let env = Env::from_iter([
        ("CAMT_XSD_VALIDATION", "false".to_owned()),
        ("CAMT_MAX_XML_BYTES", "2097152".to_owned()),
        ("CAMT_MAX_DEPTH", "32".to_owned()),
        ("CAMT_MAX_ELEMENTS", "not-a-number".to_owned()),
        ("CAMT_MAX_ENTRIES_PER_RECORD", "1000".to_owned()),
        ("CAMT_MAX_TOTAL_ENTRIES", "5000".to_owned()),
    ]);
    let cfg = CamtConfig::from_env(&env);
    assert!(!cfg.config.xsd_validation());
    assert_eq!(cfg.config.limits().max_xml_bytes, 2_097_152);
    assert_eq!(cfg.config.limits().max_depth, 32);
    assert_eq!(
        cfg.config.limits().max_elements,
        ParserLimits::default().max_elements
    );
    assert_eq!(cfg.config.limits().max_entries_per_record, 1000);
    assert_eq!(cfg.config.limits().max_total_entries, 5000);

    // The framework records the invalid value, and an application that starts with it refuses to.
    let error = env.validate().expect_err("invalid CAMT_MAX_ELEMENTS");
    assert!(
        error
            .to_string()
            .contains("`CAMT_MAX_ELEMENTS` is set to `not-a-number`"),
        "{error}"
    );
}

#[test]
fn an_invalid_limit_stops_the_application_from_starting() {
    let dir = tempfile::tempdir().expect("tempdir");
    let error = Application::configure()
        .replace_env(Env::from_iter([
            ("APP_BASE_PATH", dir.path().to_string_lossy().into_owned()),
            ("APP_ENV", "testing".to_owned()),
            ("CAMT_MAX_TOTAL_ENTRIES", "many".to_owned()),
        ]))
        .with_providers(|providers| {
            providers.add(CamtServiceProvider);
        })
        .try_create()
        .expect_err("an invalid CAMT variable");
    assert!(error.to_string().contains("CAMT_MAX_TOTAL_ENTRIES"), "{error}");
}

#[tokio::test]
async fn multipart_upload_parses_camt_and_enforces_limits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let app = Application::configure()
        .replace_env(Env::from_iter([
            ("APP_BASE_PATH", dir.path().to_string_lossy().into_owned()),
            ("APP_ENV", "testing".to_owned()),
        ]))
        .with_providers(|providers| {
            providers.add(CamtServiceProvider);
        })
        .with_config(|config, _| {
            config.set(
                CamtConfig::default()
                    .with_message_formats([MessageFormat::Camt053V02])
                    .with_limits(ParserLimits::new().with_max_xml_bytes(SYNTHETIC_CAMT053.len() + 64)),
            );
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.post("/import", import_handler);
            });
        })
        .create();

    app.post("/api/import")
        .attach(
            "statement",
            Attachment::from_data(SYNTHETIC_CAMT053.as_bytes().to_vec(), "statement.xml"),
        )
        .await
        .assert_status(StatusCode::OK)
        .assert_see("camt.053.001.02|MSG-ADAPTER-01|1");

    // Oversized upload triggers LimitExceeded -> 413 Payload Too Large.
    let oversized = vec![b' '; SYNTHETIC_CAMT053.len() + 256];
    app.post("/api/import")
        .attach("statement", Attachment::from_data(oversized, "big.xml"))
        .await
        .assert_status(StatusCode::PAYLOAD_TOO_LARGE)
        .assert_see("too_large");

    // XXE upload is rejected -> 422 Unprocessable Entity.
    let xxe = b"<!DOCTYPE x [ <!ENTITY e \"x\"> ]><Document/>";
    app.post("/api/import")
        .attach("statement", Attachment::from_data(xxe.to_vec(), "xxe.xml"))
        .await
        .assert_status(StatusCode::UNPROCESSABLE_ENTITY)
        .assert_see("invalid");
}
