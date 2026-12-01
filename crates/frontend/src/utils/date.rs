//! Shared civil date parsing and formatting helpers with leap-year validation
//! and named astronomical/calendar constants.

/// Number of days in a 400-year Gregorian cycle (era).
const ERA_DAYS: i64 = 146097;
/// Days between year 0000 and the Unix epoch (1970-01-01) in Gregorian civil calendar.
const DAYS_OFFSET_TO_UNIX_EPOCH: i64 = 719468;
/// Multiplier for the civil calendar month-to-day conversion polynomial.
const MONTH_POLYNOMIAL_MULTIPLIER: i64 = 153;
/// Offset for the civil calendar month polynomial rounding.
const MONTH_POLYNOMIAL_OFFSET: i64 = 2;
/// Divisor for the civil calendar month polynomial.
const MONTH_POLYNOMIAL_DIVISOR: i64 = 5;
/// Length of a standard Gregorian 400-year era.
const YEARS_PER_ERA: i64 = 400;

/// Represents a validated civil calendar date with computed day of week.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CivilDate {
    year: i32,
    month: u32,
    day: u32,
    weekday: &'static str,
    month_name: &'static str,
    days_since_epoch: i64,
}

/// Checks whether a given Gregorian year is a leap year.
fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Returns the number of days in a given Gregorian month (1-12), accounting for leap years.
fn days_in_month(year: i32, month: u32) -> Option<u32> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => {
            if is_leap_year(year) {
                Some(29)
            } else {
                Some(28)
            }
        }
        _ => None,
    }
}

/// Parses an ISO 8601 date string (YYYY-MM-DD) into a validated `CivilDate`.
/// Returns `None` if the format is invalid or if month/day boundaries are exceeded.
fn parse_civil_date(date_str: &str) -> Option<CivilDate> {
    let trimmed = date_str.trim();
    let parts: Vec<&str> = trimmed.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year = parts[0].parse::<i32>().ok()?;
    let month = parts[1].parse::<u32>().ok()?;
    let day = parts[2].parse::<u32>().ok()?;

    if day < 1 {
        return None;
    }
    let max_days = days_in_month(year, month)?;
    if day > max_days {
        return None;
    }

    let mut civil_year = year as i64;
    let month_value = month as i64;
    let day_value = day as i64;
    if month <= 2 {
        civil_year -= 1;
    }
    let era = civil_year.div_euclid(YEARS_PER_ERA);
    let year_of_era = civil_year.rem_euclid(YEARS_PER_ERA);
    let month_adjustment = if month > 2 {
        month_value - 3
    } else {
        month_value + 9
    };
    let day_of_year = (MONTH_POLYNOMIAL_MULTIPLIER * month_adjustment + MONTH_POLYNOMIAL_OFFSET)
        / MONTH_POLYNOMIAL_DIVISOR
        + day_value
        - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days_since_epoch = era * ERA_DAYS + day_of_era - DAYS_OFFSET_TO_UNIX_EPOCH;
    let day_of_week = (days_since_epoch + 4).rem_euclid(7);

    let weekday = match day_of_week {
        0 => "Sun",
        1 => "Mon",
        2 => "Tue",
        3 => "Wed",
        4 => "Thu",
        5 => "Fri",
        _ => "Sat",
    };

    let month_name = match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    };

    Some(CivilDate {
        year,
        month,
        day,
        weekday,
        month_name,
        days_since_epoch,
    })
}

/// Formats an upcoming drop date into a human-friendly drop string (e.g. "Drops Fri, 20 Nov").
pub fn format_upcoming_drop(air_date: &str) -> String {
    let trimmed = air_date.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with("Drops ") {
        return trimmed.to_string();
    }
    if let Some(civil_date) = parse_civil_date(trimmed) {
        format!(
            "Drops {}, {} {}",
            civil_date.weekday, civil_date.day, civil_date.month_name
        )
    } else {
        format!("Drops {trimmed}")
    }
}

