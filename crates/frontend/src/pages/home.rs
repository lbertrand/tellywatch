//! Living HomeView component rendering prioritized horizontal scroll rows
//! for UK TV dashboard feeds.

pub mod row;

pub use row::{
    calculate_drag_scroll_position, calculate_scroll_step, compute_row_dom_id,
    compute_scroll_container_aria_label, consume_drag_click_suppression, get_container_scroll_left,
    handle_row_click, handle_row_keydown_event, handle_row_mousedown, handle_row_mouseleave,
    handle_row_mousemove, handle_row_mouseup, handle_scroll_keydown, handle_scroll_next,
    handle_scroll_pointer_down, handle_scroll_pointer_leave, handle_scroll_pointer_move,
    handle_scroll_pointer_up, handle_scroll_prev, is_drag_threshold_exceeded, key_to_scroll_delta,
    scroll_container_by, scroll_container_to, DragClickSuppression, DragScrollState, HorizontalRow,
    HorizontalRowProps, ScrollDirection, DEFAULT_SCROLL_STEP, DRAG_THRESHOLD,
};

use crate::components::card::{PureShowCard, PureShowCardProps, WatchlistAction};
use leptos::prelude::*;
use shared::models::{DashboardData, WatchlistEntry};

/// Foundational surface states for the living HomeView dashboard.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum DashboardState {
    #[default]
    Loading,
    Populated(DashboardData),
    Empty,
    Error(String),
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

/// Dispatches retry recovery transitioning the state to Loading, fetching dashboard data,
/// and notifying the on_retry callback.
pub fn handle_home_retry(state_signal: RwSignal<DashboardState>, on_retry: Option<&Callback<()>>) {
    state_signal.set(DashboardState::Loading);
    fetch_dashboard_data(state_signal);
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

/// Helper creating a click callback for a show card with drag suppression check.
pub fn make_card_click_handler(
    id: String,
    row_suppress: RwSignal<bool>,
    on_card_click: Option<Callback<String>>,
    active_tab: Option<RwSignal<String>>,
) -> Callback<String> {
    Callback::new(move |_| {
        if consume_drag_click_suppression(row_suppress) {
            return;
        }
        dispatch_card_navigation(&id, on_card_click.as_ref(), active_tab);
    })
}

/// Helper creating a watchlist toggle callback with drag suppression check.
pub fn make_watchlist_toggle_handler(
    row_suppress: RwSignal<bool>,
    on_watchlist_toggle: Option<Callback<WatchlistAction>>,
    state_signal: RwSignal<DashboardState>,
) -> Callback<WatchlistAction> {
    Callback::new(move |action: WatchlistAction| {
        if consume_drag_click_suppression(row_suppress) {
            return;
        }
        dispatch_watchlist_action(action, on_watchlist_toggle.as_ref(), Some(state_signal));
    })
}

/// Interactive test driver for simulating UI actions and state transitions on HomeView.
#[derive(Clone, Copy, Debug)]
pub struct HomeInteractiveDriver {
    pub state: RwSignal<DashboardState>,
    pub active_tab: Option<RwSignal<String>>,
}

impl HomeInteractiveDriver {
    pub fn new(state: RwSignal<DashboardState>, active_tab: Option<RwSignal<String>>) -> Self {
        Self { state, active_tab }
    }

    pub fn retry(&self, on_retry: Option<&Callback<()>>) {
        handle_home_retry(self.state, on_retry);
    }
}

/// Interactive test driver for simulating UI actions on HorizontalRow.
#[derive(Clone, Copy, Debug)]
pub struct HorizontalRowDriver {
    pub container_ref: NodeRef<leptos::html::Div>,
    pub drag_state: RwSignal<DragScrollState>,
    pub suppress_next_click: RwSignal<bool>,
}

impl HorizontalRowDriver {
    pub fn new(suppress_next_click: RwSignal<bool>) -> Self {
        Self {
            container_ref: NodeRef::new(),
            drag_state: RwSignal::new(DragScrollState::new()),
            suppress_next_click,
        }
    }
    pub fn click_prev(&self) {
        handle_scroll_prev(&self.container_ref);
    }
    pub fn click_next(&self) {
        handle_scroll_next(&self.container_ref);
    }
    pub fn keydown(&self, key: &str) -> bool {
        handle_row_keydown_event(&self.container_ref, key)
    }
    pub fn pointer_down(&self, client_x: f64) {
        handle_row_mousedown(
            self.drag_state,
            self.suppress_next_click,
            &self.container_ref,
            client_x,
        );
    }
    pub fn pointer_move(&self, client_x: f64) -> Option<f64> {
        handle_row_mousemove(self.drag_state, &self.container_ref, client_x)
    }
    pub fn pointer_up(&self) -> bool {
        handle_row_mouseup(self.drag_state, self.suppress_next_click)
    }
    pub fn pointer_leave(&self) -> bool {
        handle_row_mouseleave(self.drag_state, self.suppress_next_click)
    }
    pub fn click_container(&self) -> bool {
        handle_row_click(self.suppress_next_click)
    }
}

/// Resolves the active tab signal from the explicit prop or the ambient ActiveTabContext.
pub fn resolve_active_tab(prop_active_tab: Option<RwSignal<String>>) -> Option<RwSignal<String>> {
    prop_active_tab.or_else(|| use_context::<crate::components::ActiveTabContext>().map(|c| c.0))
}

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
                        let up_next_suppress = RwSignal::new(false);
                        let drops_suppress = RwSignal::new(false);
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
                                                    season_count: None,
                                                    up_next: None,
                                                    upcoming_drop: Some(drop_subtitle),
                                                    progress_percentage: None,
                                                    in_watchlist: Some(drop.in_watchlist),
                                                    on_watchlist_toggle: Some(make_watchlist_toggle(drops_suppress)),
                                                    on_click: Some(make_card_click(id_clone.clone(), drops_suppress)),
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
                                        <HorizontalRow
                                            title="Trending in UK".to_string()
                                            row_id="trending-shows-row".to_string()
                                            suppress_next_click=trending_suppress
                                        >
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
        </div>
    }
}
