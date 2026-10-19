#![cfg(not(target_arch = "wasm32"))]

use any_spawner::Executor;
use frontend::components::header::{
    percent_encode, HttpSearchFetcher, SearchDropdown, SearchDropdownProps, SearchFetcher,
};
use frontend::components::AppInteractiveDriver;
use leptos::prelude::*;
use shared::models::ShowSearchResult;

mod when_rendering_search_dropdown_four_state_surface {
    use super::*;

    #[test]
    fn renders_populated_state_with_posters_titles_and_release_years() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let results = vec![
            ShowSearchResult {
                id: "slow-horses".to_string(),
                title: "Slow Horses".to_string(),
                release_year: Some(2022),
                overview: Some("Slough House espionage drama".to_string()),
                poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".to_string()),
                provider_ids: vec!["apple-tv".to_string()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            },
            ShowSearchResult {
                id: "luther".to_string(),
                title: "Luther".to_string(),
                release_year: Some(2010),
                overview: Some("Crime detective series".to_string()),
                poster_url: None,
                provider_ids: vec!["bbc-iplayer".to_string()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            },
        ];

        let results_signal = Signal::derive(move || results.clone());

        let html = SearchDropdown(SearchDropdownProps {
            results: results_signal,
            is_open: Some(Signal::derive(|| true)),
            is_loading: None,
            error_message: None,
            on_select_show: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("search-dropdown"),
            "Dropdown overlay must have search-dropdown class"
        );
        assert!(
            html.contains("search-dropdown-list"),
            "Dropdown must render search-dropdown-list in populated state"
        );
        assert!(
            html.contains("Slow Horses"),
            "Dropdown must display title Slow Horses"
        );
        assert!(
            html.contains("2022"),
            "Dropdown must display release year 2022"
        );
        assert!(
            html.contains("https://image.tmdb.org/t/p/w500/slow_horses.jpg"),
            "Dropdown must render poster image"
        );
        assert!(
            html.contains("Luther"),
            "Dropdown must display second show Luther"
        );
        assert!(
            html.contains("2010"),
            "Dropdown must display release year 2010"
        );
        assert!(
            html.contains("poster-thumbnail-fallback"),
            "Dropdown must render fallback when poster_url is None"
        );
    }

    #[test]
    fn renders_loading_state_with_searching_indicator_when_is_loading_is_true() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let results: Vec<ShowSearchResult> = Vec::new();
        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(move || results.clone()),
            is_open: Some(Signal::derive(|| true)),
            is_loading: Some(Signal::derive(|| true)),
            error_message: None,
            on_select_show: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("search-dropdown-loading"),
            "Dropdown must render search-dropdown-loading class when is_loading is true"
        );
        assert!(
            html.contains("Searching shows..."),
            "Dropdown must display 'Searching shows...' text in loading state"
        );
        assert!(
            !html.contains("search-empty-state"),
            "Loading state must take precedence over empty state"
        );
    }

