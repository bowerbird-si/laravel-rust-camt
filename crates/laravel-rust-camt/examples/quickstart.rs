//! Quick start example compiled and executed in CI.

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

    assert_eq!(message.group_header().message_id, "MSG-EXAMPLE-001");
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
        assert_eq!(entry.amount.amount(), 12550);
        assert_eq!(entry.amount.currency(), "EUR");
    }

    Ok(())
}
