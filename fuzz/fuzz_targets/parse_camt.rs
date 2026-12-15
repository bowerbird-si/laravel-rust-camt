#![no_main]

use laravel_rust_camt_core::{Config, ParserLimits, Reader};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let limits = ParserLimits::new()
        .with_max_xml_bytes(64 * 1024)
        .with_max_depth(32)
        .with_max_elements(4_096);

    let mut strict = Reader::new(Config::default().with_limits(limits.clone()));
    let _ = strict.read_bytes(data);

    let mut lenient = Reader::new(
        Config::default()
            .with_xsd_validation(false)
            .with_limits(limits),
    );
    let _ = lenient.read_bytes(data);
});
