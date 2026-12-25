//! Synthetic-data scan test: fails if any file in fixtures, tests, examples, fuzz corpora,
//! docs, or README contains a checksum-valid IBAN, a checksum-valid Belgian enterprise/VAT
//! number, or a non-example email address.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if matches!(
            name_str.as_ref(),
            ".git" | "target" | "vendor" | "node_modules" | "composer.lock" | "Cargo.lock"
        ) {
            continue;
        }
        if path.is_dir() {
            collect_files(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

/// Whether `bytes` starts with `prefix`, ASCII letter case aside.
trait StartsWithNoCase {
    fn starts_with_no_case(&self, prefix: &[u8]) -> bool;
}

impl StartsWithNoCase for [u8] {
    fn starts_with_no_case(&self, prefix: &[u8]) -> bool {
        self.len() >= prefix.len() && self[..prefix.len()].eq_ignore_ascii_case(prefix)
    }
}

/// Checks whether a candidate string is a checksum-valid ISO 13616 IBAN.
fn is_checksum_valid_iban(candidate: &str) -> bool {
    laravel_rust_camt_core::Iban::parse(candidate).is_ok()
}

/// Checks whether a 10-digit Belgian enterprise number (`0XXXXXXXXX` or `1XXXXXXXXX`) passes mod-97.
fn is_checksum_valid_be_enterprise(digits: &str) -> bool {
    let b = digits.as_bytes();
    if b.len() != 10 || !b.iter().all(u8::is_ascii_digit) {
        return false;
    }
    if b[0] != b'0' && b[0] != b'1' {
        return false;
    }
    let Ok(base) = digits[..8].parse::<u64>() else {
        return false;
    };
    let Ok(check) = digits[8..10].parse::<u64>() else {
        return false;
    };
    97 - (base % 97) == check
}

fn scan_content(rel: &str, content: &str, violations: &mut Vec<String>) {
    // 1. Scan alphanumeric tokens for checksum-valid IBANs and BE VAT/enterprise numbers.
    let bytes = content.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphanumeric() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let token = &content[start..i];

            if token.len() >= 15 && token.len() <= 34 && is_checksum_valid_iban(token) {
                violations.push(format!("{rel}: checksum-valid IBAN `{token}`"));
            }

            if let Some(rest) = token.strip_prefix("BE")
                && rest.len() == 10
                && is_checksum_valid_be_enterprise(rest)
            {
                violations.push(format!("{rel}: checksum-valid Belgian VAT `{token}`"));
            }

            if token.len() == 10 && is_checksum_valid_be_enterprise(token) {
                violations.push(format!(
                    "{rel}: checksum-valid Belgian enterprise number `{token}`"
                ));
            }
        } else {
            i += 1;
        }
    }

    // 2. Also scan printed forms: `Iban BE00 0000 0000 0000`, with dashes or dots. The parser drops a
    //    leading `IBAN`/`IIBAN` and every character that is not a letter or a digit, so any of
    //    these is a valid IBAN for it.
    for line in content.lines() {
        let mut idx = 0;
        let lb = line.as_bytes();
        while idx + 12 <= lb.len() {
            let starts_iban = lb[idx].is_ascii_uppercase()
                && lb[idx + 1].is_ascii_uppercase()
                && lb[idx + 2].is_ascii_digit()
                && lb[idx + 3].is_ascii_digit()
                && (idx == 0 || !lb[idx - 1].is_ascii_alphanumeric());
            let prefix = if lb[idx..].starts_with_no_case(b"iiban") {
                Some(5)
            } else if lb[idx..].starts_with_no_case(b"iban") {
                Some(4)
            } else {
                None
            };
            if starts_iban || prefix.is_some() {
                // What `Iban::parse` makes of the rest of the line.
                let mut compact = String::new();
                let mut j = idx + prefix.unwrap_or(0);
                while j < lb.len()
                    && (lb[j].is_ascii_alphanumeric() || lb[j] == b' ' || lb[j] == b'-' || lb[j] == b'.')
                {
                    if lb[j].is_ascii_alphanumeric() {
                        compact.push(lb[j].to_ascii_uppercase() as char);
                    }
                    j += 1;
                    if compact.len() >= 15 && is_checksum_valid_iban(&compact) {
                        violations.push(format!("{rel}: checksum-valid IBAN in printed form `{compact}`"));
                        break;
                    }
                    if compact.len() > 34 {
                        break;
                    }
                }
            }
            idx += 1;
        }
    }

    // 3. Scan for non-example email addresses.
    for token in content
        .split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '(' | ')' | ',' | ';'))
    {
        let Some((local, domain)) = token.split_once('@') else {
            continue;
        };
        // `crate@0.1` is an install command: the last label of a domain is never a number.
        let version = domain
            .rsplit('.')
            .next()
            .is_some_and(|label| label.bytes().all(|b| b.is_ascii_digit()));
        if version
            || local.is_empty()
            || domain.is_empty()
            || !domain.contains('.')
            || local.contains('/')
            || domain.contains('/')
            || domain.contains(':')
            || !local
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
            || !domain
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        {
            continue;
        }
        let lower = domain.to_ascii_lowercase();
        let allowed = lower == "example.com"
            || lower == "example.org"
            || lower == "example.net"
            || lower == "example.test"
            || lower.ends_with(".example.com")
            || lower.ends_with(".example.test")
            || lower == "users.noreply.github.com";
        if !allowed {
            violations.push(format!("{rel}: non-example email `{token}`"));
        }
    }
}

#[test]
fn repository_contains_only_synthetic_identifiers() {
    // Sanity-check the detectors: a valid IBAN is built here and never written down.
    let mut violations = Vec::new();
    let printed = format!("Iban be{}-0000.0000 0000", 98u32 - 44u32);
    scan_content("probe", &printed, &mut violations);
    assert_eq!(violations.len(), 1, "{violations:?}");
    violations.clear();
    scan_content("probe", "IBAN BE00 0000 0000 0000", &mut violations);
    scan_content(
        "probe",
        "IBAN validation and the IbanAccount type",
        &mut violations,
    );
    scan_content("probe", "cargo add laravel-rust-camt@0.1", &mut violations);
    assert!(violations.is_empty(), "{violations:?}");
    assert!(!is_checksum_valid_iban("BE00000000000000"));
    assert!(!is_checksum_valid_iban("NL00XXXX0000000000"));
    assert!(!is_checksum_valid_be_enterprise("0000000000"));
    assert!(!is_checksum_valid_be_enterprise("0000000001"));

    // Construct mathematically valid probes dynamically so no literal appears in source.
    let dynamic_valid_be = format!("00000000{}", 97u32);
    assert!(is_checksum_valid_be_enterprise(&dynamic_valid_be));
    let dynamic_valid_iban = format!("BE{}000000000000", 98u32 - 44u32);
    assert!(is_checksum_valid_iban(&dynamic_valid_iban));

    let root = repo_root();
    let mut files = Vec::new();
    for subdir in ["conformance", "crates", "docs", "design", "fuzz"] {
        let p = root.join(subdir);
        if p.exists() {
            collect_files(&p, &mut files);
        }
    }
    let readme = root.join("README.md");
    if readme.exists() {
        files.push(readme);
    }

    let mut violations = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        if rel.ends_with("/LICENSE") || rel.ends_with("/NOTICE") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        scan_content(&rel, &content, &mut violations);
    }

    assert!(
        violations.is_empty(),
        "synthetic data scan found real/checksum-valid identifiers:\n{}",
        violations.join("\n")
    );
}
