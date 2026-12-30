//! Reader configuration (`Genkgo\Camt\Config`).

use crate::format::MessageFormat;
use crate::limits::ParserLimits;
use crate::{CamtError, CreditDebitIndicator, Iban, Money};
use std::collections::BTreeMap;

/// Configuration for [`crate::Reader`], mirroring `Genkgo\Camt\Config`.
///
/// [`Config::default()`] registers all 12 supported CAMT message formats (matching
/// `Config::getDefault()` in PHP), enables structural schema validation, and applies
/// default [`ParserLimits`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    message_formats: Vec<MessageFormat>,
    xsd_validation: bool,
    limits: ParserLimits,
    pub(crate) currencies: BTreeMap<String, u8>,
    pub(crate) countries: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self::get_default()
    }
}

impl Config {
    /// Creates an empty configuration with no registered message formats (`new Genkgo\Camt\Config()`).
    #[must_use]
    pub fn empty() -> Self {
        Self {
            message_formats: Vec::new(),
            xsd_validation: true,
            limits: ParserLimits::default(),
            currencies: BTreeMap::new(),
            countries: BTreeMap::new(),
        }
    }

    /// Returns the default configuration with all 12 CAMT message formats registered
    /// (`Genkgo\Camt\Config::getDefault()`).
    #[must_use]
    pub fn get_default() -> Self {
        Self {
            message_formats: MessageFormat::ALL.to_vec(),
            xsd_validation: true,
            limits: ParserLimits::default(),
            currencies: BTreeMap::new(),
            countries: BTreeMap::new(),
        }
    }

    /// Registers a supported [`MessageFormat`] (`Config::addMessageFormat()`).
    pub fn add_message_format(&mut self, format: MessageFormat) -> &mut Self {
        self.message_formats.push(format);
        self
    }

    /// Builder-style helper to register a supported [`MessageFormat`].
    #[must_use]
    pub fn with_message_format(mut self, format: MessageFormat) -> Self {
        self.message_formats.push(format);
        self
    }

    /// Replaces the registered message formats list.
    #[must_use]
    pub fn with_message_formats(mut self, formats: impl IntoIterator<Item = MessageFormat>) -> Self {
        self.message_formats = formats.into_iter().collect();
        self
    }

    /// Returns the registered message formats (`Config::getMessageFormats()`).
    #[must_use]
    pub fn message_formats(&self) -> &[MessageFormat] {
        &self.message_formats
    }

    /// Disables structural schema validation (`Config::disableXsdValidation()`).
    pub fn disable_xsd_validation(&mut self) -> &mut Self {
        self.xsd_validation = false;
        self
    }

    /// Builder-style toggle for structural schema validation.
    #[must_use]
    pub fn with_xsd_validation(mut self, enabled: bool) -> Self {
        self.xsd_validation = enabled;
        self
    }

    /// Returns whether structural schema validation is enabled (`Config::getXsdValidation()`).
    #[must_use]
    pub fn xsd_validation(&self) -> bool {
        self.xsd_validation
    }

    /// Sets custom resource limits for untrusted XML parsing.
    #[must_use]
    pub fn with_limits(mut self, limits: ParserLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Returns the active [`ParserLimits`].
    #[must_use]
    pub fn limits(&self) -> &ParserLimits {
        &self.limits
    }
}

impl Config {
    /// Adds a currency, for example `config.add_currency("ZZZ", 3)?`.
    ///
    /// # Errors
    /// Rejects built-in codes, codes other than three ASCII letters and scales above 38.
    pub fn add_currency(&mut self, code: &str, places: u8) -> Result<(), CamtError> {
        let code = code.to_ascii_uppercase();
        if code.len() != 3
            || !code.bytes().all(|b| b.is_ascii_uppercase())
            || places > 38
            || crate::iso_currency_subunit(&code).is_some()
        {
            return Err(CamtError::InvalidMoney(
                "invalid currency registration".to_owned(),
            ));
        }
        self.currencies.insert(code, places);
        Ok(())
    }

    /// Adds a country, for example `config.add_iban_country("ZZ", "aaaannnnnnnn")?`.
    /// Each BBAN position takes n for digits, a for letters or c for either.
    ///
    /// # Errors
    /// Rejects built-in countries, invalid two-letter codes and patterns outside 11–30 positions.
    pub fn add_iban_country(&mut self, code: &str, pattern: &str) -> Result<(), CamtError> {
        let code = code.to_ascii_uppercase();
        if code.len() != 2
            || !code.bytes().all(|b| b.is_ascii_uppercase())
            || crate::iban::IBAN_REGISTRY.iter().any(|row| row.0 == code)
            || !(11..=30).contains(&pattern.len())
            || !pattern.bytes().all(|b| matches!(b, b'n' | b'a' | b'c'))
        {
            return Err(CamtError::InvalidIban);
        }
        let mut spec = String::new();
        for ch in pattern.chars() {
            spec.push_str("1!");
            spec.push(ch);
        }
        self.countries.insert(code, spec);
        Ok(())
    }

    // XML Schema decimal permits a leading plus. Keep the standalone PHP syntax unchanged.
    pub(crate) fn xml_money(
        &self,
        raw: &str,
        currency: &str,
        indicator: Option<CreditDebitIndicator>,
    ) -> Result<Money, CamtError> {
        let s = crate::php::trim(raw);
        let decimal = s
            .strip_prefix('+')
            .filter(|v| v.starts_with(|c: char| c.is_ascii_digit() || c == '.'))
            .unwrap_or(s);
        self.parse_money(decimal, currency, indicator)
    }

    /// Like [`Money::from_decimal`] with the extra currencies, e.g. `config.parse_money("1","ZZZ",None)?`.
    ///
    /// # Errors
    /// Returns the same errors as [`Money::from_decimal`].
    pub fn parse_money(
        &self,
        raw: &str,
        currency: &str,
        indicator: Option<CreditDebitIndicator>,
    ) -> Result<Money, CamtError> {
        Money::parse_with(raw, currency, indicator, Some(self))
    }

    /// Like [`Iban::parse`] with the extra countries, e.g. `config.parse_iban(raw)?`.
    ///
    /// # Errors
    /// Returns [`CamtError::InvalidIban`] for an invalid account.
    pub fn parse_iban(&self, raw: &str) -> Result<Iban, CamtError> {
        Iban::parse_with(raw, Some(self))
    }
}
