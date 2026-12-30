//! Bounded, XXE-proof XML tree parser built on `quick-xml`.
//!
//! Security guarantees:
//! - Rejects every `<!DOCTYPE ...>` declaration (blocks XXE, SSRF, and DTD entity expansion).
//! - Resolves only the 5 XML built-in entities and valid numeric references; any other reference
//!   and any character XML 1.0 keeps out of a document is refused.
//! - Enforces `max_xml_bytes`, `max_depth`, `max_elements`, and `max_text_bytes`.
//! - Builds the tree with a stack, never by recursion, so depth is bounded by `max_depth` alone.
//!
//! Error messages name element names but never repeat text content, and a name is cut short by
//! `CamtError`'s display.

use std::borrow::Cow;

use quick_xml::Reader as XmlReader;
use quick_xml::escape::{resolve_xml_entity, unescape_with};
use quick_xml::events::{BytesStart, Event};

use crate::error::CamtError;
use crate::limits::ParserLimits;

/// A single XML element node with local name, attributes, direct text, and child elements.
#[derive(Debug, Clone)]
pub(crate) struct XmlElement {
    pub(crate) name: String,
    pub(crate) attrs: Vec<(String, String)>,
    pub(crate) text: String,
    pub(crate) children: Vec<XmlElement>,
}

impl XmlElement {
    /// Returns the value of attribute `key` if present.
    pub(crate) fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// Returns the first direct child element whose local name equals `name`.
    pub(crate) fn child(&self, name: &str) -> Option<&XmlElement> {
        self.children.iter().find(|c| c.name == name)
    }

    /// Iterates over all direct child elements whose local name equals `name`.
    pub(crate) fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlElement> {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// Returns the direct text of the first child named `name`, if that child exists.
    pub(crate) fn child_text(&self, name: &str) -> Option<&str> {
        self.child(name).map(|c| c.text.as_str())
    }
}

/// Takes the local part of a qualified element name (`ns:Name` becomes `Name`), the name the
/// decoders look elements up by.
fn local_name(raw: &[u8]) -> Result<String, CamtError> {
    let s = std::str::from_utf8(raw)
        .map_err(|e| CamtError::Xml(format!("invalid UTF-8 in element name: {e}")))?;
    let local = match s.rsplit_once(':') {
        Some((_, rhs)) => rhs,
        None => s,
    };
    // A name has no whitespace, no slash and no character XML keeps out of a document:
    // `<Amt//>` is not an empty element but no element.
    if local.is_empty()
        || local.bytes().any(|b| b == b'/' || b.is_ascii_whitespace())
        || !s.chars().all(is_xml_char)
    {
        return Err(CamtError::Xml("malformed element name".to_owned()));
    }
    Ok(local.to_owned())
}

/// The text of a comment or a processing instruction. It may hold any character XML 1.0 allows
/// and no other, as libxml2 enforces for PHP.
fn markup_text(raw: &[u8]) -> Result<&str, CamtError> {
    let text = std::str::from_utf8(raw).map_err(text_utf8)?;
    if text.chars().any(|c| !is_xml_char(c)) {
        return Err(CamtError::Xml("a character that XML does not allow".to_owned()));
    }
    Ok(text)
}

/// Checks a processing instruction, the XML declaration included, from its bytes between `<?` and
/// `?>`. A target is a name followed by whitespace or the end. The declaration, the target `xml`,
/// comes first and once; `xml` in any other spelling is reserved, as libxml2 enforces for PHP.
fn check_processing_instruction(raw: &[u8], events: usize) -> Result<(), CamtError> {
    markup_text(raw)?;
    let target = raw.split(|b| b.is_ascii_whitespace()).next().unwrap_or_default();
    let is_name_start = |b: u8| b.is_ascii_alphabetic() || b == b'_' || b == b':' || b >= 0x80;
    let is_name_char = |b: u8| is_name_start(b) || b.is_ascii_digit() || b == b'-' || b == b'.';
    if target.is_empty() || !is_name_start(target[0]) || !target[1..].iter().all(|&b| is_name_char(b)) {
        return Err(CamtError::Xml("malformed processing instruction".to_owned()));
    }
    if target.eq_ignore_ascii_case(b"xml") && (target != b"xml" || events != 1) {
        return Err(CamtError::Xml(
            "the target xml is reserved for one declaration at the start of the document".to_owned(),
        ));
    }
    Ok(())
}

/// Whether `c` may appear in an XML 1.0 document: tab, line feed, carriage return, and the
/// characters from U+0020 up, except the surrogates and U+FFFE and U+FFFF.
fn is_xml_char(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

/// Resolves the five predefined entities and character references, and refuses everything else:
/// other references, and characters that XML 1.0 keeps out of a document.
fn unescape_strict(raw: &str) -> Result<String, CamtError> {
    // `resolve_xml_entity` and not `resolve_predefined_entity`: the latter also resolves HTML
    // entities when another crate in the build turns quick-xml's `escape-html` feature on.
    let unescaped: Cow<'_, str> = unescape_with(raw, resolve_xml_entity)
        .map_err(|_| CamtError::Xml("invalid or forbidden XML entity reference".to_owned()))?;
    if unescaped.chars().any(|c| !is_xml_char(c)) {
        return Err(CamtError::Xml("a character that XML does not allow".to_owned()));
    }
    Ok(unescaped.into_owned())
}

fn parse_element_header(e: &BytesStart<'_>, limits: &ParserLimits) -> Result<XmlElement, CamtError> {
    let name = local_name(e.name().as_ref())?;
    let mut attrs = Vec::new();
    // `attributes()` also refuses a repeated attribute name, as XML requires.
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|_| CamtError::Xml("malformed attribute".to_owned()))?;
        let key = std::str::from_utf8(attr.key.as_ref())
            .map_err(|err| CamtError::Xml(format!("invalid UTF-8 attribute name: {err}")))?
            .to_owned();
        if !key.chars().all(is_xml_char) {
            return Err(CamtError::Xml("malformed attribute".to_owned()));
        }
        let raw_val = std::str::from_utf8(attr.value.as_ref())
            .map_err(|err| CamtError::Xml(format!("invalid UTF-8 attribute value: {err}")))?;
        if raw_val.len() > limits.max_text_bytes {
            return Err(CamtError::LimitExceeded {
                limit: "max_text_bytes",
                max: limits.max_text_bytes,
            });
        }
        // A raw `<` may not appear in an attribute value, written or as a reference it may.
        if raw_val.contains('<') {
            return Err(CamtError::Xml("malformed attribute".to_owned()));
        }
        let val = unescape_strict(raw_val)?;
        attrs.push((key, val));
    }
    Ok(XmlElement {
        name,
        attrs,
        text: String::new(),
        children: Vec::new(),
    })
}

