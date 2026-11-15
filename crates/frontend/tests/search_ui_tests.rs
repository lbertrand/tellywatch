#![cfg(not(target_arch = "wasm32"))]

use frontend::components::driver::AppInteractiveDriver;
use frontend::components::header::{
    fetch_search_shows, handle_search_item_click, percent_encode, resolve_poster_url,
    HttpSearchFetcher, PosterThumbnail, PosterThumbnailProps, SearchDropdown, SearchDropdownProps,
    SearchFetcher, SearchInput, SearchInputProps, SearchItemCard, SearchItemCardProps,
};
use frontend::components::router::{get_current_url_hash, set_simulated_url_hash};
use leptos::prelude::*;
use shared::models::ShowSearchResult;

mod when_rendering_poster_thumbnails_in_search_dropdown {
    use super::*;

    #[test]
    fn renders_2_to_3_aspect_ratio_poster_pointing_to_tmdb_cdn_url() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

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

        let results = vec![show];
        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(move || results.clone()),
            is_open: Some(Signal::derive(|| true)),
            is_loading: None,
            error_message: None,
            on_select_show: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("search-poster-thumbnail"),
            "Must render search-poster-thumbnail class"
        );
        assert!(
            html.contains("src=\"https://image.tmdb.org/t/p/w500/slow_horses.jpg\""),
            "Must point to remote TMDB poster URL"
        );
        assert!(
            html.contains("data-aspect-ratio=\"2:3\"") || html.contains("aspect-ratio: 2 / 3"),
            "Must have 2:3 aspect ratio indicator"
        );
    }
}

mod when_rendering_release_year_badges {
    use super::*;

    #[test]
    fn renders_release_year_badge_beneath_title_when_present() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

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

        let item_html = SearchItemCard(SearchItemCardProps {
            show: show.clone(),
            on_select: None,
            in_watchlist: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            item_html.contains("Slow Horses"),
            "Card must render show title"
        );
        assert!(
            item_html.contains("search-result-title"),
            "Card must render search-result-title class"
        );
        assert!(
            item_html.contains("release-year-badge"),
            "Card must render release-year-badge class"
        );
        assert!(
            item_html.contains("2022"),
            "Card must render the release year 2022"
        );

        let title_pos = item_html.find("search-result-title").unwrap();
        let badge_pos = item_html.find("release-year-badge").unwrap();
        assert!(
            badge_pos > title_pos,
            "Release year badge must appear beneath title in DOM hierarchy"
        );
    }

    #[test]
    fn renders_cleanly_without_badge_when_release_year_is_none() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let show = ShowSearchResult {
            id: "mystery-show".to_string(),
            title: "Mystery Show".to_string(),
            release_year: None,
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        let item_html = SearchItemCard(SearchItemCardProps {
            show,
            on_select: None,
            in_watchlist: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(item_html.contains("Mystery Show"));
        assert!(!item_html.contains("release-year-badge"));
        assert!(item_html.contains("no-year"));
    }
}

mod when_rendering_default_poster_fallbacks {
    use super::*;

    #[test]
    fn renders_clean_svg_default_poster_silhouette_when_poster_url_is_none() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = PosterThumbnail(PosterThumbnailProps {
            poster_url: None,
            title: "Peaky Blinders".to_string(),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("poster-thumbnail-fallback"),
            "Must have poster-thumbnail-fallback class"
        );
        assert!(
            html.contains("default-poster-silhouette"),
            "Must have default-poster-silhouette class"
        );
        assert!(
            html.contains("<svg") && html.contains("fallback-silhouette"),
            "Must render fallback SVG silhouette icon"
        );
        assert!(
            !html.contains("silhouette-title-text"),
            "Must not render cramped text in the thumbnail fallback"
        );
        assert!(
            html.contains("data-aspect-ratio=\"2:3\""),
            "Must enforce 2:3 aspect ratio without layout shift"
        );
    }

    #[test]
    fn renders_silhouette_fallback_when_poster_url_is_empty_string() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = PosterThumbnail(PosterThumbnailProps {
            poster_url: Some("   ".to_string()),
            title: "Line of Duty".to_string(),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("default-poster-silhouette"),
            "Whitespace-only poster_url must fallback to default poster silhouette"
        );
        assert!(
            !html.contains("<img"),
            "Must not render img tag for empty poster_url"
        );
    }
}

mod when_rendering_search_dropdown_four_state_surface {
    use super::*;

    #[test]
    fn renders_loading_state_with_searching_indicator_when_is_loading_is_true() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(Vec::new),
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
            "Must render loading container"
        );
        assert!(
            html.contains("Searching shows..."),
            "Must render searching feedback text"
        );
        assert!(
            !html.contains("search-dropdown-list"),
            "Must not render list in loading state"
        );
        assert!(
            !html.contains("search-empty-state"),
            "Must not render empty state while loading"
        );
        assert!(
            !html.contains("search-dropdown-error"),
            "Must not render error state while loading"
        );
    }

