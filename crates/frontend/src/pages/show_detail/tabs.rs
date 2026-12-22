//! Horizontal Season Tabs selector and 16:9 responsive episode card grid components.

use leptos::prelude::*;
use shared::models::{EpisodeDetail, NextEpisodeAirInfo, SeasonDetail};

use super::seasons::{compute_season_watch_status, execute_episode_toggle, SeasonWatchStatus};

/// Resolves a still URL or relative path into a fully-qualified local or remote endpoint path.
pub fn resolve_still_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed == "none" {
        String::new()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with('/') {
        format!("https://image.tmdb.org/t/p/w780{trimmed}")
    } else {
        format!("https://image.tmdb.org/t/p/w780/{trimmed}")
    }
}

/// 16:9 responsive episode card component rendering still artwork, episode numbers, runtime, synopsis, and watch toggling.
#[component]
pub fn EpisodeCard(
    show_id: String,
    episode: EpisodeDetail,
    #[prop(optional)] on_toggle: Option<Callback<(u32, u32, bool)>>,
) -> impl IntoView {
    let season_number = episode.season_number;
    let episode_number = episode.episode_number;
    let watched_signal = RwSignal::new(episode.watched);
    let title = episode.name.clone();
    let air_date = super::seasons::format_episode_air_date(&episode);
    let synopsis = episode
        .overview
        .clone()
        .filter(|o| !o.trim().is_empty())
        .unwrap_or_else(|| "No episode synopsis available in local catalog.".to_string());
    let runtime_str = episode.runtime.map(|r| format!("{r} min"));
    let still_src = episode
        .still_path
        .as_deref()
        .map(resolve_still_url)
        .filter(|s| !s.is_empty());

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
        <article
            class="episode-card"
            data-season=season_number
            data-season-number=season_number
            data-episode=episode_number
            data-episode-number=episode_number
        >
            <div class="episode-still-container aspect-[16/9]">
                {if let Some(src) = still_src {
                    view! {
                        <img
                            class="episode-still-img"
                            src=src
                            alt=format!("S{}:E{} - {} Still", season_number, episode_number, title)
                            loading="lazy"
                            decoding="async"
                        />
                    }.into_any()
                } else {
                    view! {
                        <div class="episode-still-fallback aspect-[16/9]">
                            <span class="episode-fallback-badge">{format!("E{episode_number}")}</span>
                        </div>
                    }.into_any()
                }}
                <div class="episode-still-overlay">
                    <span class="episode-index-badge">{format!("E{episode_number}")}</span>
                    {if let Some(rt) = runtime_str.clone() {
                        view! { <span class="episode-runtime-badge">{rt}</span> }.into_any()
                    } else {
                        view! { <span class="no-runtime" style="display: none;" /> }.into_any()
                    }}
                </div>
            </div>

            <div class="episode-card-body">
                <div class="episode-card-header">
                    <div class="episode-card-meta">
                        <span class="episode-index-tag">{format!("Episode {episode_number}")}</span>
                        <h4 class="episode-card-title">{title}</h4>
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
                                "✓ Mark Watched"
                            }
                        }}
                    </button>
                </div>

                <div class="episode-card-submeta">
                    {if let Some(date) = air_date {
                        view! { <span class="episode-air-date">{date}</span> }.into_any()
                    } else {
                        view! { <span class="no-air-date" style="display: none;" /> }.into_any()
                    }}
                    {if let Some(rt) = runtime_str {
                        view! { <span class="episode-runtime">{rt}</span> }.into_any()
                    } else {
                        view! { <span class="no-runtime-sub" style="display: none;" /> }.into_any()
                    }}
                </div>

                <p class="episode-synopsis">{synopsis}</p>
            </div>
        </article>
    }
}

