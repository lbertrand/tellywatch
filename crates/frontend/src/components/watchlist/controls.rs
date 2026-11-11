//! Reactive controls above the watchlist grid: search bar, filter pills, and sort dropdown.

use leptos::prelude::*;

use super::types::{WatchlistFilterMode, WatchlistSortOrder};

/// Parses a select element string value into the corresponding WatchlistSortOrder.
pub fn parse_watchlist_sort_order(selected_value: &str) -> WatchlistSortOrder {
    match selected_value {
        "next-air-date" => WatchlistSortOrder::NextAirDate,
        "progress" => WatchlistSortOrder::ProgressPercentage,
        "title" => WatchlistSortOrder::Title,
        _ => WatchlistSortOrder::InProgressFirst,
    }
}

/// Reactive controls rendered above the watchlist grid: instant search bar, filter pills, and sort dropdown.
#[component]
pub fn WatchlistSearchFilterControls(
    query_signal: RwSignal<String>,
    filter_signal: RwSignal<WatchlistFilterMode>,
    sort_signal: RwSignal<WatchlistSortOrder>,
    #[prop(into)] total_count: usize,
    #[prop(into)] filtered_count: usize,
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

    let on_sort_change = move |event: leptos::web_sys::Event| {
        use leptos::wasm_bindgen::JsCast;
        if let Some(target) = event.target() {
            if let Ok(select) = target.dyn_into::<leptos::web_sys::HtmlSelectElement>() {
                let selected_value = select.value();
                let order = parse_watchlist_sort_order(selected_value.as_str());
                sort_signal.set(order);
            }
        }
    };

    let filter_modes = [
        WatchlistFilterMode::All,
        WatchlistFilterMode::InProgress,
        WatchlistFilterMode::Unstarted,
        WatchlistFilterMode::Completed,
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

                <div class="watchlist-sort-control">
                    <label for="watchlist-sort-select" class="sort-label">"Sort:"</label>
                    <select
                        id="watchlist-sort-select"
                        class="watchlist-sort-select"
                        aria-label="Sort watchlist entries"
                        on:change=on_sort_change
                        prop:value=move || sort_signal.get().as_str()
                    >
                        <option value="in-progress">"In-Progress First"</option>
                        <option value="next-air-date">"Next Air Date"</option>
                        <option value="progress">"Progress"</option>
                        <option value="title">"Title (A-Z)"</option>
                    </select>
                </div>
            </div>

            <div class="watchlist-filter-pills" role="radiogroup" aria-label="Filter watchlist">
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

                <span class="watchlist-count-badge" aria-live="polite">
                    {if filtered_count == total_count {
                        format!("{total_count} shows")
                    } else {
                        format!("{filtered_count} of {total_count} shows")
                    }}
                </span>
            </div>
        </section>
    }
}
