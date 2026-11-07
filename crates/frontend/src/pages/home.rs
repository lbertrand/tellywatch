//! Living HomeView component rendering prioritized horizontal scroll rows
//! for UK TV dashboard feeds.

pub mod row;

pub use row::{HorizontalRow, HorizontalRowProps};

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

/// Living Home dashboard view component.
#[component]
pub fn HomeView(
    #[prop(optional)] initial_state: Option<DashboardState>,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    let state_signal = RwSignal::new(initial_state.clone().unwrap_or(DashboardState::Loading));

    #[cfg(target_arch = "wasm32")]
    if initial_state.is_none() {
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

    let on_card_click_stored = StoredValue::new(on_card_click);

    let handle_card_nav = move |id: String| {
        if let Some(cb) = on_card_click_stored.get_value() {
            cb.run(id);
        } else {
            let nav_target = format!("show/{id}");
            crate::components::sync_url_hash(&nav_target);
        }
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
                                                    on_watchlist_toggle,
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
                                                    on_watchlist_toggle,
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
                                                    on_watchlist_toggle,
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
