//! Show Detail page component mounting HeroBanner Media Hub,
//! poster art, BBFC badge, UK streaming links, synopsis, and season accordions.

pub mod hero;
pub mod seasons;
pub mod tabs;
pub mod trailer;

use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{RichShowDetail, SeasonDetail};

pub use hero::{
    compute_watchlist_toggle_action, execute_watchlist_toggle, format_next_episode_countdown,
    handle_internal_watchlist_toggle, handle_provider_click, is_non_uk_show,
    lacks_confirmed_uk_schedule, request_add_to_watchlist, request_check_in_watchlist,
    request_remove_from_watchlist, resolve_backdrop_url, BbfcBadge, HeroBanner, ProviderLauncher,
    ShowDetailPoster, ShowDetailPosterProps, WatchlistToggle,
};
pub use seasons::{
    compute_episode_toggle_action, compute_season_watch_status, execute_episode_toggle,
    is_series_caught_up, request_toggle_episode_watch, resolve_still_url, EpisodeCard,
    EpisodeCardGrid, EpisodeCardGridProps, EpisodeCardProps, EpisodeRow, SeasonAccordion,
    SeasonAccordionItem, SeasonTabsSection, SeasonTabsSectionProps, SeasonTabsSelector,
    SeasonTabsSelectorProps, SeasonWatchStatus,
};
pub use trailer::{format_youtube_nocookie_embed_url, TrailerModal};

pub const INITIAL_POLL_DELAY_MS: u64 = 500;
pub const MAX_POLL_ATTEMPTS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollingDecision {
    PollAfter(u64),
    CeaseHydrated,
    CeaseNotFound,
    CeaseMaxAttemptsReached,
}

/// Evaluates whether a rich show detail represents an unhydrated record.
pub fn is_unhydrated(detail: &RichShowDetail) -> bool {
    !detail.is_hydrated
}

/// Computes backoff delay in milliseconds for a given attempt index (0-based).
/// Returns None if attempt >= MAX_POLL_ATTEMPTS (3).
pub fn compute_backoff_delay_ms(attempt: usize) -> Option<u64> {
    if attempt >= MAX_POLL_ATTEMPTS {
        None
    } else {
        Some(INITIAL_POLL_DELAY_MS * (1 << attempt))
    }
}

/// Evaluates what action the show detail polling effect should take given the latest fetch outcome.
pub fn evaluate_polling_decision(
    detail_res: Option<Result<&RichShowDetail, u16>>,
    attempt: usize,
) -> PollingDecision {
    match detail_res {
        Some(Ok(detail)) => {
            if !is_unhydrated(detail) {
                PollingDecision::CeaseHydrated
            } else if let Some(delay) = compute_backoff_delay_ms(attempt) {
                PollingDecision::PollAfter(delay)
            } else {
                PollingDecision::CeaseMaxAttemptsReached
            }
        }
        Some(Err(404)) => PollingDecision::CeaseNotFound,
        Some(Err(_)) => PollingDecision::CeaseNotFound,
        None => PollingDecision::CeaseMaxAttemptsReached,
    }
}

/// Renders top navigation bar with back to home link and show identifier badge.
fn render_show_nav(show_id: &str) -> impl IntoView {
    let show_id = show_id.to_string();
    view! {
        <div class="show-detail-nav">
            <a href="#home" class="detail-back-link" title="Back to Home">
                <span class="back-arrow" aria-hidden="true">"←"</span>
                <span class="back-label">"Back to Home"</span>
                <span class="back-catalog-alias" style="display: none;">"Back to Catalog"</span>
            </a>
            <div class="detail-breadcrumbs">
                <span class="detail-eyebrow">"Show Details"</span>
                <span class="show-id-badge">{show_id}</span>
            </div>
        </div>
    }
}

/// Renders empty/fallback message when show metadata is absent.
fn render_show_empty(fallback_id: &str) -> impl IntoView {
    let fallback_id = fallback_id.to_string();
    view! {
        <section class="show-hero show-detail-empty">
            <h1 class="show-title">"Show Details"</h1>
            <span class="show-id-badge">{fallback_id}</span>
            <p class="show-empty-message">"Loading show metadata or title not found in local catalog."</p>
            <a href="#home" class="btn-primary-return">"Return to Catalog"</a>
        </section>
    }
}

