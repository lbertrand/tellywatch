//! Watchlist view component displaying responsive grid of PureShowCard items
//! with reactive title search, filter pills, multi-sort controls, and floating 3-dot action menu.

pub mod api;
pub mod card_item;
pub mod controls;
pub mod menu;
pub mod types;

pub use api::*;
pub use card_item::*;
pub use controls::*;
pub use menu::*;
pub use types::*;

use leptos::prelude::*;
use shared::models::WatchlistEntry;

use crate::components::card::WatchlistAction;

/// Main WatchlistView component mounted at the `#watchlist` route.
#[component]
pub fn WatchlistView(
    #[prop(optional)] initial_entries: Option<Vec<WatchlistEntry>>,
    #[prop(optional)] initial_query: Option<String>,
    #[prop(optional)] initial_filter: Option<WatchlistFilterMode>,
    #[prop(optional)] initial_sort: Option<WatchlistSortOrder>,
    #[prop(optional)] on_reset_progress: Option<Callback<String>>,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    let query_signal = RwSignal::new(initial_query.unwrap_or_default());
    let filter_signal = RwSignal::new(initial_filter.unwrap_or(WatchlistFilterMode::All));
    let sort_signal = RwSignal::new(initial_sort.unwrap_or(WatchlistSortOrder::InProgressFirst));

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
                        let all_entries = entries_signal.get();
                        if all_entries.is_empty() {
                            view! {
                                <div class="watchlist-empty-state">
                                    <p class="empty-title">"Your Watchlist is Empty"</p>
                                    <p class="empty-desc">
                                        "Discover UK shows and add them to your watchlist to track upcoming episodes."
                                    </p>
                                </div>
                            }.into_any()
                        } else {
                            let q = query_signal.get();
                            let f = filter_signal.get();
                            let s = sort_signal.get();
                            let filtered = filter_and_sort_watchlist_entries(&all_entries, &q, f, s);
                            let total = all_entries.len();
                            let count = filtered.len();

                            view! {
                                <div class="watchlist-view-body">
                                    {WatchlistSearchFilterControls(WatchlistSearchFilterControlsProps {
                                        query_signal,
                                        filter_signal,
                                        sort_signal,
                                        total_count: total,
                                        filtered_count: count,
                                    })}
                                    {if filtered.is_empty() {
                                        view! {
                                            <div class="watchlist-empty-state watchlist-no-matches">
                                                <p class="empty-title">"No matching shows found"</p>
                                                <p class="empty-desc">
                                                    "No shows match your search query or filter selection."
                                                </p>
                                                <button
                                                    type="button"
                                                    class="watchlist-reset-query-btn btn-reset-query"
                                                    on:click=move |_| {
                                                        query_signal.set(String::new());
                                                        filter_signal.set(WatchlistFilterMode::All);
                                                    }
                                                >
                                                    "Reset Search & Filters"
                                                </button>
                                            </div>
                                        }.into_any()
                                    } else {
                                        WatchlistGrid(WatchlistGridProps {
                                            entries: filtered,
                                            on_reset_progress,
                                            on_card_click,
                                            on_watchlist_toggle: Some(handle_toggle),
                                        }).into_any()
                                    }}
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

                        let all_entries = entries_signal.get().unwrap_or_else(|| watchlist_resource.get().unwrap_or_default());
                        if all_entries.is_empty() {
                            view! {
                                <div class="watchlist-empty-state">
                                    <p class="empty-title">"Your Watchlist is Empty"</p>
                                    <p class="empty-desc">
                                        "Discover UK shows and add them to your watchlist to track upcoming episodes."
                                    </p>
                                </div>
                            }.into_any()
                        } else {
                            let q = query_signal.get();
                            let f = filter_signal.get();
                            let s = sort_signal.get();
                            let filtered = filter_and_sort_watchlist_entries(&all_entries, &q, f, s);
                            let total = all_entries.len();
                            let count = filtered.len();

                            view! {
                                <div class="watchlist-view-body">
                                    {WatchlistSearchFilterControls(WatchlistSearchFilterControlsProps {
                                        query_signal,
                                        filter_signal,
                                        sort_signal,
                                        total_count: total,
                                        filtered_count: count,
                                    })}
                                    {if filtered.is_empty() {
                                        view! {
                                            <div class="watchlist-empty-state watchlist-no-matches">
                                                <p class="empty-title">"No matching shows found"</p>
                                                <p class="empty-desc">
                                                    "No shows match your search query or filter selection."
                                                </p>
                                                <button
                                                    type="button"
                                                    class="watchlist-reset-query-btn btn-reset-query"
                                                    on:click=move |_| {
                                                        query_signal.set(String::new());
                                                        filter_signal.set(WatchlistFilterMode::All);
                                                    }
                                                >
                                                    "Reset Search & Filters"
                                                </button>
                                            </div>
                                        }.into_any()
                                    } else {
                                        WatchlistGrid(WatchlistGridProps {
                                            entries: filtered,
                                            on_reset_progress,
                                            on_card_click,
                                            on_watchlist_toggle: Some(handle_toggle),
                                        }).into_any()
                                    }}
                                </div>
                            }.into_any()
                        }
                    }}
                </Suspense>
            </div>
        </main>
    }.into_any()
}
