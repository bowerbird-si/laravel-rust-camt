//! ISO 13616 IBAN validation and normalisation (replacing `jschaedl/iban-validation`).

use std::fmt;

use crate::error::CamtError;

/// ISO 13616 IBAN Registry country entries: `(country_code, total_length, bban_structure)`.
///
/// Structure notation follows ISO 13616: `<len>!n` (digits), `<len>!a` (uppercase ASCII letters),
/// `<len>!c` (uppercase ASCII alphanumeric).
///
/// Provenance: the SWIFT IBAN Registry as shipped in `jschaedl/iban-validation` v3.1.0
/// (`Resource/iban_registry.php`, registry release 202609r103), MIT licensed; see `NOTICE`.
pub(crate) const IBAN_REGISTRY: &[(&str, usize, &str)] = &[
    ("AD", 24, "4!n4!n12!c"),
    ("AE", 23, "3!n16!n"),
    ("AL", 28, "8!n16!c"),
    ("AT", 20, "5!n11!n"),
    ("AZ", 28, "4!a20!c"),
    ("BA", 20, "3!n3!n8!n2!n"),
    ("BE", 16, "3!n7!n2!n"),
    ("BG", 22, "4!a4!n2!n8!c"),
    ("BH", 22, "4!a14!c"),
    ("BI", 27, "5!n5!n11!n2!n"),
    ("BR", 29, "8!c5!n10!n1!c1!c"),
    ("BY", 28, "4!c4!n16!c"),
    ("CH", 21, "5!n12!c"),
    ("CR", 22, "4!n14!n"),
    ("CY", 28, "3!n5!n16!c"),
    ("CZ", 24, "4!n16!n"),
    ("DE", 22, "8!n10!n"),
    ("DJ", 27, "5!n5!n11!n2!n"),
    ("DK", 18, "4!n9!n1!n"),
    ("DO", 28, "4!c20!n"),
    ("EE", 20, "2!n14!n"),
    ("EG", 29, "4!n4!n17!n"),
    ("ES", 24, "4!n4!n1!n1!n10!n"),
    ("FI", 18, "3!n11!n"),
    ("FK", 18, "2!a12!n"),
    ("FO", 18, "4!n9!n1!n"),
    ("FR", 27, "5!n5!n11!c2!n"),
    ("GB", 22, "4!a6!n8!n"),
    ("GE", 22, "2!a16!n"),
    ("GI", 23, "4!a15!c"),
    ("GL", 18, "4!n9!n1!n"),
    ("GR", 27, "3!n4!n16!c"),
    ("GT", 28, "4!c20!c"),
    ("HN", 28, "4!a20!n"),
    ("HR", 21, "7!n10!n"),
    ("HU", 28, "3!n4!n1!n15!n1!n"),
    ("IE", 22, "4!a6!n8!n"),
    ("IL", 23, "3!n3!n13!n"),
    ("IQ", 23, "4!a3!n12!n"),
    ("IS", 26, "4!n2!n6!n10!n"),
    ("IT", 27, "1!a5!n5!n12!c"),
    ("JO", 30, "4!a4!n18!c"),
    ("KW", 30, "4!a22!c"),
    ("KZ", 20, "3!n13!c"),
    ("LB", 28, "4!n20!c"),
    ("LC", 32, "4!a24!c"),
    ("LI", 21, "5!n12!c"),
    ("LT", 20, "5!n11!n"),
    ("LU", 20, "3!n13!c"),
    ("LV", 21, "4!a13!c"),
    ("LY", 25, "3!n3!n15!n"),
    ("MC", 27, "5!n5!n11!c2!n"),
    ("MD", 24, "2!c18!c"),
    ("ME", 22, "3!n13!n2!n"),
    ("MK", 19, "3!n10!c2!n"),
    ("MN", 20, "4!n12!n"),
    ("MR", 27, "5!n5!n11!n2!n"),
    ("MT", 31, "4!a5!n18!c"),
    ("MU", 30, "4!a2!n2!n12!n3!n3!a"),
    ("NI", 28, "4!a20!n"),
    ("NL", 18, "4!a10!n"),
    ("NO", 15, "4!n6!n1!n"),
    ("OM", 23, "3!n16!c"),
    ("PK", 24, "4!a16!c"),
    ("PL", 28, "8!n16!n"),
    ("PS", 29, "4!a21!c"),
    ("PT", 25, "4!n4!n11!n2!n"),
    ("QA", 29, "4!a21!c"),
    ("RO", 24, "4!a16!c"),
    ("RS", 22, "3!n13!n2!n"),
    ("RU", 33, "9!n5!n15!c"),
    ("SA", 24, "2!n18!c"),
    ("SC", 31, "4!a2!n2!n16!n3!a"),
    ("SD", 18, "2!n12!n"),
    ("SE", 24, "3!n16!n1!n"),
    ("SI", 19, "5!n8!n2!n"),
    ("SK", 24, "4!n6!n10!n"),
    ("SM", 27, "1!a5!n5!n12!c"),
    ("SO", 23, "4!n3!n12!n"),
    ("ST", 25, "4!n4!n11!n2!n"),
    ("SV", 28, "4!a20!n"),
    ("TL", 23, "3!n14!n2!n"),
    ("TN", 24, "2!n3!n13!n2!n"),
    ("TR", 26, "5!n1!n16!c"),
    ("UA", 29, "6!n19!c"),
    ("VA", 22, "3!n15!n"),
    ("VG", 24, "4!a16!n"),
    ("XK", 20, "4!n10!n2!n"),
    ("YE", 30, "4!a4!n18!c"),
];

