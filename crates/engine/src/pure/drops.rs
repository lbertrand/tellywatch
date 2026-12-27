use std::collections::{HashMap, HashSet};

use shared::models::{RawScheduleDrop, UpcomingDropCard};

/// Default lookahead window for upcoming drops in days (14 days / two weeks).
pub const DEFAULT_LOOKAHEAD_DAYS: u32 = 14;

/// Pure side-effect-free deduplicator and aggregator for upcoming TV series drops.
pub struct DropDeduplicator;

impl DropDeduplicator {
    /// Deduplicates upcoming drops across the 14-day lookahead window [start_date, start_date + DEFAULT_LOOKAHEAD_DAYS],
    /// filtering by user-enabled provider subscriptions and collapsing multiple episodes for each series
    /// into a single card with the earliest drop.
    ///
    /// The lookahead window includes `start_date` through `start_date + DEFAULT_LOOKAHEAD_DAYS` (inclusive of day 14).
    /// Drops airing before `start_date` or beyond the 14-day horizon are excluded.
    /// Results are returned sorted chronologically ascending by (air_date, air_time, show_title).
    pub fn deduplicate_drops(
        drops: &[RawScheduleDrop],
        enabled_providers: &HashSet<String>,
        start_date: &str,
    ) -> Vec<UpcomingDropCard> {
        Self::deduplicate_drops_in_window(
            drops,
            enabled_providers,
            start_date,
            DEFAULT_LOOKAHEAD_DAYS,
        )
    }

    /// Deduplicates upcoming drops within a custom date window [start_date, start_date + window_days].
    pub fn deduplicate_drops_in_window(
        drops: &[RawScheduleDrop],
        enabled_providers: &HashSet<String>,
        start_date: &str,
        window_days: u32,
    ) -> Vec<UpcomingDropCard> {
        // Step 1: Filter by enabled providers and date window
        let filtered_drops: Vec<&RawScheduleDrop> = drops
            .iter()
            .filter(|d| enabled_providers.contains(&d.provider_id))
            .filter(|d| is_within_window(&d.air_date, start_date, window_days))
            .collect();

        if filtered_drops.is_empty() {
            return Vec::new();
        }

        // Step 2: Group by normalized series title
        let mut groups: HashMap<String, Vec<&RawScheduleDrop>> = HashMap::new();
        for drop in filtered_drops {
            let key = normalize_series_title(&drop.show_title);
            groups.entry(key).or_default().push(drop);
        }

        // Step 3: For each series group, collapse to a single card with the earliest air date
        let mut cards: Vec<UpcomingDropCard> = Vec::with_capacity(groups.len());

        for (_key, mut group) in groups {
            // Sort group episodes chronologically by (air_date, air_time, season, episode)
            group.sort_by(|a, b| {
                a.air_date
                    .cmp(&b.air_date)
                    .then_with(|| {
                        let a_time = a.air_time.as_deref().unwrap_or("");
                        let b_time = b.air_time.as_deref().unwrap_or("");
                        a_time.cmp(b_time)
                    })
                    .then_with(|| a.season_number.cmp(&b.season_number))
                    .then_with(|| a.episode_number.cmp(&b.episode_number))
            });

            // Deduplicate identical episodes within the series group (e.g. TVMaze + Streaming Availability + EPG),
            // preferring primary broadcast rows with air_time and poster_url.
            let mut deduped: Vec<&RawScheduleDrop> = Vec::with_capacity(group.len());
            let mut seen_ep_keys: HashMap<(u32, u32, String), usize> = HashMap::new();
            for item in group {
                let key = if item.season_number > 0 && item.episode_number > 0 {
                    (item.season_number, item.episode_number, String::new())
                } else {
                    (
                        item.season_number,
                        item.episode_number,
                        item.air_date.clone(),
                    )
                };
                if let Some(&existing_idx) = seen_ep_keys.get(&key) {
                    let existing = deduped[existing_idx];
                    if drop_source_rank(item) > drop_source_rank(existing) {
                        deduped[existing_idx] = item;
                    }
                } else {
                    seen_ep_keys.insert(key, deduped.len());
                    deduped.push(item);
                }
            }

            let earliest = deduped[0];
            let total_episodes = deduped.len();

            // Extract best available metadata, falling back to any drop in group if missing on earliest
            let poster_url = deduped.iter().find_map(|d| d.poster_url.clone());
            let show_id = deduped.iter().find_map(|d| d.show_id.clone());
            let network_name = deduped.iter().find_map(|d| d.network_name.clone());

            let drop_subtitle = format_drop_subtitle(&earliest.air_date);

            cards.push(UpcomingDropCard {
                show_id,
                show_title: earliest.show_title.trim().to_string(),
                episode_title: earliest.episode_title.clone(),
                season_number: earliest.season_number,
                episode_number: earliest.episode_number,
                air_date: earliest.air_date.clone(),
                air_time: earliest.air_time.clone(),
                provider_id: earliest.provider_id.clone(),
                provider_name: earliest.provider_name.clone(),
                network_name,
                poster_url,
                drop_subtitle,
                total_episodes_in_window: total_episodes,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            });
        }

        // Step 4: Sort cards chronologically ascending by (air_date, air_time, show_title)
        cards.sort_by(|a, b| {
            a.air_date
                .cmp(&b.air_date)
                .then_with(|| {
                    let a_time = a.air_time.as_deref().unwrap_or("");
                    let b_time = b.air_time.as_deref().unwrap_or("");
                    a_time.cmp(b_time)
                })
                .then_with(|| a.show_title.cmp(&b.show_title))
        });

        cards
    }
}

