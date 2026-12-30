//! XML declarations are ASCII in every supported encoding.
use std::borrow::Cow;

use crate::CamtError;

fn malformed() -> CamtError {
    CamtError::Xml("invalid XML declaration".to_owned())
}

fn declaration(bytes: &[u8]) -> Result<&str, CamtError> {
    let Some(rest) = bytes
        .strip_prefix(b"<?xml")
        .filter(|s| s.first().is_some_and(u8::is_ascii_whitespace))
    else {
        return Ok("UTF-8");
    };
    let end = rest.windows(2).position(|w| w == b"?>").ok_or_else(malformed)?;
    let mut rest = std::str::from_utf8(&rest[..end]).map_err(|_| malformed())?;
    let mut encoding = "UTF-8";
    let space = [' ', '\t', '\n', '\r'];
    for key in ["version", "encoding", "standalone"] {
        let trimmed = rest.trim_start_matches(space);
        let Some(after) = trimmed.strip_prefix(key) else {
            if key == "version" {
                return Err(malformed());
            }
            continue;
        };
        if trimmed.len() == rest.len() {
            return Err(malformed());
        }
        let quoted = after
            .trim_start_matches(space)
            .strip_prefix('=')
            .ok_or_else(malformed)?
            .trim_start_matches(space);
        let quote = quoted
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"'))
            .ok_or_else(malformed)?;
        let (value, tail) = quoted[1..].split_once(quote).ok_or_else(malformed)?;
        match (key, value) {
            ("version", "1.0" | "1.1") | ("standalone", "yes" | "no") => {}
            ("encoding", name) => encoding = name,
            _ => return Err(malformed()),
        }
        rest = tail;
    }
    if !rest.trim_start_matches(space).is_empty() {
        return Err(malformed());
    }
    Ok(encoding)
}

pub(crate) fn decode(bytes: &[u8], bom: bool, max: usize) -> Result<Cow<'_, str>, CamtError> {
    match declaration(bytes)?.to_ascii_uppercase().as_str() {
        "UTF-8" | "UTF8" => {}
        "ASCII" | "US-ASCII" if bytes.is_ascii() => {}
        "ISO-8859-1" | "ISO_8859-1" | "LATIN1" if !bom => {
            let extra = bytes.iter().filter(|b| !b.is_ascii()).count();
            if extra > max - bytes.len() {
                return Err(CamtError::LimitExceeded {
                    limit: "max_xml_bytes",
                    max,
                });
            }
            let mut out = String::with_capacity(bytes.len() + extra);
            out.extend(bytes.iter().copied().map(char::from));
            return Ok(Cow::Owned(out));
        }
        _ => return Err(CamtError::Xml("unsupported character encoding".to_owned())),
    }
    std::str::from_utf8(bytes)
        .map(Cow::Borrowed)
        .map_err(|_| CamtError::Xml("document is not valid UTF-8".to_owned()))
}
