//! The parts of java.time the parser uses: a local date and time (`LocalDateTime`), the
//! current local time from the C library, adding days, and the previous or next day of a
//! given weekday (`TemporalAdjusters.previous` and `next`).

//=======================================
/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
///
/// * `year` - the year
/// * `month` - the month, 1 to 12
/// * `day` - the day of the month
///
/// Returns the day number.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

//=======================================
/// The civil date of a day number.
///
/// * `days` - days since 1970-01-01
///
/// Returns (year, month, day).
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// A date and time without a time zone, as Java's LocalDateTime (to the second).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

#[repr(C)]
struct Tm {
    tm_sec: i32,
    tm_min: i32,
    tm_hour: i32,
    tm_mday: i32,
    tm_mon: i32,
    tm_year: i32,
    tm_wday: i32,
    tm_yday: i32,
    tm_isdst: i32,
    tm_gmtoff: i64,
    tm_zone: *const u8,
}

extern "C" {
    fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
}

impl LocalDateTime {
    //=======================================
    /// The local time of a moment, by the C library's time zone rules (TZ).
    ///
    /// * `epoch` - seconds since 1970-01-01T00:00Z
    ///
    /// Returns the local date and time.
    pub fn of_epoch(epoch: i64) -> LocalDateTime {
        let mut tm = Tm { tm_sec: 0, tm_min: 0, tm_hour: 0, tm_mday: 1, tm_mon: 0, tm_year: 70, tm_wday: 0, tm_yday: 0, tm_isdst: 0, tm_gmtoff: 0, tm_zone: std::ptr::null() };
        // SAFETY: localtime_r only writes the struct it is given
        let done = unsafe { !localtime_r(&epoch, &mut tm).is_null() };
        if !done {
            let days = epoch.div_euclid(86400);
            let secs = epoch.rem_euclid(86400);
            let (year, month, day) = civil_from_days(days);
            return LocalDateTime { year, month, day, hour: (secs / 3600) as u32, minute: (secs / 60 % 60) as u32, second: (secs % 60) as u32 };
        }
        LocalDateTime {
            year: tm.tm_year as i64 + 1900,
            month: tm.tm_mon as u32 + 1,
            day: tm.tm_mday as u32,
            hour: tm.tm_hour as u32,
            minute: tm.tm_min as u32,
            second: tm.tm_sec as u32,
        }
    }

    //=======================================
    /// The current local date and time, as Java's `LocalDateTime.now()`.
    ///
    /// Returns it.
    pub fn now() -> LocalDateTime {
        let epoch = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        LocalDateTime::of_epoch(epoch)
    }

    //=======================================
    /// Parse an ISO local date and time, as Java's `LocalDateTime.parse`:
    /// YYYY-MM-DDTHH:MM, optionally :SS and a fraction.
    ///
    /// * `text` - the text
    ///
    /// Returns the date and time, or an error message.
    pub fn parse(text: &str) -> Result<LocalDateTime, String> {
        let bad = || format!("Text '{}' could not be parsed", text);
        let (date, time) = text.split_once('T').ok_or_else(bad)?;
        let parts: Vec<&str> = date.split('-').collect();
        if parts.len() != 3 || parts[0].len() < 4 || parts[1].len() != 2 || parts[2].len() != 2 {
            return Err(bad());
        }
        let year: i64 = parts[0].parse().map_err(|_| bad())?;
        let month: u32 = parts[1].parse().map_err(|_| bad())?;
        let day: u32 = parts[2].parse().map_err(|_| bad())?;
        let fields: Vec<&str> = time.split(':').collect();
        if fields.len() < 2 || fields.len() > 3 || fields[0].len() != 2 || fields[1].len() != 2 {
            return Err(bad());
        }
        let hour: u32 = fields[0].parse().map_err(|_| bad())?;
        let minute: u32 = fields[1].parse().map_err(|_| bad())?;
        let second: u32 = if fields.len() == 3 {
            let whole = fields[2].split('.').next().unwrap_or("");
            if whole.len() != 2 {
                return Err(bad());
            }
            whole.parse().map_err(|_| bad())?
        } else {
            0
        };
        let max_day = days_in_month(year, month);
        if !(1..=12).contains(&month) || day < 1 || day > max_day || hour > 23 || minute > 59 || second > 59 {
            return Err(bad());
        }
        Ok(LocalDateTime { year, month, day, hour, minute, second })
    }

    //=======================================
    /// The date a number of days later (or earlier), at the same time.
    ///
    /// * `days` - the number of days
    ///
    /// Returns the new date and time.
    pub fn plus_days(&self, days: i64) -> LocalDateTime {
        let (year, month, day) = civil_from_days(days_from_civil(self.year, self.month, self.day) + days);
        LocalDateTime { year, month, day, ..*self }
    }

    //=======================================
    /// The day of the week, as Java's `DayOfWeek.getValue()`.
    ///
    /// Returns 1 for Monday to 7 for Sunday.
    pub fn day_of_week(&self) -> u32 {
        let days = days_from_civil(self.year, self.month, self.day);
        ((days + 3).rem_euclid(7) + 1) as u32
    }