/// Ranks duplicate drop sources so richer/primary broadcast rows win over fallback entries.
fn drop_source_rank(drop: &RawScheduleDrop) -> (u8, u8, u8) {
    let source_prio = if drop.id.starts_with("motn:") {
        1
    } else if drop.id.starts_with("epg:") || drop.id.starts_with("ep-") {
        0
    } else {
        2
    };
    let has_time = u8::from(
        drop.air_time
            .as_deref()
            .is_some_and(|t| !t.trim().is_empty()),
    );
    let has_poster = u8::from(drop.poster_url.is_some());
    (source_prio, has_time, has_poster)
}

/// Normalizes a series title for strict deduplication (trims whitespace, converts to lowercase).
pub fn normalize_series_title(title: &str) -> String {
    title.trim().to_lowercase()
}

/// Formats a human-friendly drop subtitle for upcoming drop cards (e.g. "Drops Tue, 10 Nov").
pub fn format_drop_subtitle(air_date: &str) -> String {
    if let Some((y, m, d)) = parse_ymd(air_date) {
        let days = days_from_civil(y, m, d);
        let dow = ((days + 4) % 7 + 7) % 7;
        let weekday = match dow {
            0 => "Sun",
            1 => "Mon",
            2 => "Tue",
            3 => "Wed",
            4 => "Thu",
            5 => "Fri",
            _ => "Sat",
        };
        let month = match m {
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
        format!("Drops {weekday}, {d} {month}")
    } else {
        format!("Drops {}", air_date.trim())
    }
}

/// Parses a date string in YYYY-MM-DD format into validated (year, month, day).
/// Validates month bounds (1..=12), leap-year February (28/29 days), and month lengths (30/31 days).
fn parse_ymd(s: &str) -> Option<(i32, u32, u32)> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let y = parts[0].parse::<i32>().ok()?;
    let m = parts[1].parse::<u32>().ok()?;
    let d = parts[2].parse::<u32>().ok()?;

    if !(1..=9999).contains(&y) {
        return None;
    }

    let is_leap = (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
    let max_days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap {
                29
            } else {
                28
            }
        }
        _ => return None,
    };

    if d < 1 || d > max_days {
        return None;
    }

    Some((y, m, d))
}