    #[test]
    fn renders_error_state_with_diagnostic_message_when_error_is_set() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(Vec::new),
            is_open: Some(Signal::derive(|| true)),
            is_loading: Some(Signal::derive(|| false)),
            error_message: Some(Signal::derive(|| {
                Some("Failed to contact search service".to_string())
            })),
            on_select_show: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("search-dropdown-error"),
            "Must render error container"
        );
        assert!(
            html.contains("Search failed"),
            "Must render Search failed heading"
        );
        assert!(
            html.contains("Failed to contact search service"),
            "Must display the error message payload"
        );
        assert!(
            !html.contains("search-dropdown-loading"),
            "Must not render loading state when error is active"
        );
        assert!(
            !html.contains("search-empty-state"),
            "Must not render empty state when error is active"
        );
    }

    #[test]
    fn renders_empty_state_with_spelling_guidance_when_results_are_empty() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(Vec::new),
            is_open: Some(Signal::derive(|| true)),
            is_loading: Some(Signal::derive(|| false)),
            error_message: Some(Signal::derive(|| None)),
            on_select_show: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("search-empty-state"),
            "Must render search-empty-state container"
        );
        assert!(
            html.contains("No shows found"),
            "Must render No shows found title"
        );
        assert!(
            html.contains("Please check your spelling or try another title."),
            "Must render spelling guidance prompt"
        );
        assert!(
            !html.contains("search-dropdown-loading"),
            "Must not render loading state"
        );
        assert!(
            !html.contains("search-dropdown-error"),
            "Must not render error state"
        );
        assert!(
            !html.contains("search-dropdown-list"),
            "Must not render list container"
        );
    }

    #[test]
    fn renders_populated_state_with_all_result_cards() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let show1 = ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: None,
            poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".to_string()),
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };
        let show2 = ShowSearchResult {
            id: "luther".to_string(),
            title: "Luther".to_string(),
            release_year: Some(2010),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        let results = vec![show1, show2];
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
            html.contains("search-dropdown-list"),
            "Must render search-dropdown-list"
        );
        assert!(html.contains("Slow Horses"));
        assert!(html.contains("2022"));
        assert!(html.contains("Luther"));
        assert!(html.contains("2010"));
        assert!(!html.contains("search-empty-state"));
        assert!(!html.contains("search-dropdown-loading"));
        assert!(!html.contains("search-dropdown-error"));
    }

    #[test]
    fn renders_hidden_placeholder_when_is_open_is_false() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(Vec::new),
            is_open: Some(Signal::derive(|| false)),
            is_loading: None,
            error_message: None,
            on_select_show: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("search-dropdown-hidden"),
            "Must render hidden marker"
        );
        assert!(
            !html.contains("class=\"search-dropdown\""),
            "Must not render visible dropdown container"
        );
    }
}

mod when_clicking_search_dropdown_item_cards {
    use super::*;

    #[test]
    fn handle_search_item_click_invokes_on_select_callback_with_selected_show() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let selected = RwSignal::new(None::<ShowSearchResult>);
        let on_select = Callback::new(move |show: ShowSearchResult| {
            selected.set(Some(show));
        });

