//! Live health and catalog enrichment status indicator pill rendered in the application header row.

#[cfg(target_arch = "wasm32")]
use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, DbStatus, HealthResponse, HealthStatus};

pub use super::status_format::*;
pub use super::tri_dot::*;

/// Hysteresis latch for header health status indicator.
/// Debounces transient poll failures and prevents rapid red/green flickering.
/// Retains the connected state until 3 consecutive polls fail over ten seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusHysteresisLatch {
    consecutive_failures: u32,
    failure_threshold: u32,
    is_connected: bool,
}

impl Default for StatusHysteresisLatch {
    fn default() -> Self {
        Self::new(3)
    }
}

impl StatusHysteresisLatch {
    pub fn new(failure_threshold: u32) -> Self {
        Self {
            consecutive_failures: 0,
            failure_threshold,
            is_connected: false,
        }
    }

    pub fn with_initial(failure_threshold: u32, initially_connected: bool) -> Self {
        Self {
            consecutive_failures: 0,
            failure_threshold,
            is_connected: initially_connected,
        }
    }

    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    pub fn failure_threshold(&self) -> u32 {
        self.failure_threshold
    }

    pub fn is_connected(&self) -> bool {
        self.is_connected
    }

    /// Records a health poll outcome. Returns true if currently in connected state under hysteresis.
    pub fn record_poll(&mut self, is_healthy: bool) -> bool {
        if is_healthy {
            self.consecutive_failures = 0;
            self.is_connected = true;
        } else {
            self.consecutive_failures = self.consecutive_failures.saturating_add(1);
            if self.consecutive_failures >= self.failure_threshold {
                self.is_connected = false;
            }
        }
        self.is_connected
    }

    pub fn reset_success(&mut self) {
        self.consecutive_failures = 0;
        self.is_connected = true;
    }
}

/// Formats transient updating badge text for pending delta updates.
pub fn format_updating_badge(pending: u64) -> String {
    format!("Updating ({} shows)...", format_number(pending))
}

/// Computes the dot status class ('dot-connected', 'dot-syncing', 'dot-degraded', 'dot-error', 'dot-loading')
/// taking hysteresis latch into account on dropped polls.
pub fn compute_status_dot_class_with_latch(
    health: Option<&HealthResponse>,
    catalog: Option<&CatalogStatusResponse>,
    is_fetching: bool,
    latch: Option<&StatusHysteresisLatch>,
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
        None => {
            if let Some(l) = latch {
                if l.is_connected() {
                    "dot-connected"
                } else {
                    "dot-error"
                }
            } else {
                "dot-error"
            }
        }
    }
}

/// Computes the dot status class ('dot-connected', 'dot-syncing', 'dot-degraded', 'dot-error', 'dot-loading').
pub fn compute_status_dot_class(
    health: Option<&HealthResponse>,
    catalog: Option<&CatalogStatusResponse>,
    is_fetching: bool,
) -> &'static str {
    compute_status_dot_class_with_latch(health, catalog, is_fetching, None)
}

/// Updates header status signals from a health and catalog poll result using hysteresis.
#[allow(clippy::too_many_arguments)]
pub fn update_header_status_from_poll(
    health: Option<&HealthResponse>,
    catalog: Option<&CatalogStatusResponse>,
    catalog_signal: RwSignal<Option<CatalogStatusResponse>>,
    latch: RwSignal<StatusHysteresisLatch>,
    dot_class: RwSignal<String>,
    ratio_text: RwSignal<String>,
    tooltip_text: RwSignal<String>,
    pending_updates: RwSignal<u64>,
) {
    let health_ok = health
        .as_ref()
        .map(|h| h.status == HealthStatus::Ok && h.database == DbStatus::Connected)
        .unwrap_or(false);

    latch.update(|l| {
        l.record_poll(health_ok);
    });
    let current_latch = latch.get_untracked();

    let new_dot = compute_status_dot_class_with_latch(health, catalog, false, Some(&current_latch));
    dot_class.set(new_dot.to_string());

    if let Some(c) = catalog {
        catalog_signal.set(Some(c.clone()));
        let pending = if c.pending_updates > 0 {
            c.pending_updates
        } else {
            c.stats.pending_updates
        };
        pending_updates.set(pending);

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
    } else if current_latch.is_connected() {
        // Transient dropped poll: retain current ratio_text and tooltip_text without flickering red/offline
    } else {
        dot_class.set("dot-error".to_string());
        ratio_text.set("Offline".to_string());
        tooltip_text.set("Failed to connect to local engine".to_string());
    }
}

/// Interactive test driver for simulating poll updates and asserting UI outcomes.
pub struct HeaderStatusInteractiveDriver {
    pub catalog: RwSignal<Option<CatalogStatusResponse>>,
    pub card_open: RwSignal<bool>,
    pub latch: RwSignal<StatusHysteresisLatch>,
    pub dot_class: RwSignal<String>,
    pub ratio_text: RwSignal<String>,
    pub tooltip_text: RwSignal<String>,
    pub pending_updates: RwSignal<u64>,
}