/// Calculates the number of days since epoch (1970-01-01) for a Gregorian civil calendar date.
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let mut y = y as i64;
    let m = m as i64;
    let d = d as i64;
    if m <= 2 {
        y -= 1;
    }
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Checks whether an air date is within [start_date, start_date + window_days].
pub fn is_within_window(air_date: &str, start_date: &str, window_days: u32) -> bool {
    let (ay, am, ad) = match parse_ymd(air_date) {
        Some(v) => v,
        None => return false,
    };
    let (sy, sm, sd) = match parse_ymd(start_date) {
        Some(v) => v,
        None => return false,
    };

    let target_days = days_from_civil(ay, am, ad);
    let start_days = days_from_civil(sy, sm, sd);

    target_days >= start_days && target_days <= start_days + window_days as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    mod when_validating_and_parsing_dates {
        use super::*;

        #[test]
        fn then_validates_calendar_bounds_and_leap_years() {
            assert_eq!(parse_ymd("2026-11-10"), Some((2026, 11, 10)));
            assert_eq!(parse_ymd("2024-02-29"), Some((2024, 2, 29)));
            assert_eq!(parse_ymd("2000-02-29"), Some((2000, 2, 29))); // Leap century (400)
            assert_eq!(parse_ymd("2026-04-30"), Some((2026, 4, 30)));
            assert_eq!(parse_ymd("2026-01-31"), Some((2026, 1, 31)));

            // Non-numeric components
            assert_eq!(parse_ymd("abcd-11-10"), None);
            assert_eq!(parse_ymd("2026-xx-10"), None);
            assert_eq!(parse_ymd("2026-11-yy"), None);
            assert_eq!(parse_ymd("invalid"), None);

            // Invalid calendar dates
            assert_eq!(parse_ymd("2026-02-29"), None); // Non-leap year Feb 29
            assert_eq!(parse_ymd("2026-02-31"), None); // Impossible Feb 31
            assert_eq!(parse_ymd("1900-02-29"), None); // Non-leap century (100)
            assert_eq!(parse_ymd("2026-04-31"), None); // April only has 30 days
            assert_eq!(parse_ymd("2026-01-32"), None); // Day > 31
            assert_eq!(parse_ymd("2026-11-00"), None); // Day 0
            assert_eq!(parse_ymd("2026-00-10"), None); // Month 0
            assert_eq!(parse_ymd("2026-13-10"), None); // Month 13
            assert_eq!(parse_ymd("0000-01-01"), None); // Year < 1
            assert_eq!(parse_ymd("10000-01-01"), None); // Year > 9999
        }
    }

    mod when_formatting_subtitles {
        use super::*;

        #[test]
        fn then_formats_all_weekdays_and_months_with_fallback() {
            assert_eq!(format_drop_subtitle("2026-11-08"), "Drops Sun, 8 Nov");
            assert_eq!(format_drop_subtitle("2026-11-09"), "Drops Mon, 9 Nov");
            assert_eq!(format_drop_subtitle("2026-11-10"), "Drops Tue, 10 Nov");
            assert_eq!(format_drop_subtitle("2026-11-11"), "Drops Wed, 11 Nov");
            assert_eq!(format_drop_subtitle("2026-11-12"), "Drops Thu, 12 Nov");
            assert_eq!(format_drop_subtitle("2026-11-13"), "Drops Fri, 13 Nov");
            assert_eq!(format_drop_subtitle("2026-11-14"), "Drops Sat, 14 Nov");

            // Months
            assert_eq!(format_drop_subtitle("2026-01-01"), "Drops Thu, 1 Jan");
            assert_eq!(format_drop_subtitle("2026-02-01"), "Drops Sun, 1 Feb");
            assert_eq!(format_drop_subtitle("2026-03-01"), "Drops Sun, 1 Mar");
            assert_eq!(format_drop_subtitle("2026-04-01"), "Drops Wed, 1 Apr");
            assert_eq!(format_drop_subtitle("2026-05-01"), "Drops Fri, 1 May");
            assert_eq!(format_drop_subtitle("2026-06-01"), "Drops Mon, 1 Jun");
            assert_eq!(format_drop_subtitle("2026-07-01"), "Drops Wed, 1 Jul");
            assert_eq!(format_drop_subtitle("2026-08-01"), "Drops Sat, 1 Aug");
            assert_eq!(format_drop_subtitle("2026-09-01"), "Drops Tue, 1 Sep");
            assert_eq!(format_drop_subtitle("2026-10-01"), "Drops Thu, 1 Oct");
            assert_eq!(format_drop_subtitle("2026-12-01"), "Drops Tue, 1 Dec");

            // Unparseable fallback
            assert_eq!(format_drop_subtitle("invalid-date"), "Drops invalid-date");
        }
    }

    mod when_calculating_civil_days {
        use super::*;

        #[test]
        fn then_correctly_computes_epoch_offsets_and_leap_differences() {
            assert_eq!(days_from_civil(1970, 1, 1), 0);
            assert_eq!(days_from_civil(1970, 1, 2), 1);
            let feb_leap = days_from_civil(2024, 2, 29);
            let mar_leap = days_from_civil(2024, 3, 1);
            assert_eq!(mar_leap - feb_leap, 1);
        }
    }
}