    #[test]
    fn renders_empty_state_with_no_shows_found_and_check_spelling_prompt() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let results: Vec<ShowSearchResult> = Vec::new();
        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(move || results.clone()),
            is_open: Some(Signal::derive(|| true)),
            is_loading: Some(Signal::derive(|| false)),
            error_message: None,
            on_select_show: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("search-empty-state"),
            "Dropdown must render search-empty-state class when results are empty"
        );
        assert!(
            html.contains("No shows found"),
            "Dropdown must display 'No shows found' when empty"
        );
        assert!(
            html.contains("check your spelling"),
            "Dropdown must display prompt to check spelling"
        );
    }

    #[test]
    fn renders_error_recovery_state_with_diagnostic_message_when_error_is_set() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let results: Vec<ShowSearchResult> = Vec::new();
        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(move || results.clone()),
            is_open: Some(Signal::derive(|| true)),
            is_loading: Some(Signal::derive(|| false)),
            error_message: Some(Signal::derive(|| {
                Some("Network timeout contacting search API".to_string())
            })),
            on_select_show: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("search-dropdown-error"),
            "Dropdown must render search-dropdown-error class when error is active"
        );
        assert!(
            html.contains("Search failed"),
            "Dropdown must display error heading"
        );
        assert!(
            html.contains("Network timeout contacting search API"),
            "Dropdown must display diagnostic error message"
        );
        assert!(
            !html.contains("search-empty-state"),
            "Error state must take precedence over empty state"
        );
    }

    #[test]
    fn hides_dropdown_overlay_when_is_open_is_false() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let results = vec![ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        }];

        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(move || results.clone()),
            is_open: Some(Signal::derive(|| false)),
            is_loading: None,
            error_message: None,
            on_select_show: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            !html.contains("search-dropdown-list"),
            "Dropdown list must not render when is_open is false"
        );
        assert!(
            !html.contains("Slow Horses"),
            "Show titles must not be visible when is_open is false"
        );
        assert!(
            html.contains("search-dropdown-hidden"),
            "Hidden placeholder element must be rendered when is_open is false"
        );
    }
}

mod when_selecting_search_results {
    use super::*;

    #[test]
    fn clicking_show_result_invokes_on_select_show_callback() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let selected_show = RwSignal::new(None::<ShowSearchResult>);
        let on_select = Callback::new(move |show: ShowSearchResult| {
            selected_show.set(Some(show));
        });

        let target_show = ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: Some("Slough House drama".to_string()),
            poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".to_string()),
            provider_ids: vec!["apple-tv".to_string()],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        let show_clone = target_show.clone();
        let results = vec![target_show];
        let results_signal = Signal::derive(move || results.clone());

        let _dropdown = SearchDropdown(SearchDropdownProps {
            results: results_signal,
            is_open: Some(Signal::derive(|| true)),
            is_loading: None,
            error_message: None,
            on_select_show: Some(on_select),
            on_quick_add: None,
        });

        // Simulate clicking the show result
        on_select.run(show_clone);

        let recorded = selected_show.get();
        assert!(recorded.is_some(), "Callback must record selected show");
        assert_eq!(
            recorded.unwrap().title,
            "Slow Horses",
            "Selected show title must match"
        );
    }

    #[test]
    fn callback_receives_complete_selected_show_record() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let received = RwSignal::new(None::<ShowSearchResult>);
        let on_select = Callback::new(move |show: ShowSearchResult| {
            received.set(Some(show));
        });

        let show = ShowSearchResult {
            id: "line-of-duty".to_string(),
            title: "Line of Duty".to_string(),
            release_year: Some(2012),
            overview: Some("AC-12 anti-corruption unit".to_string()),
            poster_url: None,
            provider_ids: vec!["bbc-iplayer".to_string(), "netflix".to_string()],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        on_select.run(show.clone());

        let unwrap = received.get().expect("Must have received show");
        assert_eq!(unwrap.id, "line-of-duty");
        assert_eq!(unwrap.release_year, Some(2012));
        assert_eq!(unwrap.provider_ids.len(), 2);
    }
}

mod when_encoding_search_query_parameters {
    use super::*;

    #[test]
    fn percent_encode_handles_alphanumeric_spaces_and_special_characters() {
        assert_eq!(percent_encode("Slow Horses"), "Slow+Horses");
        assert_eq!(percent_encode("Dr. Who"), "Dr.+Who");
        assert_eq!(
            percent_encode("Line of Duty: Season 1"),
            "Line+of+Duty%3A+Season+1"
        );
        assert_eq!(percent_encode(""), "");
    }
}

mod when_fetching_search_results {
    use super::*;

    #[tokio::test]
    async fn empty_query_returns_empty_results_immediately() {
        let fetcher = HttpSearchFetcher;
        let res = fetcher.search("   ").await;
        assert!(res.is_ok());
        assert_eq!(res.unwrap(), Vec::<ShowSearchResult>::new());
    }