/// Returns the current Unix timestamp in seconds.
fn current_epoch_seconds() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// Computes Unix epoch days since 1970-01-01 for a valid `(year, month, day)`.
fn civil_days_since_epoch(year: i32, month: u32, day: u32) -> i64 {
    let mut civil_year = year as i64;
    let month_value = month as i64;
    let day_value = day as i64;
    if month <= 2 {
        civil_year -= 1;
    }
    let era = civil_year.div_euclid(YEARS_PER_ERA);
    let year_of_era = civil_year.rem_euclid(YEARS_PER_ERA);
    let month_adjustment = if month > 2 {
        month_value - 3
    } else {
        month_value + 9
    };
    let day_of_year = (MONTH_POLYNOMIAL_MULTIPLIER * month_adjustment + MONTH_POLYNOMIAL_OFFSET)
        / MONTH_POLYNOMIAL_DIVISOR
        + day_value
        - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * ERA_DAYS + day_of_era - DAYS_OFFSET_TO_UNIX_EPOCH
}

/// Converts Unix epoch days since 1970-01-01 to Gregorian `(year, month, day)`.
fn civil_from_epoch_days(z: i64) -> (i32, u32, u32) {
    let z = z + DAYS_OFFSET_TO_UNIX_EPOCH;
    let era = if z >= 0 { z } else { z - 146_096 } / ERA_DAYS;
    let doe = (z - era * ERA_DAYS) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * YEARS_PER_ERA;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

/// Applies the `Europe/London` GMT/BST offset (+1h between last Sunday of March 01:00 UTC and
/// last Sunday of October 01:00 UTC) so calendar date comparisons match UK local time.
pub fn uk_local_epoch_seconds(utc_secs: u64) -> u64 {
    let (year, _, _) = civil_from_epoch_days((utc_secs / 86_400) as i64);
    let march31 = civil_days_since_epoch(year, 3, 31);
    let bst_start = ((march31 - (march31 + 4).rem_euclid(7)) as u64) * 86_400 + 3_600;
    let oct31 = civil_days_since_epoch(year, 10, 31);
    let bst_end = ((oct31 - (oct31 + 4).rem_euclid(7)) as u64) * 86_400 + 3_600;
    if utc_secs >= bst_start && utc_secs < bst_end {
        utc_secs + 3_600
    } else {
        utc_secs
    }
}

/// Checks whether a civil date string (YYYY-MM-DD) represents today or a date in the future
/// relative to the given number of days since the Unix epoch.
fn is_future_or_today_from(date_str: &str, current_days_since_epoch: i64) -> bool {
    let Some(target) = parse_civil_date(date_str) else {
        return false;
    };
    target.days_since_epoch >= current_days_since_epoch
}

/// Checks whether a civil date string (YYYY-MM-DD) represents a future date strictly after today
/// relative to the given number of days since the Unix epoch.
fn is_strictly_future_from(date_str: &str, current_days_since_epoch: i64) -> bool {
    let Some(target) = parse_civil_date(date_str) else {
        return false;
    };
    target.days_since_epoch > current_days_since_epoch
}

/// Checks whether a civil date string (YYYY-MM-DD) represents today or a future date
/// relative to the UK local calendar date (`Europe/London`).
pub fn is_future_or_today(date_str: &str) -> bool {
    let current_days = (uk_local_epoch_seconds(current_epoch_seconds()) / 86400) as i64;
    is_future_or_today_from(date_str, current_days)
}

/// Checks whether a civil date string (YYYY-MM-DD) represents a future date strictly after today
/// relative to the UK local calendar date (`Europe/London`).
pub fn is_strictly_future(date_str: &str) -> bool {
    let current_days = (uk_local_epoch_seconds(current_epoch_seconds()) / 86400) as i64;
    is_strictly_future_from(date_str, current_days)
}

/// Structured calendar-tile representation for an ISO `YYYY-MM-DD` date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarDateBadge {
    pub iso_date: String,
    pub weekday: String,
    pub day: String,
    pub month: String,
    pub relative_label: Option<String>,
}

fn calendar_date_badge_from(air_date: &str, current_days_since_epoch: i64) -> CalendarDateBadge {
    let trimmed = air_date.trim();
    if let Some(civil) = parse_civil_date(trimmed) {
        let delta = civil.days_since_epoch - current_days_since_epoch;
        let relative_label = match delta {
            0 => Some("Today".to_string()),
            1 => Some("Tomorrow".to_string()),
            _ => None,
        };
        CalendarDateBadge {
            iso_date: trimmed.to_string(),
            weekday: civil.weekday.to_string(),
            day: civil.day.to_string(),
            month: civil.month_name.to_string(),
            relative_label,
        }
    } else {
        CalendarDateBadge {
            iso_date: trimmed.to_string(),
            weekday: "TBA".to_string(),
            day: "—".to_string(),
            month: String::new(),
            relative_label: None,
        }
    }
}