/// Renders the show detail page content given detail and optional seasons.
pub fn render_show_detail_content(
    fallback_id: &str,
    show_id: &str,
    detail_opt: Option<RichShowDetail>,
    seasons_opt: Option<Vec<SeasonDetail>>,
) -> impl IntoView {
    render_show_detail_content_with_watchlist(
        fallback_id,
        show_id,
        detail_opt,
        seasons_opt,
        None,
        None,
    )
}

/// Applies an episode watch status toggle to the seasons state signal.
pub fn apply_episode_watch_toggle(
    seasons_signal: RwSignal<Vec<SeasonDetail>>,
    season_number: u32,
    episode_number: u32,
    new_watched: bool,
) {
    seasons_signal.update(|seasons_list| {
        for season in seasons_list.iter_mut() {
            if season.season_number == season_number {
                for episode in season.episodes.iter_mut() {
                    if episode.episode_number == episode_number {
                        episode.watched = new_watched;
                    }
                }
            }
        }
    });
}

/// Marks all episodes in the specified season as watched (or toggles to unwatched if already all watched)
/// in the seasons state signal and returns the new watched state.
pub fn apply_season_watched(
    seasons_signal: RwSignal<Vec<SeasonDetail>>,
    season_number: u32,
) -> bool {
    let mut new_state = true;
    seasons_signal.update(|seasons_list| {
        for season in seasons_list.iter_mut() {
            if season.season_number == season_number {
                let all_watched =
                    !season.episodes.is_empty() && season.episodes.iter().all(|e| e.watched);
                new_state = !all_watched;
                for episode in season.episodes.iter_mut() {
                    episode.watched = new_state;
                }
            }
        }
    });
    new_state
}

/// Marks all episodes in the entire series as watched (or toggles to unwatched if already all watched)
/// in the seasons state signal and returns the new watched state.
pub fn apply_series_watched(seasons_signal: RwSignal<Vec<SeasonDetail>>) -> bool {
    let mut new_state = true;
    seasons_signal.update(|seasons_list| {
        let all_watched = !seasons_list.is_empty()
            && seasons_list
                .iter()
                .filter(|s| s.season_number > 0)
                .all(|s| !s.episodes.is_empty() && s.episodes.iter().all(|e| e.watched));
        new_state = !all_watched;
        for season in seasons_list.iter_mut() {
            if season.season_number > 0 {
                for episode in season.episodes.iter_mut() {
                    episode.watched = new_state;
                }
            }
        }
    });
    new_state
}

