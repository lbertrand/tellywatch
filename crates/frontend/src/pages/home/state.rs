//! State models, drivers, and optimistic update handlers for the HomeView dashboard.

use super::row::consume_drag_click_suppression;
use crate::components::card::WatchlistAction;
use leptos::prelude::*;
use shared::models::DashboardData;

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

/// Optimistically updates Up Next and Continue Watching entries when an episode is marked watched.
pub fn apply_episode_watched_optimistic(
    state_signal: RwSignal<DashboardState>,
    show_id: &str,
    season_number: u32,
    episode_number: u32,
    watched: bool,
) {
    if !watched {
        return;
    }
    state_signal.update(|state| {
        if let DashboardState::Populated(data) = state {
            for entry in &mut data.up_next {
                if entry.show_id == show_id {
                    entry.progress.watched_episodes =
                        (entry.progress.watched_episodes + 1).min(entry.progress.total_episodes);
                    if entry.progress.total_episodes > 0 {
                        entry.progress.percentage = (entry.progress.watched_episodes as f32
                            / entry.progress.total_episodes as f32)
                            * 100.0;
                    }
                    if entry.progress.watched_episodes >= entry.progress.total_episodes {
                        entry.progress.is_completed = true;
                        entry.progress.up_next = None;
                    } else if let Some(up_next) = entry.progress.up_next.as_mut() {
                        if up_next.season_number == season_number
                            && up_next.episode_number == episode_number
                        {
                            up_next.episode_number += 1;
                            up_next.title = format!("Episode {}", up_next.episode_number);
                        }
                    }
                }
            }
            for entry in &mut data.continue_watching {
                if entry.show_id == show_id {
                    entry.progress.watched_episodes =
                        (entry.progress.watched_episodes + 1).min(entry.progress.total_episodes);
                    if entry.progress.total_episodes > 0 {
                        entry.progress.percentage = (entry.progress.watched_episodes as f32
                            / entry.progress.total_episodes as f32)
                            * 100.0;
                    }
                    if entry.progress.watched_episodes >= entry.progress.total_episodes {
                        entry.progress.is_completed = true;
                        entry.progress.up_next = None;
                    } else if let Some(up_next) = entry.progress.up_next.as_mut() {
                        if up_next.season_number == season_number
                            && up_next.episode_number == episode_number
                        {
                            up_next.episode_number += 1;
                            up_next.title = format!("Episode {}", up_next.episode_number);
                        }
                    }
                }
            }
        }
    });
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

/// Action dispatched when ignoring a show from Home or Schedule cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreAction {
    pub show_id: Option<String>,
    pub title: String,
    pub poster_url: Option<String>,
}

/// Optional ambient callback context so calendar sections can dispatch Ignore actions
/// without changing `CalendarAgendaSectionProps`.
#[derive(Clone, Copy)]
pub struct IgnoreShowCallbackContext(pub Callback<IgnoreAction>);

/// Optimistically removes an ignored show from Home `upcoming_drops`, `premieres`,
/// and `trending_shows`, and persists to `POST /api/v1/ignored` on `wasm32`.
pub fn dispatch_ignore_action(
    action: IgnoreAction,
    state_signal: Option<RwSignal<DashboardState>>,
) {
    let norm_title = shared::models::normalize_ignored_title(&action.title);
    let clean_sid = action
        .show_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(signal) = state_signal {
        signal.update(|state| {
            if let DashboardState::Populated(data) = state {
                let matches_drop = |d: &shared::models::UpcomingDropCard| -> bool {
                    let sid_match = clean_sid.is_some_and(|sid| d.show_id.as_deref() == Some(sid));
                    let title_match = !norm_title.is_empty()
                        && shared::models::normalize_ignored_title(&d.show_title) == norm_title;
                    sid_match || title_match
                };
                data.upcoming_drops.retain(|d| !matches_drop(d));
                data.premieres.retain(|d| !matches_drop(d));
                data.trending_shows.retain(|t| {
                    let sid_match = clean_sid.is_some_and(|sid| t.id == sid);
                    let title_match = !norm_title.is_empty()
                        && shared::models::normalize_ignored_title(&t.title) == norm_title;
                    !(sid_match || title_match)
                });
            }
        });
    }

    #[cfg(target_arch = "wasm32")]
    {
        let req_payload = shared::models::IgnoreShowRequest {
            show_id: action.show_id,
            title: action.title,
            poster_url: action.poster_url,
        };
        leptos::task::spawn_local(async move {
            if let Ok(req) = gloo_net::http::Request::post("/api/v1/ignored").json(&req_payload) {
                let _ = req.send().await;
            }
        });
    }
}

/// Resolves the active tab signal from the explicit prop or the ambient ActiveTabContext.
pub fn resolve_active_tab(prop_active_tab: Option<RwSignal<String>>) -> Option<RwSignal<String>> {
    prop_active_tab.or_else(|| use_context::<crate::components::ActiveTabContext>().map(|c| c.0))
}
