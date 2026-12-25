//! ISO 8601 date and date-time representation and decoder (`Genkgo\Camt\Decoder\Date`).

use std::fmt;

use crate::error::CamtError;

/// A calendar date and time with a fixed UTC offset.
///
/// Mirrors PHP's `DateTimeImmutable` values produced by `Genkgo\Camt\Decoder\Date`
/// without exposing a third-party date crate in the public API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CamtDateTime {
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    nanosecond: u32,
    offset_seconds: i32,
}

impl CamtDateTime {
    /// Constructs a validated [`CamtDateTime`].
    ///
    /// # Errors
    ///
    /// Returns [`CamtError::InvalidDate`] if any date, time, or offset field is out of range.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
        nanosecond: u32,
        offset_seconds: i32,
    ) -> Result<Self, CamtError> {
        // The messages name the field only: a date from a statement is personal data.
        if !(1..=12).contains(&month) {
            return Err(CamtError::InvalidDate("month out of range".to_owned()));
        }
        let max_day = days_in_month(year, month);
        if day == 0 || day > max_day {
            return Err(CamtError::InvalidDate(
                "day out of range for the month".to_owned(),
            ));
        }
        if hour > 23 || minute > 59 || second > 59 || nanosecond >= 1_000_000_000 {
            return Err(CamtError::InvalidDate("time out of range".to_owned()));
        }
        if !(-86_399..=86_399).contains(&offset_seconds) {
            return Err(CamtError::InvalidDate("UTC offset out of range".to_owned()));
        }
        Ok(Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            nanosecond,
            offset_seconds,
        })
    }

    /// Returns the calendar year.
    #[must_use]
    pub fn year(self) -> i32 {
        self.year
    }

    /// Returns the month (`1..=12`).
    #[must_use]
    pub fn month(self) -> u8 {
        self.month
    }

    /// Returns the day of month (`1..=31`).
    #[must_use]
    pub fn day(self) -> u8 {
        self.day
    }

    /// Returns the hour (`0..=23`).
    #[must_use]
    pub fn hour(self) -> u8 {
        self.hour
    }

    /// Returns the minute (`0..=59`).
    #[must_use]
    pub fn minute(self) -> u8 {
        self.minute
    }

    /// Returns the second (`0..=59`).
    #[must_use]
    pub fn second(self) -> u8 {
        self.second
    }

    /// Returns the fractional nanoseconds (`0..1_000_000_000`).
    #[must_use]
    pub fn nanosecond(self) -> u32 {
        self.nanosecond
    }

    /// Returns the fixed UTC offset in seconds (for example `7200` for `+02:00`).
    #[must_use]
    pub fn offset_seconds(self) -> i32 {
        self.offset_seconds
    }

    /// Formats as an RFC 3339 / ISO 8601 string with explicit `±HH:MM` offset,
    /// matching PHP's `DateTimeInterface::ATOM` (`Y-m-d\TH:i:sP`).
    #[must_use]
    pub fn to_rfc3339(self) -> String {
        let sign = if self.offset_seconds < 0 { '-' } else { '+' };
        let abs = self.offset_seconds.unsigned_abs();
        let off_h = abs / 3600;
        let off_m = (abs % 3600) / 60;
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{}{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second, sign, off_h, off_m
        )
    }

    /// Formats the calendar date portion as `YYYY-MM-DD`.
    #[must_use]
    pub fn to_date_string(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Display for CamtDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_rfc3339())
    }
}

/// Decodes ISO 20022 date and date-time values (`Genkgo\Camt\Decoder\Date`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DateDecoder {
    format: Option<String>,
}

impl DateDecoder {
    /// Creates a default ISO 8601 date/date-time decoder (`new Genkgo\Camt\Decoder\Date()`).
    #[must_use]
    pub fn new() -> Self {
        Self { format: None }
    }

    /// Creates a decoder using a PHP `DateTimeImmutable::createFromFormat()`-style format string
    /// (`Genkgo\Camt\Decoder\Date::fromFormat()`).
    ///
    /// Supports PHP format specifiers commonly used in CAMT files: `!` (reset omitted fields to
    /// midnight UTC), `Y` (4-digit year), `m` (2-digit month), `d` (2-digit day), `H` (2-digit hour),
    /// `i` (2-digit minute), `s` (2-digit second), `P` (`±HH:MM` or `Z` offset), and literal separators.
    #[must_use]
    pub fn from_format(format: impl Into<String>) -> Self {
        Self {
            format: Some(format.into()),
        }
    }

