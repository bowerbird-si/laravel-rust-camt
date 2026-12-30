//! Pure-Rust structural ISO 20022 CAMT schema validation.
//!
//! Replaces libxml2 XSD validation in `Genkgo\Camt\Decoder::validate()` without bundling
//! third-party ISO XSD files or linking C libraries.
//!
//! A validation error names the element and the rule. It never repeats a value from the
//! document: not the currency code, the indicator or the date that failed.

use crate::config::Config;
use crate::datetime::DateDecoder;
use crate::error::CamtError;
use crate::format::{MessageFormat, MessageKind};
use crate::money::CreditDebitIndicator;
use crate::xml_tree::XmlElement;

/// Validates the parsed XML tree against structural ISO 20022 rules for `format`.
pub(crate) fn validate_document(
    config: &Config,
    doc: &XmlElement,
    format: MessageFormat,
) -> Result<(), CamtError> {
    if doc.name != "Document" {
        return Err(CamtError::SchemaValidation(format!(
            "expected root element <Document>, found <{}>",
            crate::error::echo(&doc.name)
        )));
    }

    let expected_root = format.root_element_name();
    if doc.children.len() != 1 || doc.children[0].name != expected_root {
        return Err(CamtError::SchemaValidation(format!(
            "expected single <{expected_root}> child under <Document> for {}",
            format.msg_id()
        )));
    }

    let root = &doc.children[0];
    validate_root(config, root, format)
}

fn validate_root(config: &Config, root: &XmlElement, format: MessageFormat) -> Result<(), CamtError> {
    let record_tag = match format.kind() {
        MessageKind::Camt052 => "Rpt",
        MessageKind::Camt053 => "Stmt",
        MessageKind::Camt054 => "Ntfctn",
    };

    let allowed_root_children: &[&str] = &["GrpHdr", record_tag, "SplmtryData"];
    check_allowed_children(root, allowed_root_children, root.name.as_str())?;

    let grp_hdr = root.child("GrpHdr").ok_or_else(|| {
        CamtError::SchemaValidation(format!(
            "missing required <GrpHdr> in <{}>",
            crate::error::echo(&root.name)
        ))
    })?;
    if root.children_named("GrpHdr").count() > 1 {
        return Err(CamtError::SchemaValidation(
            "multiple <GrpHdr> elements are not allowed".to_owned(),
        ));
    }
    validate_group_header(grp_hdr, format)?;

    let mut record_count = 0usize;
    for rec in root.children_named(record_tag) {
        record_count += 1;
        validate_record(config, rec, format)?;
    }
    if record_count == 0 {
        return Err(CamtError::SchemaValidation(format!(
            "missing required <{record_tag}> element in <{}>",
            root.name
        )));
    }

    Ok(())
}

fn validate_group_header(grp_hdr: &XmlElement, format: MessageFormat) -> Result<(), CamtError> {
    let allowed: &[&str] = match format {
        MessageFormat::Camt054V04
        | MessageFormat::Camt054V08
        | MessageFormat::Camt052V04
        | MessageFormat::Camt052V06
        | MessageFormat::Camt052V08
        | MessageFormat::Camt053V03
        | MessageFormat::Camt053V04
        | MessageFormat::Camt053V08 => &[
            "MsgId",
            "CreDtTm",
            "MsgRcpt",
            "MsgPgntn",
            "OrgnlBizQry",
            "AddtlInf",
        ],
        _ => &["MsgId", "CreDtTm", "MsgRcpt", "MsgPgntn", "AddtlInf"],
    };
    // Every GroupHeader sequence has singleton children in this order.
    let mut remaining = allowed.iter();
    for child in &grp_hdr.children {
        if !remaining.any(|name| *name == child.name) {
            return Err(CamtError::SchemaValidation("invalid GrpHdr sequence".to_owned()));
        }
        let max = match child.name.as_str() {
            "MsgId" => 35,
            "AddtlInf" => 500,
            _ => continue,
        };
        if !(1..=max).contains(&child.text.chars().count()) {
            return Err(CamtError::SchemaValidation(
                "invalid GrpHdr text length".to_owned(),
            ));
        }
    }

    require_non_empty_text(grp_hdr, "MsgId", "GrpHdr")?;
    let cre = require_non_empty_text(grp_hdr, "CreDtTm", "GrpHdr")?;
    schema_date(cre, true, "GrpHdr.CreDtTm")?;

    if let Some(pg) = grp_hdr.child("MsgPgntn") {
        validate_pagination(pg, "MsgPgntn")?;
    }

    if let Some(q) = grp_hdr.child("OrgnlBizQry") {
        check_allowed_children(q, &["MsgId", "MsgNmId", "CreDtTm"], "OrgnlBizQry")?;
        require_non_empty_text(q, "MsgId", "OrgnlBizQry")?;
        if let Some(dt) = q.child_text("CreDtTm") {
            schema_date(dt, true, "OrgnlBizQry.CreDtTm")?;
        }
    }

    Ok(())
}

