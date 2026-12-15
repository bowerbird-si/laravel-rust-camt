//! Reader configuration (`Genkgo\Camt\Config`).

use crate::format::MessageFormat;
use crate::limits::ParserLimits;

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