/// Responsive 16:9 episode card grid rendering all episodes for a specific season.
#[component]
pub fn EpisodeCardGrid(
    show_id: String,
    season: SeasonDetail,
    #[prop(optional)] on_episode_toggle: Option<Callback<(u32, u32, bool)>>,
) -> impl IntoView {
    let season_number = season.season_number;
    let episodes = season.episodes;

    if episodes.is_empty() {
        return view! {
            <div class="episode-card-grid empty" role="tabpanel" data-season=season_number>
                <p class="episode-grid-empty">"No episodes available for this season."</p>
            </div>
        }
        .into_any();
    }

    view! {
        <div class="episode-card-grid" role="tabpanel" data-season=season_number>
            {episodes.into_iter().map(|episode| {
                let target_show_id = show_id.clone();
                let toggle_cb = on_episode_toggle;
                EpisodeCard(EpisodeCardProps {
                    show_id: target_show_id,
                    episode,
                    on_toggle: toggle_cb,
                })
            }).collect_view()}
        </div>
    }
    .into_any()
}

/// Horizontal Season Tabs selector component.
fn format_season_tab_name(season_number: u32, raw_name: &str) -> String {
    let trimmed = raw_name.trim();
    if season_number == 0 {
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("season 0") {
            "Specials".to_string()
        } else {
            trimmed.to_string()
        }
    } else if trimmed.is_empty() {
        format!("Season {season_number}")
    } else {
        trimmed.to_string()
    }
}

#[component]
pub fn SeasonTabsSelector(
    seasons: Vec<SeasonDetail>,
    active_season: Signal<u32>,
    on_select_season: Callback<u32>,
    #[prop(default = None)] next_episode_to_air: Option<NextEpisodeAirInfo>,
    #[prop(optional)] on_season_watched: Option<Callback<u32>>,
) -> impl IntoView {
    if seasons.is_empty() {
        return view! {
            <div class="season-tabs-container empty">
                <p class="season-tabs-empty season-accordion-empty">"No seasons available for this title."</p>
            </div>
        }
        .into_any();
    }

    let mut sorted_seasons = seasons;
    sorted_seasons.sort_by_key(|season| std::cmp::Reverse(season.season_number));

    let in_progress_season_number = sorted_seasons
        .iter()
        .find(|season| {
            compute_season_watch_status(season, next_episode_to_air.as_ref())
                == SeasonWatchStatus::InProgress
        })
        .map(|season| season.season_number);

    let next_episode = next_episode_to_air.clone();

    view! {
        <div class="season-tabs-container">
            <div class="season-tabs-bar-wrapper">
                <div class="season-tabs-bar" role="tablist" aria-label="Seasons">
                    {sorted_seasons.into_iter().map(|season| {
                        let season_number = season.season_number;
                        let season_name = format_season_tab_name(season_number, &season.name);
                        let episode_count = season.episode_count;
                        let next_ep_for_tab = next_episode.clone();
                        let status = compute_season_watch_status(&season, next_ep_for_tab.as_ref());
                        let is_tab_expanded = in_progress_season_number == Some(season_number);

                        let is_active = Memo::new(move |_| active_season.get() == season_number);

                        view! {
                            <button
                                type="button"
                                role="tab"
                                class=move || {
                                    if is_active.get() {
                                        "season-tab-btn active"
                                    } else {
                                        "season-tab-btn"
                                    }
                                }
                                data-season=season_number
                                data-season-number=season_number
                                aria-selected=move || is_active.get().to_string()
                                aria-expanded=is_tab_expanded.to_string()
                                on:click=move |_| on_select_season.run(season_number)
                            >
                                <span class="season-tab-name">{season_name}</span>
                                <span class="season-episode-count-badge">
                                    {format!("{episode_count} Eps")}
                                </span>
                                {match status {
                                    SeasonWatchStatus::CaughtUp => view! {
                                        <span class="season-status-badge badge-caught-up" data-status="caught-up">"Caught Up"</span>
                                    }.into_any(),
                                    SeasonWatchStatus::Completed => view! {
                                        <span class="season-status-badge badge-completed" data-status="completed">"Completed"</span>
                                    }.into_any(),
                                    _ => view! { <span class="season-status-none" style="display: none;" /> }.into_any(),
                                }}
                                {if let Some(on_watched_cb) = on_season_watched {
                                    let is_completed = status == SeasonWatchStatus::Completed;
                                    let handle_tick = move |ev: leptos::web_sys::MouseEvent| {
                                        ev.stop_propagation();
                                        on_watched_cb.run(season_number);
                                    };
                                    view! {
                                        <span
                                            role="button"
                                            class=if is_completed {
                                                "season-tab-tick-btn in-watched season-mark-watched-btn btn-mark-season-watched"
                                            } else {
                                                "season-tab-tick-btn season-mark-watched-btn btn-mark-season-watched"
                                            }
                                            title=if season_number == 0 {
                                                if is_completed {
                                                    "Specials Watched (click to unmark)".to_string()
                                                } else {
                                                    "Mark Specials Watched".to_string()
                                                }
                                            } else if is_completed {
                                                format!("Season {season_number} Watched (click to unmark)")
                                            } else {
                                                format!("Mark Season {season_number} Watched")
                                            }
                                            aria-label=if season_number == 0 {
                                                if is_completed {
                                                    "Specials Watched".to_string()
                                                } else {
                                                    "Mark Specials Watched".to_string()
                                                }
                                            } else if is_completed {
                                                format!("Season {season_number} Watched")
                                            } else {
                                                format!("Mark Season {season_number} Watched")
                                            }
                                            on:click=handle_tick
                                        >
                                            "✓"
                                        </span>
                                    }.into_any()
                                } else {
                                    view! { <span class="no-season-tick" style="display: none;" /> }.into_any()
                                }}
                            </button>
                        }
                    }).collect_view()}
                </div>
            </div>
        </div>
    }
    .into_any()
}