/// Formats an ISO `YYYY-MM-DD` air date into a calendar tile badge with UK-local relative day label.
pub fn calendar_date_badge(air_date: &str) -> CalendarDateBadge {
    let current_days = (uk_local_epoch_seconds(current_epoch_seconds()) / 86_400) as i64;
    calendar_date_badge_from(air_date, current_days)
}

/// Formats the countdown / air date string for an upcoming next episode (e.g. "Airs Fri, 20 Nov (2026-11-20)").
pub fn format_next_episode_countdown(air_date: &str) -> String {
    let trimmed = air_date.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(civil_date) = parse_civil_date(trimmed) {
        format!(
            "Airs {}, {} {} ({trimmed})",
            civil_date.weekday, civil_date.day, civil_date.month_name
        )
    } else {
        format!("Airs {trimmed}")
    }
}

#[cfg(test)]
mod when_evaluating_civil_date_future_or_today {
    use super::*;

    #[test]
    fn bdd_evaluates_exact_today_and_relative_day_boundaries() {
        let Some(target) = parse_civil_date("2026-11-20") else {
            panic!("Expected valid test date");
        };
        let epoch_day = target.days_since_epoch;

        // Exact equality boundary ("today"): days_since_epoch == current_days_since_epoch -> true
        assert!(
            is_future_or_today_from("2026-11-20", epoch_day),
            "Date matching current days since epoch must evaluate to true (today)"
        );
        // Future date: target days_since_epoch > current_days_since_epoch -> true
        assert!(
            is_future_or_today_from("2026-11-20", epoch_day - 1),
            "Future date must evaluate to true"
        );
        // Past date ("yesterday"): target days_since_epoch < current_days_since_epoch -> false
        assert!(
            !is_future_or_today_from("2026-11-20", epoch_day + 1),
            "Past date (yesterday) must evaluate to false"
        );
        // Distant past date -> false
        assert!(
            !is_future_or_today_from("2020-01-01", epoch_day),
            "Past year must evaluate to false"
        );
        // Empty or malformed date -> false
        assert!(
            !is_future_or_today_from("", epoch_day),
            "Empty string must evaluate to false"
        );
        assert!(
            !is_future_or_today_from("invalid-date", epoch_day),
            "Invalid date must evaluate to false"
        );
    }

    #[test]
    fn uk_local_epoch_seconds_applies_bst_in_summer_and_gmt_in_winter() {
        let june_2330_utc =
            (civil_days_since_epoch(2026, 6, 15) as u64) * 86_400 + 23 * 3_600 + 1_800;
        assert_eq!(
            civil_from_epoch_days((uk_local_epoch_seconds(june_2330_utc) / 86_400) as i64),
            (2026, 6, 16)
        );
        let nov_2330_utc =
            (civil_days_since_epoch(2026, 11, 18) as u64) * 86_400 + 23 * 3_600 + 1_800;
        assert_eq!(
            civil_from_epoch_days((uk_local_epoch_seconds(nov_2330_utc) / 86_400) as i64),
            (2026, 11, 18)
        );
    }

    #[test]
    fn calendar_date_badge_formats_fields_and_relative_labels() {
        let base = parse_civil_date("2026-12-02").unwrap().days_since_epoch;

        let today = calendar_date_badge_from("2026-12-02", base);
        assert_eq!(today.iso_date, "2026-12-02");
        assert_eq!(today.weekday, "Wed");
        assert_eq!(today.day, "2");
        assert_eq!(today.month, "Dec");
        assert_eq!(today.relative_label.as_deref(), Some("Today"));

        let tomorrow = calendar_date_badge_from("2026-12-03", base);
        assert_eq!(tomorrow.weekday, "Thu");
        assert_eq!(tomorrow.day, "3");
        assert_eq!(tomorrow.month, "Dec");
        assert_eq!(tomorrow.relative_label.as_deref(), Some("Tomorrow"));

        let later = calendar_date_badge_from("2026-12-06", base);
        assert_eq!(later.weekday, "Sun");
        assert_eq!(later.day, "6");
        assert_eq!(later.relative_label, None);

        let invalid = calendar_date_badge_from("TBA", base);
        assert_eq!(invalid.weekday, "TBA");
        assert_eq!(invalid.day, "—");
    }
}