/// Renders the show detail page content with explicit watchlist signal and toggle callback.
pub fn render_show_detail_content_with_watchlist(
    fallback_id: &str,
    show_id: &str,
    detail_opt: Option<RichShowDetail>,
    seasons_opt: Option<Vec<SeasonDetail>>,
    in_watchlist: Option<Signal<bool>>,
    on_watchlist_toggle: Option<Callback<crate::components::card::WatchlistAction>>,
) -> impl IntoView {
    match detail_opt {
        Some(detail) => {
            let seasons_init = seasons_opt.unwrap_or_default();
            let seasons_signal = RwSignal::new(seasons_init.clone());
            let next_episode = detail.next_episode_to_air.clone();
            let next_episode_for_memo = next_episode.clone();
            let is_ended =
                crate::components::watchlist::types::is_show_ended(detail.status.as_deref());
            let initial_avail_caught_up = detail.availability.as_ref().map(|a| a.is_caught_up);
            let is_caught_up = Memo::new(move |_| {
                if is_ended {
                    return false;
                }
                let current_seasons = seasons_signal.get();
                if current_seasons.is_empty() {
                    return initial_avail_caught_up.unwrap_or(false);
                }
                seasons::is_series_caught_up(&current_seasons, next_episode_for_memo.as_ref())
            });

            if seasons_init.is_empty() {
                return view! {
                    {
                        let active_detail = detail.clone();
                        move || {
                            HeroBanner(hero::HeroBannerProps {
                                detail: active_detail.clone(),
                                in_watchlist,
                                is_caught_up: Some(is_caught_up.get()),
                                is_series_watched: None,
                                on_watchlist_toggle,
                                on_mark_series_watched: None,
                                on_reset_progress: None,
                                browser_launcher: None,
                            })
                        }
                    }
                    <section class="season-tabs-section season-accordion-section empty" aria-label="Seasons and Episodes">
                        <p class="season-tabs-empty season-accordion-empty">"No seasons available for this title."</p>
                    </section>
                }
                .into_any();
            }

            let show_id_for_toggle = show_id.to_string();
            let handle_episode_toggle = Callback::new(
                move |(season_number, episode_number, new_watched): (u32, u32, bool)| {
                    apply_episode_watch_toggle(
                        seasons_signal,
                        season_number,
                        episode_number,
                        new_watched,
                    );
                    if let Some(ctx) = use_context::<crate::components::DashboardStateContext>() {
                        crate::pages::home::apply_episode_watched_optimistic(
                            ctx.0,
                            &show_id_for_toggle,
                            season_number,
                            episode_number,
                            new_watched,
                        );
                    }
                },
            );

            #[cfg(target_arch = "wasm32")]
            let show_id_for_watched = show_id.to_string();
            let handle_season_watched = Callback::new(move |season_number: u32| {
                let _target_watched = apply_season_watched(seasons_signal, season_number);
                #[cfg(target_arch = "wasm32")]
                {
                    let sid = show_id_for_watched.clone();
                    leptos::task::spawn_local(async move {
                        let _ = crate::pages::show_detail::seasons::request_mark_season_watched(
                            &sid,
                            season_number,
                            _target_watched,
                        )
                        .await;
                    });
                }
            });

            #[cfg(target_arch = "wasm32")]
            let show_id_for_series_watch = show_id.to_string();
            let handle_mark_series_watched = Callback::new(move |_id: String| {
                let _target_watched = apply_series_watched(seasons_signal);
                #[cfg(target_arch = "wasm32")]
                {
                    let sid = show_id_for_series_watch.clone();
                    leptos::task::spawn_local(async move {
                        let _ = crate::pages::show_detail::seasons::request_mark_series_watched(
                            &sid,
                            _target_watched,
                        )
                        .await;
                    });
                }
            });

            #[cfg(target_arch = "wasm32")]
            let show_id_for_reset = show_id.to_string();
            let handle_reset_progress = Callback::new(move |_id: String| {
                seasons_signal.update(|seasons| {
                    for season in seasons {
                        for ep in &mut season.episodes {
                            ep.watched = false;
                        }
                    }
                });
                #[cfg(target_arch = "wasm32")]
                {
                    let sid = show_id_for_reset.clone();
                    leptos::task::spawn_local(async move {
                        let _ = crate::components::request_reset_progress(&sid).await;
                    });
                }
            });

            let is_series_watched = Memo::new(move |_| {
                let list = seasons_signal.get();
                !list.is_empty()
                    && list
                        .iter()
                        .filter(|s| s.season_number > 0)
                        .all(|s| !s.episodes.is_empty() && s.episodes.iter().all(|e| e.watched))
            });

            view! {
                {
                    let active_detail = detail.clone();
                    let mark_series_cb = handle_mark_series_watched;
                    let reset_cb = handle_reset_progress;
                    move || {
                        HeroBanner(hero::HeroBannerProps {
                            detail: active_detail.clone(),
                            in_watchlist,
                            is_caught_up: Some(is_caught_up.get()),
                            is_series_watched: Some(is_series_watched.into()),
                            on_watchlist_toggle,
                            on_mark_series_watched: Some(mark_series_cb),
                            on_reset_progress: Some(reset_cb),
                            browser_launcher: None,
                        })
                    }
                }
                <SeasonTabsSection
                    show_id=show_id.to_string()
                    seasons_signal=seasons_signal
                    next_episode=next_episode
                    handle_episode_toggle=handle_episode_toggle
                    handle_season_watched=handle_season_watched
                />
            }
            .into_any()
        }
        None => render_show_empty(fallback_id).into_any(),
    }
}

