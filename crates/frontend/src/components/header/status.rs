//! Live health and catalog enrichment status indicator pill rendered in the application header row.

#[cfg(target_arch = "wasm32")]
use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, DbStatus, HealthResponse, HealthStatus};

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

/// Computes the dot status class ('dot-connected', 'dot-syncing', 'dot-degraded', 'dot-error', 'dot-loading').
pub fn compute_status_dot_class(
    health: Option<&HealthResponse>,
    catalog: Option<&CatalogStatusResponse>,
    is_fetching: bool,
) -> &'static str {
    if let Some(cat) = catalog {
        if cat.is_syncing {
            return "dot-syncing";
        }
    }
    match health {
        Some(h) => match (&h.status, &h.database) {
            (HealthStatus::Ok, DbStatus::Connected) => "dot-connected",
            (HealthStatus::Degraded, _) | (_, DbStatus::Disconnected) => "dot-degraded",
            _ => "dot-error",
        },
        None if is_fetching => "dot-loading",
        None => "dot-error",
    }
}

/// Compact header status pill component using fine-grained DOM reactivity without component unmounting.
#[component]
pub fn HeaderStatusIndicator(
    #[prop(optional)] initial_health: Option<HealthResponse>,
    #[prop(optional)] initial_catalog: Option<CatalogStatusResponse>,
) -> impl IntoView {
    let initial_dot = compute_status_dot_class(
        initial_health.as_ref(),
        initial_catalog.as_ref(),
        initial_health.is_none() && initial_catalog.is_none(),
    );

    let initial_ratio = initial_catalog
        .as_ref()
        .map(|c| {
            format_header_status(
                c.stats.detailed_shows,
                c.stats.cached_images,
                c.stats.total_shows,
            )
        })
        .unwrap_or_else(|| {
            if initial_health.is_some() {
                "Ready".to_string()
            } else {
                "Connecting...".to_string()
            }
        });

    let initial_tooltip = initial_catalog
        .as_ref()
        .map(|c| {
            let detailed = c.stats.detailed_shows;
            let images = c.stats.cached_images;
            let total = c.stats.total_shows;
            let meta_pct = if total > 0 {
                (detailed as f64 / total as f64) * 100.0
            } else {
                0.0
            };
            let img_pct = if total > 0 {
                (images as f64 / total as f64) * 100.0
            } else {
                0.0
            };
            format!(
                "{} metadata ({:.1}%) • {} images cached ({:.1}%) of {} indexed • SQLite WAL Connected",
                format_number(detailed),
                meta_pct,
                format_number(images),
                img_pct,
                format_number(total),
            )
        })
        .unwrap_or_else(|| "Connecting to local engine...".to_string());

    let dot_class = RwSignal::new(initial_dot.to_string());
    let ratio_text = RwSignal::new(initial_ratio);
    let tooltip_text = RwSignal::new(initial_tooltip);

    #[cfg(target_arch = "wasm32")]
    {
        let fetch_status = move || {
            leptos::task::spawn_local(async move {
                let health = match Request::get("/api/v1/health").send().await {
                    Ok(res) if res.ok() => res.json::<HealthResponse>().await.ok(),
                    _ => None,
                };

                let catalog = match Request::get("/api/v1/catalog/status").send().await {
                    Ok(res) if res.ok() => res.json::<CatalogStatusResponse>().await.ok(),
                    _ => None,
                };

                let new_dot = compute_status_dot_class(health.as_ref(), catalog.as_ref(), false);
                dot_class.set(new_dot.to_string());

                if let Some(c) = catalog.as_ref() {
                    let detailed = c.stats.detailed_shows;
                    let images = c.stats.cached_images;
                    let total = c.stats.total_shows;
                    let is_syncing = c.is_syncing;

                    let new_ratio = if total > 0 {
                        format_header_status(detailed, images, total)
                    } else if health.is_some() {
                        "Ready".to_string()
                    } else {
                        "Connecting...".to_string()
                    };
                    ratio_text.set(new_ratio);

                    let meta_pct = if total > 0 {
                        (detailed as f64 / total as f64) * 100.0
                    } else {
                        0.0
                    };
                    let img_pct = if total > 0 {
                        (images as f64 / total as f64) * 100.0
                    } else {
                        0.0
                    };

                    let sync_label = if is_syncing {
                        " • Prefetcher active"
                    } else {
                        ""
                    };

                    let tooltip = format!(
                        "{} metadata ({:.1}%) • {} images cached ({:.1}%) of {} indexed{sync_label} • SQLite WAL Connected",
                        format_number(detailed),
                        meta_pct,
                        format_number(images),
                        img_pct,
                        format_number(total),
                    );
                    tooltip_text.set(tooltip);
                } else if health.is_some() {
                    ratio_text.set("Ready".to_string());
                    tooltip_text.set("SQLite WAL Connected • Catalog ready".to_string());
                } else {
                    dot_class.set("dot-error".to_string());
                    ratio_text.set("Offline".to_string());
                    tooltip_text.set("Failed to connect to local engine".to_string());
                }
            });
        };

        // Trigger immediate fetch on mount
        fetch_status();

        // Periodically refresh in the background every 5 seconds
        let interval_handle = leptos::prelude::set_interval_with_handle(
            move || {
                fetch_status();
            },
            std::time::Duration::from_secs(5),
        );

        on_cleanup(move || {
            if let Ok(handle) = interval_handle {
                handle.clear();
            }
        });
    }

    view! {
        <div class="header-status-pill" role="status" aria-live="polite">
            <div class="status-pill-inner" title=move || tooltip_text.get()>
                <span class=move || format!("status-dot {}", dot_class.get()) aria-hidden="true" />
                <span class="status-counts">{move || ratio_text.get()}</span>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn compute_status_dot_class_identifies_states() {
        assert_eq!(compute_status_dot_class(None, None, true), "dot-loading");
        assert_eq!(compute_status_dot_class(None, None, false), "dot-error");

        let healthy = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Connected,
            version: "0.1.0".into(),
            uptime_seconds: 100,
        };
        assert_eq!(
            compute_status_dot_class(Some(&healthy), None, false),
            "dot-connected"
        );

        let syncing_cat = CatalogStatusResponse {
            is_syncing: true,
            ..Default::default()
        };
        assert_eq!(
            compute_status_dot_class(Some(&healthy), Some(&syncing_cat), false),
            "dot-syncing"
        );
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
    fn header_status_indicator_renders_synchronously_with_initial_data() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let mut catalog = CatalogStatusResponse::default();
        catalog.stats.detailed_shows = 4011;
        catalog.stats.cached_images = 1886;
        catalog.stats.total_shows = 232524;

        let healthy = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Connected,
            version: "0.1.0".into(),
            uptime_seconds: 100,
        };

        let html = HeaderStatusIndicator(HeaderStatusIndicatorProps {
            initial_health: Some(healthy),
            initial_catalog: Some(catalog),
        })
        .into_view()
        .to_html();

        assert!(html.contains("header-status-pill"));
        assert!(html.contains("dot-connected"));
        assert!(html.contains("4k meta • 1.8k img / 232k"));
        assert!(
            html.contains("4,011 metadata (1.7%) • 1,886 images cached (0.8%) of 232,524 indexed")
        );
    }
}
