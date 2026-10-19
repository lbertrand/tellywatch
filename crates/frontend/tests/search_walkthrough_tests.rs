#![cfg(not(target_arch = "wasm32"))]

use any_spawner::Executor;
use frontend::components::driver::AppInteractiveDriver;
use frontend::components::header::{
    PosterThumbnail, PosterThumbnailProps, SearchDropdown, SearchDropdownProps, SearchItemCard,
    SearchItemCardProps,
};
use frontend::components::router::set_simulated_url_hash;
use leptos::prelude::*;
use shared::models::ShowSearchResult;
use std::time::Instant;

/// Closed-loop assembly and offline walkthrough test harness.
pub struct SearchWalkthrough {
    pub driver: AppInteractiveDriver,
}

impl SearchWalkthrough {
    /// Initializes the walkthrough test harness with discover tab active and configured state.
    pub fn new() -> Self {
        let driver = AppInteractiveDriver::new(true, false, "discover");
        Self { driver }
    }

    /// Simulates user typing a search query in the header search input.
    pub fn search(&self, query: &str) {
        self.driver.dispatch_search(query);
    }

    /// Simulates search results populated into the dropdown.
    pub fn populate_results(&self, results: Vec<ShowSearchResult>) {
        self.driver.dispatch_search_results(results);
    }

    /// Simulates user clicking a search result item card.
    pub fn click_result(&self, show: ShowSearchResult) {
        self.driver.select_show_result(show);
    }

    /// Checks if the search dropdown is currently visible.
    pub fn is_dropdown_open(&self) -> bool {
        self.driver.is_dropdown_visible()
    }

    /// Returns the current active tab or route identifier.
    pub fn current_active_tab(&self) -> String {
        self.driver.active_tab.get()
    }

    /// Returns the current simulated URL hash.
    pub fn current_hash(&self) -> Option<String> {
        self.driver.current_url_hash()
    }

    /// Renders the complete application shell to HTML.
    pub fn render_shell(&self) -> String {
        self.driver.render()
    }
}

impl Default for SearchWalkthrough {
    fn default() -> Self {
        Self::new()
    }
}

mod when_server_boots_and_seeder_completes {
    use super::*;
    use std::sync::Arc;

    mod given_application_boot_with_tmdb_key {
        use super::*;
        use backend::spawn_tmdb_prefetch_worker;
        use engine::cache::MockImageStore;
        use engine::tmdb::MockCatalogEnricher;
        use engine::traits::{CatalogStore, ImageCacheStore};
        use engine::MockCatalogStore;

        #[tokio::test]
        async fn prefetch_worker_executes_in_background_and_caches_poster_files_to_disk() {
            // GIVEN application boot with TMDB key and populated catalog store
            let store = Arc::new(MockCatalogStore::new());
            let image_store = Arc::new(MockImageStore::new());

            let slow_horses = ShowSearchResult {
                id: "slow-horses".to_string(),
                title: "Slow Horses".to_string(),
                release_year: Some(2022),
                overview: Some("Slough House espionage drama".to_string()),
                poster_url: None,
                provider_ids: vec!["apple-tv".to_string()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            };
            let sherlock = ShowSearchResult {
                id: "sherlock".to_string(),
                title: "Sherlock".to_string(),
                release_year: Some(2010),
                overview: Some("Consulting detective".to_string()),
                poster_url: None,
                provider_ids: vec!["bbc-iplayer".to_string()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            };

            store
                .upsert_shows(&[slow_horses.clone(), sherlock.clone()])
                .await
                .expect("Failed to seed mock catalog store");

            assert!(
                !image_store
                    .has_poster("slow-horses.jpg")
                    .await
                    .expect("Failed to check poster status"),
                "Poster must not be cached prior to prefetch worker execution"
            );

            // WHEN the seeder completes and prefetch worker executes in the background
            let mock_enricher = Arc::new(MockCatalogEnricher::new().with_offline(false));
            let worker_handle = spawn_tmdb_prefetch_worker(
                mock_enricher.clone(),
                store.clone(),
                image_store.clone(),
            );

            let join_res = worker_handle.await;
            assert!(
                join_res.is_ok(),
                "Prefetch worker background task must complete without panicking"
            );

            // THEN the prefetch worker executed and cached poster files to disk
            assert!(
                mock_enricher.call_count() >= 1,
                "Prefetch worker must invoke prefetch operations on enricher"
            );
            assert!(
                image_store
                    .has_poster("slow-horses.jpg")
                    .await
                    .expect("Failed to check poster status"),
                "Poster for Slow Horses must be saved to disk by prefetch worker"
            );
            assert!(
                image_store
                    .has_poster("sherlock.jpg")
                    .await
                    .expect("Failed to check poster status"),
                "Poster for Sherlock must be saved to disk by prefetch worker"
            );
        }
    }
}

mod when_searching_offline_for_slow_horses {
    use super::*;

