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
        if !(1..=12).contains(&month) {
            return Err(CamtError::InvalidDate(format!("invalid month {month}")));
        }
        let max_day = days_in_month(year, month);
        if day == 0 || day > max_day {
            return Err(CamtError::InvalidDate(format!(
                "invalid day {day} for {year:04}-{month:02}"
            )));
        }
        if hour > 23 || minute > 59 || second > 59 || nanosecond >= 1_000_000_000 {
            return Err(CamtError::InvalidDate(format!(
                "invalid time {hour:02}:{minute:02}:{second:02}"
            )));
        }
        if !(-86_399..=86_399).contains(&offset_seconds) {
            return Err(CamtError::InvalidDate(format!(
                "invalid UTC offset {offset_seconds}s"
            )));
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

/// Parses ISO 8601 `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM:SS[.fff][Z|±HH:MM]` values.
fn parse_iso8601(input: &str) -> Result<CamtDateTime, CamtError> {
    let s = input.trim();
    let bytes = s.as_bytes();
    if bytes.len() < 10 {
        return Err(invalid_date());
    }
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(invalid_date());
    }

    let year = parse_digits_i32(&s[0..4])?;
    let month = parse_digits_u8(&s[5..7])?;
    let day = parse_digits_u8(&s[8..10])?;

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

    let hour = parse_digits_u8(&rest[0..2])?;
    let minute = parse_digits_u8(&rest[3..5])?;
    let second = parse_digits_u8(&rest[6..8])?;

    let mut pos = 8usize;
    let mut nanosecond = 0u32;

    if pos < rbytes.len() && (rbytes[pos] == b'.' || rbytes[pos] == b',') {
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

    CamtDateTime::new(year, month, day, hour, minute, second, nanosecond, offset)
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
                if vi + 4 > vbytes.len() {
                    return Err(invalid_date());
                }
                year = Some(parse_digits_i32(&value[vi..vi + 4])?);
                vi += 4;
            }
            b'm' => {
                if vi + 2 > vbytes.len() {
                    return Err(invalid_date());
                }
                month = Some(parse_digits_u8(&value[vi..vi + 2])?);
                vi += 2;
            }
            b'd' => {
                if vi + 2 > vbytes.len() {
                    return Err(invalid_date());
                }
                day = Some(parse_digits_u8(&value[vi..vi + 2])?);
                vi += 2;
            }
            b'H' => {
                if vi + 2 > vbytes.len() {
                    return Err(invalid_date());
                }
                hour = parse_digits_u8(&value[vi..vi + 2])?;
                vi += 2;
            }
            b'i' => {
                if vi + 2 > vbytes.len() {
                    return Err(invalid_date());
                }
                minute = parse_digits_u8(&value[vi..vi + 2])?;
                vi += 2;
            }
            b's' => {
                if vi + 2 > vbytes.len() {
                    return Err(invalid_date());
                }
                second = parse_digits_u8(&value[vi..vi + 2])?;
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
    let (h, m) = if bytes.len() == 6 && bytes[3] == b':' {
        (parse_digits_u8(&raw[1..3])?, parse_digits_u8(&raw[4..6])?)
    } else if bytes.len() == 5 {
        (parse_digits_u8(&raw[1..3])?, parse_digits_u8(&raw[3..5])?)
    } else {
        return Err(invalid_date());
    };
    if h > 23 || m > 59 {
        return Err(invalid_date());
    }
    Ok(sign * (i32::from(h) * 3600 + i32::from(m) * 60))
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
