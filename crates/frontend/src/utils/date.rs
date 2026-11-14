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
/// relative to the system clock.
pub fn is_future_or_today(date_str: &str) -> bool {
    let current_days = (current_epoch_seconds() / 86400) as i64;
    is_future_or_today_from(date_str, current_days)
}

/// Checks whether a civil date string (YYYY-MM-DD) represents a future date strictly after today
/// relative to the system clock.
pub fn is_strictly_future(date_str: &str) -> bool {
    let current_days = (current_epoch_seconds() / 86400) as i64;
    is_strictly_future_from(date_str, current_days)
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
}