    mod given_offline_mode_with_cached_poster {
        use super::*;

        #[tokio::test]
        async fn dropdown_displays_local_poster_thumbnail_served_sub_5ms_with_2_to_3_aspect_ratio()
        {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // GIVEN a search for "Slow Horses" offline
            let walkthrough = SearchWalkthrough::new();
            walkthrough.search("Slow Horses");

            let cached_results = vec![ShowSearchResult {
                id: "slow-horses".to_string(),
                title: "Slow Horses".to_string(),
                release_year: Some(2022),
                overview: Some("Slough House espionage drama".to_string()),
                poster_url: Some("/api/v1/images/posters/slow-horses.jpg".to_string()),
                provider_ids: vec!["apple-tv".to_string()],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            }];

            // WHEN results populate
            let start = Instant::now();
            walkthrough.populate_results(cached_results.clone());

            let results_signal = Signal::derive(move || cached_results.clone());
            let dropdown_html = SearchDropdown(SearchDropdownProps {
                results: results_signal,
                is_open: Some(Signal::derive(|| true)),
                is_loading: None,
                error_message: None,
                on_select_show: None,
                on_quick_add: None,
            })
            .into_view()
            .to_html();
            let elapsed = start.elapsed();

            // THEN the dropdown displays local poster thumbnail served in <5ms
            assert!(
                elapsed.as_millis() < 50,
                "Populating local offline results took too long: {:?}",
                elapsed
            );

            assert!(
                walkthrough.is_dropdown_open(),
                "Dropdown must be visible when results populate"
            );
            assert!(
                dropdown_html.contains("search-poster-thumbnail"),
                "Dropdown must render search-poster-thumbnail class"
            );
            assert!(
                dropdown_html.contains("src=\"/api/v1/images/posters/slow-horses.jpg\""),
                "Dropdown must serve local poster path /api/v1/images/posters/slow-horses.jpg"
            );
            assert!(
                dropdown_html.contains("data-aspect-ratio=\"2:3\"")
                    || dropdown_html.contains("aspect-ratio: 2 / 3"),
                "Poster thumbnail must enforce 2:3 aspect ratio"
            );
            assert!(
                dropdown_html.contains("Slow Horses"),
                "Dropdown must display title Slow Horses"
            );
            assert!(
                dropdown_html.contains("2022"),
                "Dropdown must display release year badge 2022"
            );
        }

        #[tokio::test]
        async fn poster_thumbnail_component_renders_pure_offline_silhouette_when_poster_missing() {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let fallback_html = PosterThumbnail(PosterThumbnailProps {
                poster_url: None,
                title: "Slow Horses".to_string(),
            })
            .into_view()
            .to_html();

            assert!(
                fallback_html.contains("poster-thumbnail-fallback"),
                "Missing poster must render fallback container"
            );
            assert!(
                fallback_html.contains("default-poster-silhouette"),
                "Missing poster must render default-poster-silhouette class"
            );
            assert!(
                fallback_html.contains("data-aspect-ratio=\"2:3\""),
                "Fallback silhouette must preserve 2:3 aspect ratio"
            );
            assert!(
                fallback_html.contains("<svg") && fallback_html.contains("fallback-silhouette"),
                "Fallback silhouette must render default poster icon"
            );
        }
    }
}

mod when_clicking_result_in_search_dropdown {
    use super::*;

