/// Formats numbers with thousands separators.
fn format_num(n: u64) -> String {
    let s = n.to_string();
    if s.len() <= 3 {
        return s;
    }
    let mut result = String::new();
    let len = s.len();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            result.push(',');
        }
        result.push(c);
    }
    result
}

/// Formats a total show count with proper pluralization and thousands separators.
pub fn format_catalog_count(count: u64) -> String {
    if count == 1 {
        "1 show".to_string()
    } else {
        format!("{} shows", format_num(count))
    }
}

/// Formats the last synchronized timestamp into human-readable text.
pub fn format_last_synced(timestamp: Option<&str>) -> String {
    match timestamp {
        Some(ts) if !ts.trim().is_empty() => {
            let s = ts.trim();
            if let Some((date, time_part)) = s.split_once('T') {
                let (time_str, tz_label) = time_part
                    .strip_suffix('Z')
                    .or_else(|| time_part.strip_suffix("+00:00"))
                    .map(|st| (st, " UTC"))
                    .unwrap_or((time_part, ""));
                let clean_time = time_str.split('.').next().unwrap_or(time_str);
                format!("{date} {clean_time}{tz_label}")
            } else {
                s.to_string()
            }
        }
        _ => "Never synced".to_string(),
    }
}

/// Formats the catalog synchronization outcome into a CSS class and label string.
pub fn format_sync_outcome_badge(outcome: Option<&str>) -> (&'static str, String) {
    match outcome.map(|s| s.to_lowercase()).as_deref() {
        Some("success" | "synced" | "ok") => ("status-success", "Synced".to_string()),
        Some("partial_failure" | "partial") => ("status-partial", "Partial".to_string()),
        Some("failed" | "failure" | "error") => ("status-failed", "Failed".to_string()),
        _ => ("status-idle", "Idle".to_string()),
    }
}

/// Formats a progress count against a total with formatted numbers and percentage.
pub fn format_progress_ratio(current: u64, total: u64, suffix: &str) -> String {
    if total == 0 {
        if current == 0 {
            format!("0 {suffix}")
        } else {
            format!("{} {suffix}", format_num(current))
        }
    } else {
        let pct = ((current as f64 / total as f64) * 100.0).round() as u64;
        format!("{} / {} ({}%)", format_num(current), format_num(total), pct)
    }
}

/// Formats the cached images count and total available into ratio and percentage.
pub fn format_images_cached(cached: u64, total: u64) -> String {
    format_progress_ratio(cached, total, "cached")
}

/// Formats the detailed shows metadata count and total available into ratio and percentage.
pub fn format_metadata_progress(detailed: u64, total: u64) -> String {
    format_progress_ratio(detailed, total, "enriched")
}

/// Formats the shows with episodes count and total available into ratio and percentage.
pub fn format_episodes_progress(episodes: u64, total: u64) -> String {
    format_progress_ratio(episodes, total, "fetched")
}

/// Calculates the overall catalog completion percentage from detailed and total shows.
pub fn calculate_catalog_completion_percentage(detailed: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        ((detailed as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    }
}