impl HeaderStatusInteractiveDriver {
    pub fn new(initially_connected: bool) -> Self {
        let initial_dot = if initially_connected {
            "dot-connected"
        } else {
            "dot-loading"
        };
        let initial_ratio = if initially_connected {
            "Ready"
        } else {
            "Connecting..."
        };
        Self {
            catalog: RwSignal::new(None),
            card_open: RwSignal::new(false),
            latch: RwSignal::new(StatusHysteresisLatch::with_initial(3, initially_connected)),
            dot_class: RwSignal::new(initial_dot.to_string()),
            ratio_text: RwSignal::new(initial_ratio.to_string()),
            tooltip_text: RwSignal::new("SQLite WAL Connected".to_string()),
            pending_updates: RwSignal::new(0),
        }
    }

    pub fn dispatch_poll(
        &self,
        health: Option<&HealthResponse>,
        catalog: Option<&CatalogStatusResponse>,
    ) {
        update_header_status_from_poll(
            health,
            catalog,
            self.catalog,
            self.latch,
            self.dot_class,
            self.ratio_text,
            self.tooltip_text,
            self.pending_updates,
        );
    }

    /// Simulates the pointer entering the indicator.
    pub fn hover(&self) {
        set_card_open(self.card_open, true);
    }

    /// Simulates the pointer leaving the indicator.
    pub fn unhover(&self) {
        set_card_open(self.card_open, false);
    }

    pub fn render(&self) -> String {
        HeaderStatusIndicator(HeaderStatusIndicatorProps {
            initial_health: None,
            initial_catalog: None,
            catalog: Some(self.catalog),
            card_open: Some(self.card_open),
            latch: Some(self.latch),
            dot_class: Some(self.dot_class),
            ratio_text: Some(self.ratio_text),
            tooltip_text: Some(self.tooltip_text),
            pending_updates: Some(self.pending_updates),
        })
        .into_view()
        .to_html()
    }
}

/// Compact header status pill component using fine-grained DOM reactivity without component unmounting.
#[component]
pub fn HeaderStatusIndicator(
    #[prop(optional)] initial_health: Option<HealthResponse>,
    #[prop(optional)] initial_catalog: Option<CatalogStatusResponse>,
    #[prop(optional)] catalog: Option<RwSignal<Option<CatalogStatusResponse>>>,
    #[prop(optional)] card_open: Option<RwSignal<bool>>,
    #[prop(optional)] latch: Option<RwSignal<StatusHysteresisLatch>>,
    #[prop(optional)] dot_class: Option<RwSignal<String>>,
    #[prop(optional)] ratio_text: Option<RwSignal<String>>,
    #[prop(optional)] tooltip_text: Option<RwSignal<String>>,
    #[prop(optional)] pending_updates: Option<RwSignal<u64>>,
) -> impl IntoView {
    let initial_healthy = initial_health
        .as_ref()
        .map(|h| h.status == HealthStatus::Ok && h.database == DbStatus::Connected)
        .unwrap_or(false);

    let initial_pending = initial_catalog
        .as_ref()
        .map(|c| {
            if c.pending_updates > 0 {
                c.pending_updates
            } else {
                c.stats.pending_updates
            }
        })
        .unwrap_or(0);

    let latch = latch
        .unwrap_or_else(|| RwSignal::new(StatusHysteresisLatch::with_initial(3, initial_healthy)));

    let initial_dot = compute_status_dot_class_with_latch(
        initial_health.as_ref(),
        initial_catalog.as_ref(),
        initial_health.is_none() && initial_catalog.is_none(),
        Some(&latch.get_untracked()),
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

    let dot_class = dot_class.unwrap_or_else(|| RwSignal::new(initial_dot.to_string()));
    let ratio_text = ratio_text.unwrap_or_else(|| RwSignal::new(initial_ratio));
    let tooltip_text = tooltip_text.unwrap_or_else(|| RwSignal::new(initial_tooltip));
    let pending_updates = pending_updates.unwrap_or_else(|| RwSignal::new(initial_pending));
    let catalog = catalog.unwrap_or_else(|| RwSignal::new(initial_catalog.clone()));
    let card_open = card_open.unwrap_or_else(|| RwSignal::new(false));
    let lanes =
        Signal::derive(move || compute_lane_views(&dot_class.get(), catalog.get().as_ref()));
    let last_synced_at = Signal::derive(move || catalog.get().and_then(|c| c.last_synced_at));

    #[cfg(target_arch = "wasm32")]
    {
        let fetch_status = move || {
            leptos::task::spawn_local(async move {
                let health = match Request::get("/api/v1/health").send().await {
                    Ok(res) if res.ok() => res.json::<HealthResponse>().await.ok(),
                    _ => None,
                };

                let catalog_poll = match Request::get("/api/v1/catalog/status").send().await {
                    Ok(res) if res.ok() => res.json::<CatalogStatusResponse>().await.ok(),
                    _ => None,
                };

                update_header_status_from_poll(
                    health.as_ref(),
                    catalog_poll.as_ref(),
                    catalog,
                    latch,
                    dot_class,
                    ratio_text,
                    tooltip_text,
                    pending_updates,
                );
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
                <TriDotIndicator lanes=lanes last_synced_at=last_synced_at card_open=card_open />
                <span class="status-counts">{move || ratio_text.get()}</span>
                {move || {
                    let pending = pending_updates.get();
                    if pending > 0 {
                        view! {
                            <span class="status-updating-badge updating-badge">
                                {format_updating_badge(pending)}
                            </span>
                        }.into_any()
                    } else {
                        view! { <span class="no-updates" /> }.into_any()
                    }
                }}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            catalog: None,
            card_open: None,
            latch: None,
            dot_class: None,
            ratio_text: None,
            tooltip_text: None,
            pending_updates: None,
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
