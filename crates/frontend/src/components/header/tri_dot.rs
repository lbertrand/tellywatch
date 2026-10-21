//! Three-dot (Metadata, Images, Episodes) telemetry indicator with an accessible hover card.

use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, WorkerLaneStatus};

use crate::components::settings::format_last_synced;

const LANE_NAMES: [&str; 3] = ["Metadata", "Images", "Episodes"];
const OVERALL_DISCONNECTED_CLASSES: [&str; 2] = ["dot-error", "dot-loading"];

/// Per-lane view model rendered as one dot plus one hover card row.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneView {
    pub name: String,
    pub dot_class: &'static str,
    pub state: String,
    pub percent: f64,
    pub pending: u64,
}

fn percent_of(done: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        (done as f64 / total as f64) * 100.0
    }
}

fn lane_dot_class(worker: Option<&WorkerLaneStatus>, is_syncing: bool) -> &'static str {
    match worker {
        Some(w) if w.error_count > 0 || w.is_throttled => "dot-degraded",
        Some(w) if w.state != "idle" => "dot-syncing",
        Some(_) => "dot-connected",
        None if is_syncing => "dot-syncing",
        None => "dot-connected",
    }
}

/// Builds the three lane views. When the overall status is disconnected (offline or still
/// loading), every lane shares that state so the three dots always agree.
pub fn compute_lane_views(
    overall_dot_class: &str,
    catalog: Option<&CatalogStatusResponse>,
) -> [LaneView; 3] {
    let disconnected = OVERALL_DISCONNECTED_CLASSES.contains(&overall_dot_class);
    let disconnected_class = if overall_dot_class == "dot-loading" {
        "dot-loading"
    } else {
        "dot-error"
    };
    let stats = catalog.map(|c| &c.stats);
    let total = stats.map_or(0, |s| s.total_shows);
    let totals_done = [
        (stats.map_or(0, |s| s.detailed_shows), total),
        (
            stats.map_or(0, |s| s.cached_images),
            stats.map_or(0, |s| s.total_images),
        ),
        (stats.map_or(0, |s| s.shows_with_episodes), total),
    ];

    std::array::from_fn(|i| {
        let name = LANE_NAMES[i];
        let (done, lane_total) = totals_done[i];
        let worker = catalog.and_then(|c| c.worker_lanes.iter().find(|w| w.name == name));
        let dot_class = if disconnected {
            disconnected_class
        } else {
            lane_dot_class(worker, catalog.is_some_and(|c| c.is_syncing))
        };
        let state = if disconnected {
            "offline".to_string()
        } else {
            worker.map_or_else(|| "unknown".to_string(), |w| w.state.clone())
        };
        LaneView {
            name: name.to_string(),
            dot_class,
            state,
            percent: percent_of(done, lane_total),
            pending: lane_total.saturating_sub(done),
        }
    })
}

/// Opens or closes the telemetry hover card (mouse hover or keyboard focus).
pub fn set_card_open(card_open: RwSignal<bool>, open: bool) {
    card_open.set(open);
}

/// Three discrete lane dots with a hover/focus telemetry card.
#[component]
pub fn TriDotIndicator(
    lanes: Signal<[LaneView; 3]>,
    last_synced_at: Signal<Option<String>>,
    card_open: RwSignal<bool>,
) -> impl IntoView {
    view! {
        <div
            class="tri-dot-indicator"
            tabindex="0"
            aria-describedby="lane-telemetry"
            on:mouseenter=move |_| set_card_open(card_open, true)
            on:mouseleave=move |_| set_card_open(card_open, false)
            on:focusin=move |_| set_card_open(card_open, true)
            on:focusout=move |_| set_card_open(card_open, false)
        >
            <div class="tri-dots">
                {move || {
                    lanes
                        .get()
                        .into_iter()
                        .map(|lane| {
                            view! {
                                <span
                                    class=format!("status-dot tri-dot {}", lane.dot_class)
                                    data-lane=lane.name.clone()
                                    aria-label=format!("{}: {}", lane.name, lane.state)
                                />
                            }
                        })
                        .collect_view()
                }}
            </div>
            {move || {
                card_open
                    .get()
                    .then(|| {
                        view! {
                            <div
                                class="telemetry-card"
                                id="lane-telemetry"
                                role="tooltip"
                            >
                                {lanes
                                    .get()
                                    .into_iter()
                                    .map(|lane| {
                                        view! {
                                            <div class="telemetry-lane">
                                                <span class=format!("status-dot {}", lane.dot_class) />
                                                <span class="telemetry-lane-name">{lane.name.clone()}</span>
                                                <span class="telemetry-lane-state">{lane.state.clone()}</span>
                                                <span class="telemetry-lane-percent">
                                                    {format!("{:.1}%", lane.percent)}
                                                </span>
                                                <span class="telemetry-lane-pending">
                                                    {format!("{} pending", lane.pending)}
                                                </span>
                                            </div>
                                        }
                                    })
                                    .collect_view()}
                                <div class="telemetry-last-sync">
                                    {format!(
                                        "Last sync: {}",
                                        format_last_synced(last_synced_at.get().as_deref()),
                                    )}
                                </div>
                            </div>
                        }
                    })
            }}
        </div>
    }
}
