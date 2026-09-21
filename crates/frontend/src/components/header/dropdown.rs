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
                                    let show_for_click = show.clone();
                                    let has_poster = show.poster_url.is_some();
                                    let poster_url = show.poster_url.unwrap_or_default();
                                    let title = show.title.clone();
                                    let year = show.release_year.map(|y| y.to_string()).unwrap_or_default();

                                    view! {
                                        <div
                                            class="search-result-card"
                                            role="option"
                                            tabindex="0"
                                            data-id=show.id.clone()
                                            on:click=move |_| {
                                                if let Some(cb) = on_select_show {
                                                    cb.run(show_for_click.clone());
                                                }
                                            }
                                        >
                                            {if has_poster {
                                                view! {
                                                    <img
                                                        class="search-poster-thumbnail"
                                                        src=poster_url
                                                        alt=title.clone()
                                                        loading="lazy"
                                                    />
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <div class="poster-thumbnail-fallback">
                                                        <span class="fallback-icon">"📺"</span>
                                                    </div>
                                                }.into_any()
                                            }}
                                            <div class="search-result-info">
                                                <span class="search-result-title">{title}</span>
                                                <div class="search-result-meta">
                                                    {if !year.is_empty() {
                                                        view! {
                                                            <span class="search-result-year">{year}</span>
                                                        }.into_any()
                                                    } else {
                                                        view! { <span class="no-year" /> }.into_any()
                                                    }}
                                                </div>
                                            </div>
                                        </div>
                                    }
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }}
                </div>
            }.into_any()
        }}
    }
}