/// quick-xml reads the document from a `&str`, so its bytes are valid UTF-8; this only names the
/// impossible case.
fn text_utf8(error: std::str::Utf8Error) -> CamtError {
    CamtError::Xml(format!("invalid UTF-8 text: {error}"))
}

/// Applies XML 1.0's line-end rule to text as written in the document: `\r\n` and a lone `\r`
/// become `\n`, as libxml2 does for PHP. A character reference to a carriage return is not text
/// and keeps it.
fn normalize_line_ends(raw: &str) -> Cow<'_, str> {
    if !raw.contains('\r') {
        return Cow::Borrowed(raw);
    }
    let mut normalized = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            normalized.push('\n');
        } else {
            normalized.push(c);
        }
    }
    Cow::Owned(normalized)
}

fn append_text(elem: &mut XmlElement, piece: &str, limits: &ParserLimits) -> Result<(), CamtError> {
    let new_len = elem.text.len().saturating_add(piece.len());
    if new_len > limits.max_text_bytes {
        return Err(CamtError::LimitExceeded {
            limit: "max_text_bytes",
            max: limits.max_text_bytes,
        });
    }
    elem.text.push_str(piece);
    Ok(())
}

/// Parses untrusted XML bytes into a bounded [`XmlElement`] tree.
///
/// Rejects empty input, DTD/entity declarations, malformed XML, content outside the root element
/// other than whitespace, several root elements, and inputs exceeding any configured limit in
/// `limits`.
pub(crate) fn parse_xml(bytes: &[u8], limits: &ParserLimits) -> Result<XmlElement, CamtError> {
    if bytes.len() > limits.max_xml_bytes {
        return Err(CamtError::LimitExceeded {
            limit: "max_xml_bytes",
            max: limits.max_xml_bytes,
        });
    }

    // One byte order mark may open the document. A second one is content before the root, which
    // libxml2 refuses for PHP; quick-xml would drop it as silently as it drops the first.
    let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(CamtError::Xml(
            "a second byte order mark before the root element".to_owned(),
        ));
    }
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(CamtError::EmptyDocument);
    }

    let xml_str = crate::encoding::decode(bytes, bom, limits.max_xml_bytes)?;

    let mut reader = XmlReader::from_str(&xml_str);
    reader.config_mut().check_end_names = true;
    reader.config_mut().expand_empty_elements = false;

    let mut stack: Vec<XmlElement> = Vec::new();
    let mut root: Option<XmlElement> = None;
    let mut element_count = 0usize;
    // What came before: the XML declaration is the first event.
    let mut events = 0usize;

    loop {
        events += 1;
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if root.is_some() && stack.is_empty() {
                    return Err(CamtError::Xml(
                        "multiple root elements are not permitted".to_owned(),
                    ));
                }
                element_count += 1;
                if element_count > limits.max_elements {
                    return Err(CamtError::LimitExceeded {
                        limit: "max_elements",
                        max: limits.max_elements,
                    });
                }
                if stack.len() + 1 > limits.max_depth {
                    return Err(CamtError::LimitExceeded {
                        limit: "max_depth",
                        max: limits.max_depth,
                    });
                }
                let node = parse_element_header(&e, limits)?;
                stack.push(node);
            }
            Ok(Event::Empty(e)) => {
                if root.is_some() && stack.is_empty() {
                    return Err(CamtError::Xml(
                        "multiple root elements are not permitted".to_owned(),
                    ));
                }
                element_count += 1;
                if element_count > limits.max_elements {
                    return Err(CamtError::LimitExceeded {
                        limit: "max_elements",
                        max: limits.max_elements,
                    });
                }
                if stack.len() + 1 > limits.max_depth {
                    return Err(CamtError::LimitExceeded {
                        limit: "max_depth",
                        max: limits.max_depth,
                    });
                }
                let node = parse_element_header(&e, limits)?;
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    root = Some(node);
                }
            }
            Ok(Event::End(e)) => {
                let end_name = local_name(e.name().as_ref())?;
                let finished = stack
                    .pop()
                    .ok_or_else(|| CamtError::Xml("unexpected closing tag".to_owned()))?;
                if finished.name != end_name {
                    // Both names come from the document.
                    return Err(CamtError::Xml(format!(
                        "mismatched closing tag: expected </{}>, found </{}>",
                        crate::error::echo(&finished.name),
                        crate::error::echo(&end_name)
                    )));
                }
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    root = Some(finished);
                }
            }
            Ok(Event::Text(t)) => {
                let raw = std::str::from_utf8(t.as_ref()).map_err(text_utf8)?;
                // XML 1.0 keeps `]]>` out of character data; in an attribute value and a comment
                // it may appear.
                if raw.contains("]]>") {
                    return Err(CamtError::Xml(
                        "character data may not hold ]]> in its literal form".to_owned(),
                    ));
                }
                let unescaped = unescape_strict(&normalize_line_ends(raw))?;
                match stack.last_mut() {
                    Some(top) => append_text(top, &unescaped, limits)?,
                    // Whitespace around the root element is fine; other content is not well-formed.
                    None if unescaped.bytes().all(|b| b.is_ascii_whitespace()) => {}
                    None => {
                        return Err(CamtError::Xml(
                            "character data is not allowed outside the root element".to_owned(),
                        ));
                    }
                }
            }
            Ok(Event::GeneralRef(g)) => {
                let Some(top) = stack.last_mut() else {
                    return Err(CamtError::Xml(
                        "entity reference is not allowed outside the root element".to_owned(),
                    ));
                };
                let name = std::str::from_utf8(g.as_ref())
                    .map_err(|e| CamtError::Xml(format!("invalid UTF-8 entity reference: {e}")))?;
                let resolved = match resolve_xml_entity(name) {
                    Some(value) => value.to_string(),
                    None => {
                        // The reference's name is document text and stays out of the message.
                        let ch = g
                            .resolve_char_ref()
                            .map_err(|_| CamtError::Xml("invalid character reference".to_owned()))?
                            .ok_or_else(|| {
                                CamtError::Xml("forbidden or unknown XML entity reference".to_owned())
                            })?;
                        if !is_xml_char(ch) {
                            return Err(CamtError::Xml("a character that XML does not allow".to_owned()));
                        }
                        ch.to_string()
                    }
                };
                append_text(top, &resolved, limits)?;
            }
            Ok(Event::CData(c)) => {
                let Some(top) = stack.last_mut() else {
                    return Err(CamtError::Xml(
                        "CDATA section is not allowed outside the root element".to_owned(),
                    ));
                };
                let s = std::str::from_utf8(c.as_ref())
                    .map_err(|e| CamtError::Xml(format!("invalid UTF-8 in CDATA: {e}")))?;
                if s.chars().any(|c| !is_xml_char(c)) {
                    return Err(CamtError::Xml("a character that XML does not allow".to_owned()));
                }
                append_text(top, &normalize_line_ends(s), limits)?;
            }
            Ok(Event::DocType(_)) => {
                return Err(CamtError::Xml(
                    "XML DOCTYPE declarations and external entities are forbidden".to_owned(),
                ));
            }
            Ok(Event::Decl(d)) => check_processing_instruction(d.as_ref(), events)?,
            Ok(Event::PI(pi)) => check_processing_instruction(pi.as_ref(), events)?,
            Ok(Event::Comment(c)) => {
                // XML 1.0 keeps every character but its own out of a comment, the string "--", and
                // a hyphen right before the closing ones.
                let text = markup_text(c.as_ref())?;
                if text.contains("--") {
                    return Err(CamtError::Xml(
                        "a comment may not contain two hyphens in a row".to_owned(),
                    ));
                }
                if text.ends_with('-') {
                    return Err(CamtError::Xml("a comment may not end with a hyphen".to_owned()));
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                // quick-xml's message can quote the token it stumbled over.
                return Err(CamtError::Xml(format!(
                    "XML syntax error: {}",
                    crate::error::echo(&e.to_string())
                )));
            }
        }
    }

    if !stack.is_empty() {
        return Err(CamtError::Xml("unclosed XML element before EOF".to_owned()));
    }

    root.ok_or(CamtError::EmptyDocument)
}