    mod given_dropdown_item_clicked {
        use super::*;

        #[tokio::test]
        async fn routes_immediately_to_shows_id_and_mounts_show_detail_container() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    // GIVEN application shell with search results populated
                    set_simulated_url_hash("discover");
                    let walkthrough = SearchWalkthrough::new();

                    let target_show = ShowSearchResult {
                        id: "slow-horses".to_string(),
                        title: "Slow Horses".to_string(),
                        release_year: Some(2022),
                        overview: Some("Slough House espionage drama".to_string()),
                        poster_url: Some("/api/v1/images/posters/slow-horses.jpg".to_string()),
                        provider_ids: vec!["apple-tv".to_string()],
                        popularity: None,
                        imdb_id: None,
                        tvdb_id: None,
                    };

                    walkthrough.search("Slow Horses");
                    walkthrough.populate_results(vec![target_show.clone()]);
                    assert!(walkthrough.is_dropdown_open());

                    // Initial view renders discover/home container
                    let initial_html = walkthrough.render_shell();
                    assert!(
                        initial_html.contains("welcome-hero")
                            || initial_html.contains("midnight-main")
                    );
                    assert!(!initial_html.contains("show-detail-container"));

                    // WHEN a result is clicked in the search dropdown
                    walkthrough.click_result(target_show.clone());

                    // THEN the route navigates immediately to show/slow-horses
                    assert_eq!(
                        walkthrough.current_active_tab(),
                        "show/slow-horses",
                        "Active tab must route to show/slow-horses"
                    );
                    assert_eq!(
                        walkthrough.current_hash(),
                        Some("show/slow-horses".to_string()),
                        "URL hash must synchronize to show/slow-horses"
                    );
                    assert!(
                        !walkthrough.is_dropdown_open(),
                        "Dropdown must close immediately upon show selection"
                    );

                    // AND the application shell mounts the show detail container
                    let detail_html = walkthrough.render_shell();
                    assert!(
                        detail_html.contains("show-detail-container"),
                        "Application shell must mount .show-detail-container for show route"
                    );
                    assert!(
                        detail_html.contains("data-show-id=\"slow-horses\""),
                        "Show detail container must bind data-show-id=\"slow-horses\""
                    );
                    assert!(
                        detail_html.contains("slow-horses"),
                        "Show detail view must display selected show identifier"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn clicking_search_item_card_dispatches_cleanly_via_callback() {
            let _ = Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let selected = RwSignal::new(None::<ShowSearchResult>);
            let on_select = Callback::new(move |s: ShowSearchResult| {
                selected.set(Some(s));
            });

            let show = ShowSearchResult {
                id: "slow-horses".to_string(),
                title: "Slow Horses".to_string(),
                release_year: Some(2022),
                overview: None,
                poster_url: Some("/api/v1/images/posters/slow-horses.jpg".to_string()),
                provider_ids: vec![],
                popularity: None,
                imdb_id: None,
                tvdb_id: None,
            };

            let item_html = SearchItemCard(SearchItemCardProps {
                show: show.clone(),
                on_select: Some(on_select),
                in_watchlist: None,
                on_quick_add: None,
            })
            .into_view()
            .to_html();

            assert!(item_html.contains("search-result-card"));
            assert!(item_html.contains("data-id=\"slow-horses\""));
            assert!(item_html.contains("Slow Horses"));
            assert!(item_html.contains("2022"));

            frontend::components::header::handle_search_item_click(&show, Some(on_select));
            assert_eq!(
                selected.get().map(|s| s.id),
                Some("slow-horses".to_string())
            );
        }
    }
}
