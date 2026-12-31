//! Watchlist view component displaying responsive grid of PureShowCard items
//! with reactive title search, filter pills, multi-sort controls, and floating 3-dot action menu.

pub mod api;
pub mod card_item;
pub mod controls;
pub mod types;

pub use api::*;
pub use card_item::*;
pub use controls::*;
pub use types::*;

use leptos::prelude::*;
use shared::models::WatchlistEntry;

use crate::components::card::WatchlistAction;

/// Content body of the WatchlistView rendering empty state, search/filter controls, and card grid.
#[component]
pub fn WatchlistContentBody(
    #[prop(default = vec![])] all_entries: Vec<WatchlistEntry>,
    query_signal: RwSignal<String>,
    filter_signal: RwSignal<WatchlistFilterMode>,
    sort_signal: RwSignal<WatchlistSortOrder>,
    #[prop(optional)] on_card_click: Option<Callback<String>>,
    #[prop(optional)] on_watchlist_toggle: Option<Callback<WatchlistAction>>,
    #[prop(optional)] entries_signal: Option<Signal<Vec<WatchlistEntry>>>,
) -> impl IntoView {
    let fallback_entries = StoredValue::new(all_entries);

    let get_all_entries = move || {
        if let Some(sig) = entries_signal {
            sig.get()
        } else {
            fallback_entries.get_value()
        }
    };

    let has_entries = Memo::new(move |_| {
        if let Some(sig) = entries_signal {
            sig.with(|v| !v.is_empty())
        } else {
            fallback_entries.with_value(|v| !v.is_empty())
        }
    });

    let partitioned_memo = Memo::new(move |_| {
        let entries = get_all_entries();
        let query = query_signal.get();
        let filter = filter_signal.get();
        let sort = sort_signal.get();
        let filtered = filter_watchlist_entries(&entries, &query, filter);
        let (mut active, caught_up, ended) = partition_watchlist_sections(filtered);
        if sort != WatchlistSortOrder::InProgressFirst {
            apply_watchlist_sort_order(&mut active, sort);
        }
        (active, caught_up, ended)
    });

    let total_count = Signal::derive(move || {
        if let Some(sig) = entries_signal {
            sig.with(Vec::len)
        } else {
            fallback_entries.with_value(Vec::len)
        }
    });
    let filtered_count =
        Signal::derive(move || partitioned_memo.with(|(a, c, e)| a.len() + c.len() + e.len()));

    let caught_up_expanded = RwSignal::new(false);
    let archive_expanded = RwSignal::new(false);

    view! {
        {move || {
            if !has_entries.get() {
                view! {
                    <div class="watchlist-empty-state">
                        <p class="empty-title">"Your Watchlist is Empty"</p>
                        <p class="empty-desc">
                            "Discover UK shows and add them to your watchlist to track upcoming episodes."
                        </p>
                    </div>
                }
                .into_any()
            } else {
                view! {
                    <div class="watchlist-view-body">
                        {WatchlistSearchFilterControls(WatchlistSearchFilterControlsProps {
                            query_signal,
                            filter_signal,
                            sort_signal,
                            total_count,
                            filtered_count,
                        })}
                        {move || {
                            let (active, caught_up, ended) = partitioned_memo.get();
                            let is_query_active =
                                query_signal.with(|q| !q.trim().is_empty());
                            let is_completed_filter =
                                filter_signal.get() == WatchlistFilterMode::Completed;

                            if active.is_empty() && caught_up.is_empty() && ended.is_empty() {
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
                                let caught_up_stored = StoredValue::new(caught_up);
                                let ended_stored = StoredValue::new(ended);
                                let has_caught_up = caught_up_stored.with_value(|v| !v.is_empty());
                                let caught_up_len = caught_up_stored.with_value(Vec::len);
                                let has_ended = ended_stored.with_value(|v| !v.is_empty());
                                let ended_len = ended_stored.with_value(Vec::len);

                                view! {
                                    <div class="watchlist-sections-wrapper">
                                        {if !active.is_empty() {
                                            view! {
                                                <div class="watchlist-active-section">
                                                    {WatchlistGrid(WatchlistGridProps {
                                                        entries: active,
                                                        on_card_click,
                                                        on_watchlist_toggle,
                                                    })}
                                                </div>
                                            }.into_any()
                                        } else {
                                            view! { <span class="no-active-shows" /> }.into_any()
                                        }}

                                        {if has_caught_up {
                                            view! {
                                                <section class="watchlist-caught-up-section watchlist-archive-section" aria-label="Caught up series">
                                                    <button
                                                        type="button"
                                                        class="watchlist-caught-up-toggle-btn watchlist-archive-toggle-btn"
                                                        aria-expanded=move || {
                                                            if caught_up_expanded.get() || is_query_active || is_completed_filter {
                                                                "true"
                                                            } else {
                                                                "false"
                                                            }
                                                        }
                                                        on:click=move |_| caught_up_expanded.update(|open| *open = !*open)
                                                    >
                                                        <span class="archive-toggle-chevron" aria-hidden="true">
                                                            {move || {
                                                                if caught_up_expanded.get() || is_query_active || is_completed_filter {
                                                                    "▼"
                                                                } else {
                                                                    "▶"
                                                                }
                                                            }}
                                                        </span>
                                                        <span class="archive-toggle-title">"Caught Up"</span>
                                                        <span class="archive-toggle-badge">{format!("{caught_up_len} shows")}</span>
                                                    </button>

                                                    {move || {
                                                        if caught_up_expanded.get() || is_query_active || is_completed_filter {
                                                            view! {
                                                                <div class="watchlist-caught-up-body watchlist-archive-body">
                                                                    <p class="watchlist-archive-caption">
                                                                        "Ongoing series where you've watched all available UK episodes and no new drop date is confirmed yet (A–Z)."
                                                                    </p>
                                                                    {WatchlistGrid(WatchlistGridProps {
                                                                        entries: caught_up_stored.get_value(),
                                                                        on_card_click,
                                                                        on_watchlist_toggle,
                                                                    })}
                                                                </div>
                                                            }.into_any()
                                                        } else {
                                                            view! { <span class="caught-up-collapsed" /> }.into_any()
                                                        }
                                                    }}
                                                </section>
                                            }.into_any()
                                        } else {
                                            view! { <span class="no-caught-up-section" /> }.into_any()
                                        }}

                                        {if has_ended {
                                            view! {
                                                <section class="watchlist-archive-section" aria-label="Ended series archive">
                                                    <button
                                                        type="button"
                                                        class="watchlist-archive-toggle-btn"
                                                        aria-expanded=move || {
                                                            if archive_expanded.get() || is_query_active || is_completed_filter {
                                                                "true"
                                                            } else {
                                                                "false"
                                                            }
                                                        }
                                                        on:click=move |_| archive_expanded.update(|open| *open = !*open)
                                                    >
                                                        <span class="archive-toggle-chevron" aria-hidden="true">
                                                            {move || {
                                                                if archive_expanded.get() || is_query_active || is_completed_filter {
                                                                    "▼"
                                                                } else {
                                                                    "▶"
                                                                }
                                                            }}
                                                        </span>
                                                        <span class="archive-toggle-title">"Ended & Completed"</span>
                                                        <span class="archive-toggle-badge">{format!("{ended_len} shows")}</span>
                                                    </button>

                                                    {move || {
                                                        if archive_expanded.get() || is_query_active || is_completed_filter {
                                                            view! {
                                                                <div class="watchlist-archive-body">
                                                                    <p class="watchlist-archive-caption">
                                                                        "Series that have ended or been canceled and you've watched in full (A–Z)."
                                                                    </p>
                                                                    {WatchlistGrid(WatchlistGridProps {
                                                                        entries: ended_stored.get_value(),
                                                                        on_card_click,
                                                                        on_watchlist_toggle,
                                                                    })}
                                                                </div>
                                                            }.into_any()
                                                        } else {
                                                            view! { <span class="archive-collapsed" /> }.into_any()
                                                        }
                                                    }}
                                                </section>
                                            }.into_any()
                                        } else {
                                            view! { <span class="no-ended-archive" /> }.into_any()
                                        }}
                                    </div>
                                }.into_any()
                            }
                        }}
                    </div>
                }
                .into_any()
            }
        }}
    }
}