fn validate_pagination(pg: &XmlElement, ctx: &str) -> Result<(), CamtError> {
    check_allowed_children(pg, &["PgNb", "LastPgInd"], ctx)?;
    // Max5NumericText: one to five digits.
    let nb = require_non_empty_text(pg, "PgNb", ctx)?;
    if nb.len() > 5 || !nb.bytes().all(|b| b.is_ascii_digit()) {
        return Err(CamtError::SchemaValidation(format!(
            "{ctx}.PgNb must be one to five digits"
        )));
    }
    let last = require_non_empty_text(pg, "LastPgInd", ctx)?;
    if !matches!(
        last.trim_matches([' ', '\t', '\r', '\n']),
        "true" | "false" | "1" | "0"
    ) {
        return Err(CamtError::SchemaValidation(format!(
            "{ctx}.LastPgInd must be a boolean"
        )));
    }
    Ok(())
}

fn validate_record(config: &Config, rec: &XmlElement, format: MessageFormat) -> Result<(), CamtError> {
    let ctx = rec.name.as_str();
    let allowed: &[&str] = match format.kind() {
        MessageKind::Camt052 => &[
            "Id",
            "RptPgntn",
            "ElctrncSeqNb",
            "RptgSeq",
            "LglSeqNb",
            "CreDtTm",
            "FrToDt",
            "CpyDplctInd",
            "RptgSrc",
            "Acct",
            "RltdAcct",
            "Intrst",
            "Bal",
            "TxsSummry",
            "Ntry",
            "AddtlRptInf",
        ],
        MessageKind::Camt053 => &[
            "Id",
            "StmtPgntn",
            "ElctrncSeqNb",
            "RptgSeq",
            "LglSeqNb",
            "CreDtTm",
            "FrToDt",
            "CpyDplctInd",
            "RptgSrc",
            "Acct",
            "RltdAcct",
            "Intrst",
            "Bal",
            "TxsSummry",
            "Ntry",
            "AddtlStmtInf",
        ],
        MessageKind::Camt054 => &[
            "Id",
            "NtfctnPgntn",
            "ElctrncSeqNb",
            "RptgSeq",
            "LglSeqNb",
            "CreDtTm",
            "FrToDt",
            "CpyDplctInd",
            "RptgSrc",
            "Acct",
            "RltdAcct",
            "Intrst",
            "TxsSummry",
            "Ntry",
            "AddtlNtfctnInf",
        ],
    };
    check_allowed_children(rec, allowed, ctx)?;

    require_non_empty_text(rec, "Id", ctx)?;

    // CreDtTm is optional in all three .001.08 versions.
    let cre_optional = matches!(
        format,
        MessageFormat::Camt054V08 | MessageFormat::Camt052V08 | MessageFormat::Camt053V08
    );
    if let Some(code) = rec.child_text("CpyDplctInd")
        && !matches!(code, "COPY" | "CODU" | "DUPL")
    {
        return Err(CamtError::SchemaValidation("invalid CpyDplctInd".to_owned()));
    }
    match rec.child("CreDtTm") {
        Some(el) => {
            schema_date(&el.text, true, &format!("{ctx}.CreDtTm"))?;
        }
        None if !cre_optional => {
            return Err(CamtError::SchemaValidation(format!(
                "missing required <CreDtTm> in <{ctx}>"
            )));
        }
        None => {}
    }

    if let Some(acct) = rec.child("Acct") {
        validate_account(acct, format, ctx)?;
    } else {
        return Err(CamtError::SchemaValidation(format!(
            "missing required <Acct> in <{ctx}>"
        )));
    }

    if format.kind() == MessageKind::Camt053 && rec.children_named("Bal").count() == 0 {
        return Err(CamtError::SchemaValidation(
            "camt.053 <Stmt> requires at least one <Bal> element".to_owned(),
        ));
    }

    if let Some(pg) = rec
        .child("StmtPgntn")
        .or_else(|| rec.child("RptPgntn"))
        .or_else(|| rec.child("NtfctnPgntn"))
    {
        validate_pagination(pg, pg.name.as_str())?;
    }

    if let Some(fr_to) = rec.child("FrToDt") {
        check_allowed_children(fr_to, &["FrDtTm", "ToDtTm"], "FrToDt")?;
        let fr = require_non_empty_text(fr_to, "FrDtTm", "FrToDt")?;
        let to = require_non_empty_text(fr_to, "ToDtTm", "FrToDt")?;
        schema_date(fr, true, "FrToDt.FrDtTm")?;
        schema_date(to, true, "FrToDt.ToDtTm")?;
    }

    for bal in rec.children_named("Bal") {
        validate_balance(config, bal, format)?;
    }

    for entry in rec.children_named("Ntry") {
        validate_entry(config, entry, format)?;
    }

    Ok(())
}

