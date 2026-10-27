//! Ambient status indicator and telemetry card (Catalog Data & Poster Cache).

use leptos::prelude::*;
use shared::models::{CatalogStatusResponse, WorkerLaneStatus};

use crate::components::settings::format_last_synced;

const LANE_NAMES: [&str; 3] = ["Metadata", "Images", "Episodes"];
const PIPELINE_NAMES: [&str; 2] = ["Catalog Data", "Poster Cache"];
const OVERALL_DISCONNECTED_CLASSES: [&str; 2] = ["dot-error", "dot-loading"];

/// Per-lane / per-pipeline view model rendered in the hover card.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneView {
    pub name: String,
    pub dot_class: &'static str,
    pub state: String,
    pub percent: f64,
    pub pending: u64,
}

pub type PipelineView = LaneView;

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

/// Builds the three lane views for backwards-compatibility.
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

/// Builds dual pipeline telemetry views (Catalog Data & Poster Cache).
pub fn compute_pipeline_views(
    overall_dot_class: &str,
    catalog: Option<&CatalogStatusResponse>,
) -> [PipelineView; 2] {
    let disconnected = OVERALL_DISCONNECTED_CLASSES.contains(&overall_dot_class);
    let disconnected_class = if overall_dot_class == "dot-loading" {
        "dot-loading"
    } else {
        "dot-error"
    };
    let stats = catalog.map(|c| &c.stats);
    let total_shows = stats.map_or(0, |s| s.total_shows);
    let detailed_shows = stats.map_or(0, |s| s.detailed_shows);
    let shows_with_episodes = stats.map_or(0, |s| s.shows_with_episodes);
    let catalog_done = detailed_shows.min(shows_with_episodes);
    let cached_images = stats.map_or(0, |s| s.cached_images);
    let total_images = stats.map_or(0, |s| {
        if s.total_images > 0 {
            s.total_images
        } else {
            s.total_shows
        }
    });

    let is_syncing = catalog.is_some_and(|c| c.is_syncing);

    // Pipeline 0: Catalog Data
    let catalog_worker = catalog.and_then(|c| {
        c.worker_lanes
            .iter()
            .find(|w| w.name == "Catalog Data" || w.name == "Metadata")
    });
    let catalog_dot_class = if disconnected {
        disconnected_class
    } else {
        lane_dot_class(catalog_worker, is_syncing)
    };
    let catalog_state = if disconnected {
        "offline".to_string()
    } else {
        catalog_worker.map_or_else(
            || {
                if is_syncing {
                    "working".to_string()
                } else {
                    "idle".to_string()
                }
            },
            |w| w.state.clone(),
        )
    };

    // Pipeline 1: Poster Cache
    let poster_worker = catalog.and_then(|c| {
        c.worker_lanes
            .iter()
            .find(|w| w.name == "Poster Cache" || w.name == "Images")
    });
    let poster_dot_class = if disconnected {
        disconnected_class
    } else {
        lane_dot_class(poster_worker, is_syncing)
    };
    let poster_state = if disconnected {
        "offline".to_string()
    } else {
        poster_worker.map_or_else(
            || {
                if is_syncing {
                    "working".to_string()
                } else {
                    "idle".to_string()
                }
            },
            |w| w.state.clone(),
        )
    };

    [
        PipelineView {
            name: PIPELINE_NAMES[0].to_string(),
            dot_class: catalog_dot_class,
            state: catalog_state,
            percent: percent_of(catalog_done, total_shows),
            pending: total_shows.saturating_sub(catalog_done),
        },
        PipelineView {
            name: PIPELINE_NAMES[1].to_string(),
            dot_class: poster_dot_class,
            state: poster_state,
            percent: percent_of(cached_images, total_images),
            pending: total_images.saturating_sub(cached_images),
        },
    ]
}

/// Opens or closes the telemetry hover card (mouse hover or keyboard focus).
pub fn set_card_open(card_open: RwSignal<bool>, open: bool) {
    card_open.set(open);
}

/// Single ambient status dot with an accessible hover card showing dual pipelines.
#[component]
pub fn AmbientStatusDot(
    #[prop(into)] dot_class: Signal<String>,
    #[prop(into)] pipelines: Signal<[PipelineView; 2]>,
    #[prop(into)] last_synced_at: Signal<Option<String>>,
    card_open: RwSignal<bool>,
) -> impl IntoView {
    view! {
        <div
            class="ambient-dot-indicator"
            tabindex="0"
            aria-describedby="lane-telemetry"
            on:mouseenter=move |_| set_card_open(card_open, true)
            on:mouseleave=move |_| set_card_open(card_open, false)
            on:focusin=move |_| set_card_open(card_open, true)
            on:focusout=move |_| set_card_open(card_open, false)
        >
            <div class="ambient-dot-container">
                <span
                    class=move || format!("status-dot ambient-status-dot {}", dot_class.get())
                    aria-label=move || format!("Engine Status: {}", dot_class.get())
                />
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
                                on:mouseenter=move |_| set_card_open(card_open, true)
                                on:mouseleave=move |_| set_card_open(card_open, false)
                            >
                                {pipelines
                                    .get()
                                    .into_iter()
                                    .map(|pipeline| {
                                        view! {
                                            <div class="telemetry-lane" data-pipeline=pipeline.name.clone()>
                                                <span class=format!("status-dot {}", pipeline.dot_class) />
                                                <span class="telemetry-lane-name">{pipeline.name.clone()}</span>
                                                <span class="telemetry-lane-state">{pipeline.state.clone()}</span>
                                                <span class="telemetry-lane-percent">
                                                    {format!("{:.1}%", pipeline.percent)}
                                                </span>
                                                <span class="telemetry-lane-pending">
                                                    {format!("{} pending", pipeline.pending)}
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
