//! Rust port of `genkgo/camt`: parse ISO 20022 CAMT bank-to-customer XML messages
//! (`camt.052`, `camt.053`, and `camt.054`) in Laravel for Rust applications.
//!
//! Community package, not affiliated with Laravel.
//!
//! All framework-free parser types from [`laravel_rust_camt_core`] are re-exported at the
//! crate root. Register [`CamtServiceProvider`] to bind [`CamtConfig`] and a shared
//! [`CamtParser`] in the Laravel container, and use [`CamtParser::parse_upload`] to parse
//! uploaded bank XML files on Tokio's blocking pool.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

use std::io;
use std::path::Path;

use laravel::{
    config::{Config as LaravelConfig, Env},
    container::Registrar,
    foundation::ServiceProvider,
    http::UploadedFile,
};

pub use laravel_rust_camt_core::*;

/// Laravel application settings for the CAMT XML parser.
///
/// Mirrors configuring `Genkgo\Camt\Config` in PHP applications, adding bounded resource
/// limits ([`ParserLimits`]) for untrusted bank XML uploads.
///
/// ```
/// use laravel_rust_camt::{CamtConfig, ParserLimits};
///
/// let config = CamtConfig::default()
///     .with_xsd_validation(true)
///     .with_limits(ParserLimits::new().with_max_xml_bytes(4 * 1024 * 1024));
/// assert!(config.config.xsd_validation());
/// assert_eq!(config.config.limits().max_xml_bytes, 4 * 1024 * 1024);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CamtConfig {
    /// Core CAMT reader configuration (formats, schema validation, and parser limits).
    pub config: Config,
}

impl CamtConfig {
    /// Wraps a core [`Config`] for registration in Laravel's configuration store.
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self { config }
    }

    /// Reads optional CAMT parser settings from the Laravel [`Env`]. A variable that is absent
    /// leaves the default in place. A variable that is set to a value its type cannot hold
    /// (`CAMT_MAX_DEPTH=many`) is left at the default here, and Laravel reports it when the
    /// application starts, so a mistake does not run unnoticed.
    ///
    /// Recognised variables:
    /// - `CAMT_XSD_VALIDATION` (`true` / `false`)
    /// - `CAMT_MAX_XML_BYTES`
    /// - `CAMT_MAX_DEPTH`
    /// - `CAMT_MAX_ELEMENTS`
    /// - `CAMT_MAX_ENTRIES_PER_RECORD`
    /// - `CAMT_MAX_TOTAL_ENTRIES`
    #[must_use]
    pub fn from_env(env: &Env) -> Self {
        let mut core = Config::default();
        if let Some(enabled) = env.get::<bool>("CAMT_XSD_VALIDATION") {
            core = core.with_xsd_validation(enabled);
        }

        let mut limits = ParserLimits::default();
        if let Some(v) = env.get::<usize>("CAMT_MAX_XML_BYTES") {
            limits = limits.with_max_xml_bytes(v);
        }
        if let Some(v) = env.get::<usize>("CAMT_MAX_DEPTH") {
            limits = limits.with_max_depth(v);
        }
        if let Some(v) = env.get::<usize>("CAMT_MAX_ELEMENTS") {
            limits = limits.with_max_elements(v);
        }
        if let Some(v) = env.get::<usize>("CAMT_MAX_ENTRIES_PER_RECORD") {
            limits = limits.with_max_entries_per_record(v);
        }
        if let Some(v) = env.get::<usize>("CAMT_MAX_TOTAL_ENTRIES") {
            limits = limits.with_max_total_entries(v);
        }

        Self {
            config: core.with_limits(limits),
        }
    }

    /// Enables or disables structural ISO 20022 schema validation.
    #[must_use]
    pub fn with_xsd_validation(mut self, enabled: bool) -> Self {
        self.config = self.config.with_xsd_validation(enabled);
        self
    }

    /// Replaces the allowed [`MessageFormat`] set.
    #[must_use]
    pub fn with_message_formats(mut self, formats: impl IntoIterator<Item = MessageFormat>) -> Self {
        self.config = self.config.with_message_formats(formats);
        self
    }

    /// Sets custom [`ParserLimits`] for untrusted XML documents.
    #[must_use]
    pub fn with_limits(mut self, limits: ParserLimits) -> Self {
        self.config = self.config.with_limits(limits);
        self
    }
}

