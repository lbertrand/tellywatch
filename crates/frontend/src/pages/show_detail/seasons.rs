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

/// Episode row component rendering title, air date, and interactive watch toggle button.
#[component]
pub fn EpisodeRow(
    show_id: String,
    episode: EpisodeDetail,
    #[prop(optional)] on_toggle: Option<Callback<(u32, u32, bool)>>,
) -> impl IntoView {
    let s_num = episode.season_number;
    let ep_num = episode.episode_number;
    let watched_signal = RwSignal::new(episode.watched);
    let title = episode.name.clone();
    let air_date = episode.air_date.clone();

    let show_id_click = show_id.clone();
    let handle_toggle = move |ev: leptos::web_sys::MouseEvent| {
        ev.stop_propagation();
        let next_state = !watched_signal.get();
        watched_signal.set(next_state);

        if let Some(ref cb) = on_toggle {
            cb.run((s_num, ep_num, next_state));
        }

        let sid = show_id_click.clone();
        leptos::task::spawn_local(async move {
            let _ = request_toggle_episode_watch(&sid, s_num, ep_num, next_state).await;
        });
    };

    view! {
        <div
            class="episode-row"
            data-season=s_num
            data-season-number=s_num
            data-episode=ep_num
            data-episode-number=ep_num
        >
            <div class="episode-info">
                <span class="episode-index-badge">{format!("E{ep_num}")}</span>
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
                aria-label=format!("Toggle Season {s_num} Episode {ep_num} Watched")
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

/// Expandable accordion item for a single TV series season.
#[component]
pub fn SeasonAccordionItem(
    show_id: String,
    season: SeasonDetail,
    #[prop(optional)] is_expanded: Option<RwSignal<bool>>,
    #[prop(optional)] on_episode_toggle: Option<Callback<(u32, u32, bool)>>,
) -> impl IntoView {
    let s_num = season.season_number;
    let s_name = season.name.clone();
    let ep_count = season.episode_count;
    let expanded = is_expanded.unwrap_or_else(|| RwSignal::new(s_num == 1));

    let episodes = season.episodes.clone();

    view! {
        <div class="season-accordion-item" data-season=s_num data-season-number=s_num>
            <button
                type="button"
                class="season-accordion-header"
                aria-expanded=move || expanded.get().to_string()
                on:click=move |_| expanded.update(|e| *e = !*e)
            >
                <div class="season-header-title-group">
                    <span class="season-name">{s_name}</span>
                    <span class="season-episode-count-badge">
                        {format!("{ep_count} Episodes")}
                    </span>
                </div>
                <span class="season-chevron" aria-hidden="true">
                    {move || if expanded.get() { "▾" } else { "▸" }}
                </span>
            </button>
            {move || {
                if expanded.get() {
                    let ep_list = episodes.clone();
                    let sid = show_id.clone();
                    let cb = on_episode_toggle;
                    view! {
                        <div class="season-episodes-list">
                            {ep_list.into_iter().map(|ep| {
                                EpisodeRow(EpisodeRowProps {
                                    show_id: sid.clone(),
                                    episode: ep,
                                    on_toggle: cb,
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
                {seasons.into_iter().map(|s| {
                    let sid = show_id.clone();
                    let cb = on_episode_toggle;
                    SeasonAccordionItem(SeasonAccordionItemProps {
                        show_id: sid,
                        season: s,
                        is_expanded: None,
                        on_episode_toggle: cb,
                    })
                }).collect_view()}
            </div>
        </section>
    }
    .into_any()
}