/// Container section mounting SeasonTabsSelector together with the active Season's EpisodeCardGrid.
#[component]
pub fn SeasonTabsSection(
    show_id: String,
    seasons_signal: RwSignal<Vec<SeasonDetail>>,
    #[prop(default = None)] next_episode: Option<NextEpisodeAirInfo>,
    handle_episode_toggle: Callback<(u32, u32, bool)>,
    handle_season_watched: Callback<u32>,
) -> impl IntoView {
    let seasons_init = seasons_signal.get_untracked();
    let default_season = {
        let mut sorted = seasons_init;
        sorted.sort_by_key(|s| std::cmp::Reverse(s.season_number));
        sorted
            .iter()
            .find(|s| {
                compute_season_watch_status(s, next_episode.as_ref())
                    == SeasonWatchStatus::InProgress
            })
            .map(|s| s.season_number)
            .or_else(|| sorted.first().map(|s| s.season_number))
            .unwrap_or(1)
    };
    let active_season_signal = RwSignal::new(default_season);

    view! {
        <section class="season-tabs-section season-accordion-section" aria-label="Seasons and Episodes">
            <h2 class="season-accordion-heading">"Seasons & Episodes"</h2>
            {
                let seasons_for_tabs = seasons_signal;
                let next_ep_for_tabs = next_episode.clone();
                let on_watched_for_tabs = handle_season_watched;
                move || {
                    SeasonTabsSelector(SeasonTabsSelectorProps {
                        seasons: seasons_for_tabs.get(),
                        active_season: active_season_signal.read_only().into(),
                        on_select_season: Callback::new(move |s| active_season_signal.set(s)),
                        next_episode_to_air: next_ep_for_tabs.clone(),
                        on_season_watched: Some(on_watched_for_tabs),
                    })
                }
            }
            {
                let seasons_for_grid = seasons_signal;
                let show_id_for_grid = show_id.clone();
                move || {
                    let active = active_season_signal.get();
                    let all_seasons = seasons_for_grid.get();
                    let active_season_detail = all_seasons
                        .into_iter()
                        .find(|s| s.season_number == active)
                        .unwrap_or_else(|| SeasonDetail {
                            season_number: active,
                            episode_count: 0,
                            name: if active == 0 {
                                "Specials".to_string()
                            } else {
                                format!("Season {active}")
                            },
                            episodes: Vec::new(),
                        });
                    EpisodeCardGrid(EpisodeCardGridProps {
                        show_id: show_id_for_grid.clone(),
                        season: active_season_detail,
                        on_episode_toggle: Some(handle_episode_toggle),
                    })
                }
            }
        </section>
    }
}
