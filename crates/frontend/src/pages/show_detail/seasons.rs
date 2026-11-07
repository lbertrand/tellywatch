//! Season and episode accordions with interactive watch state toggling.

use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{EpisodeDetail, NextEpisodeAirInfo, SeasonDetail};

/// Watch progress status for an individual season.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SeasonWatchStatus {
    Unstarted,
    InProgress,
    CaughtUp,
    Completed,
}

impl SeasonWatchStatus {
    pub fn is_in_progress(&self) -> bool {
        matches!(self, Self::InProgress)
    }

    pub fn is_caught_up(&self) -> bool {
        matches!(self, Self::CaughtUp)
    }

    pub fn is_completed(&self) -> bool {
        matches!(self, Self::Completed)
    }
}

/// Evaluates the watch status of a season based on its episodes and optional upcoming episode information.
/// - Unstarted: No episodes watched (or empty episodes)
/// - InProgress: User has watched at least one episode, but has unwatched aired episodes remaining
/// - CaughtUp: All aired episodes in an active season are watched, with upcoming unreleased episodes remaining
/// - Completed: All episodes in the season are watched and no upcoming unreleased episodes in this season
pub fn compute_season_watch_status(
    season: &SeasonDetail,
    next_episode_to_air: Option<&NextEpisodeAirInfo>,
) -> SeasonWatchStatus {
    if season.episodes.is_empty() {
        return SeasonWatchStatus::Unstarted;
    }

    let watched_count = season.episodes.iter().filter(|e| e.watched).count();
    let total_episodes = season.episodes.len();

    if watched_count == 0 {
        SeasonWatchStatus::Unstarted
    } else if watched_count == total_episodes {
        let has_upcoming = next_episode_to_air
            .map(|next| next.season_number == season.season_number)
            .unwrap_or(false);
        if has_upcoming {
            SeasonWatchStatus::CaughtUp
        } else {
            SeasonWatchStatus::Completed
        }
    } else {
        if let Some(next) = next_episode_to_air {
            if next.season_number == season.season_number {
                let aired_episodes: Vec<&EpisodeDetail> = season
                    .episodes
                    .iter()
                    .filter(|e| e.episode_number < next.episode_number)
                    .collect();
                if !aired_episodes.is_empty() && aired_episodes.iter().all(|e| e.watched) {
                    return SeasonWatchStatus::CaughtUp;
                }
            }
        }
        SeasonWatchStatus::InProgress
    }
}

