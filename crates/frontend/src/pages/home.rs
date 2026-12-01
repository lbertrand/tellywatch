//! Living HomeView component rendering prioritized horizontal scroll rows
//! for UK TV dashboard feeds.

pub mod row;
pub mod state;

pub use row::{
    calculate_drag_scroll_position, calculate_scroll_step, compute_row_dom_id,
    compute_scroll_container_aria_label, consume_drag_click_suppression, get_container_scroll_left,
    handle_row_click, handle_row_keydown_event, handle_row_mousedown, handle_row_mouseleave,
    handle_row_mousemove, handle_row_mouseup, handle_scroll_keydown, handle_scroll_next,
    handle_scroll_pointer_down, handle_scroll_pointer_leave, handle_scroll_pointer_move,
    handle_scroll_pointer_up, handle_scroll_prev, is_drag_threshold_exceeded, key_to_scroll_delta,
    scroll_container_by, scroll_container_to, DragClickSuppression, DragScrollState, HorizontalRow,
    HorizontalRowDriver, HorizontalRowProps, ScrollDirection, DEFAULT_SCROLL_STEP, DRAG_THRESHOLD,
};
pub use state::{
    apply_episode_watched_optimistic, dispatch_card_navigation, dispatch_watchlist_action,
    fetch_dashboard_data, handle_home_retry, make_card_click_handler,
    make_watchlist_toggle_handler, resolve_active_tab, DashboardState, HomeInteractiveDriver,
};

use crate::components::card::{PureShowCard, PureShowCardProps, WatchlistAction};
use leptos::prelude::*;
use shared::models::WatchlistEntry;