    /// Decodes `value` into a [`CamtDateTime`].
    ///
    /// # Errors
    ///
    /// Returns [`CamtError::InvalidMessage`] when `value` is empty (matching PHP's
    /// `InvalidMessageException`), or [`CamtError::InvalidDate`] when `value` cannot be parsed.
    pub fn decode(&self, value: &str) -> Result<CamtDateTime, CamtError> {
        if value.is_empty() {
            return Err(CamtError::InvalidMessage(
                "cannot decode empty string as a date".to_owned(),
            ));
        }

        if let Some(fmt_str) = &self.format {
            parse_with_format(fmt_str, value)
        } else {
            parse_iso8601(value)
        }
    }
}

fn invalid_date() -> CamtError {
    CamtError::InvalidDate("malformed date or date-time".to_owned())
}

/// Parses ISO 8601 `YYYY-MM-DD`, `YYYY-MM-DD[Z|±HH:MM]`, and
/// `YYYY-MM-DD[T|t| ]HH:MM:SS[.fff][Z|z|±HH:MM|±HHMM]` values. The characters PHP's date parser
/// skips around a value are ignored; a comma before the fraction is not accepted, as PHP's is not.
fn parse_iso8601(input: &str) -> Result<CamtDateTime, CamtError> {
    let s = crate::php::date_trim(input);
    let bytes = s.as_bytes();
    if bytes.len() < 10 {
        return Err(invalid_date());
    }
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(invalid_date());
    }

    let year = parse_digits_i32(digits(s, 0..4)?)?;
    let month = parse_digits_u8(digits(s, 5..7)?)?;
    let day = parse_digits_u8(digits(s, 8..10)?)?;

    if bytes.len() == 10 {
        return CamtDateTime::new(year, month, day, 0, 0, 0, 0, 0);
    }

    // Optional date-only with timezone offset (e.g. `2026-06-15Z` or `2026-06-15+02:00`)
    if matches!(bytes[10], b'Z' | b'z' | b'+' | b'-') {
        let offset = parse_offset(&s[10..])?;
        return CamtDateTime::new(year, month, day, 0, 0, 0, 0, offset);
    }

    if !matches!(bytes[10], b'T' | b't' | b' ') {
        return Err(invalid_date());
    }

    let rest = &s[11..];
    let rbytes = rest.as_bytes();
    if rbytes.len() < 8 || rbytes[2] != b':' || rbytes[5] != b':' {
        return Err(invalid_date());
    }

    let hour = parse_digits_u8(digits(rest, 0..2)?)?;
    let minute = parse_digits_u8(digits(rest, 3..5)?)?;
    let second = parse_digits_u8(digits(rest, 6..8)?)?;

    let mut pos = 8usize;
    let mut nanosecond = 0u32;

    if pos < rbytes.len() && rbytes[pos] == b'.' {
        pos += 1;
        let frac_start = pos;
        while pos < rbytes.len() && rbytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == frac_start {
            return Err(invalid_date());
        }
        let frac = &rest[frac_start..pos];
        let mut nano: u32 = 0;
        let mut mul: u32 = 100_000_000;
        for b in frac.bytes().take(9) {
            nano += u32::from(b - b'0') * mul;
            mul /= 10;
        }
        nanosecond = nano;
    }

    let offset = if pos == rbytes.len() {
        0
    } else {
        parse_offset(&rest[pos..])?
    };

    let (year, month, day, hour, minute, second) = carry_overflow(year, month, day, hour, minute, second);
    CamtDateTime::new(year, month, day, hour, minute, second, nanosecond, offset)
}