fn validate_account(acct: &XmlElement, format: MessageFormat, ctx: &str) -> Result<(), CamtError> {
    let id = acct
        .child("Id")
        .ok_or_else(|| CamtError::SchemaValidation(format!("missing required <Id> in {ctx}.<Acct>")))?;

    // AccountIdentification3Choice in camt.052.001.01, AccountIdentification4Choice after it.
    if format == MessageFormat::Camt052V01 {
        check_allowed_children(id, &["IBAN", "BBAN", "UPIC", "PrtryAcct"], "Acct.Id")?;
    } else {
        check_allowed_children(id, &["IBAN", "Othr"], "Acct.Id")?;
    }

    if id.children.is_empty() {
        return Err(CamtError::SchemaValidation(format!(
            "{ctx}.Acct.Id must contain an account identifier"
        )));
    }
    Ok(())
}

fn validate_balance(config: &Config, bal: &XmlElement, format: MessageFormat) -> Result<(), CamtError> {
    let tp = bal
        .child("Tp")
        .ok_or_else(|| CamtError::SchemaValidation("missing required <Tp> in <Bal>".to_owned()))?;
    if format == MessageFormat::Camt052V01 {
        if tp.child("Cd").is_none() && tp.child("Prtry").is_none() {
            return Err(CamtError::SchemaValidation(
                "camt.052 v01 <Bal><Tp> requires <Cd> or <Prtry>".to_owned(),
            ));
        }
    } else {
        // BalanceType5Choice and BalanceType10Choice are a choice of Cd or Prtry.
        let choice = tp.child("CdOrPrtry").ok_or_else(|| {
            CamtError::SchemaValidation("missing required <CdOrPrtry> in <Bal><Tp>".to_owned())
        })?;
        if choice.child("Cd").is_none() && choice.child("Prtry").is_none() {
            return Err(CamtError::SchemaValidation(
                "missing required <Cd> or <Prtry> in <Bal><Tp><CdOrPrtry>".to_owned(),
            ));
        }
    }

    validate_amount_element(config, bal, "Amt", "Bal")?;
    validate_cdt_dbt_ind(bal, "Bal")?;

    let dt = bal
        .child("Dt")
        .ok_or_else(|| CamtError::SchemaValidation("missing required <Dt> in <Bal>".to_owned()))?;
    validate_date_choice(dt, "Bal.Dt")?;
    Ok(())
}

