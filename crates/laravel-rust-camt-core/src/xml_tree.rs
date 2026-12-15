//! Bounded, XXE-proof XML tree parser built on `quick-xml`.
//!
//! Security guarantees:
//! - Rejects every `<!DOCTYPE ...>` declaration (blocks XXE, SSRF, and DTD entity expansion).
//! - Rejects any unknown/custom entity reference; resolves only the 5 XML built-in entities and valid numeric references.
//! - Enforces `max_xml_bytes`, `max_depth`, `max_elements`, and `max_text_bytes`.

use quick_xml::Reader as XmlReader;
use quick_xml::escape::{resolve_predefined_entity, unescape_with};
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

    /// Returns the trimmed-free direct text of the first child named `name`, if that child exists.
    pub(crate) fn child_text(&self, name: &str) -> Option<&str> {
        self.child(name).map(|c| c.text.as_str())
    }
}

fn local_name(raw: &[u8]) -> Result<String, CamtError> {
    let s = std::str::from_utf8(raw)
        .map_err(|e| CamtError::Xml(format!("invalid UTF-8 in element name: {e}")))?;
    let local = match s.rsplit_once(':') {
        Some((_, rhs)) => rhs,
        None => s,
    };
    Ok(local.to_owned())
}

fn unescape_strict(raw: &str) -> Result<String, CamtError> {
    unescape_with(raw, resolve_predefined_entity)
        .map(|cow| cow.into_owned())
        .map_err(|e| CamtError::Xml(format!("invalid or forbidden XML entity reference: {e}")))
}

fn parse_element_header(e: &BytesStart<'_>, limits: &ParserLimits) -> Result<XmlElement, CamtError> {
    let name = local_name(e.name().as_ref())?;
    let mut attrs = Vec::new();
    for attr_res in e.attributes() {
        let attr = attr_res.map_err(|err| CamtError::Xml(format!("malformed attribute: {err}")))?;
        let key = std::str::from_utf8(attr.key.as_ref())
            .map_err(|err| CamtError::Xml(format!("invalid UTF-8 attribute name: {err}")))?
            .to_owned();
        let raw_val = std::str::from_utf8(attr.value.as_ref())
            .map_err(|err| CamtError::Xml(format!("invalid UTF-8 attribute value: {err}")))?;
        if raw_val.len() > limits.max_text_bytes {
            return Err(CamtError::LimitExceeded {
                limit: "max_text_bytes",
                max: limits.max_text_bytes,
            });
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
/// Rejects empty input, DTD/entity declarations, malformed XML, multiple roots, and inputs
/// exceeding any configured limit in `limits`.
pub(crate) fn parse_xml(bytes: &[u8], limits: &ParserLimits) -> Result<XmlElement, CamtError> {
    if bytes.len() > limits.max_xml_bytes {
        return Err(CamtError::LimitExceeded {
            limit: "max_xml_bytes",
            max: limits.max_xml_bytes,
        });
    }

    // Strip optional UTF-8 BOM before checking emptiness.
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Err(CamtError::EmptyDocument);
    }

    let xml_str = std::str::from_utf8(bytes)
        .map_err(|e| CamtError::Xml(format!("document is not valid UTF-8: {e}")))?;

    let mut reader = XmlReader::from_str(xml_str);
    reader.config_mut().check_end_names = true;
    reader.config_mut().expand_empty_elements = false;

    let mut stack: Vec<XmlElement> = Vec::new();
    let mut root: Option<XmlElement> = None;
    let mut element_count = 0usize;

    loop {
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
                    .ok_or_else(|| CamtError::Xml(format!("unexpected closing tag </{end_name}>")))?;
                if finished.name != end_name {
                    return Err(CamtError::Xml(format!(
                        "mismatched closing tag: expected </{}>, found </{end_name}>",
                        finished.name
                    )));
                }
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    root = Some(finished);
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(top) = stack.last_mut() {
                    let raw = std::str::from_utf8(t.as_ref())
                        .map_err(|e| CamtError::Xml(format!("invalid UTF-8 text: {e}")))?;
                    let unescaped = unescape_strict(raw)?;
                    append_text(top, &unescaped, limits)?;
                }
            }
            Ok(Event::GeneralRef(g)) => {
                if let Some(top) = stack.last_mut() {
                    let name = std::str::from_utf8(g.as_ref())
                        .map_err(|e| CamtError::Xml(format!("invalid UTF-8 entity ref: {e}")))?;
                    let resolved = if let Some(ch) = resolve_predefined_entity(name) {
                        ch.to_owned()
                    } else if let Some(ch) = g
                        .resolve_char_ref()
                        .map_err(|e| CamtError::Xml(format!("invalid character ref &{name};: {e}")))?
                    {
                        ch.to_string()
                    } else {
                        return Err(CamtError::Xml(format!(
                            "forbidden or unknown XML entity reference &{name};"
                        )));
                    };
                    append_text(top, &resolved, limits)?;
                }
            }
            Ok(Event::CData(c)) => {
                if let Some(top) = stack.last_mut() {
                    let s = std::str::from_utf8(c.as_ref())
                        .map_err(|e| CamtError::Xml(format!("invalid UTF-8 in CDATA: {e}")))?;
                    append_text(top, s, limits)?;
                }
            }
            Ok(Event::DocType(_)) => {
                return Err(CamtError::Xml(
                    "XML DOCTYPE declarations and external entities are forbidden".to_owned(),
                ));
            }
            Ok(Event::Decl(_) | Event::Comment(_) | Event::PI(_)) => {}
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(CamtError::Xml(format!("XML syntax error: {e}")));
            }
        }
    }

    if !stack.is_empty() {
        return Err(CamtError::Xml("unclosed XML element before EOF".to_owned()));
    }

    root.ok_or(CamtError::EmptyDocument)
}