    //=======================================
    /// The last day before this one that is a given weekday
    /// (`TemporalAdjusters.previous`).
    ///
    /// * `weekday` - 1 for Monday to 7 for Sunday
    ///
    /// Returns that day.
    pub fn previous(&self, weekday: u32) -> LocalDateTime {
        let diff = (self.day_of_week() as i64 - weekday as i64).rem_euclid(7);
        self.plus_days(-(if diff == 0 { 7 } else { diff }))
    }

    //=======================================
    /// The first day after this one that is a given weekday (`TemporalAdjusters.next`).
    ///
    /// * `weekday` - 1 for Monday to 7 for Sunday
    ///
    /// Returns that day.
    pub fn next(&self, weekday: u32) -> LocalDateTime {
        let diff = (weekday as i64 - self.day_of_week() as i64).rem_euclid(7);
        self.plus_days(if diff == 0 { 7 } else { diff })
    }
}

impl std::fmt::Display for LocalDateTime {
    //=======================================
    /// Format as Java's `LocalDateTime.toString()`: seconds only when they are not zero.
    ///
    /// * `f` - the formatter
    ///
    /// Returns the result of writing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}T{:02}:{:02}", self.year, self.month, self.day, self.hour, self.minute)?;
        if self.second != 0 {
            write!(f, ":{:02}", self.second)?;
        }
        Ok(())
    }
}

//=======================================
/// The number of days in a month.
///
/// * `year` - the year
/// * `month` - the month, 1 to 12
///
/// Returns the number of days (0 for a month out of range).
pub fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekdays_and_days() {
        let date = LocalDateTime::parse("2026-11-29T10:15").unwrap();
        assert_eq!(date.day_of_week(), 7);
        assert_eq!(date.plus_days(3).to_string(), "2026-12-02T10:15");
        assert_eq!(date.previous(7).to_string(), "2026-11-22T10:15");
        assert_eq!(date.next(1).to_string(), "2026-11-30T10:15");
        assert_eq!(civil_from_days(days_from_civil(2000, 2, 29)), (2000, 2, 29));
    }
}

//=======================================
/// The current time in seconds since 1970-01-01T00:00Z.
///
/// Returns the seconds.
pub fn epoch_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

//=======================================
/// A moment as local time with the zone's abbreviation, as Java's
/// `DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss z")` in the system zone.
///
/// * `epoch` - seconds since 1970-01-01T00:00Z
///
/// Returns the text.
pub fn format_zoned(epoch: i64) -> String {
    let mut tm = Tm { tm_sec: 0, tm_min: 0, tm_hour: 0, tm_mday: 1, tm_mon: 0, tm_year: 70, tm_wday: 0, tm_yday: 0, tm_isdst: 0, tm_gmtoff: 0, tm_zone: std::ptr::null() };
    // SAFETY: localtime_r only writes the struct it is given
    let done = unsafe { !localtime_r(&epoch, &mut tm).is_null() };
    let zone = if done && !tm.tm_zone.is_null() {
        // SAFETY: tm_zone points at a NUL-terminated abbreviation owned by the C library
        unsafe { std::ffi::CStr::from_ptr(tm.tm_zone as *const std::ffi::c_char) }.to_string_lossy().to_string()
    } else {
        "UTC".to_string()
    };
    let local = LocalDateTime::of_epoch(epoch);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02} {}", local.year, local.month, local.day, local.hour, local.minute, local.second, zone)
}

//=======================================
/// Parse an ISO instant, as Java's `Instant.parse`: YYYY-MM-DDTHH:MM[:SS[.fff]] then Z
/// or an offset.
///
/// * `text` - the text
///
/// Returns seconds since 1970-01-01T00:00Z, or None.
pub fn parse_instant(text: &str) -> Option<i64> {
    let text = text.trim();
    let (body, offset) = if let Some(rest) = text.strip_suffix('Z').or_else(|| text.strip_suffix('z')) {
        (rest, 0i64)
    } else {
        let cut = text.rfind(['+', '-']).filter(|&pos| pos > 10)?;
        let (hours, minutes) = text[cut + 1..].split_once(':').unwrap_or((&text[cut + 1..], "0"));
        let value = hours.parse::<i64>().ok()? * 3600 + minutes.parse::<i64>().ok()? * 60;
        (&text[..cut], if &text[cut..cut + 1] == "-" { -value } else { value })
    };
    let local = LocalDateTime::parse(body).ok()?;
    Some(days_from_civil(local.year, local.month, local.day) * 86400 + local.hour as i64 * 3600 + local.minute as i64 * 60 + local.second as i64 - offset)
}

//=======================================
/// A moment in UTC, as Java's `Instant.toString()` (to the second).
///
/// * `epoch` - seconds since 1970-01-01T00:00Z
///
/// Returns the text.
pub fn instant_string(epoch: i64) -> String {
    let days = epoch.div_euclid(86400);
    let secs = epoch.rem_euclid(86400);
    let (year, month, day) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", year, month, day, secs / 3600, secs / 60 % 60, secs % 60)
}