fn validate_entry(config: &Config, entry: &XmlElement, format: MessageFormat) -> Result<(), CamtError> {
    validate_amount_element(config, entry, "Amt", "Ntry")?;
    validate_cdt_dbt_ind(entry, "Ntry")?;

    if format == MessageFormat::Camt052V01 && entry.child("NtryDtls").is_some() {
        return Err(CamtError::SchemaValidation(
            "camt.052.001.01 <Ntry> does not permit <NtryDtls>; use <TxDtls> directly".to_owned(),
        ));
    }

    let sts = entry
        .child("Sts")
        .ok_or_else(|| CamtError::SchemaValidation("missing required <Sts> in <Ntry>".to_owned()))?;
    let is_v08 = matches!(
        format,
        MessageFormat::Camt052V08 | MessageFormat::Camt053V08 | MessageFormat::Camt054V08
    );
    if is_v08 {
        if sts.child("Cd").is_none() && sts.child("Prtry").is_none() {
            return Err(CamtError::SchemaValidation(
                "v08 <Ntry><Sts> requires <Cd> or <Prtry>".to_owned(),
            ));
        }
    } else if sts.text.is_empty() {
        return Err(CamtError::SchemaValidation(
            "<Ntry><Sts> cannot be empty".to_owned(),
        ));
    }

    if entry.child("BkTxCd").is_none() {
        return Err(CamtError::SchemaValidation(
            "missing required <BkTxCd> in <Ntry>".to_owned(),
        ));
    }

    if let Some(bd) = entry.child("BookgDt") {
        validate_date_choice(bd, "Ntry.BookgDt")?;
    }
    if let Some(vd) = entry.child("ValDt") {
        validate_date_choice(vd, "Ntry.ValDt")?;
    }

    // The XSD requires <Amt> in a <TxDtls> of camt.052.001.04, .06, camt.053.001.03, .04 and
    // camt.054.001.04; in the .001.08 formats it is optional and the .001.02 formats have no
    // <Amt> there. Their <Refs> allows one <Prtry>, where later versions allow any number.
    let requires_tx_amount = matches!(
        format,
        MessageFormat::Camt052V04
            | MessageFormat::Camt052V06
            | MessageFormat::Camt053V03
            | MessageFormat::Camt053V04
            | MessageFormat::Camt054V04
    );
    let one_tx_reference = matches!(
        format,
        MessageFormat::Camt052V02 | MessageFormat::Camt053V02 | MessageFormat::Camt054V02
    );
    for ntry_dtls in entry.children_named("NtryDtls") {
        for tx in ntry_dtls.children_named("TxDtls") {
            if requires_tx_amount && tx.child("Amt").is_none() {
                return Err(CamtError::SchemaValidation(format!(
                    "{} <TxDtls> requires <Amt>",
                    format.msg_id()
                )));
            }
            if one_tx_reference
                && let Some(refs) = tx.child("Refs")
                && refs.children_named("Prtry").count() > 1
            {
                return Err(CamtError::SchemaValidation(format!(
                    "{} <Refs> allows at most one <Prtry>",
                    format.msg_id()
                )));
            }
        }
    }

    Ok(())
}

fn validate_amount_element(
    config: &Config,
    parent: &XmlElement,
    tag: &str,
    ctx: &str,
) -> Result<(), CamtError> {
    let amt = parent
        .child(tag)
        .ok_or_else(|| CamtError::SchemaValidation(format!("missing required <{tag}> in <{ctx}>")))?;
    let ccy = amt.attr("Ccy").ok_or_else(|| {
        CamtError::SchemaValidation(format!("missing required Ccy attribute on {ctx}.<{tag}>"))
    })?;
    let indicator = parent
        .child_text("CdtDbtInd")
        .and_then(CreditDebitIndicator::from_code);
    config
        .xml_money(&amt.text, ccy, indicator)
        .map_err(|err| match err {
            CamtError::UnknownCurrency(_) => CamtError::SchemaValidation(format!(
                "currency code on {ctx}.<{tag}> is not an ISO 4217 currency"
            )),
            _ => CamtError::SchemaValidation(format!("{ctx}.<{tag}> is not a valid amount")),
        })?;
    Ok(())
}

