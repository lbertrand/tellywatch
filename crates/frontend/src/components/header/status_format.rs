//! Pure formatting utilities for the header status indicator.

/// Formats an integer with standard thousands separators (e.g. 232,524).
pub fn format_number(n: u64) -> String {
    let s = n.to_string();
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

/// Formats an integer into a compact representation with decimal precision (e.g. 12.8k, 232k).
pub fn compact_number(n: u64) -> String {
    if n >= 100_000 {
        format!("{}k", n / 1000)
    } else if n >= 1000 {
        let thousands = n / 1000;
        let hundreds = (n % 1000) / 100;
        if hundreds > 0 {
            format!("{thousands}.{hundreds}k")
        } else {
            format!("{thousands}k")
        }
    } else {
        n.to_string()
    }
}

/// Formats the detailed / total shows ratio into a compact header string.
pub fn format_catalog_ratio(detailed: u64, total: u64) -> String {
    if total == 0 {
        return "0 shows".to_string();
    }
    let detailed_fmt = format_number(detailed);
    if total >= 100_000 {
        format!("{detailed_fmt} / {}k", total / 1000)
    } else {
        format!("{detailed_fmt} / {}", format_number(total))
    }
}

/// Formats total shows and pending queue jobs into a compact header status summary string.
pub fn format_header_status_summary(total: u64, pending: u64, is_syncing: bool) -> String {
    if total == 0 {
        return "Connecting...".to_string();
    }
    let total_fmt = format_number(total);
    if pending > 0 {
        let pending_fmt = format_number(pending);
        format!("{total_fmt} shows • {pending_fmt} remaining")
    } else if is_syncing {
        format!("{total_fmt} shows • Syncing")
    } else {
        format!("{total_fmt} shows • Idle")
    }
}

/// Formats metadata, images, and total catalog shows into a compact multi-metric header string.
pub fn format_header_status(detailed: u64, cached_images: u64, total: u64) -> String {
    if total == 0 {
        return "0 shows".to_string();
    }
    let total_fmt = compact_number(total);
    let meta_fmt = compact_number(detailed);
    let img_fmt = compact_number(cached_images);
    format!("{meta_fmt} meta • {img_fmt} img / {total_fmt}")
}

/// Formats transient updating badge text for pending delta updates.
pub fn format_updating_badge(pending: u64) -> String {
    format!("Updating ({} shows)...", format_number(pending))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_header_status_summary() {
        assert_eq!(format_header_status_summary(0, 0, false), "Connecting...");
        assert_eq!(
            format_header_status_summary(232524, 0, false),
            "232,524 shows • Idle"
        );
        assert_eq!(
            format_header_status_summary(232524, 15, true),
            "232,524 shows • 15 remaining"
        );
        assert_eq!(
            format_header_status_summary(232524, 4447, true),
            "232,524 shows • 4,447 remaining"
        );
        assert_eq!(
            format_header_status_summary(232524, 0, true),
            "232,524 shows • Syncing"
        );
    }

    #[test]
    fn format_number_adds_commas_correctly() {
        assert_eq!(format_number(0), "0");
        assert_eq!(format_number(999), "999");
        assert_eq!(format_number(1000), "1,000");
        assert_eq!(format_number(4011), "4,011");
        assert_eq!(format_number(232524), "232,524");
    }

    #[test]
    fn format_catalog_ratio_compacts_large_totals() {
        assert_eq!(format_catalog_ratio(0, 0), "0 shows");
        assert_eq!(format_catalog_ratio(4011, 232524), "4,011 / 232k");
        assert_eq!(format_catalog_ratio(500, 8000), "500 / 8,000");
    }

    #[test]
    fn test_compact_number() {
        assert_eq!(compact_number(0), "0");
        assert_eq!(compact_number(500), "500");
        assert_eq!(compact_number(1000), "1k");
        assert_eq!(compact_number(1886), "1.8k");
        assert_eq!(compact_number(12800), "12.8k");
        assert_eq!(compact_number(232755), "232k");
    }

    #[test]
    fn test_format_header_status() {
        assert_eq!(format_header_status(0, 0, 0), "0 shows");
        assert_eq!(
            format_header_status(12800, 12700, 232755),
            "12.8k meta • 12.7k img / 232k"
        );
        assert_eq!(
            format_header_status(4011, 1886, 232524),
            "4k meta • 1.8k img / 232k"
        );
    }

    #[test]
    fn test_format_updating_badge() {
        assert_eq!(format_updating_badge(0), "Updating (0 shows)...");
        assert_eq!(format_updating_badge(5), "Updating (5 shows)...");
        assert_eq!(format_updating_badge(1250), "Updating (1,250 shows)...");
    }
}
