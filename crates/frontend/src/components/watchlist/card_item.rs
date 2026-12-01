//! Watchlist item card, grid, and skeleton views.

use leptos::prelude::*;
use shared::models::WatchlistEntry;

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

/// Individual item card in the watchlist grid with clean poster and unified watchlist toggle.
#[component]
pub fn WatchlistCardItem(
    entry: WatchlistEntry,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    let wrapper_id = entry.show_id.clone();
    let card_id = entry.show_id.clone();
    let show_title = entry.title.clone();
    let category_attr = entry.availability.as_ref().map(|a| match &a.category {
        shared::models::WatchCategory::AvailableNow { in_progress: true } => {
            "available-in-progress"
        }
        shared::models::WatchCategory::AvailableNow { in_progress: false } => "available-unstarted",
        shared::models::WatchCategory::AiringSoon { .. } => "airing-soon",
        shared::models::WatchCategory::AwaitingUkDate { .. } => "awaiting-uk-date",
        shared::models::WatchCategory::NotOnYourServices { .. } => "not-on-your-services",
        shared::models::WatchCategory::CaughtUp => "caught-up",
        shared::models::WatchCategory::Completed => "completed",
    });

    let progress_signal = RwSignal::new(entry.progress.clone());

    let handle_card_nav = move |id: String| {
        handle_watchlist_card_navigation(&id, on_card_click.as_ref());
    };

    view! {
        <div class="watchlist-card-wrapper" data-show-id=wrapper_id data-category=category_attr>
            {
                let card_id = card_id.clone();
                let show_title = show_title.clone();
                let poster_url = entry.poster_url.clone();
                let provider_ids = entry.provider_ids.clone();
                let badge_override = entry.availability.as_ref().map(|a| a.badge.clone());
                move || {
                    let current_progress = progress_signal.get();
                    let is_ended = crate::components::watchlist::types::is_show_ended(entry.status.as_deref());
                    let upcoming_drop = match &badge_override {
                        Some(shared::models::AvailabilityBadge::Drops(d)) => Some(d.clone()),
                        Some(_) => None,
                        None => current_progress
                            .up_next
                            .as_ref()
                            .and_then(|up_next_episode| up_next_episode.air_date.as_deref())
                            .filter(|air_date| crate::utils::date::is_strictly_future(air_date))
                            .map(|air_date| air_date.to_string()),
                    };

                    PureShowCard(crate::components::card::PureShowCardProps {
                        id: card_id.clone(),
                        title: show_title.clone(),
                        poster_url: poster_url.clone(),
                        provider_name: None,
                        provider_id: None,
                        provider_ids: Some(provider_ids.clone()),
                        season_count: None,
                        up_next: current_progress.up_next.clone(),
                        upcoming_drop,
                        progress_percentage: Some(current_progress.percentage),
                        in_watchlist: Some(true),
                        is_ended: Some(is_ended),
                        availability_badge: badge_override.clone(),
                        on_watchlist_toggle,
                        on_click: Some(Callback::new(handle_card_nav)),
                    })
                }
            }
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
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    view! {
        <div class="watchlist-grid" aria-label="Your Watchlist Grid">
            {entries.into_iter().map(|entry| {
                WatchlistCardItem(WatchlistCardItemProps {
                    entry,
                    on_card_click,
                    on_watchlist_toggle,
                })
            }).collect_view()}
        </div>
    }
}
