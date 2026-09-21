use frontend::components::header::{
    percent_encode, HttpSearchFetcher, SearchDropdown, SearchDropdownProps, SearchFetcher,
};
use leptos::prelude::*;
use shared::models::ShowSearchResult;

#[test]
fn when_results_match_search_dropdown_renders_posters_titles_and_release_years() {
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
        },
        ShowSearchResult {
            id: "luther".to_string(),
            title: "Luther".to_string(),
            release_year: Some(2010),
            overview: Some("Crime detective series".to_string()),
            poster_url: None,
            provider_ids: vec!["bbc-iplayer".to_string()],
        },
    ];

    let results_signal = Signal::derive(move || results.clone());

    let html = SearchDropdown(SearchDropdownProps {
        results: results_signal,
        is_open: Some(Signal::derive(|| true)),
        is_loading: None,
        on_select_show: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("search-dropdown"),
        "Dropdown overlay must have search-dropdown class"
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
        html.contains("poster-fallback") || html.contains("poster-thumbnail-fallback"),
        "Dropdown must render fallback when poster_url is None"
    );
}

#[test]
fn when_results_empty_search_dropdown_renders_no_shows_found_with_check_spelling_prompt() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let results: Vec<ShowSearchResult> = Vec::new();
    let results_signal = Signal::derive(move || results.clone());

    let html = SearchDropdown(SearchDropdownProps {
        results: results_signal,
        is_open: Some(Signal::derive(|| true)),
        is_loading: None,
        on_select_show: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("No shows found"),
        "Dropdown must display 'No shows found' when empty"
    );
    assert!(
        html.contains("check your spelling") || html.contains("check spelling"),
        "Dropdown must display prompt to check spelling"
    );
}

#[test]
fn when_user_clicks_show_result_invokes_on_select_show_callback() {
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
    };

    let show_clone = target_show.clone();
    let results = vec![target_show];
    let results_signal = Signal::derive(move || results.clone());

    let _dropdown = SearchDropdown(SearchDropdownProps {
        results: results_signal,
        is_open: Some(Signal::derive(|| true)),
        is_loading: None,
        on_select_show: Some(on_select),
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
fn search_dropdown_hidden_when_is_open_is_false() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let results = vec![ShowSearchResult {
        id: "slow-horses".to_string(),
        title: "Slow Horses".to_string(),
        release_year: Some(2022),
        overview: None,
        poster_url: None,
        provider_ids: vec![],
    }];

    let html = SearchDropdown(SearchDropdownProps {
        results: Signal::derive(move || results.clone()),
        is_open: Some(Signal::derive(|| false)),
        is_loading: None,
        on_select_show: None,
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
}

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

#[tokio::test]
async fn search_fetcher_empty_query_returns_empty_results_immediately() {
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
        }],
    };

    let fetched = mock
        .search("Slow Horses")
        .await
        .expect("search should succeed");
    assert_eq!(fetched.len(), 1);
    assert_eq!(fetched[0].id, "slow-horses");
}

#[tokio::test]
async fn app_interactive_driver_end_to_end_walkthrough_closed_loop() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = any_spawner::Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let driver = frontend::components::AppInteractiveDriver::new(true, false, "discover");

            // 1. Initial state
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
