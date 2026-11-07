//! Living HomeView component rendering prioritized horizontal scroll rows
//! for UK TV dashboard feeds.

pub mod row;

pub use row::{
    calculate_drag_scroll_position, calculate_scroll_step, compute_row_dom_id,
    compute_scroll_container_aria_label, get_container_scroll_left, handle_scroll_keydown,
    handle_scroll_next, handle_scroll_pointer_down, handle_scroll_pointer_leave,
    handle_scroll_pointer_move, handle_scroll_pointer_up, handle_scroll_prev,
    is_drag_threshold_exceeded, key_to_scroll_delta, scroll_container_by, scroll_container_to,
    DragScrollState, HorizontalRow, HorizontalRowProps, ScrollDirection, DEFAULT_SCROLL_STEP,
    DRAG_THRESHOLD,
};

use crate::components::card::{PureShowCard, PureShowCardProps, WatchlistAction};
use leptos::prelude::*;
use shared::models::{DashboardData, WatchlistEntry};

/// Foundational surface states for the living HomeView dashboard.
#[derive(Debug, Clone, PartialEq)]
pub enum DashboardState {
    Loading,
    Populated(DashboardData),
    Empty,
    Error(String),
}

impl Default for DashboardState {
    fn default() -> Self {
        Self::Loading
    }
}

impl DashboardState {
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::Populated(data) => {
                data.up_next.is_empty()
                    && data.upcoming_drops.is_empty()
                    && data.trending_shows.is_empty()
                    && data.continue_watching.is_empty()
            }
            _ => false,
        }
    }

    pub fn data(&self) -> Option<&DashboardData> {
        match self {
            Self::Populated(data) => Some(data),
            _ => None,
        }
    }

    pub fn error(&self) -> Option<&str> {
        match self {
            Self::Error(msg) => Some(msg),
            _ => None,
        }
    }
}

/// Dispatches card click navigation by triggering an optional callback, updating active_tab signal,
/// and synchronizing the URL hash.
pub fn dispatch_card_navigation(
    show_id: &str,
    on_card_click: Option<&Callback<String>>,
    active_tab: Option<RwSignal<String>>,
) {
    if let Some(cb) = on_card_click {
        cb.run(show_id.to_string());
    }
    if let Some(tab_signal) = active_tab {
        tab_signal.set(format!("show/{show_id}"));
    }
    let nav_target = format!("show/{show_id}");
    crate::components::sync_url_hash(&nav_target);
}

/// Dispatches retry recovery transitioning the state to Loading and notifying on_retry callback.
pub fn handle_home_retry(state_signal: RwSignal<DashboardState>, on_retry: Option<&Callback<()>>) {
    state_signal.set(DashboardState::Loading);
    if let Some(cb) = on_retry {
        cb.run(());
    }
}

/// Dispatches watchlist action to external callbacks, updates local DashboardState populated entries,
/// and persists to the backend API via wasm.
pub fn dispatch_watchlist_action(
    action: WatchlistAction,
    external_toggle: Option<&Callback<WatchlistAction>>,
    state_signal: Option<RwSignal<DashboardState>>,
) {
    if let Some(cb) = external_toggle {
        cb.run(action.clone());
    }

    if let Some(signal) = state_signal {
        signal.update(|state| {
            if let DashboardState::Populated(data) = state {
                let (target_id, new_val) = match &action {
                    WatchlistAction::Add(id) => (id.as_str(), true),
                    WatchlistAction::Remove(id) => (id.as_str(), false),
                };

                for entry in &mut data.up_next {
                    if entry.show_id == target_id {
                        entry.in_watchlist = new_val;
                    }
                }
                for entry in &mut data.continue_watching {
                    if entry.show_id == target_id {
                        entry.in_watchlist = new_val;
                    }
                }
                for drop in &mut data.upcoming_drops {
                    let sid = drop.show_id.as_deref().unwrap_or(&drop.show_title);
                    if sid == target_id {
                        drop.in_watchlist = new_val;
                    }
                }
                for trend in &mut data.trending_shows {
                    if trend.id == target_id {
                        trend.in_watchlist = new_val;
                    }
                }
            }
        });
    }

    #[cfg(target_arch = "wasm32")]
    {
        let action_clone = action;
        leptos::task::spawn_local(async move {
            match action_clone {
                WatchlistAction::Add(id) => {
                    let _ = crate::pages::show_detail::hero::request_add_to_watchlist(&id).await;
                }
                WatchlistAction::Remove(id) => {
                    let _ =
                        crate::pages::show_detail::hero::request_remove_from_watchlist(&id).await;
                }
            }
        });
    }
}

/// Triggers dashboard data fetch and updates the state signal.
pub fn fetch_dashboard_data(state_signal: RwSignal<DashboardState>) {
    state_signal.set(DashboardState::Loading);
    #[cfg(target_arch = "wasm32")]
    leptos::task::spawn_local(async move {
        match gloo_net::http::Request::get("/api/v1/dashboard")
            .send()
            .await
        {
            Ok(resp) => {
                if resp.ok() {
                    if let Ok(data) = resp.json::<DashboardData>().await {
                        if data.up_next.is_empty()
                            && data.upcoming_drops.is_empty()
                            && data.trending_shows.is_empty()
                            && data.continue_watching.is_empty()
                        {
                            state_signal.set(DashboardState::Empty);
                        } else {
                            state_signal.set(DashboardState::Populated(data));
                        }
                    } else {
                        state_signal.set(DashboardState::Error(
                            "Failed to parse dashboard data".to_string(),
                        ));
                    }
                } else {
                    state_signal.set(DashboardState::Error(format!(
                        "Dashboard error HTTP {}",
                        resp.status()
                    )));
                }
            }
            Err(err) => {
                state_signal.set(DashboardState::Error(format!("Network error: {err}")));
            }
        }
    });
}

