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

/// Fetches show search results from `/api/v1/shows/search?q={query}`.
pub async fn fetch_search_shows(query: &str) -> Result<Vec<ShowSearchResult>, String> {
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

/// Resolves a poster URL or filename into a fully-qualified local or remote endpoint path.
pub fn resolve_poster_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        String::new()
    } else if trimmed.starts_with('/')
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
    {
        trimmed.to_string()
    } else {
        format!("/api/v1/images/posters/{trimmed}")
    }
}

/// Poster thumbnail component rendering a 2:3 high-res local image or an SVG typographic silhouette fallback.
#[component]
pub fn PosterThumbnail(
    #[prop(optional)] poster_url: Option<String>,
    #[prop(into)] title: String,
) -> impl IntoView {
    let resolved = poster_url
        .filter(|u| !u.trim().is_empty())
        .map(|u| resolve_poster_url(&u));

    view! {
        {if let Some(src) = resolved {
            view! {
                <img
                    class="search-poster-thumbnail"
                    src=src
                    alt=title.clone()
                    loading="lazy"
                    data-aspect-ratio="2:3"
                    style="aspect-ratio: 2 / 3;"
                />
            }.into_any()
        } else {
            let silhouette_title = title.clone();
            view! {
                <div
                    class="poster-thumbnail-fallback typography-silhouette"
                    data-aspect-ratio="2:3"
                    aria-hidden="true"
                >
                    <svg
                        class="fallback-silhouette"
                        width="18"
                        height="18"
                        viewBox="0 0 24 24"
                        fill="none"
                        xmlns="http://www.w3.org/2000/svg"
                        aria-hidden="true"
                    >
                        <rect x="2" y="3" width="20" height="15" rx="2" stroke="currentColor" stroke-width="1.5" />
                        <path d="M8 21h8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                        <path d="M12 18v3" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                    </svg>
                    <span class="silhouette-title-text">{silhouette_title}</span>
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

/// Individual item card in the search dropdown results list.
#[component]
pub fn SearchItemCard(
    show: ShowSearchResult,
    #[prop(optional)] on_select: Option<Callback<ShowSearchResult>>,
) -> impl IntoView {
    let show_for_click = show.clone();
    let title = show.title.clone();
    let year = show.release_year.map(|y| y.to_string());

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
                                {current_results.into_iter().map(|show| {
                                    SearchItemCard(SearchItemCardProps {
                                        show,
                                        on_select: on_select_show,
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