/// Normalises an IBAN as `Iban\Validation\Iban::getNormalizedIban()` does: trims, uppercases ASCII
/// letters, drops a leading `IBAN` or `IIBAN`, then drops every character that is not an ASCII
/// letter or digit (so spaces, dashes and dots in printed forms disappear).
#[must_use]
fn normalize_iban(raw: &str) -> String {
    let upper = crate::php::trim(raw).to_ascii_uppercase();
    let body = upper
        .strip_prefix("IIBAN")
        .or_else(|| upper.strip_prefix("IBAN"))
        .unwrap_or(&upper);
    body.bytes()
        .filter(|b| b.is_ascii_alphanumeric())
        .map(char::from)
        .collect()
}

/// Validates a BBAN string against an ISO 13616 structure specification such as `"4!a10!n"`.
fn matches_bban_structure(bban: &[u8], spec: &str) -> bool {
    let mut pos = 0usize;
    let spec_bytes = spec.as_bytes();
    let mut i = 0usize;

    while i < spec_bytes.len() {
        let mut count = 0usize;
        while i < spec_bytes.len() && spec_bytes[i].is_ascii_digit() {
            count = count * 10 + usize::from(spec_bytes[i] - b'0');
            i += 1;
        }
        if i + 1 >= spec_bytes.len() || spec_bytes[i] != b'!' {
            return false;
        }
        let kind = spec_bytes[i + 1];
        i += 2;

        if pos + count > bban.len() {
            return false;
        }
        for &b in &bban[pos..pos + count] {
            let ok = match kind {
                b'n' => b.is_ascii_digit(),
                b'a' => b.is_ascii_uppercase(),
                b'c' => b.is_ascii_digit() || b.is_ascii_uppercase(),
                _ => false,
            };
            if !ok {
                return false;
            }
        }
        pos += count;
    }

    pos == bban.len()
}

/// Computes ISO 13616 mod-97 remainder on a normalised uppercase IBAN byte slice.
fn iban_mod97(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 5 {
        return None;
    }
    let mut rem: u32 = 0;
    for &b in bytes[4..].iter().chain(&bytes[..4]) {
        if b.is_ascii_digit() {
            rem = (rem * 10 + u32::from(b - b'0')) % 97;
        } else if b.is_ascii_uppercase() {
            let val = u32::from(b - b'A') + 10;
            rem = (rem * 100 + val) % 97;
        } else {
            return None;
        }
    }
    Some(rem)
}

/// A validated, normalised ISO 13616 International Bank Account Number (IBAN).
///
/// Mirrors `Genkgo\Camt\Iban` in PHP `genkgo/camt`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Iban {
    normalized: String,
}

impl Iban {
    /// Parses, validates, and normalises an IBAN string.
    ///
    /// Like `Genkgo\Camt\Iban::__construct()`: a leading `IBAN` or `IIBAN` is dropped, separators
    /// such as spaces and dashes are removed, ASCII letters are uppercased, and the result must
    /// pass the registry, length, BBAN structure and mod-97 checks.
    ///
    /// # Errors
    ///
    /// Returns [`CamtError::InvalidIban`] if the country is not in the ISO 13616 registry,
    /// the length or BBAN character classes do not match, or the mod-97 checksum is invalid.
    pub fn parse(raw: &str) -> Result<Self, CamtError> {
        Self::parse_with(raw, None)
    }

    pub(crate) fn parse_with(raw: &str, config: Option<&crate::Config>) -> Result<Self, CamtError> {
        let normalized = normalize_iban(raw);
        let bytes = normalized.as_bytes();
        if bytes.len() < 15 || bytes.len() > 34 {
            return Err(CamtError::InvalidIban);
        }
        if !bytes[0].is_ascii_uppercase()
            || !bytes[1].is_ascii_uppercase()
            || !bytes[2].is_ascii_digit()
            || !bytes[3].is_ascii_digit()
        {
            return Err(CamtError::InvalidIban);
        }
        let country = &normalized[0..2];
        let (expected_len, bban_spec) = IBAN_REGISTRY
            .binary_search_by_key(&country, |&(cc, _, _)| cc)
            .ok()
            .map(|idx| {
                let (_, len, spec) = IBAN_REGISTRY[idx];
                (len, spec)
            })
            .or_else(|| {
                config?
                    .countries
                    .get(country)
                    .map(|spec| (4 + spec.len() / 3, spec.as_str()))
            })
            .ok_or(CamtError::InvalidIban)?;
        if bytes.len() != expected_len {
            return Err(CamtError::InvalidIban);
        }
        if !matches_bban_structure(&bytes[4..], bban_spec) {
            return Err(CamtError::InvalidIban);
        }
        if iban_mod97(bytes) != Some(1) {
            return Err(CamtError::InvalidIban);
        }
        Ok(Self { normalized })
    }

    /// Returns the normalised electronic IBAN string (`Genkgo\Camt\Iban::getIban()`).
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.normalized
    }

    /// Returns the two-letter ISO 3166-1 country code prefix.
    #[must_use]
    pub fn country_code(&self) -> &str {
        &self.normalized[0..2]
    }

    /// Returns the two check digits.
    #[must_use]
    pub fn check_digits(&self) -> &str {
        &self.normalized[2..4]
    }

    /// Returns the Basic Bank Account Number (BBAN) portion.
    #[must_use]
    pub fn bban(&self) -> &str {
        &self.normalized[4..]
    }

    /// Compares this IBAN with a raw IBAN string after normalisation (`Genkgo\Camt\Iban::equals()`),
    /// so a printed form with spaces or an `IBAN` prefix compares equal to the electronic form.
    #[must_use]
    pub fn equals(&self, other: &str) -> bool {
        normalize_iban(other) == self.normalized
    }
}

impl fmt::Display for Iban {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.normalized)
    }
}
