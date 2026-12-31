//! Dedicated `#ignored` tab view displaying all user-ignored shows with the same
//! Midnight layout, controls, and card grid look and feel as `WatchlistView`.

use leptos::prelude::*;
use shared::models::IgnoredShowEntry;

use crate::components::watchlist::WatchlistSkeletonGrid;

#[cfg(target_arch = "wasm32")]
async fn fetch_ignored_shows() -> Vec<IgnoredShowEntry> {
    if let Ok(resp) = gloo_net::http::Request::get("/api/v1/ignored").send().await {
        if resp.ok() {
            if let Ok(fetched) = resp.json::<Vec<IgnoredShowEntry>>().await {
                return fetched;
            }
        }
    }
    Vec::new()
}

#[cfg(not(target_arch = "wasm32"))]
async fn fetch_ignored_shows() -> Vec<IgnoredShowEntry> {
    Vec::new()
}

#[component]
fn IgnoredContentBody(
    items_signal: Signal<Vec<IgnoredShowEntry>>,
    query_signal: RwSignal<String>,
    error_msg: RwSignal<Option<String>>,
    on_unignore: Callback<i64>,
) -> impl IntoView {
    let active_tab_ctx = use_context::<crate::components::ActiveTabContext>();

    let filtered_memo = Memo::new(move |_| {
        let q = query_signal.get().trim().to_ascii_lowercase();
        let all = items_signal.get();
        if q.is_empty() {
            all
        } else {
            all.into_iter()
                .filter(|entry| entry.title.to_ascii_lowercase().contains(&q))
                .collect()
        }
    });

    let has_items = Memo::new(move |_| items_signal.with(|v| !v.is_empty()));

    view! {
        {move || {
            error_msg.get().map(|err| view! {
                <div class="settings-error" role="alert">
                    <span class="error-text">{err}</span>
                </div>
            })
        }}

        {move || {
            if !has_items.get() {
                view! {
                    <div class="watchlist-empty-state ignored-empty-state">
                        <p class="empty-title">"No Ignored Shows"</p>
                        <p class="empty-desc">
                            "Use the ignore button on any Home, Schedule, or Show Detail card to hide long-running or unwanted shows."
                        </p>
                    </div>
                }.into_any()
            } else {
                view! {
                    <div class="watchlist-view-body">
                        <section class="watchlist-controls-panel" aria-label="Ignored shows search controls">
                            <div class="watchlist-search-row">
                                <div class="watchlist-search-input-wrapper">
                                    <span class="watchlist-search-icon" aria-hidden="true">
                                        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
                                            <circle cx="11" cy="11" r="8"></circle>
                                            <line x1="21" y1="21" x2="16.65" y2="16.65"></line>
                                        </svg>
                                    </span>
                                    <input
                                        type="search"
                                        class="watchlist-search-input"
                                        placeholder="Search ignored shows by title..."
                                        aria-label="Search ignored shows by title"
                                        prop:value=move || query_signal.get()
                                        on:input=move |ev| query_signal.set(event_target_value(&ev))
                                    />
                                    {move || {
                                        if query_signal.with(|q| !q.is_empty()) {
                                            view! {
                                                <button
                                                    type="button"
                                                    class="watchlist-search-clear-btn"
                                                    aria-label="Clear search query"
                                                    on:click=move |_| query_signal.set(String::new())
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
                                <span class="ignored-helper-hint">
                                    "Hidden from Home & Schedule — click ⊘ on any card to unignore"
                                </span>
                                <span class="watchlist-count-badge" aria-live="polite">
                                    {move || {
                                        let total_count = items_signal.with(Vec::len);
                                        let filtered_count = filtered_memo.with(Vec::len);
                                        if filtered_count < total_count {
                                            format!("{filtered_count} of {total_count} shows")
                                        } else if total_count == 1 {
                                            "1 show".to_string()
                                        } else {
                                            format!("{total_count} shows")
                                        }
                                    }}
                                </span>
                            </div>
                        </section>

                        {move || {
                            let filtered = filtered_memo.get();
                            if filtered.is_empty() {
                                view! {
                                    <div class="watchlist-empty-state watchlist-no-matches">
                                        <p class="empty-title">"No matching shows found"</p>
                                        <p class="empty-desc">
                                            "No ignored shows match your search query."
                                        </p>
                                        <button
                                            type="button"
                                            class="watchlist-reset-query-btn btn-reset-query"
                                            on:click=move |_| query_signal.set(String::new())
                                        >
                                            "Reset Search"
                                        </button>
                                    </div>
                                }.into_any()
                            } else {
                                view! {
                                    <div class="watchlist-grid ignored-grid" aria-label="Ignored Shows Grid">
                                        {filtered.into_iter().map(|entry| {
                                            let row_id = entry.id;
                                            let title = entry.title.clone();
                                            let title_alt = title.clone();
                                            let title_fallback = title.clone();
                                            let title_label = title.clone();
                                            let has_poster = entry
                                                .poster_url
                                                .as_ref()
                                                .is_some_and(|u| !u.trim().is_empty() && u.trim() != "none");
                                            let poster_src = entry
                                                .poster_url
                                                .as_deref()
                                                .map(crate::components::header::dropdown::resolve_poster_url)
                                                .unwrap_or_default();
                                            let nav_show_id = entry.show_id.clone();
                                            let card_class = if nav_show_id.is_some() {
                                                "pure-show-card ignored-card ignored-card--navigable aspect-[2/3]"
                                            } else {
                                                "pure-show-card ignored-card aspect-[2/3]"
                                            };
                                            let unignore_aria = format!("Unignore {}", title_label);

                                            view! {
                                                <div class="watchlist-card-wrapper ignored-card-wrapper" data-ignored-id=row_id>
                                                    <article
                                                        class=card_class
                                                        data-id=nav_show_id.clone().unwrap_or_default()
                                                        on:click=move |_| {
                                                            if let Some(ref sid) = nav_show_id {
                                                                let target = format!("show/{sid}");
                                                                if let Some(ctx) = active_tab_ctx {
                                                                    ctx.0.set(target.clone());
                                                                }
                                                                crate::components::sync_url_hash(&target);
                                                            }
                                                        }
                                                    >
                                                        <div class="poster-wrapper">
                                                            {if has_poster {
                                                                view! {
                                                                    <img
                                                                        class="poster-image"
                                                                        src=poster_src
                                                                        alt=title_alt
                                                                        loading="lazy"
                                                                        decoding="async"
                                                                    />
                                                                }.into_any()
                                                            } else {
                                                                view! {
                                                                    <div class="poster-fallback">
                                                                        <span class="fallback-title">{title_fallback}</span>
                                                                    </div>
                                                                }.into_any()
                                                            }}
                                                            <button
                                                                type="button"
                                                                class="ignored-card-unignore-btn"
                                                                aria-label=unignore_aria
                                                                title="Unignore show (restore to Home & Schedule)"
                                                                on:click=move |ev: leptos::web_sys::MouseEvent| {
                                                                    ev.stop_propagation();
                                                                    on_unignore.run(row_id);
                                                                }
                                                            >
                                                                "⊘"
                                                            </button>
                                                        </div>
                                                        <div class="card-info">
                                                            <h3 class="card-title">
                                                                <span class="card-title-text">{title}</span>
                                                            </h3>
                                                            <p class="card-subtitle">"Ignored"</p>
                                                        </div>
                                                    </article>
                                                </div>
                                            }
                                        }).collect_view()}
                                    </div>
                                }.into_any()
                            }
                        }}
                    </div>
                }.into_any()
            }
        }}
    }
}

/// Main IgnoredView component mounted at the `#ignored` route.
#[component]
pub fn IgnoredView(
    #[prop(optional)] initial_items: Option<Vec<IgnoredShowEntry>>,
) -> impl IntoView {
    let query_signal = RwSignal::new(String::new());
    let error_msg = RwSignal::new(None::<String>);

    if let Some(items) = initial_items {
        let items_rw = RwSignal::new(items);
        let items_signal: Signal<Vec<IgnoredShowEntry>> = items_rw.into();
        let on_unignore = Callback::new(move |row_id: i64| {
            error_msg.set(None);
            items_rw.update(|list| list.retain(|e| e.id != row_id));
        });

        return view! {
            <main class="midnight-main watchlist-container ignored-container" aria-label="Ignored Shows">
                <header class="watchlist-header watchlist-title-row">
                    <h1 class="watchlist-title hero-title">"Ignored Shows"</h1>
                </header>
                <div class="watchlist-content">
                    <IgnoredContentBody
                        items_signal=items_signal
                        query_signal=query_signal
                        error_msg=error_msg
                        on_unignore=on_unignore
                    />
                </div>
            </main>
        }
        .into_any();
    }

    let items_override = RwSignal::new(None::<Vec<IgnoredShowEntry>>);
    let ignored_resource = LocalResource::new(fetch_ignored_shows);
    let items_signal = Signal::derive(move || {
        items_override
            .get()
            .or_else(|| ignored_resource.get())
            .unwrap_or_default()
    });

    let on_unignore = Callback::new(move |row_id: i64| {
        error_msg.set(None);
        items_override.update(|opt| {
            let mut list = opt
                .take()
                .or_else(|| ignored_resource.get_untracked())
                .unwrap_or_default();
            list.retain(|e| e.id != row_id);
            *opt = Some(list);
        });
        #[cfg(target_arch = "wasm32")]
        {
            leptos::task::spawn_local(async move {
                let url = format!("/api/v1/ignored/{row_id}");
                match gloo_net::http::Request::delete(&url).send().await {
                    Ok(resp) if resp.ok() => {}
                    Ok(resp) => {
                        error_msg.set(Some(format!(
                            "Failed to unignore show (HTTP {}).",
                            resp.status()
                        )));
                    }
                    Err(e) => {
                        error_msg.set(Some(format!("Request error: {e}")));
                    }
                }
            });
        }
    });

    view! {
        <main class="midnight-main watchlist-container ignored-container" aria-label="Ignored Shows">
            <header class="watchlist-header watchlist-title-row">
                <h1 class="watchlist-title hero-title">"Ignored Shows"</h1>
            </header>
            <div class="watchlist-content">
                <Suspense fallback=move || view! { <WatchlistSkeletonGrid /> }>
                    {move || {
                        let has_data = items_override.with(Option::is_some)
                            || ignored_resource.with(Option::is_some);
                        if has_data {
                            view! {
                                <IgnoredContentBody
                                    items_signal=items_signal
                                    query_signal=query_signal
                                    error_msg=error_msg
                                    on_unignore=on_unignore
                                />
                            }.into_any()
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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn renders_empty_and_populated_ignored_card_grid_matching_watchlist_style() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = any_spawner::Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let empty_html = IgnoredView(IgnoredViewProps {
                    initial_items: Some(Vec::new()),
                })
                .into_view()
                .to_html();
                assert!(empty_html.contains("watchlist-header"));
                assert!(empty_html.contains("Ignored Shows"));
                assert!(empty_html.contains("No Ignored Shows"));

                let populated_html = IgnoredView(IgnoredViewProps {
                    initial_items: Some(vec![
                        IgnoredShowEntry {
                            id: 1,
                            show_id: Some("101".to_string()),
                            normalized_title: "eastenders".to_string(),
                            title: "EastEnders".to_string(),
                            poster_url: Some("/ee.jpg".to_string()),
                            created_at: "2026-12-27T14:40:00Z".to_string(),
                        },
                        IgnoredShowEntry {
                            id: 2,
                            show_id: None,
                            normalized_title: "daytime quiz".to_string(),
                            title: "Daytime Quiz".to_string(),
                            poster_url: None,
                            created_at: "2026-12-27T14:41:00Z".to_string(),
                        },
                    ]),
                })
                .into_view()
                .to_html();

                assert!(populated_html.contains("watchlist-controls-panel"));
                assert!(populated_html.contains("watchlist-grid"));
                assert!(populated_html.contains("ignored-card-unignore-btn"));
                assert!(populated_html.contains("EastEnders"));
                assert!(populated_html.contains("Daytime Quiz"));
                assert!(populated_html.contains("poster-fallback"));
                assert!(populated_html.contains("2 shows"));

                // Verify query-filtered body renders count and matching card without controls teardown
                let items_rw = RwSignal::new(vec![
                    IgnoredShowEntry {
                        id: 1,
                        show_id: Some("101".to_string()),
                        normalized_title: "eastenders".to_string(),
                        title: "EastEnders".to_string(),
                        poster_url: None,
                        created_at: "2026-12-27T14:40:00Z".to_string(),
                    },
                    IgnoredShowEntry {
                        id: 2,
                        show_id: None,
                        normalized_title: "daytime quiz".to_string(),
                        title: "Daytime Quiz".to_string(),
                        poster_url: None,
                        created_at: "2026-12-27T14:41:00Z".to_string(),
                    },
                ]);
                let filtered_html = IgnoredContentBody(IgnoredContentBodyProps {
                    items_signal: items_rw.into(),
                    query_signal: RwSignal::new("east".to_string()),
                    error_msg: RwSignal::new(None),
                    on_unignore: Callback::new(|_| {}),
                })
                .into_view()
                .to_html();
                assert!(filtered_html.contains("1 of 2 shows"));
                assert!(filtered_html.contains("EastEnders"));
                assert!(!filtered_html.contains("Daytime Quiz"));
            })
            .await;
    }
}
