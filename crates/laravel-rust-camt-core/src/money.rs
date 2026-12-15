//! Exact decimal monetary amounts (replacing `moneyphp/money` without floats).

use std::fmt;

use crate::currency::iso_currency_subunit;
use crate::error::CamtError;

/// ISO 20022 credit/debit indicator (`CdtDbtInd`).
///
/// Mirrors the `'CRDT'` / `'DBIT'` values used by `Genkgo\Camt\DTO\Entry`,
/// `Genkgo\Camt\DTO\EntryTransactionDetail`, and `Genkgo\Camt\Util\MoneyFactory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CreditDebitIndicator {
    /// Credit (`CRDT`, positive amount).
    Credit,
    /// Debit (`DBIT`, negative amount).
    Debit,
}

impl CreditDebitIndicator {
    /// Parses `"CRDT"` or `"DBIT"` into a [`CreditDebitIndicator`].
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "CRDT" => Some(Self::Credit),
            "DBIT" => Some(Self::Debit),
            _ => None,
        }
    }

    /// Returns the ISO 20022 four-character code (`"CRDT"` or `"DBIT"`).
    #[must_use]
    pub fn as_code(self) -> &'static str {
        match self {
            Self::Credit => "CRDT",
            Self::Debit => "DBIT",
        }
    }
}

impl fmt::Display for CreditDebitIndicator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_code())
    }
}

/// Exact monetary amount in minor units for an ISO 4217 currency.
///
/// Replaces `Money\Money` and `Genkgo\Camt\Util\MoneyFactory` from PHP `genkgo/camt`
/// using exact integer arithmetic (`i128`) with zero floating-point operations.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Money {
    amount: i128,
    currency: String,
    subunit: u8,
}

impl Money {
    /// Constructs a [`Money`] value from exact minor units and an ISO 4217 currency code.
    ///
    /// # Errors
    ///
    /// Returns [`CamtError::UnknownCurrency`] if `currency` is not a recognised ISO 4217 code.
    pub fn new(amount: i128, currency: impl Into<String>) -> Result<Self, CamtError> {
        let currency = currency.into();
        let subunit =
            iso_currency_subunit(&currency).ok_or_else(|| CamtError::UnknownCurrency(currency.clone()))?;
        Ok(Self {
            amount,
            currency,
            subunit,
        })
    }

    /// Parses an exact decimal string (for example `"27.50"` or `"12.34500"`) for `currency`,
    /// negating the result when `indicator` is [`CreditDebitIndicator::Debit`].
    ///
    /// Equivalent to `Genkgo\Camt\Util\MoneyFactory::create()`, using exact decimal integer
    /// arithmetic and half-away-from-zero rounding to the currency's ISO 4217 subunit scale
    /// instead of floating-point negation.
    ///
    /// # Errors
    ///
    /// Returns [`CamtError::UnknownCurrency`] for unrecognised currencies or
    /// [`CamtError::InvalidMoney`] for malformed or overflowing decimal strings.
    pub fn from_decimal(
        raw: &str,
        currency: &str,
        indicator: Option<CreditDebitIndicator>,
    ) -> Result<Self, CamtError> {
        let subunit =
            iso_currency_subunit(currency).ok_or_else(|| CamtError::UnknownCurrency(currency.to_owned()))?;

        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(CamtError::InvalidMoney("empty amount".to_owned()));
        }

        let (mut negative, unsigned) = if let Some(rest) = trimmed.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = trimmed.strip_prefix('+') {
            (false, rest)
        } else {
            (false, trimmed)
        };

        if unsigned.is_empty() {
            return Err(CamtError::InvalidMoney("missing digits".to_owned()));
        }

        let (int_part, frac_part) = match unsigned.split_once('.') {
            Some((i, f)) => {
                if f.contains('.') {
                    return Err(CamtError::InvalidMoney("multiple decimal points".to_owned()));
                }
                (i, f)
            }
            None => (unsigned, ""),
        };

