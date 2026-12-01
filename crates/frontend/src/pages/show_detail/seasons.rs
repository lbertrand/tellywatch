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

    let watched_count = season
        .episodes
        .iter()
        .filter(|episode| episode.watched)
        .count();
    let total_episodes = season.episodes.len();

    if watched_count == 0 {
        SeasonWatchStatus::Unstarted
    } else if watched_count == total_episodes {
        let has_upcoming = next_episode_to_air
            .map(|next_episode| {
                next_episode.season_number == season.season_number
                    && crate::utils::date::is_future_or_today(&next_episode.air_date)
            })
            .unwrap_or(false);
        if has_upcoming {
            SeasonWatchStatus::CaughtUp
        } else {
            SeasonWatchStatus::Completed
        }
    } else {
        // Any unwatched episode that has already aired means the user is InProgress, NOT CaughtUp
        let has_unwatched_aired = season.episodes.iter().any(|episode| {
            if episode.watched {
                return false;
            }
            if let Some(ref d) = episode.air_date {
                !crate::utils::date::is_future_or_today(d)
            } else {
                false
            }
        });

        if has_unwatched_aired {
            return SeasonWatchStatus::InProgress;
        }

        if let Some(next_episode) = next_episode_to_air {
            if next_episode.season_number == season.season_number {
                let next_is_future = crate::utils::date::is_future_or_today(&next_episode.air_date);
                if next_is_future {
                    let aired_episodes: Vec<&EpisodeDetail> = season
                        .episodes
                        .iter()
                        .filter(|episode| episode.episode_number < next_episode.episode_number)
                        .collect();
                    if !aired_episodes.is_empty()
                        && aired_episodes.iter().all(|episode| episode.watched)
                    {
                        return SeasonWatchStatus::CaughtUp;
                    }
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
    if seasons.is_empty() {
        return false;
    }

    let total_watched: usize = seasons
        .iter()
        .filter(|season| season.season_number > 0)
        .map(|season| {
            season
                .episodes
                .iter()
                .filter(|episode| episode.watched)
                .count()
        })
        .sum();
    if total_watched == 0 {
        return false;
    }

    if let Some(next_episode) = next_episode_to_air {
        // Series is only caught up if the scheduled episode is actually in the future (today or later)
        if !crate::utils::date::is_future_or_today(&next_episode.air_date) {
            return false;
        }

        for season in seasons {
            if season.season_number == 0 {
                continue;
            }
            let status = compute_season_watch_status(season, Some(next_episode));
            match status {
                SeasonWatchStatus::InProgress => return false,
                SeasonWatchStatus::Unstarted => {
                    if season.season_number < next_episode.season_number
                        || (season.season_number == next_episode.season_number
                            && next_episode.episode_number > 1)
                    {
                        return false;
                    }
                }
                SeasonWatchStatus::CaughtUp | SeasonWatchStatus::Completed => {}
            }
        }
        true
    } else {
        // When next_episode_to_air is None (e.g. Citadel S1-S2 all watched, or unconfirmed UK drop):
        // An ongoing series is caught up once at least one regular season is completed and every
        // remaining regular season is either completed or unstarted awaiting UK confirmation
        // (with no already-aired confirmed UK episodes left unwatched).
        let regular_seasons: Vec<&SeasonDetail> =
            seasons.iter().filter(|s| s.season_number > 0).collect();

        let has_completed_season = regular_seasons
            .iter()
            .any(|s| compute_season_watch_status(s, None) == SeasonWatchStatus::Completed);

        let has_unstarted_with_past_air_date = regular_seasons.iter().any(|s| {
            compute_season_watch_status(s, None) == SeasonWatchStatus::Unstarted
                && s.episodes.iter().any(|ep| {
                    let is_unconfirmed_or_tba = matches!(
                        ep.regional_date,
                        Some(
                            shared::models::RegionalDate::Unconfirmed
                                | shared::models::RegionalDate::Tba
                                | shared::models::RegionalDate::OriginDateOnly { .. }
                        )
                    );
                    !is_unconfirmed_or_tba
                        && ep
                            .air_date
                            .as_deref()
                            .is_some_and(|d| !crate::utils::date::is_future_or_today(d))
                })
        });

        let all_prior_completed = regular_seasons.iter().all(|s| {
            let st = compute_season_watch_status(s, None);
            st == SeasonWatchStatus::Completed || st == SeasonWatchStatus::Unstarted
        });

        has_completed_season && !has_unstarted_with_past_air_date && all_prior_completed
    }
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

/// Formats an episode's air date for display in EpisodeRow and EpisodeCard,
/// surfacing UK linear broadcast channel/time or canonical origin-country air date fallback.
pub fn format_episode_air_date(episode: &EpisodeDetail) -> Option<String> {
    match &episode.regional_date {
        Some(shared::models::RegionalDate::Confirmed {
            date,
            air_time,
            network_or_provider,
            source: shared::models::DateSource::UkEpg,
        }) => shared::models::AvailabilityBadge::LinearBroadcast {
            channel: network_or_provider
                .clone()
                .unwrap_or_else(|| "Sky One".to_string()),
            air_date: date.clone(),
            air_time: air_time.clone().unwrap_or_default(),
        }
        .display_label(),
        Some(shared::models::RegionalDate::OriginDateOnly {
            origin_country,
            date,
        }) => shared::models::AvailabilityBadge::OriginDateFallback {
            origin_country: origin_country.clone(),
            air_date: date.clone(),
            has_aired: !crate::utils::date::is_strictly_future(date),
        }
        .display_label(),
        _ => episode.air_date.clone(),
    }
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
    let air_date = format_episode_air_date(&episode);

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

/// Dispatches an HTTP request to mark an entire series watched or unwatched for a show.
pub async fn request_mark_series_watched(
    show_id: &str,
    watched: bool,
) -> Result<shared::models::ShowProgress, String> {
    let payload = serde_json::json!({
        "show_id": show_id,
        "watched": watched,
    });

    let response = Request::post("/api/v1/watch/series")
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
            .map_err(|e| format!("Failed to parse series progress: {e}"))
    } else {
        Err(format!(
            "Series watch request failed with status {}",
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
    #[prop(optional)] next_episode_to_air: Option<NextEpisodeAirInfo>,
    #[prop(optional)] on_episode_toggle: Option<Callback<(u32, u32, bool)>>,
    #[prop(optional)] on_season_watched: Option<Callback<u32>>,
) -> impl IntoView {
    let season_number = season.season_number;
    let season_name = season.name.clone();
    let episode_count = season.episode_count;
    let expanded = is_expanded.unwrap_or_else(|| RwSignal::new(false));

    let episodes_signal = RwSignal::new(season.episodes.clone());
    let next_episode_for_status = next_episode_to_air.clone();

    let current_status = Memo::new(move |_| {
        let episodes = episodes_signal.get();
        let season_detail = SeasonDetail {
            season_number,
            episode_count,
            name: season_name.clone(),
            episodes,
        };
        compute_season_watch_status(&season_detail, next_episode_for_status.as_ref())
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
                    on:click=move |_| expanded.update(|is_current_expanded| *is_current_expanded = !*is_current_expanded)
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
                    let on_episode_toggle_callback = on_episode_toggle;
                    view! {
                        <div class="season-episodes-list">
                            {episodes_list.into_iter().map(|episode_item| {
                                let episode_toggle_callback = Callback::new(move |(toggled_season_number, toggled_episode_number, new_watched): (u32, u32, bool)| {
                                    episodes_signal.update(|episodes| {
                                        if let Some(episode) = episodes.iter_mut().find(|episode| episode.season_number == toggled_season_number && episode.episode_number == toggled_episode_number) {
                                            episode.watched = new_watched;
                                        }
                                    });
                                    if let Some(callback) = on_episode_toggle_callback.as_ref() {
                                        callback.run((toggled_season_number, toggled_episode_number, new_watched));
                                    }
                                });
                                EpisodeRow(EpisodeRowProps {
                                    show_id: target_show_id.clone(),
                                    episode: episode_item,
                                    on_toggle: Some(episode_toggle_callback),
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
    sorted_seasons.sort_by_key(|season| std::cmp::Reverse(season.season_number));

    let in_progress_season_number = sorted_seasons
        .iter()
        .find(|season| {
            compute_season_watch_status(season, next_episode_to_air.as_ref())
                == SeasonWatchStatus::InProgress
        })
        .map(|season| season.season_number);

    view! {
        <section class="season-accordion-section" aria-label="Seasons and Episodes">
            <h2 class="season-accordion-heading">"Seasons & Episodes"</h2>
            <div class="season-accordion-list">
                {sorted_seasons.into_iter().map(|season_item| {
                    let target_show_id = show_id.clone();
                    let callback = on_episode_toggle;
                    let is_default_expanded = in_progress_season_number == Some(season_item.season_number);
                    SeasonAccordionItem(SeasonAccordionItemProps {
                        show_id: target_show_id,
                        season: season_item,
                        is_expanded: Some(RwSignal::new(is_default_expanded)),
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

pub use super::tabs::{
    resolve_still_url, EpisodeCard, EpisodeCardGrid, EpisodeCardGridProps, EpisodeCardProps,
    SeasonTabsSection, SeasonTabsSectionProps, SeasonTabsSelector, SeasonTabsSelectorProps,
};
