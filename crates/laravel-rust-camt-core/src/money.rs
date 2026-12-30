//! Exact decimal monetary amounts (replacing `moneyphp/money` without floats).
//!
//! The amount syntax is the one `Money\Parser\DecimalMoneyParser` accepts: an optional minus sign,
//! digits, a decimal point and more digits, where the point and either group of digits may be
//! missing. A leading plus sign is not accepted, and a text needs a digit somewhere.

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
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Money {
    amount: i128,
    currency: String,
    subunit: u8,
}

impl Money {
    /// Constructs a [`Money`] value from exact minor units and an ISO 4217 currency code.
    ///
    /// As in PHP, the code is uppercased before it is looked up and stored.
    ///
    /// # Errors
    ///
    /// Returns [`CamtError::UnknownCurrency`] if `currency` is not a recognised ISO 4217 code.
    pub fn new(amount: i128, currency: impl Into<String>) -> Result<Self, CamtError> {
        let currency = currency.into().to_ascii_uppercase();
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
    /// instead of floating-point negation. The syntax is that of PHP's `DecimalMoneyParser`:
    /// an optional minus sign, then digits, a decimal point and more digits, where the point
    /// and either group of digits may be missing (`.5` and `1.` are amounts). PHP negates a
    /// debit through a float, which also lets `1e5` through there; this refuses it. The
    /// currency code is uppercased first, as `Money\Currency` does.
    ///
    /// # Errors
    ///
    /// Returns [`CamtError::InvalidMoney`] for a malformed or overflowing decimal string and
    /// [`CamtError::UnknownCurrency`] for an unrecognised currency, in that order.
    pub fn from_decimal(
        raw: &str,
        currency: &str,
        indicator: Option<CreditDebitIndicator>,
    ) -> Result<Self, CamtError> {
        Self::parse_with(raw, currency, indicator, None)
    }

    pub(crate) fn parse_with(
        raw: &str,
        currency: &str,
        indicator: Option<CreditDebitIndicator>,
        config: Option<&crate::Config>,
    ) -> Result<Self, CamtError> {
        let trimmed = crate::php::trim(raw);
        if trimmed.is_empty() {
            return Err(CamtError::InvalidMoney("empty amount".to_owned()));
        }

        let (mut negative, unsigned) = match trimmed.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, trimmed),
        };

        let (int_part, frac_part) = match unsigned.split_once('.') {
            Some((int_part, frac_part)) => (int_part, frac_part),
            None => (unsigned, ""),
        };

        // PHP's pattern `^(-)?(\d+)?\.?(\d+)?$`, with a digit in at least one of the two groups.
        if (int_part.is_empty() && frac_part.is_empty())
            || !int_part.bytes().all(|b| b.is_ascii_digit())
            || !frac_part.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(CamtError::InvalidMoney("not a decimal number".to_owned()));
        }

        let currency = currency.to_ascii_uppercase();
        let subunit = iso_currency_subunit(&currency)
            .or_else(|| config?.currencies.get(&currency).copied())
            .ok_or_else(|| CamtError::UnknownCurrency(currency.clone()))?;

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
            currency,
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