/// Living Home dashboard view component.
#[component]
pub fn HomeView(
    #[prop(optional)] initial_state: Option<DashboardState>,
    #[prop(optional)] state: Option<RwSignal<DashboardState>>,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
    #[prop(optional)] active_tab: Option<RwSignal<String>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let state_signal = state
        .or_else(|| {
            if initial_state.is_some() {
                None
            } else {
                use_context::<crate::components::DashboardStateContext>().map(|c| c.0)
            }
        })
        .unwrap_or_else(|| RwSignal::new(initial_state.clone().unwrap_or(DashboardState::Loading)));

    #[cfg(target_arch = "wasm32")]
    if initial_state.is_none() && state.is_none() {
        fetch_dashboard_data(state_signal);
    }

    let active_tab = resolve_active_tab(active_tab);

    let on_retry_stored = StoredValue::new(on_retry);
    let on_card_click_stored = StoredValue::new(on_card_click);
    let on_watchlist_toggle_stored = StoredValue::new(on_watchlist_toggle);

    let handle_retry = move || {
        handle_home_retry(state_signal, on_retry_stored.get_value().as_ref());
    };

    let make_card_click = move |id: String, row_suppress: RwSignal<bool>| {
        make_card_click_handler(
            id,
            row_suppress,
            on_card_click_stored.get_value(),
            active_tab,
        )
    };

    let make_watchlist_toggle = move |row_suppress: RwSignal<bool>| {
        make_watchlist_toggle_handler(
            row_suppress,
            on_watchlist_toggle_stored.get_value(),
            state_signal,
        )
    };

    view! {
        <main class="midnight-main home-view" aria-label="UK TV Dashboard">
            <header class="home-page-header page-header">
                <h1 class="home-title hero-title page-title">"UK TV Dashboard"</h1>
                <p class="home-subtitle hero-subtitle page-subtitle">"Track UK broadcast premieres and streaming drops without compromise"</p>
            </header>
            {move || {
                match state_signal.get() {
                    DashboardState::Loading => {
                        view! {
                            <div class="home-loading-state" aria-busy="true">
                                <HorizontalRow title="Up Next".to_string() is_loading=true skeleton_count=5 />
                                <HorizontalRow title="Upcoming Drops".to_string() is_loading=true skeleton_count=5 />
                                <HorizontalRow title="New Series Premieres".to_string() is_loading=true skeleton_count=5 />
                                <HorizontalRow title="Trending in UK".to_string() is_loading=true skeleton_count=5 />
                            </div>
                        }.into_any()
                    }
                    DashboardState::Error(err_msg) => {
                        view! {
                            <div class="home-error-state" role="alert">
                                <h3>"Unable to Load Dashboard"</h3>
                                <p class="error-text">{err_msg}</p>
                                <button
                                    type="button"
                                    class="retry-btn"
                                    on:click=move |_| handle_retry()
                                >
                                    "Retry"
                                </button>
                            </div>
                        }.into_any()
                    }
                    DashboardState::Empty => {
                        view! {
                            <div class="home-empty-state">
                                <p>"No TV listings currently available. Check your subscriptions in Settings."</p>
                            </div>
                        }.into_any()
                    }
                    DashboardState::Populated(data) => {
                        let up_next_entries: Vec<WatchlistEntry> = if !data.up_next.is_empty() {
                            data.up_next.clone()
                        } else {
                            data.continue_watching.clone()
                        };

                        let has_tracked_shows = !up_next_entries.is_empty();
                        let up_next_suppress = RwSignal::new(false);
                        let drops_suppress = RwSignal::new(false);
                        let premieres_suppress = RwSignal::new(false);
                        let trending_suppress = RwSignal::new(false);

                        view! {
                            <div class="home-populated-feed">
                                {if has_tracked_shows {
                                    view! {
                                        <HorizontalRow
                                            title="Up Next".to_string()
                                            row_id="up-next-row".to_string()
                                            suppress_next_click=up_next_suppress
                                        >
                                            {up_next_entries.into_iter().map(|entry| {
                                                let id_clone = entry.show_id.clone();
                                                let upcoming_drop = match entry
                                                    .availability
                                                    .as_ref()
                                                    .map(|a| &a.badge)
                                                {
                                                    Some(shared::models::AvailabilityBadge::Drops(d)) => {
                                                        Some(d.clone())
                                                    }
                                                    _ => entry
                                                        .progress
                                                        .up_next
                                                        .as_ref()
                                                        .and_then(|ep| ep.air_date.as_deref())
                                                        .filter(|d| crate::utils::date::is_strictly_future(d))
                                                        .map(str::to_string),
                                                };
                                                let card_view = PureShowCard(PureShowCardProps {
                                                    id: entry.show_id.clone(),
                                                    title: entry.title.clone(),
                                                    poster_url: entry.poster_url.clone(),
                                                    provider_name: None,
                                                    provider_id: None,
                                                    provider_ids: Some(entry.provider_ids.clone()),
                                                    season_count: None,
                                                    up_next: entry.progress.up_next.clone(),
                                                    upcoming_drop,
                                                    progress_percentage: Some(entry.progress.percentage),
                                                    in_watchlist: Some(entry.in_watchlist),
                                                    is_ended: Some(crate::components::watchlist::types::is_show_ended(entry.status.as_deref())),
                                                    availability_badge: entry.availability.as_ref().map(|a| a.badge.clone()),
                                                    on_watchlist_toggle: Some(make_watchlist_toggle(up_next_suppress)),
                                                    on_click: Some(make_card_click(id_clone.clone(), up_next_suppress)),
                                                });
                                                view! {
                                                    <div class="scroll-card-wrapper" data-show-id=entry.show_id.clone()>
                                                        {card_view}
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </HorizontalRow>
                                    }.into_any()
                                } else {
                                    view! { <span class="up-next-collapsed" /> }.into_any()
                                }}

                                {if !data.upcoming_drops.is_empty() {
                                    view! {
                                        <HorizontalRow
                                            title="Upcoming Drops".to_string()
                                            row_id="upcoming-drops-row".to_string()
                                            suppress_next_click=drops_suppress
                                        >
                                            {data.upcoming_drops.into_iter().map(|drop| {
                                                let show_id = drop.show_id.clone().unwrap_or_else(|| drop.show_title.clone());
                                                let id_clone = show_id.clone();
                                                let drop_subtitle = if drop.drop_subtitle.trim().is_empty() {
                                                    drop.air_date.clone()
                                                } else {
                                                    drop.drop_subtitle.clone()
                                                };
                                                let card_view = PureShowCard(PureShowCardProps {
                                                    id: show_id.clone(),
                                                    title: drop.show_title.clone(),
                                                    poster_url: drop.poster_url.clone(),
                                                    provider_name: Some(drop.provider_name.clone()),
                                                    provider_id: Some(drop.provider_id.clone()),
                                                    provider_ids: None,
                                                    season_count: None,
                                                    up_next: None,
                                                    upcoming_drop: Some(drop_subtitle),
                                                    progress_percentage: None,
                                                    in_watchlist: Some(drop.in_watchlist),
                                                    is_ended: None,
                                                    availability_badge: None,
                                                    on_watchlist_toggle: Some(make_watchlist_toggle(drops_suppress)),
                                                    on_click: Some(make_card_click(id_clone.clone(), drops_suppress)),
                                                });
                                                view! {
                                                    <div class="scroll-card-wrapper" data-show-id=show_id>
                                                        {card_view}
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </HorizontalRow>
                                    }.into_any()
                                } else {
                                    view! { <span class="upcoming-drops-empty" /> }.into_any()
                                }}

                                {if !data.premieres.is_empty() {
                                    view! {
                                        <HorizontalRow
                                            title="New Series Premieres".to_string()
                                            row_id="premieres-row".to_string()
                                            suppress_next_click=premieres_suppress
                                        >
                                            {data.premieres.into_iter().map(|drop| {
                                                let show_id = drop.show_id.clone().unwrap_or_else(|| drop.show_title.clone());
                                                let id_clone = show_id.clone();
                                                let drop_subtitle = if drop.drop_subtitle.trim().is_empty() {
                                                    drop.air_date.clone()
                                                } else {
                                                    drop.drop_subtitle.clone()
                                                };
                                                let card_view = PureShowCard(PureShowCardProps {
                                                    id: show_id.clone(),
                                                    title: drop.show_title.clone(),
                                                    poster_url: drop.poster_url.clone(),
                                                    provider_name: Some(drop.provider_name.clone()),
                                                    provider_id: Some(drop.provider_id.clone()),
                                                    provider_ids: None,
                                                    season_count: None,
                                                    up_next: None,
                                                    upcoming_drop: Some(drop_subtitle),
                                                    progress_percentage: None,
                                                    in_watchlist: Some(drop.in_watchlist),
                                                    is_ended: None,
                                                    availability_badge: None,
                                                    on_watchlist_toggle: Some(make_watchlist_toggle(premieres_suppress)),
                                                    on_click: Some(make_card_click(id_clone.clone(), premieres_suppress)),
                                                });
                                                view! {
                                                    <div class="scroll-card-wrapper" data-show-id=show_id>
                                                        {card_view}
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </HorizontalRow>
                                    }.into_any()
                                } else {
                                    view! { <span class="premieres-empty new-series-premieres-empty" /> }.into_any()
                                }}

                                {if !data.trending_shows.is_empty() {
                                    view! {
                                        <HorizontalRow
                                            title="Trending in UK".to_string()
                                            row_id="trending-shows-row".to_string()
                                            suppress_next_click=trending_suppress
                                        >
                                            {data.trending_shows.into_iter().map(|trend| {
                                                let id_clone = trend.id.clone();
                                                let card_view = PureShowCard(PureShowCardProps {
                                                    id: trend.id.clone(),
                                                    title: trend.title.clone(),
                                                    poster_url: trend.poster_url.clone(),
                                                    provider_name: None,
                                                    provider_id: None,
                                                    provider_ids: Some(trend.provider_ids.clone()),
                                                    season_count: None,
                                                    up_next: None,
                                                    upcoming_drop: None,
                                                    progress_percentage: None,
                                                    in_watchlist: Some(trend.in_watchlist),
                                                    is_ended: None,
                                                    availability_badge: None,
                                                    on_watchlist_toggle: Some(make_watchlist_toggle(trending_suppress)),
                                                    on_click: Some(make_card_click(id_clone.clone(), trending_suppress)),
                                                });
                                                view! {
                                                    <div class="scroll-card-wrapper" data-show-id=trend.id.clone()>
                                                        {card_view}
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </HorizontalRow>
                                    }.into_any()
                                } else {
                                    view! { <span class="trending-shows-empty" /> }.into_any()
                                }}
                            </div>
                        }.into_any()
                    }
                }
            }}
        </main>
    }
}
