//! Live health and catalog enrichment status indicator pill rendered in the application header row.

#[cfg(target_arch = "wasm32")]
use gloo_net::http::Request;
use leptos::prelude::*;
#[cfg(target_arch = "wasm32")]
use shared::models::SystemStatusResponse;
use shared::models::{CatalogStatusResponse, DbStatus, HealthResponse, HealthStatus};

pub use super::ambient_dot::*;
pub use super::status_driver::*;
pub use super::status_format::*;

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

/// Computes the dot status class ('dot-connected', 'dot-syncing', 'dot-degraded', 'dot-error', 'dot-loading')
/// taking hysteresis latch into account on dropped polls.
pub fn compute_status_dot_class_with_latch(
    health: Option<&HealthResponse>,
    catalog: Option<&CatalogStatusResponse>,
    is_fetching: bool,
    latch: Option<&StatusHysteresisLatch>,
) -> &'static str {
    if let Some(cat) = catalog {
        if cat.is_syncing || cat.pending_updates > 0 || cat.stats.pending_updates > 0 {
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

/// Computes the native summary tooltip text for the header status pill.
pub fn compute_status_tooltip(
    health: Option<&HealthResponse>,
    catalog: Option<&CatalogStatusResponse>,
    latch: Option<&StatusHysteresisLatch>,
) -> String {
    if let Some(catalog_status) = catalog {
        let total = catalog_status.total_shows;
        let pending = if catalog_status.pending_updates > 0 {
            catalog_status.pending_updates
        } else {
            catalog_status.stats.pending_updates
        };
        let is_syncing = catalog_status.is_syncing || pending > 0;

        let sync_desc = if is_syncing && pending > 0 {
            format!("Syncing ({} remaining)", format_number(pending))
        } else if is_syncing {
            "Syncing".to_string()
        } else {
            "Up to date".to_string()
        };

        format!(
            "{} shows indexed • {sync_desc} • SQLite WAL Connected",
            format_number(total),
        )
    } else if health.is_some() || latch.is_some_and(|latch| latch.is_connected()) {
        "SQLite WAL Connected • Catalog ready".to_string()
    } else {
        "Failed to connect to local engine".to_string()
    }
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

    latch.update(|latch| {
        latch.record_poll(health_ok);
    });
    let current_latch = latch.get_untracked();

    let new_dot = compute_status_dot_class_with_latch(health, catalog, false, Some(&current_latch));
    dot_class.set(new_dot.to_string());

    if let Some(catalog_resp) = catalog {
        catalog_signal.set(Some(catalog_resp.clone()));
        let pending = if catalog_resp.pending_updates > 0 {
            catalog_resp.pending_updates
        } else {
            catalog_resp.stats.pending_updates
        };
        pending_updates.set(pending);

        let detailed = catalog_resp.stats.detailed_shows;
        let images = catalog_resp.stats.cached_images;
        let total = catalog_resp.stats.total_shows;

        let new_ratio = if total > 0 {
            format_header_status(detailed, images, total)
        } else if health.is_some() {
            "Ready".to_string()
        } else {
            "Connecting...".to_string()
        };
        ratio_text.set(new_ratio);

        let tooltip = compute_status_tooltip(health, Some(catalog_resp), Some(&current_latch));
        tooltip_text.set(tooltip);
    } else if health.is_some() {
        ratio_text.set("Ready".to_string());
        tooltip_text.set(compute_status_tooltip(health, None, Some(&current_latch)));
    } else if current_latch.is_connected() {
        // Transient dropped poll: retain current ratio_text and tooltip_text without flickering red/offline
    } else {
        dot_class.set("dot-error".to_string());
        ratio_text.set("Offline".to_string());
        tooltip_text.set(compute_status_tooltip(None, None, Some(&current_latch)));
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
    #[prop(optional)] tooltip_text: Option<RwSignal<String>>,
) -> impl IntoView {
    let initial_healthy = initial_health
        .as_ref()
        .map(|h| h.status == HealthStatus::Ok && h.database == DbStatus::Connected)
        .unwrap_or(false);

    let latch = latch
        .unwrap_or_else(|| RwSignal::new(StatusHysteresisLatch::with_initial(3, initial_healthy)));

    let initial_dot = compute_status_dot_class_with_latch(
        initial_health.as_ref(),
        initial_catalog.as_ref(),
        initial_health.is_none() && initial_catalog.is_none(),
        Some(&latch.get_untracked()),
    );

    let dot_class = dot_class.unwrap_or_else(|| RwSignal::new(initial_dot.to_string()));
    let catalog = catalog.unwrap_or_else(|| RwSignal::new(initial_catalog.clone()));
    let card_open = card_open.unwrap_or_else(|| RwSignal::new(false));

    let initial_tooltip = compute_status_tooltip(
        initial_health.as_ref(),
        initial_catalog.as_ref(),
        Some(&latch.get_untracked()),
    );
    let tooltip_text = tooltip_text.unwrap_or_else(|| RwSignal::new(initial_tooltip));
    let _ = &tooltip_text;

    let pipelines =
        Signal::derive(move || compute_pipeline_views(&dot_class.get(), catalog.get().as_ref()));
    let total_shows = Signal::derive(move || {
        catalog
            .get()
            .map(|c| {
                if c.total_shows > 0 {
                    c.total_shows
                } else {
                    c.stats.total_shows
                }
            })
            .unwrap_or(0)
    });
    let pending_jobs = Signal::derive(move || {
        catalog
            .get()
            .map(|c| {
                if c.pending_updates > 0 {
                    c.pending_updates
                } else {
                    c.stats.pending_updates
                }
            })
            .unwrap_or(0)
    });
    let is_syncing = Signal::derive(move || catalog.get().map(|c| c.is_syncing).unwrap_or(false));
    let last_synced_at = Signal::derive(move || {
        catalog
            .get()
            .and_then(|catalog_resp| catalog_resp.last_synced_at)
    });

    #[cfg(target_arch = "wasm32")]
    {
        let ratio_text = RwSignal::new(String::new());
        let pending_updates = RwSignal::new(0);
        let watchlist_ctx = use_context::<crate::components::WatchlistContext>();

        let fetch_status = move || {
            leptos::task::spawn_local(async move {
                let status_opt = match Request::get("/api/v1/status")
                    .header("Cache-Control", "no-cache")
                    .header("Pragma", "no-cache")
                    .send()
                    .await
                {
                    Ok(res) if res.ok() => res.json::<SystemStatusResponse>().await.ok(),
                    _ => None,
                };

                let (health, catalog_poll) = match &status_opt {
                    Some(s) => {
                        if let Some(ctx) = watchlist_ctx {
                            let server_ids: std::collections::HashSet<String> =
                                s.watchlist_show_ids.iter().cloned().collect();
                            ctx.0.update(|ids| {
                                ids.retain(|item| {
                                    !item.chars().all(|c| c.is_ascii_digit())
                                        || server_ids.contains(item)
                                });
                                for id in server_ids {
                                    ids.insert(id);
                                }
                            });
                        }
                        (Some(s.health.clone()), Some(s.catalog.clone()))
                    }
                    None => (None, None),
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

        // Periodically refresh in the background every 3 seconds (skipping when tab is hidden)
        let interval_handle = leptos::prelude::set_interval_with_handle(
            move || {
                let is_hidden = leptos::web_sys::window()
                    .and_then(|w| w.document())
                    .map(|d| d.hidden())
                    .unwrap_or(false);
                if !is_hidden {
                    fetch_status();
                }
            },
            std::time::Duration::from_secs(3),
        );

        let vis_handle = window_event_listener(leptos::ev::visibilitychange, move |_| {
            let is_hidden = leptos::web_sys::window()
                .and_then(|w| w.document())
                .map(|d| d.hidden())
                .unwrap_or(false);
            if !is_hidden {
                fetch_status();
            }
        });

        on_cleanup(move || {
            if let Ok(handle) = interval_handle {
                handle.clear();
            }
            drop(vis_handle);
        });
    }

    view! {
        <div class="header-status-pill ambient-status-pill" role="status" aria-live="polite">
            <div
                class="status-pill-inner"
                tabindex="0"
                on:mouseenter=move |_| set_card_open(card_open, true)
                on:mouseleave=move |_| set_card_open(card_open, false)
                on:focusin=move |_| set_card_open(card_open, true)
                on:focusout=move |_| set_card_open(card_open, false)
            >
                <AmbientStatusDot
                    dot_class=dot_class
                    pipelines=pipelines
                    total_shows=total_shows
                    pending_jobs=pending_jobs
                    is_syncing=is_syncing
                    last_synced_at=last_synced_at
                    card_open=card_open
                />
                <span class="status-pill-text">
                    {move || {
                        format_header_status_summary(
                            total_shows.get(),
                            pending_jobs.get(),
                            is_syncing.get(),
                        )
                    }}
                </span>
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
            tooltip_text: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("header-status-pill"));
        assert!(html.contains("dot-connected"));
        assert!(html.contains("ambient-status-dot"));
        assert!(html.contains("status-pill-text"));
        assert!(html.contains("232,524 shows • Idle"));
        assert!(!html.contains("status-counts"));
        assert!(!html.contains("title="));
    }
}
