//! Watchlist view component displaying responsive grid of PureShowCard items
//! sorted by in-progress titles first, with dynamic empty states and reset progress handling.

use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{ShowProgress, WatchlistEntry};

use crate::components::card::{PureShowCard, WatchlistAction};
use crate::components::skeleton::ScheduleSkeleton;

/// Sorts watchlist entries placing in-progress titles first, then by title.
pub fn sort_watchlist_entries(entries: &mut [WatchlistEntry]) {
    entries.sort_by(|a, b| {
        let a_in_progress = a.progress.watched_episodes > 0 && !a.progress.is_completed;
        let b_in_progress = b.progress.watched_episodes > 0 && !b.progress.is_completed;
        match (a_in_progress, b_in_progress) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
        }
    });
}

/// Dispatches the reset progress callback with the show ID when clicked.
pub fn handle_reset_progress(show_id: &str, on_reset: Option<&Callback<String>>) -> bool {
    if let Some(cb) = on_reset {
        cb.run(show_id.to_string());
        true
    } else {
        false
    }
}

/// Sends a request to clear watch history and reset progress for a show.
pub async fn request_reset_progress(show_id: &str) -> Result<ShowProgress, String> {
    let payload = serde_json::json!({ "show_id": show_id });
    let response = Request::post("/api/v1/watch/reset")
        .json(&payload)
        .map_err(|e| format!("Serialization error: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        response
            .json::<ShowProgress>()
            .await
            .map_err(|e| format!("Failed to parse reset progress: {e}"))
    } else {
        Err(format!(
            "Reset progress failed with status {}",
            response.status()
        ))
    }
}

/// Sends a request to mark an entire season watched for a show.
pub async fn request_mark_season_watched(
    show_id: &str,
    season_number: u32,
) -> Result<ShowProgress, String> {
    let payload = serde_json::json!({
        "show_id": show_id,
        "season_number": season_number,
        "watched": true,
    });
    let response = Request::post("/api/v1/watch/season")
        .json(&payload)
        .map_err(|e| format!("Serialization error: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        response
            .json::<ShowProgress>()
            .await
            .map_err(|e| format!("Failed to parse season progress: {e}"))
    } else {
        Err(format!(
            "Season watch request failed with status {}",
            response.status()
        ))
    }
}

/// Sends a request to remove a show from the user's watchlist.
pub async fn request_remove_from_watchlist(show_id: &str) -> Result<(), String> {
    let url = format!("/api/v1/watchlist/{show_id}");
    let response = Request::delete(&url)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        Ok(())
    } else {
        Err(format!(
            "Remove from watchlist failed with status {}",
            response.status()
        ))
    }
}

/// Dispatches watchlist untick removal: filters the show from the signal, invokes optional callbacks,
/// and fires the HTTP DELETE request.
pub fn execute_watchlist_untick(
    entries_signal: RwSignal<Vec<WatchlistEntry>>,
    show_id: &str,
    on_toggle: Option<&Callback<WatchlistAction>>,
) -> bool {
    let before_len = entries_signal.with(|list| list.len());
    let target = show_id.to_string();
    entries_signal.update(|list| {
        list.retain(|e| e.show_id != target);
    });
    let after_len = entries_signal.with(|list| list.len());
    let removed = after_len < before_len;

    if removed {
        let action = WatchlistAction::Remove(target.clone());
        if let Some(cb) = on_toggle {
            cb.run(action);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let id_async = target;
            leptos::task::spawn_local(async move {
                let _ = request_remove_from_watchlist(&id_async).await;
            });
        }
    }

    removed
}

/// Fetches the user's watchlist entries from the backend API.
pub async fn fetch_watchlist() -> Result<Vec<WatchlistEntry>, String> {
    let response = Request::get("/api/v1/watchlist")
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if response.ok() {
        let mut entries = response
            .json::<Vec<WatchlistEntry>>()
            .await
            .map_err(|e| format!("Failed to parse watchlist: {e}"))?;
        sort_watchlist_entries(&mut entries);
        Ok(entries)
    } else {
        Err(format!(
            "Watchlist request failed with status {}",
            response.status()
        ))
    }
}

/// Individual item card in the watchlist grid with progress and actions.
#[component]
pub fn WatchlistCardItem(
    entry: WatchlistEntry,
    #[prop(optional)] on_reset_progress: Option<Callback<String>>,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    let wrapper_id = entry.show_id.clone();
    let card_id = entry.show_id.clone();
    let show_id_reset = entry.show_id.clone();
    let show_id_season = entry.show_id.clone();
    let show_title = entry.title.clone();

    let progress_signal = RwSignal::new(entry.progress.clone());

    let handle_reset = move |ev: leptos::web_sys::MouseEvent| {
        ev.stop_propagation();
        handle_reset_progress(&show_id_reset, on_reset_progress.as_ref());
        progress_signal.update(|p| {
            p.watched_episodes = 0;
            p.percentage = 0.0;
            p.is_completed = false;
        });
        #[cfg(target_arch = "wasm32")]
        {
            let id_clone = show_id_reset.clone();
            leptos::task::spawn_local(async move {
                if let Ok(updated) = request_reset_progress(&id_clone).await {
                    progress_signal.set(updated);
                }
            });
        }
    };

    let handle_card_nav = move |id: String| {
        if let Some(cb) = on_card_click.as_ref() {
            cb.run(id);
        } else {
            let nav_target = format!("show/{id}");
            crate::components::sync_url_hash(&nav_target);
        }
    };

    view! {
        <div class="watchlist-card-wrapper" data-show-id=wrapper_id>
            {
                let card_id = card_id.clone();
                let show_title = show_title.clone();
                let poster_url = entry.poster_url.clone();
                move || {
                    let current_progress = progress_signal.get();
                    let is_returning = current_progress.is_completed
                        || (current_progress.total_episodes > 0
                            && current_progress.watched_episodes >= current_progress.total_episodes);
                    let upcoming_drop = if is_returning {
                        current_progress
                            .up_next
                            .as_ref()
                            .and_then(|u| u.air_date.clone())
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
            <div class="watchlist-card-actions">
                <button
                    type="button"
                    class="watchlist-reset-btn btn-reset-progress"
                    aria-label=format!("Reset progress for {}", entry.title)
                    on:click=handle_reset
                >
                    "Reset Progress"
                </button>
                {
                    let season_show_id = show_id_season.clone();
                    let season_title = entry.title.clone();
                    move || {
                        let p = progress_signal.get();
                        if p.watched_episodes == 0 {
                            let _sid = season_show_id.clone();
                            let handle_season_click = move |ev: leptos::web_sys::MouseEvent| {
                                ev.stop_propagation();
                                #[cfg(target_arch = "wasm32")]
                                {
                                    let id_clone = _sid.clone();
                                    leptos::task::spawn_local(async move {
                                        if let Ok(updated) = request_mark_season_watched(&id_clone, 1).await {
                                            progress_signal.set(updated);
                                        }
                                    });
                                }
                            };
                            view! {
                                <button
                                    type="button"
                                    class="watchlist-season-btn btn-mark-season-watched"
                                    aria-label=format!("Mark Season 1 Watched for {}", season_title)
                                    on:click=handle_season_click
                                >
                                    "Mark S1 Watched"
                                </button>
                            }.into_any()
                        } else {
                            view! { <span class="season-already-watched" /> }.into_any()
                        }
                    }
                }
            </div>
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

/// Main WatchlistView component mounted at the `#watchlist` route.
#[component]
pub fn WatchlistView(
    #[prop(optional)] initial_entries: Option<Vec<WatchlistEntry>>,
    #[prop(optional)] on_reset_progress: Option<Callback<String>>,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    if let Some(mut entries) = initial_entries {
        sort_watchlist_entries(&mut entries);
        let entries_signal = RwSignal::new(entries);

        let handle_toggle = Callback::new(move |action: WatchlistAction| {
            if let WatchlistAction::Remove(ref id) = action {
                execute_watchlist_untick(entries_signal, id, on_watchlist_toggle.as_ref());
            } else if let Some(cb) = on_watchlist_toggle.as_ref() {
                cb.run(action);
            }
        });

        return view! {
            <main class="midnight-main watchlist-container">
                <header class="watchlist-header watchlist-title-row">
                    <h1 class="watchlist-title hero-title">"Your Watchlist"</h1>
                </header>
                <div class="watchlist-content">
                    {move || {
                        let current_entries = entries_signal.get();
                        if current_entries.is_empty() {
                            view! {
                                <div class="watchlist-empty-state">
                                    <p class="empty-title">"Your Watchlist is Empty"</p>
                                    <p class="empty-desc">
                                        "Discover UK shows and add them to your watchlist to track upcoming episodes."
                                    </p>
                                </div>
                            }.into_any()
                        } else {
                            view! {
                                <div class="watchlist-grid" aria-label="Your Watchlist Grid">
                                    {current_entries.into_iter().map(|entry| {
                                        WatchlistCardItem(WatchlistCardItemProps {
                                            entry,
                                            on_reset_progress,
                                            on_card_click,
                                            on_watchlist_toggle: Some(handle_toggle),
                                        })
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }
                    }}
                </div>
            </main>
        }.into_any();
    }

    let entries_signal = RwSignal::new(None::<Vec<WatchlistEntry>>);
    let watchlist_resource =
        LocalResource::new(move || async move { fetch_watchlist().await.unwrap_or_default() });

    let handle_toggle = Callback::new(move |action: WatchlistAction| {
        if let WatchlistAction::Remove(ref id) = action {
            let target_id = id.clone();
            entries_signal.update(|opt| {
                if let Some(list) = opt.as_mut() {
                    list.retain(|e| e.show_id != target_id);
                }
            });
            if let Some(cb) = on_watchlist_toggle.as_ref() {
                cb.run(action);
            }
            #[cfg(target_arch = "wasm32")]
            {
                leptos::task::spawn_local(async move {
                    let _ = request_remove_from_watchlist(&target_id).await;
                });
            }
        } else if let Some(cb) = on_watchlist_toggle.as_ref() {
            cb.run(action);
        }
    });

    view! {
        <main class="midnight-main watchlist-container">
            <header class="watchlist-header watchlist-title-row">
                <h1 class="watchlist-title hero-title">"Your Watchlist"</h1>
            </header>
            <div class="watchlist-content">
                <Suspense fallback=move || view! { <WatchlistSkeletonGrid /> }>
                    {move || {
                        if entries_signal.get().is_none() {
                            if let Some(loaded) = watchlist_resource.get() {
                                entries_signal.set(Some(loaded));
                            }
                        }

                        let entries = entries_signal.get().unwrap_or_else(|| watchlist_resource.get().unwrap_or_default());
                        if entries.is_empty() {
                            view! {
                                <div class="watchlist-empty-state">
                                    <p class="empty-title">"Your Watchlist is Empty"</p>
                                    <p class="empty-desc">
                                        "Discover UK shows and add them to your watchlist to track upcoming episodes."
                                    </p>
                                </div>
                            }.into_any()
                        } else {
                            view! {
                                <div class="watchlist-grid" aria-label="Your Watchlist Grid">
                                    {entries.into_iter().map(|entry| {
                                        WatchlistCardItem(WatchlistCardItemProps {
                                            entry,
                                            on_reset_progress,
                                            on_card_click,
                                            on_watchlist_toggle: Some(handle_toggle),
                                        })
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }
                    }}
                </Suspense>
            </div>
        </main>
    }.into_any()
}
