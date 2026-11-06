use std::collections::{HashMap, HashSet};

use shared::models::{RawScheduleDrop, UpcomingDropCard};

/// Default lookahead window for upcoming drops in days.
pub const DEFAULT_LOOKAHEAD_DAYS: u32 = 14;

/// Pure side-effect-free deduplicator and aggregator for upcoming TV series drops.
pub struct DropDeduplicator;

impl DropDeduplicator {
    /// Deduplicates upcoming drops across the lookahead window, filtering by enabled provider subscriptions
    /// and collapsing multiple episodes for the same series into a single card with the earliest drop.
    /// Results are returned sorted chronologically by air date and air time ascending.
    pub fn deduplicate_drops(
        drops: &[RawScheduleDrop],
        enabled_providers: &HashSet<String>,
    ) -> Vec<UpcomingDropCard> {
        Self::deduplicate_drops_filtered(drops, Some(enabled_providers))
    }

    /// Deduplicates upcoming drops without provider filtering.
    pub fn deduplicate_drops_all(drops: &[RawScheduleDrop]) -> Vec<UpcomingDropCard> {
        Self::deduplicate_drops_filtered(drops, None)
    }

    /// Deduplicates upcoming drops with a slice of enabled provider IDs.
    pub fn deduplicate_drops_slice(
        drops: &[RawScheduleDrop],
        enabled_providers: &[String],
    ) -> Vec<UpcomingDropCard> {
        let set: HashSet<String> = enabled_providers.iter().cloned().collect();
        Self::deduplicate_drops(drops, &set)
    }

    /// Deduplicates upcoming drops with optional enabled provider filtering.
    pub fn deduplicate_drops_filtered(
        drops: &[RawScheduleDrop],
        enabled_providers: Option<&HashSet<String>>,
    ) -> Vec<UpcomingDropCard> {
        // Step 1: Filter by enabled providers if a filter set is provided
        let filtered_drops: Vec<&RawScheduleDrop> = drops
            .iter()
            .filter(|d| match enabled_providers {
                Some(providers) => providers.contains(&d.provider_id),
                None => true,
            })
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

            let earliest = group[0];
            let total_episodes = group.len();

            // Extract best available metadata, falling back to any drop in group if missing on earliest
            let poster_url = group
                .iter()
                .find_map(|d| d.poster_url.clone())
                .or_else(|| earliest.poster_url.clone());

            let show_id = group
                .iter()
                .find_map(|d| d.show_id.clone())
                .or_else(|| earliest.show_id.clone());

            let network_name = group
                .iter()
                .find_map(|d| d.network_name.clone())
                .or_else(|| earliest.network_name.clone());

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

    /// Deduplicates upcoming drops within a strict date window [start_date, start_date + window_days].
    pub fn deduplicate_drops_in_window(
        drops: &[RawScheduleDrop],
        enabled_providers: &HashSet<String>,
        start_date: &str,
        window_days: u32,
    ) -> Vec<UpcomingDropCard> {
        let windowed_drops: Vec<RawScheduleDrop> = drops
            .iter()
            .filter(|d| is_within_window(&d.air_date, start_date, window_days))
            .cloned()
            .collect();

        Self::deduplicate_drops(&windowed_drops, enabled_providers)
    }
}

/// Normalizes a series title for strict deduplication (trims whitespace, converts to lowercase).
pub fn normalize_series_title(title: &str) -> String {
    title.trim().to_lowercase()
}

/// Formats a human-friendly drop subtitle for upcoming drop cards.
pub fn format_drop_subtitle(air_date: &str) -> String {
    format!("Drops {}", air_date.trim())
}

/// Parses a date string in YYYY-MM-DD format into (year, month, day).
pub fn parse_ymd(s: &str) -> Option<(i32, u32, u32)> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let y = parts[0].parse::<i32>().ok()?;
    let m = parts[1].parse::<u32>().ok()?;
    let d = parts[2].parse::<u32>().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

/// Calculates the number of days since epoch (1970-01-01) for a civil calendar date.
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let mut y = y as i64;
    let m = m as i64;
    let d = d as i64;
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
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