/// Living Home dashboard view component.
#[component]
pub fn HomeView(
    #[prop(optional)] initial_state: Option<DashboardState>,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
    #[prop(optional)] active_tab: Option<RwSignal<String>>,
    #[prop(optional)] on_retry: Option<Callback<()>>,
) -> impl IntoView {
    let state_signal = RwSignal::new(initial_state.clone().unwrap_or(DashboardState::Loading));

    #[cfg(target_arch = "wasm32")]
    if initial_state.is_none() {
        fetch_dashboard_data(state_signal);
    }

    let on_retry_stored = StoredValue::new(on_retry);
    let on_card_click_stored = StoredValue::new(on_card_click);
    let on_watchlist_toggle_stored = StoredValue::new(on_watchlist_toggle);

    let handle_retry = move || {
        handle_home_retry(state_signal, on_retry_stored.get_value().as_ref());
    };
    let handle_card_nav = move |id: String| {
        dispatch_card_navigation(&id, on_card_click_stored.get_value().as_ref(), active_tab);
    };
    let handle_watchlist_toggle_action = move |action: WatchlistAction| {
        dispatch_watchlist_action(
            action,
            on_watchlist_toggle_stored.get_value().as_ref(),
            Some(state_signal),
        );
    };

    view! {
        <div class="home-view" aria-label="UK TV Dashboard">
            {move || {
                match state_signal.get() {
                    DashboardState::Loading => {
                        view! {
                            <div class="home-loading-state" aria-busy="true">
                                <HorizontalRow title="Up Next".to_string() is_loading=true skeleton_count=5 />
                                <HorizontalRow title="Upcoming Drops".to_string() is_loading=true skeleton_count=5 />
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

                        view! {
                            <div class="home-populated-feed">
                                {if has_tracked_shows {
                                    view! {
                                        <HorizontalRow title="Up Next".to_string() row_id="up-next-row".to_string()>
                                            {up_next_entries.into_iter().map(|entry| {
                                                let id_clone = entry.show_id.clone();
                                                let card_view = PureShowCard(PureShowCardProps {
                                                    id: entry.show_id.clone(),
                                                    title: entry.title.clone(),
                                                    poster_url: entry.poster_url.clone(),
                                                    provider_name: None,
                                                    provider_id: None,
                                                    season_count: None,
                                                    up_next: entry.progress.up_next.clone(),
                                                    upcoming_drop: None,
                                                    progress_percentage: Some(entry.progress.percentage),
                                                    in_watchlist: Some(entry.in_watchlist),
                                                    on_watchlist_toggle: Some(Callback::new(handle_watchlist_toggle_action)),
                                                    on_click: Some(Callback::new(move |_| handle_card_nav(id_clone.clone()))),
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
                                        <HorizontalRow title="Upcoming Drops".to_string() row_id="upcoming-drops-row".to_string()>
                                            {data.upcoming_drops.into_iter().map(|drop| {
                                                let show_id = drop.show_id.clone().unwrap_or_else(|| drop.show_title.clone());
                                                let id_clone = show_id.clone();
                                                let card_view = PureShowCard(PureShowCardProps {
                                                    id: show_id.clone(),
                                                    title: drop.show_title.clone(),
                                                    poster_url: drop.poster_url.clone(),
                                                    provider_name: Some(drop.provider_name.clone()),
                                                    provider_id: Some(drop.provider_id.clone()),
                                                    season_count: None,
                                                    up_next: None,
                                                    upcoming_drop: Some(drop.drop_subtitle.clone()),
                                                    progress_percentage: None,
                                                    in_watchlist: Some(drop.in_watchlist),
                                                    on_watchlist_toggle: Some(Callback::new(handle_watchlist_toggle_action)),
                                                    on_click: Some(Callback::new(move |_| handle_card_nav(id_clone.clone()))),
                                                });
                                                view! {
                                                    <div class="scroll-card-wrapper" data-show-id=show_id.clone()>
                                                        {card_view}
                                                    </div>
                                                }
                                            }).collect_view()}
                                        </HorizontalRow>
                                    }.into_any()
                                } else {
                                    view! { <span class="upcoming-drops-empty" /> }.into_any()
                                }}

                                {if !data.trending_shows.is_empty() {
                                    view! {
                                        <HorizontalRow title="Trending in UK".to_string() row_id="trending-shows-row".to_string()>
                                            {data.trending_shows.into_iter().map(|trend| {
                                                let id_clone = trend.id.clone();
                                                let provider_id = trend.provider_ids.first().cloned();
                                                let card_view = PureShowCard(PureShowCardProps {
                                                    id: trend.id.clone(),
                                                    title: trend.title.clone(),
                                                    poster_url: trend.poster_url.clone(),
                                                    provider_name: None,
                                                    provider_id,
                                                    season_count: None,
                                                    up_next: None,
                                                    upcoming_drop: None,
                                                    progress_percentage: None,
                                                    in_watchlist: Some(trend.in_watchlist),
                                                    on_watchlist_toggle: Some(Callback::new(handle_watchlist_toggle_action)),
                                                    on_click: Some(Callback::new(move |_| handle_card_nav(id_clone.clone()))),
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
        </div>
    }
}