/// Main Show Detail page component.
#[component]
pub fn ShowDetailPage(
    show_id: String,
    #[prop(optional)] initial_detail: Option<RichShowDetail>,
    #[prop(optional)] initial_seasons: Option<Vec<SeasonDetail>>,
    #[prop(optional)] initial_in_watchlist: Option<bool>,
) -> impl IntoView {
    let show_id_badge = show_id.clone();
    let show_id_nav = show_id.clone();
    let show_id_acc = show_id.clone();

    let watchlist_ctx = use_context::<crate::components::WatchlistContext>();
    let initial_is_in = initial_in_watchlist.unwrap_or_else(|| {
        if let Some(ctx) = watchlist_ctx {
            ctx.0.get_untracked().contains(&show_id)
        } else {
            false
        }
    });
    let in_watchlist_signal = RwSignal::new(initial_is_in);
    let show_id_for_toggle_ctx = show_id.clone();
    let on_toggle_watchlist =
        Callback::new(move |action: crate::components::card::WatchlistAction| {
            in_watchlist_signal.update(|w| *w = !*w);
            if let Some(ctx) = watchlist_ctx {
                let id = show_id_for_toggle_ctx.clone();
                ctx.0.update(|s| match &action {
                    crate::components::card::WatchlistAction::Add(_) => {
                        s.insert(id);
                    }
                    crate::components::card::WatchlistAction::Remove(_) => {
                        s.remove(&id);
                    }
                });
            }
        });

    #[cfg(target_arch = "wasm32")]
    if initial_in_watchlist.is_none() && watchlist_ctx.is_none() {
        let show_id_for_wl = show_id.clone();
        leptos::task::spawn_local(async move {
            let is_in = request_check_in_watchlist(&show_id_for_wl).await;
            in_watchlist_signal.set(is_in);
        });
    }

    if let Some(detail) = initial_detail.as_ref() {
        if detail.id.is_empty() && detail.title.is_empty() {
            let fallback_id = show_id.clone();
            return view! {
                <main class="midnight-main show-detail-container" data-show-id=show_id>
                    {render_show_nav(&fallback_id)}
                    {render_show_empty(&fallback_id)}
                </main>
            }
            .into_any();
        }
    }

    if let (Some(detail), Some(seasons)) = (initial_detail.clone(), initial_seasons.clone()) {
        return view! {
            <main class="midnight-main show-detail-container" data-show-id=show_id.clone()>
                {render_show_nav(&show_id_nav)}
                {render_show_detail_content_with_watchlist(
                    &show_id_nav,
                    &show_id_acc,
                    Some(detail),
                    Some(seasons),
                    Some(in_watchlist_signal.into()),
                    Some(on_toggle_watchlist),
                )}
            </main>
        }
        .into_any();
    }

    let show_id_for_seasons = show_id.clone();
    let seasons_for_resource = initial_seasons.clone();
    let seasons_resource = LocalResource::new(move || {
        let id = show_id_for_seasons.clone();
        let init = seasons_for_resource.clone();
        async move {
            if let Some(s) = init {
                return Some(s);
            }
            let url = format!("/api/v1/shows/{id}/seasons");
            match Request::get(&url).send().await {
                Ok(res) if res.ok() => res.json::<Vec<SeasonDetail>>().await.ok(),
                _ => None,
            }
        }
    });

    if let Some(detail) = initial_detail {
        let show_id_inner = show_id.clone();
        return view! {
            <main class="midnight-main show-detail-container" data-show-id=show_id>
                {render_show_nav(&show_id_nav)}
                <Transition fallback={
                    let detail_for_fallback = detail.clone();
                    let in_watchlist_fallback = in_watchlist_signal;
                    let on_watchlist_toggle_fallback = on_toggle_watchlist;
                    move || view! {
                        {HeroBanner(hero::HeroBannerProps {
                            detail: detail_for_fallback.clone(),
                            in_watchlist: Some(in_watchlist_fallback.into()),
                            is_caught_up: None,
                            is_series_watched: None,
                            on_watchlist_toggle: Some(on_watchlist_toggle_fallback),
                            on_mark_series_watched: None,
                            on_reset_progress: None,
                            browser_launcher: None,
                        })}
                        <div class="seasons-loading" />
                    }
                }>
                    {
                        let detail_for_content = detail.clone();
                        let in_watchlist_content = in_watchlist_signal;
                        let on_watchlist_toggle_content = on_toggle_watchlist;
                        let active_show_id = show_id_inner.clone();
                        let nav_id = show_id_nav.clone();
                        move || {
                            let seasons = seasons_resource.get().flatten().unwrap_or_default();
                            render_show_detail_content_with_watchlist(
                                &nav_id,
                                &active_show_id,
                                Some(detail_for_content.clone()),
                                Some(seasons),
                                Some(in_watchlist_content.into()),
                                Some(on_watchlist_toggle_content),
                            )
                        }
                    }
                </Transition>
            </main>
        }
        .into_any();
    }

    let show_id_for_fetch = show_id.clone();
    let show_id_for_url = show_id.clone();
    let fallback_id_1 = show_id.clone();
    let fallback_id_2 = show_id.clone();

    let (memoized_detail, set_memoized_detail) =
        signal::<Option<RichShowDetail>>(initial_detail.clone());
    let (memoized_seasons, set_memoized_seasons) =
        signal::<Option<Vec<SeasonDetail>>>(initial_seasons.clone());
    #[allow(unused_variables)]
    let poll_attempt = RwSignal::new(0usize);

    let detail_resource = LocalResource::new(move || {
        let id = show_id_for_fetch.clone();
        async move {
            let url = format!("/api/v1/shows/{id}");
            match Request::get(&url).send().await {
                Ok(res) if res.status() == 200 => res.json::<RichShowDetail>().await.ok().map(Ok),
                Ok(res) => Some(Err(res.status())),
                Err(_) => Some(Err(500)),
            }
        }
    });

    // Reactive polling effect for unhydrated shows with bounded exponential backoff
    #[cfg(target_arch = "wasm32")]
    {
        let detail_res = detail_resource;
        let seasons_res = seasons_resource;
        Effect::new(move |_| {
            if let Some(res_result) = detail_res.get() {
                let mapped = match &res_result {
                    Some(Ok(detail)) => Some(Ok(detail)),
                    Some(Err(code)) => Some(Err(*code)),
                    None => None,
                };
                let current_attempt = poll_attempt.get_untracked();
                match evaluate_polling_decision(mapped, current_attempt) {
                    PollingDecision::PollAfter(delay_ms) => {
                        poll_attempt.update(|a| *a += 1);
                        leptos::prelude::set_timeout(
                            move || {
                                detail_res.refetch();
                                seasons_res.refetch();
                            },
                            std::time::Duration::from_millis(delay_ms),
                        );
                    }
                    PollingDecision::CeaseHydrated
                    | PollingDecision::CeaseNotFound
                    | PollingDecision::CeaseMaxAttemptsReached => {}
                }
            }
        });
    }

    view! {
        <main class="midnight-main show-detail-container" data-show-id=show_id>
            {render_show_nav(&show_id_badge)}

            <Transition fallback=move || {
                let fallback_id = fallback_id_1.clone();
                view! {
                    <section class="show-hero show-detail-skeleton">
                        <div class="show-detail-grid">
                            <div class="show-detail-poster-col">
                                <div class="show-detail-poster-skeleton aspect-[2/3]" />
                            </div>
                            <div class="show-detail-info-col">
                                <h1 class="show-title">"Show Details"</h1>
                                <span class="show-id-badge">{fallback_id}</span>
                            </div>
                        </div>
                    </section>
                }
            }>
                {move || {
                    let fallback_id = fallback_id_2.clone();
                    let show_id_for_acc = show_id_acc.clone();

                    let detail_val = detail_resource.get();
                    let seasons_val = seasons_resource.get();

                    if let Some(Some(Ok(ref d))) = detail_val {
                        if !d.id.is_empty() && d.id != show_id_for_url {
                            crate::components::sync_url_hash(&format!("show/{}", d.id));
                        }
                        set_memoized_detail.set(Some(d.clone()));
                        if let Some(ctx) = watchlist_ctx {
                            let set = ctx.0.get_untracked();
                            if set.contains(&d.id) || set.contains(&d.title.trim().to_lowercase()) {
                                in_watchlist_signal.set(true);
                            }
                        }
                    }
                    if let Some(Some(ref s)) = seasons_val {
                        set_memoized_seasons.set(Some(s.clone()));
                    }

                    let active_detail = match detail_val {
                        Some(Some(Ok(d))) => Some(d),
                        Some(Some(Err(_))) => None,
                        _ => memoized_detail.get(),
                    };
                    let active_seasons = match seasons_val {
                        Some(Some(s)) => Some(s),
                        _ => memoized_seasons.get(),
                    };

                    render_show_detail_content_with_watchlist(
                        &fallback_id,
                        &show_id_for_acc,
                        active_detail,
                        active_seasons,
                        Some(in_watchlist_signal.into()),
                        Some(on_toggle_watchlist),
                    )
                }}
            </Transition>
        </main>
    }
    .into_any()
}
