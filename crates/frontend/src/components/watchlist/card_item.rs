//! Watchlist item card, grid, and skeleton views.

use leptos::prelude::*;
use shared::models::WatchlistEntry;

use super::menu::{WatchlistCardMenu, WatchlistCardMenuProps};
use crate::components::card::{PureShowCard, WatchlistAction};
use crate::components::skeleton::ScheduleSkeleton;

/// Dispatches card click navigation via callback if present or falls back to hash navigation.
pub fn handle_watchlist_card_navigation(
    show_id: &str,
    on_card_click: Option<&Callback<String>>,
) -> bool {
    if let Some(callback) = on_card_click {
        callback.run(show_id.to_string());
        true
    } else {
        let nav_target = format!("show/{show_id}");
        crate::components::sync_url_hash(&nav_target);
        false
    }
}

/// Individual item card in the watchlist grid with progress and floating 3-dot action menu.
#[component]
pub fn WatchlistCardItem(
    entry: WatchlistEntry,
    #[prop(optional)] on_reset_progress: Option<Callback<String>>,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
    #[prop(optional)] initial_menu_open: Option<bool>,
) -> impl IntoView {
    let wrapper_id = entry.show_id.clone();
    let card_id = entry.show_id.clone();
    let show_id_menu = entry.show_id.clone();
    let show_title = entry.title.clone();
    let menu_title = entry.title.clone();

    let progress_signal = RwSignal::new(entry.progress.clone());

    let handle_card_nav = move |id: String| {
        handle_watchlist_card_navigation(&id, on_card_click.as_ref());
    };

    view! {
        <div class="watchlist-card-wrapper" data-show-id=wrapper_id>
            {
                let card_id = card_id.clone();
                let show_title = show_title.clone();
                let poster_url = entry.poster_url.clone();
                move || {
                    let current_progress = progress_signal.get();
                    let upcoming_drop = if current_progress.watched_episodes > 0 {
                        current_progress
                            .up_next
                            .as_ref()
                            .and_then(|up_next_episode| up_next_episode.air_date.as_deref())
                            .filter(|air_date| crate::utils::date::is_future_or_today(air_date))
                            .map(|air_date| air_date.to_string())
                    } else {
                        None
                    };

                    PureShowCard(crate::components::card::PureShowCardProps {
                        id: card_id.clone(),
                        title: show_title.clone(),
                        poster_url: poster_url.clone(),
                        provider_name: None,
                        provider_id: None,
                        season_count: None,
                        up_next: current_progress.up_next.clone(),
                        upcoming_drop,
                        progress_percentage: Some(current_progress.percentage),
                        in_watchlist: Some(true),
                        on_watchlist_toggle,
                        on_click: Some(Callback::new(handle_card_nav)),
                    })
                }
            }
            {WatchlistCardMenu(WatchlistCardMenuProps {
                show_id: show_id_menu,
                show_title: menu_title,
                progress_signal,
                on_reset_progress,
                initial_open: initial_menu_open,
            })}
        </div>
    }
}

/// Shimmering skeleton grid for watchlist loading state.
#[component]
pub fn WatchlistSkeletonGrid(#[prop(default = 6)] count: usize) -> impl IntoView {
    view! {
        <div class="watchlist-grid skeleton-grid" aria-label="Watchlist Loading" aria-busy="true">
            {(0..count).map(|_| {
                view! { <ScheduleSkeleton /> }
            }).collect_view()}
        </div>
    }
}

/// Responsive grid displaying cards for watchlist entries.
#[component]
pub fn WatchlistGrid(
    entries: Vec<WatchlistEntry>,
    #[prop(optional)] on_reset_progress: Option<Callback<String>>,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    view! {
        <div class="watchlist-grid" aria-label="Your Watchlist Grid">
            {entries.into_iter().map(|entry| {
                WatchlistCardItem(WatchlistCardItemProps {
                    entry,
                    on_reset_progress,
                    on_card_click,
                    on_watchlist_toggle,
                    initial_menu_open: None,
                })
            }).collect_view()}
        </div>
    }
}
