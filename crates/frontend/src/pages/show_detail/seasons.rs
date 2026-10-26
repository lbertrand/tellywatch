//! Season and episode accordions with interactive watch state toggling.

use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{EpisodeDetail, SeasonDetail};

/// Dispatches an HTTP request to toggle an episode watch state.
pub async fn request_toggle_episode_watch(
    show_id: &str,
    season_number: u32,
    episode_number: u32,
    watched: bool,
) -> Result<(), String> {
    let payload = serde_json::json!({
        "show_id": show_id,
        "season_number": season_number,
        "episode_number": episode_number,
        "watched": watched,
    });

    let response = Request::post("/api/v1/watch/episode")
        .header("content-type", "application/json")
        .json(&payload)
        .map_err(|e| format!("Serialization error: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    if response.ok() {
        Ok(())
    } else {
        Err(format!(
            "Failed to toggle episode watch status: {}",
            response.status()
        ))
    }
}

/// Computes the next episode toggle state and dispatches the callback if present.
pub fn compute_episode_toggle_action(
    season_number: u32,
    episode_number: u32,
    current_state: bool,
    on_toggle: Option<&Callback<(u32, u32, bool)>>,
) -> bool {
    let next_state = !current_state;
    if let Some(callback) = on_toggle {
        callback.run((season_number, episode_number, next_state));
    }
    next_state
}

/// Dispatches episode toggle state update and triggers local async HTTP request.
pub fn execute_episode_toggle(
    watched_signal: RwSignal<bool>,
    show_id: &str,
    season_number: u32,
    episode_number: u32,
    on_toggle: Option<&Callback<(u32, u32, bool)>>,
) -> bool {
    let next_state = compute_episode_toggle_action(
        season_number,
        episode_number,
        watched_signal.get(),
        on_toggle,
    );
    watched_signal.set(next_state);

    #[cfg(target_arch = "wasm32")]
    {
        let target_show_id = show_id.to_string();
        leptos::task::spawn_local(async move {
            let _ = request_toggle_episode_watch(
                &target_show_id,
                season_number,
                episode_number,
                next_state,
            )
            .await;
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = show_id;

    next_state
}

/// Episode row component rendering title, air date, and interactive watch toggle button.
#[component]
pub fn EpisodeRow(
    show_id: String,
    episode: EpisodeDetail,
    #[prop(optional)] on_toggle: Option<Callback<(u32, u32, bool)>>,
) -> impl IntoView {
    let season_number = episode.season_number;
    let episode_number = episode.episode_number;
    let watched_signal = RwSignal::new(episode.watched);
    let title = episode.name.clone();
    let air_date = episode.air_date.clone();

    let show_id_click = show_id.clone();
    let handle_toggle = move |ev: leptos::web_sys::MouseEvent| {
        ev.stop_propagation();
        execute_episode_toggle(
            watched_signal,
            &show_id_click,
            season_number,
            episode_number,
            on_toggle.as_ref(),
        );
    };

    view! {
        <div
            class="episode-row"
            data-season=season_number
            data-season-number=season_number
            data-episode=episode_number
            data-episode-number=episode_number
        >
            <div class="episode-info">
                <span class="episode-index-badge">{format!("E{episode_number}")}</span>
                <span class="episode-title">{title}</span>
                {if let Some(date) = air_date {
                    view! { <span class="episode-air-date">{date}</span> }.into_any()
                } else {
                    view! { <span class="no-air-date" /> }.into_any()
                }}
            </div>
            <button
                type="button"
                class=move || {
                    if watched_signal.get() {
                        "episode-watch-toggle watched"
                    } else {
                        "episode-watch-toggle unwatched"
                    }
                }
                aria-label=format!("Toggle Season {season_number} Episode {episode_number} Watched")
                on:click=handle_toggle
            >
                {move || {
                    if watched_signal.get() {
                        "✓ Watched"
                    } else {
                        "Mark Watched"
                    }
                }}
            </button>
        </div>
    }
}

/// Dispatches an HTTP request to mark an entire season watched for a show.
pub async fn request_mark_season_watched(
    show_id: &str,
    season_number: u32,
    watched: bool,
) -> Result<shared::models::ShowProgress, String> {
    let payload = serde_json::json!({
        "show_id": show_id,
        "season_number": season_number,
        "watched": watched,
    });

    let response = Request::post("/api/v1/watch/season")
        .header("content-type", "application/json")
        .json(&payload)
        .map_err(|e| format!("Serialization error: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    if response.ok() {
        response
            .json::<shared::models::ShowProgress>()
            .await
            .map_err(|e| format!("Failed to parse season progress: {e}"))
    } else {
        Err(format!(
            "Season watch request failed with status {}",
            response.status()
        ))
    }
}

/// Marks all episodes in the season signal as watched, invokes the callback, and dispatches the HTTP request.
pub fn execute_mark_season_watched(
    episodes_signal: RwSignal<Vec<EpisodeDetail>>,
    show_id: &str,
    season_number: u32,
    on_season_watched: Option<&Callback<u32>>,
) {
    episodes_signal.update(|episodes| {
        for ep in episodes.iter_mut() {
            ep.watched = true;
        }
    });

    if let Some(cb) = on_season_watched {
        cb.run(season_number);
    }

    #[cfg(target_arch = "wasm32")]
    {
        let sid = show_id.to_string();
        leptos::task::spawn_local(async move {
            let _ = request_mark_season_watched(&sid, season_number, true).await;
        });
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = show_id;
}

/// Expandable accordion item for a single TV series season.
#[component]
pub fn SeasonAccordionItem(
    show_id: String,
    season: SeasonDetail,
    #[prop(optional)] is_expanded: Option<RwSignal<bool>>,
    #[prop(optional)] on_episode_toggle: Option<Callback<(u32, u32, bool)>>,
    #[prop(optional)] on_season_watched: Option<Callback<u32>>,
) -> impl IntoView {
    let season_number = season.season_number;
    let season_name = season.name.clone();
    let episode_count = season.episode_count;
    let expanded = is_expanded.unwrap_or_else(|| RwSignal::new(season_number == 1));

    let episodes_signal = RwSignal::new(season.episodes.clone());

    let show_id_season = show_id.clone();
    let handle_mark_season = move |ev: leptos::web_sys::MouseEvent| {
        ev.stop_propagation();
        execute_mark_season_watched(
            episodes_signal,
            &show_id_season,
            season_number,
            on_season_watched.as_ref(),
        );
    };

    view! {
        <div class="season-accordion-item" data-season=season_number data-season-number=season_number>
            <div class="season-accordion-header">
                <button
                    type="button"
                    class="season-header-title-btn"
                    aria-expanded=move || expanded.get().to_string()
                    on:click=move |_| expanded.update(|e| *e = !*e)
                >
                    <div class="season-header-title-group">
                        <span class="season-name">{season_name.clone()}</span>
                        <span class="season-episode-count-badge">
                            {format!("{episode_count} Episodes")}
                        </span>
                    </div>
                    <span class="season-chevron" aria-hidden="true">
                        {move || if expanded.get() { "▾" } else { "▸" }}
                    </span>
                </button>
                <button
                    type="button"
                    class="season-mark-watched-btn btn-mark-season-watched"
                    aria-label=format!("Mark {season_name} Watched")
                    on:click=handle_mark_season
                >
                    "Mark Season Watched"
                </button>
            </div>
            {move || {
                if expanded.get() {
                    let episodes_list = episodes_signal.get();
                    let target_show_id = show_id.clone();
                    let callback = on_episode_toggle;
                    view! {
                        <div class="season-episodes-list">
                            {episodes_list.into_iter().map(|episode_item| {
                                EpisodeRow(EpisodeRowProps {
                                    show_id: target_show_id.clone(),
                                    episode: episode_item,
                                    on_toggle: callback,
                                })
                            }).collect_view()}
                        </div>
                    }.into_any()
                } else {
                    view! { <span class="season-collapsed-placeholder" style="display: none;" /> }.into_any()
                }
            }}
        </div>
    }
}

/// Top-level Season Accordion container rendering all seasons for a show.
#[component]
pub fn SeasonAccordion(
    show_id: String,
    seasons: Vec<SeasonDetail>,
    #[prop(optional)] on_episode_toggle: Option<Callback<(u32, u32, bool)>>,
    #[prop(optional)] on_season_watched: Option<Callback<u32>>,
) -> impl IntoView {
    if seasons.is_empty() {
        return view! {
            <section class="season-accordion-section empty" aria-label="Seasons and Episodes">
                <p class="season-accordion-empty">"No seasons available for this title."</p>
            </section>
        }
        .into_any();
    }

    view! {
        <section class="season-accordion-section" aria-label="Seasons and Episodes">
            <h2 class="season-accordion-heading">"Seasons & Episodes"</h2>
            <div class="season-accordion-list">
                {seasons.into_iter().map(|season_item| {
                    let target_show_id = show_id.clone();
                    let callback = on_episode_toggle;
                    SeasonAccordionItem(SeasonAccordionItemProps {
                        show_id: target_show_id,
                        season: season_item,
                        is_expanded: None,
                        on_episode_toggle: callback,
                        on_season_watched,
                    })
                }).collect_view()}
            </div>
        </section>
    }
    .into_any()
}