/// Determines if the user is caught up with all aired episodes for a series
/// that has upcoming episodes scheduled to air.
pub fn is_series_caught_up(
    seasons: &[SeasonDetail],
    next_episode_to_air: Option<&NextEpisodeAirInfo>,
) -> bool {
    let next = match next_episode_to_air {
        Some(n) => n,
        None => return false,
    };
    if seasons.is_empty() {
        return false;
    }
    let total_watched: usize = seasons
        .iter()
        .filter(|s| s.season_number > 0)
        .map(|s| s.episodes.iter().filter(|e| e.watched).count())
        .sum();
    if total_watched == 0 {
        return false;
    }

    for s in seasons {
        if s.season_number == 0 {
            continue;
        }
        let status = compute_season_watch_status(s, Some(next));
        match status {
            SeasonWatchStatus::InProgress => return false,
            SeasonWatchStatus::Unstarted => {
                if s.season_number < next.season_number
                    || (s.season_number == next.season_number && next.episode_number > 1)
                {
                    return false;
                }
            }
            SeasonWatchStatus::CaughtUp | SeasonWatchStatus::Completed => {}
        }
    }
    true
}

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
    #[prop(optional)] status: Option<SeasonWatchStatus>,
    #[prop(optional)] next_episode_to_air: Option<NextEpisodeAirInfo>,
    #[prop(optional)] on_episode_toggle: Option<Callback<(u32, u32, bool)>>,
    #[prop(optional)] on_season_watched: Option<Callback<u32>>,
) -> impl IntoView {
    let _ = status;
    let season_number = season.season_number;
    let season_name = season.name.clone();
    let episode_count = season.episode_count;
    let expanded = is_expanded.unwrap_or_else(|| RwSignal::new(false));

    let episodes_signal = RwSignal::new(season.episodes.clone());
    let next_ep_for_status = next_episode_to_air.clone();

    let current_status = Memo::new(move |_| {
        let eps = episodes_signal.get();
        let s = SeasonDetail {
            season_number,
            episode_count,
            name: season_name.clone(),
            episodes: eps,
        };
        compute_season_watch_status(&s, next_ep_for_status.as_ref())
    });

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
                        <span class="season-name">{season.name.clone()}</span>
                        <span class="season-episode-count-badge">
                            {format!("{episode_count} Episodes")}
                        </span>
                        {move || match current_status.get() {
                            SeasonWatchStatus::CaughtUp => view! {
                                <span class="season-status-badge badge-caught-up" data-status="caught-up">"Caught Up"</span>
                            }.into_any(),
                            SeasonWatchStatus::Completed => view! {
                                <span class="season-status-badge badge-completed" data-status="completed">"Completed"</span>
                            }.into_any(),
                            _ => view! { <span class="season-status-none" /> }.into_any(),
                        }}
                    </div>
                    <span class="season-chevron" aria-hidden="true">
                        {move || if expanded.get() { "▾" } else { "▸" }}
                    </span>
                </button>
                <button
                    type="button"
                    class="season-mark-watched-btn btn-mark-season-watched"
                    aria-label=format!("Mark {} Watched", season.name)
                    on:click=handle_mark_season
                >
                    "Mark Season Watched"
                </button>
            </div>
            {move || {
                if expanded.get() {
                    let episodes_list = episodes_signal.get();
                    let target_show_id = show_id.clone();
                    let on_ep_cb = on_episode_toggle;
                    view! {
                        <div class="season-episodes-list">
                            {episodes_list.into_iter().map(|episode_item| {
                                let ep_cb = {
                                    let episodes_signal = episodes_signal;
                                    let on_ep_cb = on_ep_cb;
                                    Callback::new(move |(s_num, ep_num, new_watched): (u32, u32, bool)| {
                                        episodes_signal.update(|eps| {
                                            if let Some(ep) = eps.iter_mut().find(|e| e.season_number == s_num && e.episode_number == ep_num) {
                                                ep.watched = new_watched;
                                            }
                                        });
                                        if let Some(cb) = on_ep_cb.as_ref() {
                                            cb.run((s_num, ep_num, new_watched));
                                        }
                                    })
                                };
                                EpisodeRow(EpisodeRowProps {
                                    show_id: target_show_id.clone(),
                                    episode: episode_item,
                                    on_toggle: Some(ep_cb),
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

/// Top-level Season Accordion container rendering all seasons for a show in reverse numerical order,
/// collapsing all seasons by default unless exactly one season is actively in-progress with unwatched episodes.
#[component]
pub fn SeasonAccordion(
    show_id: String,
    seasons: Vec<SeasonDetail>,
    #[prop(default = None)] next_episode_to_air: Option<NextEpisodeAirInfo>,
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

    // Sort seasons in reverse numerical order (e.g. Season 4, Season 3, Season 2, Season 1)
    let mut sorted_seasons = seasons;
    sorted_seasons.sort_by(|a, b| b.season_number.cmp(&a.season_number));

    let in_progress_season_num = sorted_seasons
        .iter()
        .find(|s| {
            compute_season_watch_status(s, next_episode_to_air.as_ref())
                == SeasonWatchStatus::InProgress
        })
        .map(|s| s.season_number);

    view! {
        <section class="season-accordion-section" aria-label="Seasons and Episodes">
            <h2 class="season-accordion-heading">"Seasons & Episodes"</h2>
            <div class="season-accordion-list">
                {sorted_seasons.into_iter().map(|season_item| {
                    let target_show_id = show_id.clone();
                    let callback = on_episode_toggle;
                    let is_default_expanded = in_progress_season_num == Some(season_item.season_number);
                    let item_status = compute_season_watch_status(&season_item, next_episode_to_air.as_ref());
                    SeasonAccordionItem(SeasonAccordionItemProps {
                        show_id: target_show_id,
                        season: season_item,
                        is_expanded: Some(RwSignal::new(is_default_expanded)),
                        status: Some(item_status),
                        next_episode_to_air: next_episode_to_air.clone(),
                        on_episode_toggle: callback,
                        on_season_watched,
                    })
                }).collect_view()}
            </div>
        </section>
    }
    .into_any()
}
