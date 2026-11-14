//! Reactive controls above the watchlist grid: search bar, filter pills, and multi-sort pills.

use leptos::prelude::*;

use super::types::{WatchlistFilterMode, WatchlistSortOrder};

/// Parses a string value into the corresponding WatchlistSortOrder.
pub fn parse_watchlist_sort_order(selected_value: &str) -> WatchlistSortOrder {
    match selected_value {
        "next-air-date" | "airing-soonest" => WatchlistSortOrder::NextAirDate,
        "progress" | "most-watched" => WatchlistSortOrder::ProgressPercentage,
        "title" | "a-z" => WatchlistSortOrder::Title,
        _ => WatchlistSortOrder::InProgressFirst,
    }
}

/// Reactive controls rendered above the watchlist grid: instant search bar, filter pills, and multi-sort pills.
#[component]
pub fn WatchlistSearchFilterControls(
    query_signal: RwSignal<String>,
    filter_signal: RwSignal<WatchlistFilterMode>,
    sort_signal: RwSignal<WatchlistSortOrder>,
    #[prop(into)] total_count: Signal<usize>,
    #[prop(into)] filtered_count: Signal<usize>,
) -> impl IntoView {
    let on_search_input = move |event: leptos::web_sys::Event| {
        use leptos::wasm_bindgen::JsCast;
        if let Some(target) = event.target() {
            if let Ok(input) = target.dyn_into::<leptos::web_sys::HtmlInputElement>() {
                query_signal.set(input.value());
            }
        }
    };

    let clear_query = move |_| {
        query_signal.set(String::new());
    };

    let filter_modes = [
        WatchlistFilterMode::All,
        WatchlistFilterMode::Ongoing,
        WatchlistFilterMode::Ended,
        WatchlistFilterMode::InProgress,
        WatchlistFilterMode::Unstarted,
        WatchlistFilterMode::Completed,
    ];

    let sort_orders = [
        WatchlistSortOrder::InProgressFirst,
        WatchlistSortOrder::NextAirDate,
        WatchlistSortOrder::ProgressPercentage,
        WatchlistSortOrder::Title,
    ];

    view! {
        <section class="watchlist-controls-panel" aria-label="Watchlist search and filter controls">
            <div class="watchlist-search-row">
                <div class="watchlist-search-input-wrapper">
                    <input
                        type="search"
                        class="watchlist-search-input"
                        placeholder="Search watchlist by title..."
                        aria-label="Search watchlist by title"
                        prop:value=move || query_signal.get()
                        on:input=on_search_input
                    />
                    {move || {
                        if !query_signal.get().is_empty() {
                            view! {
                                <button
                                    type="button"
                                    class="watchlist-search-clear-btn"
                                    aria-label="Clear search query"
                                    on:click=clear_query
                                >
                                    "✕"
                                </button>
                            }.into_any()
                        } else {
                            view! { <span class="search-clear-none" /> }.into_any()
                        }
                    }}
                </div>
            </div>

            <div class="watchlist-pills-bar">
                <div class="watchlist-control-group watchlist-filter-group">
                    <span class="watchlist-control-label">"Filter:"</span>
                    <div class="watchlist-filter-pills" role="radiogroup" aria-label="Filter watchlist by status">
                        {filter_modes.into_iter().map(|mode| {
                            let pill_mode = mode;
                            view! {
                                <button
                                    type="button"
                                    role="radio"
                                    class=move || {
                                        if filter_signal.get() == pill_mode {
                                            "watchlist-filter-pill is-active"
                                        } else {
                                            "watchlist-filter-pill"
                                        }
                                    }
                                    aria-checked=move || if filter_signal.get() == pill_mode { "true" } else { "false" }
                                    on:click=move |_| filter_signal.set(pill_mode)
                                >
                                    {mode.label()}
                                </button>
                            }
                        }).collect_view()}
                    </div>
                </div>

                <div class="watchlist-control-divider" aria-hidden="true" />

                <div class="watchlist-control-group watchlist-sort-group">
                    <span class="watchlist-control-label">"Sort:"</span>
                    <div class="watchlist-sort-pills" role="radiogroup" aria-label="Sort watchlist entries">
                        {sort_orders.into_iter().map(|order| {
                            let pill_order = order;
                            view! {
                                <button
                                    type="button"
                                    role="radio"
                                    class=move || {
                                        if sort_signal.get() == pill_order {
                                            "watchlist-sort-pill is-active"
                                        } else {
                                            "watchlist-sort-pill"
                                        }
                                    }
                                    aria-checked=move || if sort_signal.get() == pill_order { "true" } else { "false" }
                                    on:click=move |_| sort_signal.set(pill_order)
                                >
                                    {order.label()}
                                </button>
                            }
                        }).collect_view()}
                    </div>
                </div>

                <span class="watchlist-count-badge" aria-live="polite">
                    {move || {
                        let total = total_count.get();
                        let filtered = filtered_count.get();
                        if filtered == total {
                            format!("{total} shows")
                        } else {
                            format!("{filtered} of {total} shows")
                        }
                    }}
                </span>
            </div>
        </section>
    }
}
