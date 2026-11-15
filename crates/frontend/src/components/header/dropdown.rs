use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::ShowSearchResult;

/// Trait defining the show search fetching contract.
pub trait SearchFetcher: 'static {
    fn search(
        &self,
        query: &str,
    ) -> impl std::future::Future<Output = Result<Vec<ShowSearchResult>, String>>;
}

/// Default HTTP-based implementation of `SearchFetcher`.
#[derive(Clone, Copy, Debug, Default)]
pub struct HttpSearchFetcher;

impl SearchFetcher for HttpSearchFetcher {
    fn search(
        &self,
        query: &str,
    ) -> impl std::future::Future<Output = Result<Vec<ShowSearchResult>, String>> {
        fetch_search_shows(query)
    }
}

/// Encodes a query parameter string safely into application/x-www-form-urlencoded format.
pub fn percent_encode(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            b' ' => encoded.push('+'),
            other => {
                use std::fmt::Write;
                let _ = write!(encoded, "%{:02X}", other);
            }
        }
    }
    encoded
}

/// Fetches show search results from `/api/v1/shows/search?q={query}` with optional AbortSignal.
#[cfg(target_arch = "wasm32")]
pub async fn fetch_search_shows_with_signal(
    query: &str,
    signal: Option<&web_sys::AbortSignal>,
) -> Result<Vec<ShowSearchResult>, String> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let encoded = percent_encode(trimmed);
    let url = format!("/api/v1/shows/search?q={encoded}");
    let mut req = Request::get(&url);
    if let Some(sig) = signal {
        req = req.abort_signal(Some(sig));
    }
    let response = req
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    if response.ok() {
        response
            .json::<Vec<ShowSearchResult>>()
            .await
            .map_err(|e| format!("Failed to parse search response: {e}"))
    } else {
        Err(format!(
            "Search request failed with status {}",
            response.status()
        ))
    }
}

/// Fetches show search results from `/api/v1/shows/search?q={query}`.
pub async fn fetch_search_shows(query: &str) -> Result<Vec<ShowSearchResult>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        fetch_search_shows_with_signal(query, None).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let encoded = percent_encode(trimmed);
        let url = format!("/api/v1/shows/search?q={encoded}");
        let response = Request::get(&url)
            .send()
            .await
            .map_err(|e| format!("Network error: {e}"))?;

        if response.ok() {
            response
                .json::<Vec<ShowSearchResult>>()
                .await
                .map_err(|e| format!("Failed to parse search response: {e}"))
        } else {
            Err(format!(
                "Search request failed with status {}",
                response.status()
            ))
        }
    }
}

/// Resolves a poster URL or filename into a fully-qualified local or remote endpoint path.
pub fn resolve_poster_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed == "none" {
        String::new()
    } else if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("/custom/")
        || trimmed.starts_with("/api/")
    {
        trimmed.to_string()
    } else if trimmed.starts_with('/') {
        format!("https://image.tmdb.org/t/p/w500{trimmed}")
    } else {
        format!("https://image.tmdb.org/t/p/w500/{trimmed}")
    }
}

/// Poster thumbnail component rendering a 2:3 high-res local image or an SVG silhouette fallback.
#[component]
pub fn PosterThumbnail(
    #[prop(optional)] poster_url: Option<String>,
    #[prop(into)] title: String,
) -> impl IntoView {
    let resolved = poster_url
        .filter(|u| !u.trim().is_empty() && u.trim() != "none")
        .map(|u| resolve_poster_url(&u))
        .filter(|u| !u.is_empty());

    view! {
        {if let Some(src) = resolved {
            view! {
                <img
                    class="search-poster-thumbnail"
                    src=src
                    alt=title.clone()
                    loading="lazy"
                    decoding="async"
                    data-aspect-ratio="2:3"
                    style="aspect-ratio: 2 / 3;"
                />
            }.into_any()
        } else {
            view! {
                <div
                    class="poster-thumbnail-fallback default-poster-silhouette"
                    data-aspect-ratio="2:3"
                    aria-hidden="true"
                >
                    <svg
                        class="fallback-silhouette"
                        width="20"
                        height="20"
                        viewBox="0 0 24 24"
                        fill="none"
                        xmlns="http://www.w3.org/2000/svg"
                        aria-hidden="true"
                    >
                        <rect x="2" y="3" width="20" height="15" rx="2" stroke="currentColor" stroke-width="1.5" />
                        <path d="M8 21h8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                        <path d="M12 18v3" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                    </svg>
                </div>
            }.into_any()
        }}
    }
}

/// Dispatches an item click event from a SearchItemCard to either a parent callback or the router hash.
pub fn handle_search_item_click(
    show: &ShowSearchResult,
    on_select: Option<Callback<ShowSearchResult>>,
) {
    if let Some(cb) = on_select {
        cb.run(show.clone());
    } else {
        let nav_target = format!("show/{}", show.id);
        crate::components::router::sync_url_hash(&nav_target);
    }
}

use crate::components::card::WatchlistAction;