        if int_part.is_empty() && frac_part.is_empty() {
            return Err(CamtError::InvalidMoney("missing digits".to_owned()));
        }
        if !int_part.bytes().all(|b| b.is_ascii_digit()) || !frac_part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(CamtError::InvalidMoney("non-digit character".to_owned()));
        }

        let mut magnitude: u128 = 0;
        for b in int_part.bytes() {
            let digit = u128::from(b - b'0');
            magnitude = magnitude
                .checked_mul(10)
                .and_then(|v| v.checked_add(digit))
                .ok_or_else(|| CamtError::InvalidMoney("amount overflow".to_owned()))?;
        }

        let sub = usize::from(subunit);
        let frac_bytes = frac_part.as_bytes();
        for idx in 0..sub {
            let digit = if idx < frac_bytes.len() {
                u128::from(frac_bytes[idx] - b'0')
            } else {
                0
            };
            magnitude = magnitude
                .checked_mul(10)
                .and_then(|v| v.checked_add(digit))
                .ok_or_else(|| CamtError::InvalidMoney("amount overflow".to_owned()))?;
        }

        // Half-away-from-zero rounding on any extra fractional digits beyond the currency's subunit.
        if frac_bytes.len() > sub && frac_bytes[sub] >= b'5' {
            magnitude = magnitude
                .checked_add(1)
                .ok_or_else(|| CamtError::InvalidMoney("amount overflow".to_owned()))?;
        }

        if indicator == Some(CreditDebitIndicator::Debit) {
            negative = !negative;
        }

        let signed = if magnitude == 0 {
            0i128
        } else if negative {
            let max_neg = (i128::MAX as u128) + 1;
            if magnitude > max_neg {
                return Err(CamtError::InvalidMoney("amount overflow".to_owned()));
            }
            if magnitude == max_neg {
                i128::MIN
            } else {
                -(magnitude as i128)
            }
        } else {
            i128::try_from(magnitude).map_err(|_| CamtError::InvalidMoney("amount overflow".to_owned()))?
        };

        Ok(Self {
            amount: signed,
            currency: currency.to_owned(),
            subunit,
        })
    }

    /// Returns the signed minor-unit integer amount (for example `-2750` for `-27.50 EUR`).
    #[must_use]
    pub fn amount(&self) -> i128 {
        self.amount
    }

    /// Returns the minor-unit amount as a base-10 string, matching `Money::getAmount()` in PHP.
    #[must_use]
    pub fn amount_string(&self) -> String {
        self.amount.to_string()
    }

    /// Returns the uppercase three-letter ISO 4217 currency code.
    #[must_use]
    pub fn currency(&self) -> &str {
        &self.currency
    }

    /// Returns the number of decimal subunit places for this currency (`0`, `2`, `3`, or `4`).
    #[must_use]
    pub fn subunit(&self) -> u8 {
        self.subunit
    }

    /// Returns `true` when the amount is zero.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.amount == 0
    }

    /// Returns `true` when the amount is strictly positive.
    #[must_use]
    pub fn is_positive(&self) -> bool {
        self.amount > 0
    }

    /// Returns `true` when the amount is strictly negative.
    #[must_use]
    pub fn is_negative(&self) -> bool {
        self.amount < 0
    }

    /// Formats the amount as an exact decimal string without the currency code
    /// (for example `"-27.50"`, `"100"`, or `"1.234"`).
    #[must_use]
    pub fn format_decimal(&self) -> String {
        let sign = if self.amount < 0 { "-" } else { "" };
        let abs = self.amount.unsigned_abs();
        let sub = usize::from(self.subunit);
        if sub == 0 {
            return format!("{sign}{abs}");
        }
        let scale = 10u128.pow(u32::from(self.subunit));
        let whole = abs / scale;
        let frac = abs % scale;
        format!("{sign}{whole}.{frac:0sub$}")
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.format_decimal(), self.currency)
    }
}
