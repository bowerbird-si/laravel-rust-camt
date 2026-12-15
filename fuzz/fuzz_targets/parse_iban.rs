#![no_main]

use laravel_rust_camt_core::Iban;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        if let Ok(iban) = Iban::parse(s) {
            assert!(iban.equals(s));
            assert_eq!(iban.as_str().len(), 4 + iban.bban().len());
        }
    }
});
