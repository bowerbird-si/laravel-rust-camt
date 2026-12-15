#![no_main]

use laravel_rust_camt_core::{CreditDebitIndicator, DateDecoder, Money};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        for ccy in ["EUR", "JPY", "KWD", "CLF", "ZZZ"] {
            let _ = Money::from_decimal(s, ccy, None);
            let _ = Money::from_decimal(s, ccy, Some(CreditDebitIndicator::Credit));
            let _ = Money::from_decimal(s, ccy, Some(CreditDebitIndicator::Debit));
        }
        let _ = DateDecoder::new().decode(s);
    }
});