        let target_show = ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: None,
            poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".to_string()),
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        let card_html = SearchItemCard(SearchItemCardProps {
            show: target_show.clone(),
            on_select: Some(on_select),
            in_watchlist: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(card_html.contains("class=\"search-result-card\""));
        assert!(card_html.contains("role=\"option\""));
        assert!(card_html.contains("tabindex=\"0\""));
        assert!(card_html.contains("data-id=\"slow-horses\""));
        assert!(card_html.contains("Slow Horses"));

        // Execute the extracted event handler wired to on:click (RE-81)
        handle_search_item_click(&target_show, Some(on_select));

        assert_eq!(selected.get().unwrap().id, "slow-horses");
        assert_eq!(selected.get().unwrap().title, "Slow Horses");
    }

    #[test]
    fn handle_search_item_click_without_callback_synchronizes_url_hash_to_show_id() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        set_simulated_url_hash("home");
        assert_eq!(get_current_url_hash(), Some("home".to_string()));

        let target_show = ShowSearchResult {
            id: "luther".to_string(),
            title: "Luther".to_string(),
            release_year: Some(2010),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        let card_html = SearchItemCard(SearchItemCardProps {
            show: target_show.clone(),
            on_select: None,
            in_watchlist: None,
            on_quick_add: None,
        })
        .into_view()
        .to_html();

        assert!(card_html.contains("data-id=\"luther\""));

        // Execute the extracted event handler wired to on:click (RE-81)
        handle_search_item_click(&target_show, None);

        assert_eq!(get_current_url_hash(), Some("show/luther".to_string()));
    }

    #[test]
    fn app_interactive_driver_executes_search_selection_and_router_navigation() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let driver = AppInteractiveDriver::new(true, false, "discover");
        let target_show = ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: None,
            poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".to_string()),
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        driver.dispatch_search("slow");
        assert_eq!(driver.current_search_query(), "slow");
        driver.dispatch_search_results(vec![target_show.clone()]);
        assert!(driver.is_dropdown_visible());
        assert_eq!(driver.current_search_results().len(), 1);

        // WHEN user selects show result
        driver.select_show_result(target_show.clone());

        // THEN active tab is updated to show/:id and URL hash is synchronized
        assert_eq!(driver.active_tab.get(), "show/slow-horses");
        assert_eq!(
            driver.current_url_hash(),
            Some("show/slow-horses".to_string())
        );
        assert_eq!(
            driver.current_selected_show().map(|s| s.id),
            Some("slow-horses".to_string())
        );
        assert!(!driver.is_dropdown_visible());
    }

    #[test]
    fn search_input_wires_selection_to_active_tab_and_url_hash() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        set_simulated_url_hash("discover");
        let active_tab = RwSignal::new("discover".to_string());
        let selected_show = RwSignal::new(None::<ShowSearchResult>);
        let on_select_show = Callback::new(move |s: ShowSearchResult| {
            selected_show.set(Some(s));
        });

        let show = ShowSearchResult {
            id: "doctor-who".to_string(),
            title: "Doctor Who".to_string(),
            release_year: Some(2005),
            overview: None,
            poster_url: Some("https://image.tmdb.org/t/p/w500/doctor_who.jpg".to_string()),
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        let search_results = Signal::derive(move || vec![show.clone()]);

        let input_view = SearchInput(SearchInputProps {
            search_query: None,
            on_search: None,
            debounce_ms: 250,
            placeholder: None,
            active_tab: Some(active_tab),
            search_results: Some(search_results),
            is_dropdown_open: Some(Signal::derive(|| true)),
            is_searching: None,
            search_error: None,
            on_select_show: Some(on_select_show),
        });

        let html = input_view.into_view().to_html();
        assert!(html.contains("search-container"));
        assert!(html.contains("search-dropdown"));
        assert!(html.contains("Doctor Who"));
        assert!(html.contains("2005"));
        assert!(html.contains("search-poster-thumbnail"));
        assert!(html.contains("https://image.tmdb.org/t/p/w500/doctor_who.jpg"));
    }
}

mod when_resolving_poster_urls_and_encoding_queries {
    use super::*;

    #[test]
    fn resolves_local_filenames_remote_urls_and_empty_strings() {
        assert_eq!(resolve_poster_url(""), "");
        assert_eq!(resolve_poster_url("   "), "");
        assert_eq!(
            resolve_poster_url("slow_horses.jpg"),
            "https://image.tmdb.org/t/p/w500/slow_horses.jpg"
        );
        assert_eq!(
            resolve_poster_url("/custom/posters/slow.jpg"),
            "/custom/posters/slow.jpg"
        );
        assert_eq!(
            resolve_poster_url("https://image.tmdb.org/t/p/w500/abc.jpg"),
            "https://image.tmdb.org/t/p/w500/abc.jpg"
        );
        assert_eq!(
            resolve_poster_url("http://image.tmdb.org/t/p/w500/abc.jpg"),
            "http://image.tmdb.org/t/p/w500/abc.jpg"
        );
    }

    #[test]
    fn percent_encodes_special_characters_and_spaces() {
        assert_eq!(
            percent_encode("Peaky Blinders & Friends"),
            "Peaky+Blinders+%26+Friends"
        );
        assert_eq!(percent_encode("a-z_A-Z.0-9~"), "a-z_A-Z.0-9~");
    }

    #[tokio::test]
    async fn fetch_search_shows_returns_empty_vector_for_blank_query() {
        let res = fetch_search_shows("   ").await;
        assert_eq!(res.unwrap(), Vec::<ShowSearchResult>::new());
    }

    #[tokio::test]
    async fn http_search_fetcher_trait_implementation_forwards_to_fetch_search_shows() {
        let fetcher = HttpSearchFetcher;
        let res = fetcher.search("").await;
        assert_eq!(res.unwrap(), Vec::<ShowSearchResult>::new());
    }
}