/// Main WatchlistView component mounted at the `#watchlist` route.
#[component]
pub fn WatchlistView(
    #[prop(optional)] initial_entries: Option<Vec<WatchlistEntry>>,
    #[prop(optional)] initial_query: Option<String>,
    #[prop(optional)] initial_filter: Option<WatchlistFilterMode>,
    #[prop(optional)] initial_sort: Option<WatchlistSortOrder>,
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
            } else if let Some(callback) = on_watchlist_toggle.as_ref() {
                callback.run(action);
            }
        });

        let entries_sig: Signal<Vec<WatchlistEntry>> = entries_signal.into();

        return view! {
            <main class="midnight-main watchlist-container">
                <header class="watchlist-header watchlist-title-row">
                    <h1 class="watchlist-title hero-title">"Your Watchlist"</h1>
                </header>
                <div class="watchlist-content">
                    {WatchlistContentBody(WatchlistContentBodyProps {
                        all_entries: vec![],
                        query_signal,
                        filter_signal,
                        sort_signal,
                        on_card_click,
                        on_watchlist_toggle: Some(handle_toggle),
                        entries_signal: Some(entries_sig),
                    })}
                </div>
            </main>
        }
        .into_any();
    }

    let entries_signal = RwSignal::new(None::<Vec<WatchlistEntry>>);
    let watchlist_resource =
        LocalResource::new(move || async move { fetch_watchlist().await.unwrap_or_default() });

    let entries_sig = Signal::derive(move || {
        entries_signal
            .get()
            .or_else(|| watchlist_resource.get())
            .unwrap_or_default()
    });

    let handle_toggle = Callback::new(move |action: WatchlistAction| {
        if let WatchlistAction::Remove(ref id) = action {
            let target_id = id.clone();
            entries_signal.update(|opt| {
                let mut list = opt
                    .take()
                    .or_else(|| watchlist_resource.get_untracked())
                    .unwrap_or_default();
                list.retain(|entry| entry.show_id != target_id);
                *opt = Some(list);
            });
            if let Some(callback) = on_watchlist_toggle.as_ref() {
                callback.run(action);
            }
            #[cfg(target_arch = "wasm32")]
            {
                leptos::task::spawn_local(async move {
                    let _ = request_remove_from_watchlist(&target_id).await;
                });
            }
        } else if let Some(callback) = on_watchlist_toggle.as_ref() {
            callback.run(action);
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
                        let has_data = entries_signal.with(Option::is_some)
                            || watchlist_resource.with(Option::is_some);
                        if has_data {
                            WatchlistContentBody(WatchlistContentBodyProps {
                                all_entries: vec![],
                                query_signal,
                                filter_signal,
                                sort_signal,
                                on_card_click,
                                on_watchlist_toggle: Some(handle_toggle),
                                entries_signal: Some(entries_sig),
                            }).into_any()
                        } else {
                            view! { <WatchlistSkeletonGrid /> }.into_any()
                        }
                    }}
                </Suspense>
            </div>
        </main>
    }
    .into_any()
}