/// Places the leap second (`:60`, at any minute) and the hour `24` that XML Schema allows at the
/// moment they name, as PHP's date parser does: `12:34:60` is the first second of `12:35` and
/// `24:00:00` the midnight that starts the next day. PHP reads an hour up to 24, a minute up to 59
/// and a second up to 60, whatever the other fields hold (`24:30:00` and `12:34:60` are times;
/// `25:00:00`, `12:60:00` and `12:34:61` are not). A field beyond its bound, and an impossible
/// day, is left as it is for [`CamtDateTime::new`] to refuse.
fn carry_overflow(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> (i32, u8, u8, u8, u8, u8) {
    if (hour != 24 && second != 60)
        || hour > 24
        || minute > 59
        || second > 60
        || day > days_in_month(year, month)
    {
        return (year, month, day, hour, minute, second);
    }
    let mut within_day = i64::from(hour) * 3_600 + i64::from(minute) * 60 + i64::from(second);
    let (year, month, day) = if within_day < 86_400 {
        (year, month, day)
    } else {
        within_day -= 86_400;
        civil_from_days(days_from_civil(year, month, day) + 1)
    };
    (
        year,
        month,
        day,
        (within_day / 3_600) as u8,
        (within_day / 60 % 60) as u8,
        (within_day % 60) as u8,
    )
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let year = i64::from(if month <= 2 { year.saturating_sub(1) } else { year });
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let day_of_year =
        (153 * i64::from(if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The proleptic Gregorian date of a count of days since 1970-01-01 (`civil_from_days`).
fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_pointer = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_pointer + 2) / 5 + 1) as u8;
    let month = if month_pointer < 10 {
        month_pointer + 3
    } else {
        month_pointer - 9
    } as u8;
    ((year + i64::from(month <= 2)) as i32, month, day)
}

fn parse_with_format(format: &str, value: &str) -> Result<CamtDateTime, CamtError> {
    let mut year: Option<i32> = None;
    let mut month: Option<u8> = None;
    let mut day: Option<u8> = None;
    let mut hour: u8 = 0;
    let mut minute: u8 = 0;
    let mut second: u8 = 0;
    let mut offset: i32 = 0;

    let fbytes = format.as_bytes();
    let vbytes = value.as_bytes();
    let mut fi = 0usize;
    let mut vi = 0usize;

    while fi < fbytes.len() {
        let f = fbytes[fi];
        fi += 1;
        match f {
            b'!' | b'|' => {
                // PHP resets unspecified components to Unix epoch / zero time.
            }
            b'\\' => {
                if fi >= fbytes.len() || vi >= vbytes.len() || vbytes[vi] != fbytes[fi] {
                    return Err(invalid_date());
                }
                fi += 1;
                vi += 1;
            }
            b'Y' => {
                year = Some(parse_digits_i32(digits(value, vi..vi + 4)?)?);
                vi += 4;
            }
            b'm' => {
                month = Some(parse_digits_u8(digits(value, vi..vi + 2)?)?);
                vi += 2;
            }
            b'd' => {
                day = Some(parse_digits_u8(digits(value, vi..vi + 2)?)?);
                vi += 2;
            }
            b'H' => {
                hour = parse_digits_u8(digits(value, vi..vi + 2)?)?;
                vi += 2;
            }
            b'i' => {
                minute = parse_digits_u8(digits(value, vi..vi + 2)?)?;
                vi += 2;
            }
            b's' => {
                second = parse_digits_u8(digits(value, vi..vi + 2)?)?;
                vi += 2;
            }
            b'P' => {
                let remaining = &value[vi..];
                offset = parse_offset(remaining)?;
                vi = vbytes.len();
            }
            lit => {
                if vi >= vbytes.len() || vbytes[vi] != lit {
                    return Err(invalid_date());
                }
                vi += 1;
            }
        }
    }

    if vi != vbytes.len() {
        return Err(invalid_date());
    }

    let y = year.unwrap_or(1970);
    let m = month.unwrap_or(1);
    let d = day.unwrap_or(1);
    CamtDateTime::new(y, m, d, hour, minute, second, 0, offset)
}

fn parse_offset(raw: &str) -> Result<i32, CamtError> {
    if raw == "Z" || raw == "z" {
        return Ok(0);
    }
    let bytes = raw.as_bytes();
    let sign = match bytes.first().copied() {
        Some(b'+') => 1i32,
        Some(b'-') => -1i32,
        _ => return Err(invalid_date()),
    };
    // Every range is read through `digits`, which refuses one that ends inside a character.
    let (h, m) = if bytes.len() == 6 && bytes[3] == b':' {
        (
            parse_digits_u8(digits(raw, 1..3)?)?,
            parse_digits_u8(digits(raw, 4..6)?)?,
        )
    } else if bytes.len() == 5 {
        (
            parse_digits_u8(digits(raw, 1..3)?)?,
            parse_digits_u8(digits(raw, 3..5)?)?,
        )
    } else {
        return Err(invalid_date());
    };
    if h > 23 || m > 59 {
        return Err(invalid_date());
    }
    Ok(sign * (i32::from(h) * 3600 + i32::from(m) * 60))
}

/// Returns the part of `value` in `range`, or the invalid-date error when the range lies outside
/// `value` or does not end between characters (input is untrusted and may hold any UTF-8).
fn digits(value: &str, range: std::ops::Range<usize>) -> Result<&str, CamtError> {
    value.get(range).ok_or_else(invalid_date)
}

fn parse_digits_i32(slice: &str) -> Result<i32, CamtError> {
    if !slice.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid_date());
    }
    slice.parse::<i32>().map_err(|_| invalid_date())
}

fn parse_digits_u8(slice: &str) -> Result<u8, CamtError> {
    if !slice.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid_date());
    }
    slice.parse::<u8>().map_err(|_| invalid_date())
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}
