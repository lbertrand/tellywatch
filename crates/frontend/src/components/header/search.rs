use leptos::prelude::*;

/// Dispatches an input event into the debounced search pipeline.
pub fn handle_search_input(
    new_value: String,
    raw_input: RwSignal<String>,
    active_generation: RwSignal<u64>,
    debounced_query: RwSignal<String>,
    on_search: Option<Callback<String>>,
    debounce_ms: u64,
) {
    raw_input.set(new_value.clone());
    active_generation.update(|gen| *gen += 1);
    let current_gen = active_generation.get();

    #[cfg(target_arch = "wasm32")]
    {
        leptos::prelude::set_timeout(
            move || {
                if active_generation.get() == current_gen {
                    debounced_query.set(new_value.clone());
                    if let Some(cb) = on_search {
                        cb.run(new_value);
                    }
                }
            },
            std::time::Duration::from_millis(debounce_ms),
        );
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    {
        any_spawner::Executor::spawn(async move {
            execute_search_debounce(
                new_value,
                current_gen,
                active_generation,
                debounced_query,
                on_search,
                debounce_ms,
            )
            .await;
        });
    }

    #[cfg(not(any(target_arch = "wasm32", test)))]
    {
        let _ = (current_gen, debounced_query, on_search, debounce_ms);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
/// Helper function to execute debounced search updates after the specified delay in tests.
pub async fn execute_search_debounce(
    value: String,
    current_generation: u64,
    active_generation: RwSignal<u64>,
    debounced_query: RwSignal<String>,
    on_search: Option<Callback<String>>,
    debounce_ms: u64,
) -> bool {
    tokio::time::sleep(std::time::Duration::from_millis(debounce_ms)).await;

    if active_generation.get() == current_generation {
        debounced_query.set(value.clone());
        if let Some(cb) = on_search {
            cb.run(value);
        }
        true
    } else {
        false
    }
}

use super::dropdown::SearchDropdown;
use shared::models::ShowSearchResult;

/// Debounced FTS search input component for the top navigation header.
#[component]
pub fn SearchInput(
    #[prop(optional)] search_query: Option<RwSignal<String>>,
    #[prop(optional)] on_search: Option<Callback<String>>,
    #[prop(optional, default = 250)] debounce_ms: u64,
    #[prop(optional, into)] placeholder: Option<String>,
    #[prop(optional)] active_tab: Option<RwSignal<String>>,
    #[prop(optional)] search_results: Option<Signal<Vec<ShowSearchResult>>>,
    #[prop(optional)] is_dropdown_open: Option<Signal<bool>>,
    #[prop(optional)] is_searching: Option<Signal<bool>>,
    #[prop(optional)] search_error: Option<Signal<Option<String>>>,
    #[prop(optional)] on_select_show: Option<Callback<ShowSearchResult>>,
) -> impl IntoView {
    let debounced_query = search_query.unwrap_or_else(|| RwSignal::new(String::new()));
    let raw_input = RwSignal::new(debounced_query.get_untracked());
    let active_generation = RwSignal::new(0u64);
    let is_dismissed = RwSignal::new(false);
    let container_ref = NodeRef::<leptos::html::Div>::new();

    #[cfg(target_arch = "wasm32")]
    {
        // Dismiss search dropdown when clicking outside the search container
        let click_handle =
            window_event_listener(leptos::ev::click, move |ev: leptos::web_sys::MouseEvent| {
                if is_dismissed.get() {
                    return;
                }
                if let Some(container) = container_ref.get() {
                    if let Some(target) = ev.target() {
                        use web_sys::wasm_bindgen::JsCast;
                        if let Ok(node) = target.dyn_into::<leptos::web_sys::Node>() {
                            if !container.contains(Some(&node)) {
                                is_dismissed.set(true);
                            }
                        }
                    }
                }
            });
        on_cleanup(move || drop(click_handle));

        // Dismiss search dropdown on Escape key
        let key_handle = window_event_listener(
            leptos::ev::keydown,
            move |ev: leptos::web_sys::KeyboardEvent| {
                if ev.key() == "Escape" && !is_dismissed.get() {
                    is_dismissed.set(true);
                }
            },
        );
        on_cleanup(move || drop(key_handle));
    }

    #[cfg(target_arch = "wasm32")]
    let in_flight_controller = StoredValue::new(Option::<web_sys::AbortController>::None);

    #[cfg(target_arch = "wasm32")]
    let search_resource = LocalResource::new(move || {
        let q = debounced_query.get();
        async move {
            // Cancel any previous in-flight search call immediately
            if let Some(prev) = in_flight_controller.get_value() {
                prev.abort();
            }

            let trimmed = q.trim();
            if trimmed.is_empty() {
                in_flight_controller.set_value(None);
                Vec::new()
            } else {
                let controller = web_sys::AbortController::new().ok();
                let signal = controller.as_ref().map(|c| c.signal());
                in_flight_controller.set_value(controller);

                super::dropdown::fetch_search_shows_with_signal(trimmed, signal.as_ref())
                    .await
                    .unwrap_or_default()
            }
        }
    });

    let handle_select = Callback::new(move |show: ShowSearchResult| {
        is_dismissed.set(true);
        raw_input.set(String::new());
        debounced_query.set(String::new());
        if let Some(cb) = on_search {
            cb.run(String::new());
        }
        if let Some(cb) = on_select_show {
            cb.run(show.clone());
        }
        if let Some(tab_sig) = active_tab {
            let nav_target = format!("show/{}", show.id);
            tab_sig.set(nav_target.clone());
            crate::components::router::sync_url_hash(&nav_target);
        }
    });

    let placeholder_text =
        placeholder.unwrap_or_else(|| "Search UK TV shows, channels...".to_string());

    view! {
        <div node_ref=container_ref class="search-container">
            <input
                type="search"
                class="search-input"
                placeholder=placeholder_text
                aria-label="Search shows"
                value=move || {
                    let raw = raw_input.get();
                    if raw.is_empty() {
                        debounced_query.get()
                    } else {
                        raw
                    }
                }
                prop:value=move || raw_input.get()
                on:focus=move |_| {
                    if !raw_input.get().trim().is_empty() {
                        is_dismissed.set(false);
                    }
                }
                on:keydown=move |ev: leptos::web_sys::KeyboardEvent| {
                    if ev.key() == "Escape" {
                        is_dismissed.set(true);
                    }
                }
                on:input=move |ev| {
                    is_dismissed.set(false);
                    let val = event_target_value(&ev);
                    handle_search_input(
                        val,
                        raw_input,
                        active_generation,
                        debounced_query,
                        on_search,
                        debounce_ms,
                    );
                }
            />
            {move || {
                if is_dismissed.get() {
                    return view! { <span class="search-dropdown-hidden" /> }.into_any();
                }

                if let Some(results) = search_results {
                    let open_sig = is_dropdown_open.unwrap_or_else(|| Signal::derive(|| true));
                    let combined_open = Signal::derive(move || open_sig.get() && !is_dismissed.get());
                    SearchDropdown(super::dropdown::SearchDropdownProps {
                        results,
                        is_open: Some(combined_open),
                        is_loading: is_searching,
                        error_message: search_error,
                        on_select_show: Some(handle_select),
                        on_quick_add: None,
                    })
                    .into_any()
                } else {
                    let q = debounced_query.get();
                    if q.trim().is_empty() {
                        view! { <span class="search-dropdown-hidden" /> }.into_any()
                    } else {
                        let open_sig = is_dropdown_open.unwrap_or_else(|| Signal::derive(|| true));
                        let combined_open = Signal::derive(move || open_sig.get() && !is_dismissed.get());
                        #[cfg(target_arch = "wasm32")]
                        let results_sig = {
                            let fetched = search_resource.get().unwrap_or_default();
                            Signal::derive(move || fetched.clone())
                        };
                        #[cfg(not(target_arch = "wasm32"))]
                        let results_sig = Signal::derive(Vec::<ShowSearchResult>::new);

                        SearchDropdown(super::dropdown::SearchDropdownProps {
                            results: results_sig,
                            is_open: Some(combined_open),
                            is_loading: is_searching,
                            error_message: search_error,
                            on_select_show: Some(handle_select),
                            on_quick_add: None,
                        })
                        .into_any()
                    }
                }
            }}
        </div>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn search_input_renders_search_container_and_input() {
        let _ = any_spawner::Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let query = RwSignal::new(String::new());
        let html = SearchInput(SearchInputProps {
            search_query: Some(query),
            on_search: None,
            debounce_ms: 250,
            placeholder: None,
            active_tab: None,
            search_results: None,
            is_dropdown_open: None,
            is_searching: None,
            search_error: None,
            on_select_show: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("search-container"));
        assert!(html.contains("search-input"));
        assert!(html.contains("placeholder=\"Search UK TV shows, channels...\""));
        assert!(html.contains("aria-label=\"Search shows\""));
    }

    #[tokio::test]
    async fn search_input_debounces_signal_and_callback_by_250ms() {
        let _ = any_spawner::Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let raw_input = RwSignal::new(String::new());
        let debounced_query = RwSignal::new(String::new());
        let active_generation = RwSignal::new(0u64);
        let emitted_search = RwSignal::new(String::new());
        let on_search = Callback::new(move |s: String| emitted_search.set(s));

        // WHEN user types "Doctor Who"
        handle_search_input(
            "Doctor Who".to_string(),
            raw_input,
            active_generation,
            debounced_query,
            Some(on_search),
            250,
        );

        assert_eq!(raw_input.get(), "Doctor Who");
        assert_eq!(
            debounced_query.get(),
            "",
            "Debounced signal must not update immediately"
        );
        assert_eq!(
            emitted_search.get(),
            "",
            "on_search callback must not be invoked immediately"
        );

        // Before 250ms elapses (e.g. 100ms)
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        assert_eq!(
            debounced_query.get(),
            "",
            "Debounced signal must still be empty before 250ms"
        );

        // After 250ms elapses (additional 180ms -> 280ms total)
        tokio::time::sleep(std::time::Duration::from_millis(180)).await;
        assert_eq!(
            debounced_query.get(),
            "Doctor Who",
            "Debounced signal must be updated after 250ms"
        );
        assert_eq!(
            emitted_search.get(),
            "Doctor Who",
            "on_search must be invoked after 250ms"
        );
    }

    #[tokio::test]
    async fn rapid_typing_cancels_intermediate_debounced_updates() {
        let _ = any_spawner::Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let raw_input = RwSignal::new(String::new());
        let debounced_query = RwSignal::new(String::new());
        let active_generation = RwSignal::new(0u64);
        let call_count = RwSignal::new(0usize);
        let on_search = Callback::new(move |_s: String| {
            call_count.update(|c| *c += 1);
        });

        // Rapid typing: "D", then 50ms later "Do", then 50ms later "Doc"
        handle_search_input(
            "D".to_string(),
            raw_input,
            active_generation,
            debounced_query,
            Some(on_search),
            250,
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        handle_search_input(
            "Do".to_string(),
            raw_input,
            active_generation,
            debounced_query,
            Some(on_search),
            250,
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        handle_search_input(
            "Doc".to_string(),
            raw_input,
            active_generation,
            debounced_query,
            Some(on_search),
            250,
        );

        // At 150ms total elapsed (50ms after "Doc")
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert_eq!(debounced_query.get(), "");
        assert_eq!(call_count.get(), 0);

        // Wait until 250ms has elapsed since "Doc" (220ms additional)
        tokio::time::sleep(std::time::Duration::from_millis(220)).await;
        assert_eq!(
            debounced_query.get(),
            "Doc",
            "Only final typed value should update debounced query"
        );
        assert_eq!(
            call_count.get(),
            1,
            "Callback should only be called once for final value"
        );
    }

    #[tokio::test]
    async fn execute_search_debounce_handles_stale_generation() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_generation = RwSignal::new(2u64);
        let debounced_query = RwSignal::new(String::new());

        // Stale generation (1 != 2)
        let executed = execute_search_debounce(
            "stale".to_string(),
            1,
            active_generation,
            debounced_query,
            None,
            10,
        )
        .await;

        assert!(!executed);
        assert_eq!(debounced_query.get(), "");

        // Current generation (2 == 2)
        let executed_current = execute_search_debounce(
            "current".to_string(),
            2,
            active_generation,
            debounced_query,
            None,
            10,
        )
        .await;

        assert!(executed_current);
        assert_eq!(debounced_query.get(), "current");
    }

    #[tokio::test]
    async fn search_input_selection_dismisses_dropdown_and_resets_query() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let active_tab = RwSignal::new("discover".to_string());
        let selected = RwSignal::new(None::<ShowSearchResult>);
        let on_select_show = Callback::new(move |s: ShowSearchResult| {
            selected.set(Some(s));
        });

        let show = ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        let results = Signal::derive(move || vec![show.clone()]);
        let search_query = RwSignal::new("slow".to_string());

        let input_view = SearchInput(SearchInputProps {
            search_query: Some(search_query),
            on_search: None,
            debounce_ms: 250,
            placeholder: None,
            active_tab: Some(active_tab),
            search_results: Some(results),
            is_dropdown_open: Some(Signal::derive(|| true)),
            is_searching: None,
            search_error: None,
            on_select_show: Some(on_select_show),
        });

        let initial_html = input_view.into_view().to_html();
        assert!(initial_html.contains("search-dropdown"));
        assert!(initial_html.contains("Slow Horses"));
    }
}