fn validate_cdt_dbt_ind(parent: &XmlElement, ctx: &str) -> Result<(), CamtError> {
    let ind = require_non_empty_text(parent, "CdtDbtInd", ctx)?;
    if !matches!(ind, "CRDT" | "DBIT") {
        return Err(CamtError::SchemaValidation(format!(
            "{ctx}.CdtDbtInd must be CRDT or DBIT"
        )));
    }
    Ok(())
}

fn validate_date_choice(el: &XmlElement, ctx: &str) -> Result<(), CamtError> {
    let val = el
        .child_text("Dt")
        .filter(|s| !s.is_empty())
        .or_else(|| el.child_text("DtTm").filter(|s| !s.is_empty()))
        .ok_or_else(|| CamtError::SchemaValidation(format!("{ctx} requires <Dt> or <DtTm>")))?;
    schema_date(val, el.child_text("Dt").is_none_or(str::is_empty), ctx)?;
    Ok(())
}

fn require_non_empty_text<'a>(parent: &'a XmlElement, child: &str, ctx: &str) -> Result<&'a str, CamtError> {
    // The XSD types are `xs:string` based with a minimum length of one character: a space is a
    // value, so only the empty string is refused here.
    let text = parent
        .child_text(child)
        .ok_or_else(|| CamtError::SchemaValidation(format!("missing required <{child}> in <{ctx}>")))?;
    if text.is_empty() {
        return Err(CamtError::SchemaValidation(format!(
            "empty required <{child}> in <{ctx}>"
        )));
    }
    Ok(text)
}

fn check_allowed_children(parent: &XmlElement, allowed: &[&str], ctx: &str) -> Result<(), CamtError> {
    for child in &parent.children {
        if !allowed.contains(&child.name.as_str()) {
            // The element name comes from the document; the context is the port's own text.
            return Err(CamtError::SchemaValidation(format!(
                "unexpected element <{}> in <{ctx}>",
                crate::error::echo(&child.name)
            )));
        }
    }
    Ok(())
}

// Additional lexical constraints on the ISO subset understood by DateDecoder.
// Check the original digits before the decoder carries hour 24 or second 60.
fn schema_date(raw: &str, datetime: bool, ctx: &str) -> Result<(), CamtError> {
    DateDecoder::new()
        .decode(raw)
        .map_err(|e| CamtError::SchemaValidation(format!("{ctx}: {e}")))?;
    let bad = || CamtError::SchemaValidation(format!("{ctx}: invalid ISO date or date-time"));
    let s = raw.trim_matches([' ', '\t', '\r', '\n']);
    let mut tail = s.get(10..).ok_or_else(bad)?;
    if datetime {
        let clock = tail.get(..9).ok_or_else(bad)?;
        if !clock.starts_with('T') || clock.ends_with(":60") {
            return Err(bad());
        }
        tail = &tail[9..];
        let fraction = if let Some(digits) = tail.strip_prefix('.') {
            tail = digits.trim_start_matches(|c: char| c.is_ascii_digit());
            &digits[..digits.len() - tail.len()]
        } else {
            ""
        };
        if clock.starts_with("T24") && (clock != "T24:00:00" || fraction.bytes().any(|b| b != b'0')) {
            return Err(bad());
        }
    }
    if !matches!(tail, "" | "Z")
        && !(tail.len() == 6
            && matches!(tail.as_bytes()[0], b'+' | b'-')
            && tail.as_bytes()[3] == b':'
            && &tail.as_bytes()[1..] <= b"14:00")
    {
        return Err(bad());
    }
    Ok(())
}