/// Individual item card in the search dropdown results list.
#[component]
pub fn SearchItemCard(
    show: ShowSearchResult,
    #[prop(optional)] on_select: Option<Callback<ShowSearchResult>>,
    #[prop(optional)] in_watchlist: Option<bool>,
    #[prop(optional)] on_quick_add: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    let show_for_click = show.clone();
    let title = show.title.clone();
    let title_for_quick_add = title.clone();
    let title_for_click_action = title.clone();
    let show_id_for_quick_add = show.id.clone();
    let year = show.release_year.map(|y| y.to_string());

    let watchlist_ctx = use_context::<crate::components::WatchlistContext>();
    let is_in = in_watchlist.unwrap_or_else(|| {
        if let Some(ctx) = watchlist_ctx {
            let set = ctx.0.get_untracked();
            set.contains(&show.id) || set.contains(&title.trim().to_lowercase())
        } else {
            false
        }
    });
    let in_watchlist_signal = RwSignal::new(is_in);

    #[cfg(target_arch = "wasm32")]
    if in_watchlist.is_none() && watchlist_ctx.is_none() {
        let show_id_check = show.id.clone();
        let show_title_check = title.clone();
        leptos::task::spawn_local(async move {
            let is_in = crate::pages::show_detail::hero::request_check_in_watchlist_with_title(
                &show_id_check,
                &show_title_check,
            )
            .await;
            in_watchlist_signal.set(is_in);
        });
    }

    view! {
        <div
            class="search-result-card"
            role="option"
            tabindex="0"
            data-id=show.id.clone()
            on:click=move |_| {
                handle_search_item_click(&show_for_click, on_select);
            }
        >
            {PosterThumbnail(PosterThumbnailProps {
                poster_url: show.poster_url.clone(),
                title: title.clone(),
            })}
            <div class="search-result-info">
                <span class="search-result-title">{title}</span>
                <div class="search-result-meta">
                    {if let Some(y) = year {
                        view! {
                            <span class="search-result-year release-year-badge">{y}</span>
                        }.into_any()
                    } else {
                        view! { <span class="no-year" /> }.into_any()
                    }}
                </div>
            </div>
            <button
                type="button"
                class=move || {
                    if in_watchlist_signal.get() {
                        "search-quick-add-btn in-watchlist"
                    } else {
                        "search-quick-add-btn"
                    }
                }
                aria-label=move || {
                    if in_watchlist_signal.get() {
                        format!("Remove {} from watchlist", title_for_quick_add)
                    } else {
                        format!("Add {} to watchlist", title_for_quick_add)
                    }
                }
                on:click=move |ev: leptos::web_sys::MouseEvent| {
                    ev.stop_propagation();
                    in_watchlist_signal.update(|w| *w = !*w);
                    let current = in_watchlist_signal.get();
                    if let Some(ctx) = watchlist_ctx {
                        let id = show_id_for_quick_add.clone();
                        let norm_title = title_for_click_action.trim().to_lowercase();
                        ctx.0.update(|s| {
                            if current {
                                s.insert(id);
                                if !norm_title.is_empty() {
                                    s.insert(norm_title);
                                }
                            } else {
                                s.remove(&id);
                                s.remove(&norm_title);
                            }
                        });
                    }
                    let action = if current {
                        WatchlistAction::Add(show_id_for_quick_add.clone())
                    } else {
                        WatchlistAction::Remove(show_id_for_quick_add.clone())
                    };
                    if let Some(ref cb) = on_quick_add {
                        cb.run(action);
                    }
                    let id_clone = show_id_for_quick_add.clone();
                    leptos::task::spawn_local(async move {
                        if current {
                            let _ = crate::pages::show_detail::hero::request_add_to_watchlist(&id_clone).await;
                        } else {
                            let _ = crate::pages::show_detail::hero::request_remove_from_watchlist(&id_clone).await;
                        }
                    });
                }
            >
                "✓"
            </button>
        </div>
    }
}

/// Dropdown search results overlay component displaying poster thumbnails, title, and release year.
#[component]
pub fn SearchDropdown(
    #[prop(into)] results: Signal<Vec<ShowSearchResult>>,
    #[prop(optional)] is_open: Option<Signal<bool>>,
    #[prop(optional)] is_loading: Option<Signal<bool>>,
    #[prop(optional)] error_message: Option<Signal<Option<String>>>,
    #[prop(optional)] on_select_show: Option<Callback<ShowSearchResult>>,
    #[prop(optional)] on_quick_add: Option<Callback<WatchlistAction>>,
) -> impl IntoView {
    let open_signal = is_open.unwrap_or_else(|| Signal::derive(|| true));
    let loading_signal = is_loading.unwrap_or_else(|| Signal::derive(|| false));
    let error_signal = error_message.unwrap_or_else(|| Signal::derive(|| None));

    view! {
        {move || {
            if !open_signal.get() {
                return view! { <span class="search-dropdown-hidden" /> }.into_any();
            }

            let current_results = results.get();
            let loading = loading_signal.get();
            let error = error_signal.get();

            view! {
                <div class="search-dropdown" role="region" aria-label="Search Results">
                    {if loading {
                        view! {
                            <div class="search-dropdown-loading">
                                <span class="loading-text">"Searching shows..."</span>
                            </div>
                        }.into_any()
                    } else if let Some(err) = error {
                        view! {
                            <div class="search-dropdown-error">
                                <p class="error-title">"Search failed"</p>
                                <p class="error-message">{err}</p>
                            </div>
                        }.into_any()
                    } else if current_results.is_empty() {
                        view! {
                            <div class="search-empty-state">
                                <p class="empty-title">"No shows found"</p>
                                <p class="empty-prompt">"Please check your spelling or try another title."</p>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <div class="search-dropdown-list" role="listbox">
                                {current_results.into_iter().take(10).map(|show| {
                                    SearchItemCard(SearchItemCardProps {
                                        show,
                                        on_select: on_select_show,
                                        in_watchlist: None,
                                        on_quick_add,
                                    })
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }}
                </div>
            }.into_any()
        }}
    }
}