/// Thread-safe, container-managed CAMT parser service.
///
/// Construct directly with [`CamtParser::new`] or resolve from Laravel's service container
/// after registering [`CamtServiceProvider`]. Each parse call constructs an isolated
/// [`Reader`] from the shared [`Config`], so concurrent handlers can share `&CamtParser`.
#[derive(Clone, Debug, Default)]
pub struct CamtParser {
    config: Config,
}

impl CamtParser {
    /// Creates a new [`CamtParser`] using `config`.
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self { config }
    }

    /// Returns the active [`Config`].
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Creates a fresh core [`Reader`] configured with this parser's settings.
    #[must_use]
    pub fn reader(&self) -> Reader {
        Reader::new(self.config.clone())
    }

    /// Parses a CAMT XML string (`Genkgo\Camt\Reader::readString()`).
    ///
    /// # Errors
    ///
    /// Returns [`CamtError`] when parsing, validation, or resource limits fail.
    pub fn parse_string(&self, xml: &str) -> Result<Message, CamtError> {
        self.reader().read_string(xml)
    }

    /// Parses raw UTF-8 CAMT XML bytes.
    ///
    /// # Errors
    ///
    /// Returns [`CamtError`] when parsing, validation, or resource limits fail.
    pub fn parse_bytes(&self, xml: &[u8]) -> Result<Message, CamtError> {
        self.reader().read_bytes(xml)
    }

    /// Reads and parses a CAMT XML file from disk (`Genkgo\Camt\Reader::readFile()`).
    ///
    /// # Errors
    ///
    /// Returns [`CamtError`] when reading, size limits, parsing, or validation fail.
    pub fn parse_file(&self, path: impl AsRef<Path>) -> Result<Message, CamtError> {
        self.reader().read_file(path)
    }

    /// Parses a Laravel [`UploadedFile`] on Tokio's blocking thread pool.
    ///
    /// Checks `file.size()` against `ParserLimits::max_xml_bytes` before spawning blocking
    /// work and clones the [`UploadedFile`] handle so the temporary upload stays alive until
    /// parsing finishes.
    ///
    /// # Errors
    ///
    /// Returns [`CamtError::LimitExceeded`] if the upload exceeds `max_xml_bytes`,
    /// [`CamtError::Io`] if no Tokio runtime is active or the file cannot be read, or any
    /// parsing/validation error.
    pub async fn parse_upload(&self, file: &UploadedFile) -> Result<Message, CamtError> {
        let max_bytes = self.config.limits().max_xml_bytes;
        if file.size() > max_bytes as u64 {
            return Err(CamtError::LimitExceeded {
                limit: "max_xml_bytes",
                max: max_bytes,
            });
        }

        let runtime = tokio::runtime::Handle::try_current()
            .map_err(|e| CamtError::Io(io::Error::other(e.to_string())))?;
        let config = self.config.clone();
        let upload = file.clone();

        runtime
            .spawn_blocking(move || Reader::new(config).read_file(upload.path()))
            .await
            .map_err(|e| CamtError::Io(io::Error::other(e.to_string())))?
    }
}

/// Parses an uploaded CAMT XML file using `parser` on Tokio's blocking pool.
///
/// Convenience wrapper around [`CamtParser::parse_upload`].
///
/// # Errors
///
/// Returns [`CamtError`] under the same conditions as [`CamtParser::parse_upload`].
pub async fn parse_upload(parser: &CamtParser, file: &UploadedFile) -> Result<Message, CamtError> {
    parser.parse_upload(file).await
}

/// Registers [`CamtConfig`] and a shared [`CamtParser`] in Laravel's service container.
///
/// ```
/// use laravel::Application;
/// use laravel_rust_camt::{CamtConfig, CamtServiceProvider, ParserLimits};
///
/// let _app = Application::configure()
///     .with_providers(|providers| {
///         providers.add(CamtServiceProvider);
///     })
///     .with_config(|config, _| {
///         config.set(
///             CamtConfig::default()
///                 .with_limits(ParserLimits::new().with_max_xml_bytes(5 * 1024 * 1024)),
///         );
///     });
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct CamtServiceProvider;

impl ServiceProvider for CamtServiceProvider {
    fn config(&self, config: &mut LaravelConfig, env: &Env) {
        config.set(CamtConfig::from_env(env));
    }

    fn register(&self, app: &mut Registrar) {
        let camt_config = app.config().section::<CamtConfig>().config.clone();
        app.instance(CamtParser::new(camt_config));
    }
}

/// Returns the version of the `laravel-rust-camt` crate.
///
/// ```
/// assert_eq!(laravel_rust_camt::version(), env!("CARGO_PKG_VERSION"));
/// ```
#[must_use]
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