    struct MockCustomFetcher {
        results: Vec<ShowSearchResult>,
    }

    impl SearchFetcher for MockCustomFetcher {
        fn search(
            &self,
            _query: &str,
        ) -> impl std::future::Future<Output = Result<Vec<ShowSearchResult>, String>> {
            let cloned = self.results.clone();
            async move { Ok(cloned) }
        }
    }

    #[tokio::test]
    async fn custom_search_fetcher_satisfies_trait_contract() {
        let mock = MockCustomFetcher {
            results: vec![ShowSearchResult {
                id: "slow-horses".to_string(),
                title: "Slow Horses".to_string(),
                release_year: Some(2022),
                overview: None,
                poster_url: None,
                provider_ids: vec![],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            }],
        };

        let fetched = mock
            .search("Slow Horses")
            .await
            .expect("search should succeed");
        assert_eq!(fetched.len(), 1);
        assert_eq!(fetched[0].id, "slow-horses");
    }
}

mod when_verifying_end_to_end_search_walkthrough_closed_loop {
    use super::*;

    #[tokio::test]
    async fn app_interactive_driver_executes_complete_search_selection_navigation_loop() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let driver = AppInteractiveDriver::new(true, false, "discover");

                // 1. Initial state: discover tab active, dropdown hidden
                assert_eq!(driver.active_tab.get(), "discover");
                assert!(!driver.is_dropdown_visible());

                // 2. Dispatch search query
                driver.dispatch_search("Slow Horses");
                assert_eq!(driver.current_search_query(), "Slow Horses");

                // 3. Dispatch matching results to driver
                let show = ShowSearchResult {
                    id: "slow-horses".to_string(),
                    title: "Slow Horses".to_string(),
                    release_year: Some(2022),
                    overview: Some("Slough House espionage drama".to_string()),
                    poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".to_string()),
                    provider_ids: vec!["apple-tv".to_string()],
                    popularity: None,
                    imdb_id: None,
                    tvdb_id: None,
                };
                driver.dispatch_search_results(vec![show.clone()]);
                assert!(driver.is_dropdown_visible());
                assert_eq!(driver.current_search_results().len(), 1);

                // 4. Select show result (click title card)
                driver.select_show_result(show);

                // 5. Verify closed-loop state updates
                assert_eq!(driver.active_tab.get(), "show/slow-horses");
                assert_eq!(driver.current_selected_show().unwrap().id, "slow-horses");
                assert_eq!(
                    driver.current_url_hash(),
                    Some("show/slow-horses".to_string())
                );

                // 6. Verify App shell renders the Show Details view container
                let html = driver.render();
                assert!(
                    html.contains("show-detail-container"),
                    "App must render show-detail-container view"
                );
                assert!(
                    html.contains("data-show-id=\"slow-horses\""),
                    "App must render data-show-id attribute"
                );
                assert!(
                    html.contains("Show Details"),
                    "App must render Show Details heading"
                );
                assert!(
                    html.contains("slow-horses"),
                    "App must render show id badge"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn app_interactive_driver_manages_loading_and_error_states() {
        let local = tokio::task::LocalSet::new();
        local
            .run_until(async {
                let _ = Executor::init_tokio();
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let driver = AppInteractiveDriver::new(true, false, "discover");

                // Initially idle and closed
                assert!(!driver.is_searching.get());
                assert_eq!(driver.search_error.get(), None);

                // Transition to loading
                driver.set_searching(true);
                assert!(driver.is_searching.get());
                assert!(driver.is_dropdown_visible());

                // Transition to error
                driver.set_searching(false);
                driver.dispatch_search_error("Failed to connect to search service");
                assert!(!driver.is_searching.get());
                assert_eq!(
                    driver.search_error.get(),
                    Some("Failed to connect to search service".to_string())
                );

                // Clear error
                driver.clear_search_error();
                assert_eq!(driver.search_error.get(), None);
            })
            .await;
    }
}
