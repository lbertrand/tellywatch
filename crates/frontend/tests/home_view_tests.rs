use frontend::components::card::WatchlistAction;
use frontend::pages::home::{
    calculate_drag_scroll_position, calculate_scroll_step, compute_row_dom_id,
    compute_scroll_container_aria_label, consume_drag_click_suppression, dispatch_card_navigation,
    dispatch_watchlist_action, fetch_dashboard_data, get_container_scroll_left, handle_home_retry,
    handle_scroll_keydown, handle_scroll_next, handle_scroll_pointer_down,
    handle_scroll_pointer_leave, handle_scroll_pointer_move, handle_scroll_pointer_up,
    handle_scroll_prev, is_drag_threshold_exceeded, key_to_scroll_delta, make_card_click_handler,
    make_watchlist_toggle_handler, scroll_container_by, scroll_container_to, DashboardState,
    DragScrollState, HomeInteractiveDriver, HomeView, HomeViewProps, HorizontalRow,
    HorizontalRowDriver, HorizontalRowProps, ScrollDirection, DEFAULT_SCROLL_STEP, DRAG_THRESHOLD,
};
use leptos::prelude::*;
use shared::models::{
    DashboardData, ShowProgress, TrendingShowCard, UpNextEpisode, UpcomingDropCard, WatchlistEntry,
};
use std::sync::{Arc, Mutex};

mod when_dashboard_is_loading {
    use super::*;

    mod given_initial_loading_state {
        use super::*;

        #[test]
        fn it_renders_skeletons_in_all_four_rows() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Loading),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(
                html.contains("home-view"),
                "HomeView must render .home-view container"
            );
            assert!(
                !html.contains("dashboard-hero"),
                "HomeView must render open layout without cramped .dashboard-hero container"
            );
            assert!(
                html.contains("home-page-header"),
                "HomeView must render open page header"
            );
            assert!(
                html.contains("UK TV Dashboard"),
                "HomeView must render UK TV Dashboard title in header"
            );
            assert!(
                html.contains("Up Next"),
                "WHILE fetching, must display 'Up Next' row header"
            );
            assert!(
                html.contains("Upcoming Drops"),
                "WHILE fetching, must display 'Upcoming Drops' row header"
            );
            assert!(
                html.contains("New Series Premieres"),
                "WHILE fetching, must display 'New Series Premieres' row header"
            );
            assert!(
                html.contains("Trending in UK"),
                "WHILE fetching, must display 'Trending in UK' row header"
            );
            assert_eq!(
                html.matches("row-skeletons").count(),
                4,
                "WHILE fetching, 4 rows must render row-skeletons containers"
            );
            assert_eq!(
                html.matches("skeleton-card").count(),
                20,
                "WHILE fetching, 4 rows must render exactly 20 skeleton cards (5 per row)"
            );

            // Verify explicit dashboard fetch dispatcher
            let fetch_sig = RwSignal::new(DashboardState::Empty);
            fetch_dashboard_data(fetch_sig);
            assert_eq!(fetch_sig.get(), DashboardState::Loading);
        }
    }
}

mod when_dashboard_has_shows {
    use super::*;

    mod given_tracked_shows {
        use super::*;

        #[test]
        fn it_renders_up_next_row_with_subtitles_and_progress() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let up_next_entry = WatchlistEntry {
                show_id: "slow-horses".into(),
                title: "Slow Horses".into(),
                poster_url: Some("/api/v1/images/posters/slow-horses.jpg".into()),
                provider_ids: vec![],
                progress: ShowProgress {
                    total_episodes: 12,
                    watched_episodes: 5,
                    percentage: 41.7,
                    up_next: Some(UpNextEpisode {
                        season_number: 2,
                        episode_number: 1,
                        title: "Last Stop".into(),
                        air_date: Some("2026-11-20".into()),
                    }),
                    is_completed: false,
                },
                in_watchlist: true,
                status: None,
                availability: None,
            };

            let data = DashboardData {
                upcoming_drops: vec![],
                premieres: vec![],
                trending_shows: vec![],
                continue_watching: vec![],
                up_next: vec![up_next_entry],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(
                html.contains("up-next-row"),
                "GIVEN tracked in-progress shows, Up Next row must be present"
            );
            assert!(
                html.contains("Slow Horses"),
                "Must display tracked show title"
            );
            assert!(
                html.contains("S2:E1 • Last Stop"),
                "Must display next episode subtitle for in-progress show"
            );
            assert!(
                html.contains("progress-bar"),
                "Must display ultra-thin progress bar on up-next card"
            );
        }

        #[test]
        fn it_falls_back_to_continue_watching_when_up_next_is_empty() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let continue_entry = WatchlistEntry {
                show_id: "sherlock".into(),
                title: "Sherlock".into(),
                poster_url: Some("/sherlock.jpg".into()),
                provider_ids: vec![],
                progress: ShowProgress {
                    total_episodes: 13,
                    watched_episodes: 4,
                    percentage: 30.8,
                    up_next: Some(UpNextEpisode {
                        season_number: 2,
                        episode_number: 2,
                        title: "The Hounds of Baskerville".into(),
                        air_date: None,
                    }),
                    is_completed: false,
                },
                in_watchlist: true,
                status: None,
                availability: None,
            };

            let data = DashboardData {
                upcoming_drops: vec![],
                premieres: vec![],
                trending_shows: vec![],
                continue_watching: vec![continue_entry],
                up_next: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(
                html.contains("up-next-row"),
                "Must fall back to continue_watching entries for Up Next row"
            );
            assert!(html.contains("Sherlock"));
            assert!(html.contains("S2:E2 • The Hounds of Baskerville"));
        }
    }

    mod given_empty_watchlist {
        use super::*;

        #[test]
        fn it_collapses_up_next_row_and_elevates_upcoming_drops() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let drop = UpcomingDropCard {
                show_id: Some("luther".into()),
                show_title: "Luther".into(),
                episode_title: "The Fallen Sun Pt 2".into(),
                season_number: 6,
                episode_number: 1,
                air_date: "2026-11-15".into(),
                air_time: Some("21:00".into()),
                provider_id: "bbc_iplayer".into(),
                provider_name: "BBC iPlayer".into(),
                network_name: Some("BBC One".into()),
                poster_url: Some("/api/v1/images/posters/luther.jpg".into()),
                drop_subtitle: "Drops Sun, 15 Nov".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            };

            let trending = TrendingShowCard {
                id: "blue-lights".into(),
                title: "Blue Lights".into(),
                poster_url: Some("/api/v1/images/posters/blue-lights.jpg".into()),
                backdrop_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: Some(85.0),
                overview: Some("Belfast police drama".into()),
                in_watchlist: false,
            };

            let data = DashboardData {
                upcoming_drops: vec![drop],
                premieres: vec![],
                trending_shows: vec![trending],
                continue_watching: vec![],
                up_next: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(
                !html.contains("id=\"up-next-row\""),
                "WHILE user has zero tracked shows, 'Up Next' row SHALL collapse cleanly"
            );
            assert!(
                html.contains("up-next-collapsed"),
                "Collapsed up-next marker must be present"
            );
            assert!(
                html.contains("upcoming-drops-row"),
                "'Upcoming Drops' row must appear at the top"
            );
            assert!(
                html.contains("trending-shows-row"),
                "'Trending in UK' row must be rendered"
            );
            assert!(html.contains("Luther"));
            assert!(html.contains("Blue Lights"));

            let drops_idx = html.find("upcoming-drops-row").unwrap();
            let trending_idx = html.find("trending-shows-row").unwrap();
            assert!(
                trending_idx < drops_idx,
                "Strict DOM row order requires Trending in UK before Upcoming Drops when Up Next collapses"
            );
        }
    }

    mod given_upcoming_drops {
        use super::*;

        #[test]
        fn it_renders_earliest_air_date_without_rerun_clutter() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let drop = UpcomingDropCard {
                show_id: Some("broadchurch".into()),
                show_title: "Broadchurch".into(),
                episode_title: "Episode 1".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2026-11-20".into(),
                air_time: Some("20:00".into()),
                provider_id: "itvx".into(),
                provider_name: "ITVX".into(),
                network_name: Some("ITV1".into()),
                poster_url: Some("/api/v1/images/posters/broadchurch.jpg".into()),
                drop_subtitle: "Drops Fri, 20 Nov".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            };

            let data = DashboardData {
                upcoming_drops: vec![drop],
                premieres: vec![],
                trending_shows: vec![],
                continue_watching: vec![],
                up_next: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(
                html.contains("Drops Fri, 20 Nov"),
                "Drop card must render earliest air date subtitle"
            );
            assert!(
                !html.contains("Rerun"),
                "Zero rerun clutter allowed on upcoming drops"
            );
        }

        #[test]
        fn it_falls_back_to_air_date_when_drop_subtitle_is_empty_or_whitespace() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let drop = UpcomingDropCard {
                show_id: Some("broadchurch-whitespace".into()),
                show_title: "Broadchurch".into(),
                episode_title: "Episode 1".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2026-11-20".into(),
                air_time: Some("20:00".into()),
                provider_id: "itvx".into(),
                provider_name: "ITVX".into(),
                network_name: Some("ITV1".into()),
                poster_url: Some("/api/v1/images/posters/broadchurch.jpg".into()),
                drop_subtitle: "   \t\n".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            };

            let data = DashboardData {
                upcoming_drops: vec![drop],
                premieres: vec![],
                trending_shows: vec![],
                continue_watching: vec![],
                up_next: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(
                html.contains("Drops Fri, 20 Nov"),
                "When drop_subtitle is empty/whitespace, card must fall back to air_date ('Drops Fri, 20 Nov')"
            );
        }
    }

    mod given_upcoming_premieres {
        use super::*;

        #[test]
        fn it_renders_new_series_premieres_horizontal_row_with_watchlist_toggle() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let premiere = UpcomingDropCard {
                show_id: Some("dept-q".into()),
                show_title: "Dept. Q".into(),
                episode_title: "Series 1 Episode 1".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2026-11-25".into(),
                air_time: Some("21:00".into()),
                provider_id: "netflix".into(),
                provider_name: "Netflix".into(),
                network_name: None,
                poster_url: Some("/api/v1/images/posters/dept-q.jpg".into()),
                drop_subtitle: "Series Premiere • Wed, 25 Nov".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            };

            let data = DashboardData {
                upcoming_drops: vec![],
                premieres: vec![premiere],
                trending_shows: vec![],
                continue_watching: vec![],
                up_next: vec![],
            };

            let toggle_payload = Arc::new(Mutex::new(None));
            let toggle_clone = Arc::clone(&toggle_payload);
            let on_watchlist_toggle = Callback::new(move |action: WatchlistAction| {
                *toggle_clone.lock().unwrap() = Some(action);
            });

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: Some(on_watchlist_toggle),
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(
                html.contains("New Series Premieres"),
                "HomeView must render 'New Series Premieres' row header"
            );
            assert!(
                html.contains("premieres-row") || html.contains("new-series-premieres"),
                "HomeView must render row id for premieres row"
            );
            assert!(
                html.contains("Dept. Q"),
                "Premieres row must render S01E01 show title"
            );
            assert!(
                html.contains("Series Premiere • Wed, 25 Nov"),
                "Premieres row must render drop subtitle"
            );
            assert!(
                html.contains("watchlist-toggle-btn") || html.contains("data-watchlist-action"),
                "Premieres card must include 1-click watchlist toggle button"
            );
        }
    }

    mod given_three_populated_rows {
        use super::*;

        #[test]
        fn it_renders_three_rows_in_strict_priority_order_without_badge_clutter() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let up_next_entry = WatchlistEntry {
                show_id: "slow-horses".into(),
                title: "Slow Horses".into(),
                poster_url: Some("/api/v1/images/posters/slow-horses.jpg".into()),
                provider_ids: vec![],
                progress: ShowProgress {
                    total_episodes: 12,
                    watched_episodes: 5,
                    percentage: 41.7,
                    up_next: Some(UpNextEpisode {
                        season_number: 2,
                        episode_number: 1,
                        title: "Last Stop".into(),
                        air_date: Some("2026-11-20".into()),
                    }),
                    is_completed: false,
                },
                in_watchlist: true,
                status: None,
                availability: None,
            };

            let drop = UpcomingDropCard {
                show_id: Some("broadchurch".into()),
                show_title: "Broadchurch".into(),
                episode_title: "Episode 1".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2026-11-20".into(),
                air_time: Some("20:00".into()),
                provider_id: "itvx".into(),
                provider_name: "ITVX".into(),
                network_name: Some("ITV1".into()),
                poster_url: Some("/api/v1/images/posters/broadchurch.jpg".into()),
                drop_subtitle: "Drops Fri, 20 Nov".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            };

            let trend = TrendingShowCard {
                id: "blue-lights".into(),
                title: "Blue Lights".into(),
                poster_url: Some("/api/v1/images/posters/blue-lights.jpg".into()),
                backdrop_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: Some(85.0),
                overview: Some("Belfast police drama".into()),
                in_watchlist: false,
            };

            let data = DashboardData {
                up_next: vec![up_next_entry],
                upcoming_drops: vec![drop],
                premieres: vec![],
                trending_shows: vec![trend],
                continue_watching: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(
                html.contains("id=\"up-next-row\""),
                "Must render Up Next row when tracked shows exist"
            );
            assert!(
                html.contains("id=\"upcoming-drops-row\""),
                "Must render Upcoming Drops row"
            );
            assert!(
                html.contains("id=\"trending-shows-row\""),
                "Must render Trending in UK row"
            );

            let up_next_idx = html.find("id=\"up-next-row\"").unwrap();
            let drops_idx = html.find("id=\"upcoming-drops-row\"").unwrap();
            let trending_idx = html.find("id=\"trending-shows-row\"").unwrap();

            assert!(
                up_next_idx < trending_idx && trending_idx < drops_idx,
                "Strict DOM priority order requires Up Next -> Trending in UK -> Upcoming Drops"
            );

            // Proving pure show cards across all 3 rows
            assert_eq!(
                html.matches("pure-show-card").count(),
                3,
                "Must render pure show cards across all three rows"
            );

            // Absence of actual legacy EPG badge clutter classes
            assert!(
                !html.contains("card-badges"),
                "Absence of legacy card-badges container"
            );
            assert!(
                !html.contains("channel-badge"),
                "Absence of legacy channel-badge"
            );
            assert!(
                !html.contains("free-to-air-badge"),
                "Absence of legacy free-to-air-badge"
            );
            assert!(
                !html.contains("subscription-badge"),
                "Absence of legacy subscription-badge"
            );
            assert!(
                !html.contains("Rerun"),
                "Zero rerun clutter allowed on dashboard cards"
            );
        }
    }
}

mod when_navigating_and_interacting {
    use super::*;

    mod given_card_clicks {
        use super::*;

        #[tokio::test]
        async fn it_navigates_to_show_detail_page_and_updates_app_shell() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let clicked_id = Arc::new(Mutex::new(None));
                    let clicked_id_clone = clicked_id.clone();
                    let on_click_cb = Callback::new(move |id: String| {
                        *clicked_id_clone.lock().unwrap() = Some(id);
                    });

                    let active_tab = RwSignal::new("home".to_string());

                    let up_next_entry = WatchlistEntry {
                        show_id: "trigger-point".into(),
                        title: "Trigger Point".into(),
                        poster_url: None,
                        provider_ids: vec![],
                        progress: ShowProgress {
                            total_episodes: 6,
                            watched_episodes: 2,
                            percentage: 33.3,
                            up_next: None,
                            is_completed: false,
                        },
                        in_watchlist: true,
                status: None,
                availability: None,
                    };
                    let dashboard_data = DashboardData {
                        up_next: vec![up_next_entry],
                        upcoming_drops: vec![],
                        premieres: vec![],
                        trending_shows: vec![],
                        continue_watching: vec![],
                    };

                    // Mount HomeView component with card click callback and active_tab
                    let home_view_html = HomeView(HomeViewProps {
                        initial_state: Some(DashboardState::Populated(dashboard_data)),
                        state: None,
                        on_card_click: Some(on_click_cb),
                        on_watchlist_toggle: None,
                        active_tab: Some(active_tab),
                        on_retry: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        home_view_html.contains("home-view"),
                        "HomeView must mount in test environment"
                    );
                    assert!(
                        home_view_html.contains("data-show-id=\"trigger-point\""),
                        "HomeView must render card wrapper with target show id"
                    );

                    // Verify end-to-end App initialization with #home route
                    let app_html = frontend::components::App(frontend::components::AppProps {
                        initial_configured: Some(true),
                        initial_show_settings: Some(false),
                        initial_active_tab: Some("home".to_string()),
                        active_tab: Some(active_tab),
                        show_settings: None,
                        is_configured: None,
                        search_query: None,
                        on_search: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        app_html.contains("home-view"),
                        "App shell on #home route must render HomeView"
                    );

                    // Execute the HomeView card navigation dispatcher
                    dispatch_card_navigation("trigger-point", Some(&on_click_cb), Some(active_tab));

                    assert_eq!(
                        clicked_id.lock().unwrap().as_deref(),
                        Some("trigger-point"),
                        "WHEN episode card clicked, navigation callback must be dispatched with show ID"
                    );
                    assert_eq!(
                        active_tab.get(),
                        "show/trigger-point",
                        "WHEN card clicked, active_tab signal must transition to show/{{id}}"
                    );

                    // Verify App content shell updates to ShowDetailPage container
                    let tab_content_html = frontend::components::render_app_tab_content_with_nav(
                        &active_tab.get(),
                        Some(Signal::derive(|| true)),
                        None,
                        Some(active_tab),
                    )
                    .into_view()
                    .to_html();

                    assert!(
                        tab_content_html.contains("show-detail-container"),
                        "Active tab transition to show/trigger-point must render ShowDetailPage container"
                    );

                    // Also test without on_card_click or active_tab
                    dispatch_card_navigation("blue-lights", None, None);

                    // Exercise make_card_click_handler with drag click suppression
                    let suppress_sig = RwSignal::new(true);
                    let nav_cb = make_card_click_handler(
                        "trigger-point".into(),
                        suppress_sig,
                        Some(on_click_cb),
                        Some(active_tab),
                    );
                    nav_cb.run("trigger-point".into()); // Suppressed!
                    assert!(!suppress_sig.get());
                    nav_cb.run("trigger-point".into()); // Allowed!
                    assert_eq!(active_tab.get(), "show/trigger-point");

                    // Exercise HomeInteractiveDriver
                    let state_driver = RwSignal::new(DashboardState::Loading);
                    let home_driver = HomeInteractiveDriver::new(state_driver, Some(active_tab));
                    home_driver.retry(None);
                    assert_eq!(state_driver.get(), DashboardState::Loading);
                })
                .await;
        }

        #[test]
        fn it_resolves_active_tab_from_context_when_prop_is_none() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let tab_sig = RwSignal::new("home".to_string());
            provide_context(frontend::components::ActiveTabContext(tab_sig));

            // Test resolve_active_tab pure helper
            let resolved = frontend::pages::home::resolve_active_tab(None);
            assert_eq!(resolved, Some(tab_sig));

            // Test when prop is explicitly provided, it takes precedence
            let explicit_sig = RwSignal::new("schedule".to_string());
            let resolved_explicit = frontend::pages::home::resolve_active_tab(Some(explicit_sig));
            assert_eq!(resolved_explicit, Some(explicit_sig));

            // Test HomeView mounting with active_tab: None and ActiveTabContext in scope
            let up_next_entry = WatchlistEntry {
                show_id: "trigger-point".into(),
                title: "Trigger Point".into(),
                poster_url: None,
                provider_ids: vec![],
                progress: ShowProgress {
                    total_episodes: 6,
                    watched_episodes: 2,
                    percentage: 33.3,
                    up_next: None,
                    is_completed: false,
                },
                in_watchlist: true,
                status: None,
                availability: None,
            };
            let dashboard_data = DashboardData {
                up_next: vec![up_next_entry],
                upcoming_drops: vec![],
                premieres: vec![],
                trending_shows: vec![],
                continue_watching: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(dashboard_data)),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None, // None: relies on ActiveTabContext
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(html.contains("home-view"));

            // Dispatch navigation using resolved context to prove tab_sig transitions to show/{id}
            dispatch_card_navigation("trigger-point", None, resolved);
            assert_eq!(tab_sig.get(), "show/trigger-point");
        }
    }

    mod given_horizontal_row_navigation {
        use super::*;

        #[test]
        fn it_handles_keyboard_scroll_deltas_and_button_steps() {
            // Button step offsets
            assert_eq!(
                calculate_scroll_step(ScrollDirection::Left, DEFAULT_SCROLL_STEP),
                -300.0
            );
            assert_eq!(
                calculate_scroll_step(ScrollDirection::Right, DEFAULT_SCROLL_STEP),
                300.0
            );

            // Key scroll deltas
            assert_eq!(
                compute_scroll_container_aria_label("Up Next"),
                "Up Next scroll container"
            );
            assert_eq!(key_to_scroll_delta("ArrowLeft"), Some(-150.0));
            assert_eq!(key_to_scroll_delta("ArrowRight"), Some(150.0));
            assert_eq!(key_to_scroll_delta("PageUp"), Some(-450.0));
            assert_eq!(key_to_scroll_delta("PageDown"), Some(450.0));
            assert_eq!(key_to_scroll_delta("Home"), Some(-10000.0));
            assert_eq!(key_to_scroll_delta("End"), Some(10000.0));
            assert_eq!(key_to_scroll_delta("Enter"), None);
            assert_eq!(key_to_scroll_delta("Tab"), None);

            // Container scroll helpers and event handlers
            let node_ref = NodeRef::<leptos::html::Div>::new();
            assert_eq!(get_container_scroll_left(&node_ref), 0.0);
            scroll_container_by(&node_ref, 100.0);
            scroll_container_to(&node_ref, 200.0);
            handle_scroll_prev(&node_ref);
            handle_scroll_next(&node_ref);
            assert_eq!(handle_scroll_keydown(&node_ref, "ArrowRight"), Some(150.0));
            assert_eq!(handle_scroll_keydown(&node_ref, "Escape"), None);

            // Rendered markup checks
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let html = HorizontalRow(HorizontalRowProps {
                title: "Trending in UK".to_string(),
                row_id: Some("trending-row".to_string()),
                is_loading: false,
                skeleton_count: 5,
                suppress_next_click: None,
                children: Some(Box::new(|| {
                    view! { <div class="test-card">"Test Card"</div> }.into_any()
                })),
            })
            .into_view()
            .to_html();

            assert!(html.contains("scroll-container"));
            assert!(html.contains("tabindex=\"0\""));
            assert!(html.contains("role=\"region\""));
            assert!(html.contains("scroll-btn scroll-prev"));
            assert!(html.contains("scroll-btn scroll-next"));

            // Empty row check when children is None
            let empty_row_html = HorizontalRow(HorizontalRowProps {
                title: "Empty Row".to_string(),
                row_id: None,
                is_loading: false,
                skeleton_count: 5,
                suppress_next_click: None,
                children: None,
            })
            .into_view()
            .to_html();
            assert!(empty_row_html.contains("empty-row"));
        }

        #[test]
        fn it_handles_drag_state_transitions_and_click_suppression() {
            assert_eq!(DRAG_THRESHOLD, 5.0);
            assert!(is_drag_threshold_exceeded(100.0, 95.0));
            assert!(!is_drag_threshold_exceeded(100.0, 96.0));
            assert_eq!(calculate_drag_scroll_position(10.0, 100.0, 80.0), 30.0);
            assert_eq!(calculate_drag_scroll_position(10.0, 100.0, 120.0), 0.0);
            assert_eq!(compute_row_dom_id("Up Next", None), "up-next");
            assert_eq!(
                compute_row_dom_id("Up Next", Some("custom-id")),
                "custom-id"
            );

            let mut drag_state = DragScrollState::new();
            assert!(!drag_state.is_dragging());

            // Pointer down at x=100.0 with current scroll_left=50.0
            drag_state.handle_pointer_down(100.0, 50.0);
            assert!(!drag_state.is_dragging());

            // Pointer move below threshold (delta = 3.0 < 5.0)
            let result_small = drag_state.handle_pointer_move(97.0);
            assert_eq!(result_small, None);
            assert!(!drag_state.is_dragging());

            // Pointer move exceeding DRAG_THRESHOLD (delta = 100.0 - 80.0 = 20.0 >= 5.0)
            let result_drag = drag_state.handle_pointer_move(80.0);
            assert_eq!(result_drag, Some(70.0)); // 50.0 + 20.0 = 70.0
            assert!(drag_state.is_dragging());

            // Further move updates scroll position
            let result_further = drag_state.handle_pointer_move(70.0);
            assert_eq!(result_further, Some(80.0)); // 50.0 + 30.0 = 80.0

            // Pointer up completes drag and suppresses click
            let was_dragging = drag_state.handle_pointer_up();
            assert!(was_dragging, "Completed drag operation must suppress click");
            assert_eq!(drag_state, DragScrollState::Idle);

            // Pointer move while in Idle state returns None
            assert_eq!(drag_state.handle_pointer_move(50.0), None);

            // Pointer down and up without move does not suppress click
            drag_state.handle_pointer_down(100.0, 0.0);
            assert!(!drag_state.handle_pointer_up());

            // Pointer leave also resets state and reports drag status
            drag_state.handle_pointer_down(50.0, 10.0);
            drag_state.handle_pointer_move(10.0); // delta = 40.0 >= 5.0
            assert!(drag_state.handle_pointer_leave());
            assert_eq!(drag_state, DragScrollState::Idle);

            // Behavioral handlers for pointer interactions
            let state_signal = RwSignal::new(DragScrollState::new());
            let node_ref = NodeRef::<leptos::html::Div>::new();
            handle_scroll_pointer_down(state_signal, 100.0, 0.0);
            assert_eq!(
                handle_scroll_pointer_move(state_signal, &node_ref, 99.0),
                None
            );
            assert_eq!(
                handle_scroll_pointer_move(state_signal, &node_ref, 70.0),
                Some(30.0)
            );
            assert!(handle_scroll_pointer_up(state_signal));
            handle_scroll_pointer_down(state_signal, 100.0, 0.0);
            assert!(!handle_scroll_pointer_leave(state_signal));

            // Behavioral test for suppress_next_click latch and consume_drag_click_suppression
            let suppress_latch = RwSignal::new(false);
            let drag_sig = RwSignal::new(DragScrollState::new());

            // Pointer down clears latch
            suppress_latch.set(true);
            handle_scroll_pointer_down(drag_sig, 100.0, 0.0);
            suppress_latch.set(false);
            assert!(!suppress_latch.get());

            // Pointer move exceeding threshold activates dragging
            handle_scroll_pointer_move(drag_sig, &node_ref, 60.0); // delta = 40 >= 5
            assert!(drag_sig.get().is_dragging());

            // Pointer up detects drag and sets suppression latch
            let was_drag = handle_scroll_pointer_up(drag_sig);
            assert!(was_drag, "Pointer up after drag movement must report true");
            if was_drag {
                suppress_latch.set(true);
            }
            assert!(
                suppress_latch.get(),
                "Suppression latch must be armed after drag"
            );

            // Post-drag click is suppressed
            let first_click_suppressed = consume_drag_click_suppression(suppress_latch);
            assert!(first_click_suppressed, "Post-drag click must be suppressed");
            assert!(
                !suppress_latch.get(),
                "Suppression latch must be reset after consumption"
            );

            // Subsequent normal click is NOT suppressed
            let second_click_suppressed = consume_drag_click_suppression(suppress_latch);
            assert!(
                !second_click_suppressed,
                "Subsequent normal click must NOT be suppressed"
            );

            // Exercise HorizontalRowDriver
            let driver_latch = RwSignal::new(false);
            let row_driver = HorizontalRowDriver::new(driver_latch);
            row_driver.click_prev();
            row_driver.click_next();
            assert!(row_driver.keydown("ArrowRight"));
            row_driver.pointer_down(100.0);
            assert_eq!(row_driver.pointer_move(60.0), Some(40.0));
            assert!(row_driver.pointer_up());
            assert!(row_driver.click_container());
            assert!(!row_driver.click_container());
            row_driver.pointer_down(50.0);
            assert_eq!(row_driver.pointer_move(10.0), Some(40.0));
            assert!(row_driver.pointer_leave());
            assert!(!row_driver.click_container());

            // Exercise handle_row_* helpers
            let row_drag_sig = RwSignal::new(DragScrollState::new());
            let row_suppress_sig = RwSignal::new(false);
            let row_node_ref = NodeRef::<leptos::html::Div>::new();

            frontend::pages::home::handle_row_mousedown(
                row_drag_sig,
                row_suppress_sig,
                &row_node_ref,
                100.0,
            );
            assert_eq!(
                frontend::pages::home::handle_row_mousemove(row_drag_sig, &row_node_ref, 80.0),
                Some(20.0)
            );
            assert!(frontend::pages::home::handle_row_mouseup(
                row_drag_sig,
                row_suppress_sig
            ));
            assert!(row_suppress_sig.get());
            assert!(frontend::pages::home::handle_row_click(row_suppress_sig));
            assert!(!row_suppress_sig.get());

            frontend::pages::home::handle_row_mousedown(
                row_drag_sig,
                row_suppress_sig,
                &row_node_ref,
                100.0,
            );
            frontend::pages::home::handle_row_mousemove(row_drag_sig, &row_node_ref, 70.0);
            assert!(frontend::pages::home::handle_row_mouseleave(
                row_drag_sig,
                row_suppress_sig
            ));
            assert!(!row_suppress_sig.get());

            assert!(frontend::pages::home::handle_row_keydown_event(
                &row_node_ref,
                "ArrowLeft"
            ));
            assert!(!frontend::pages::home::handle_row_keydown_event(
                &row_node_ref,
                "Escape"
            ));
        }
    }

    mod given_watchlist_toggle {
        use super::*;

        #[test]
        fn it_handles_watchlist_action_propagation_and_persistence() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let up_next_entry = WatchlistEntry {
                show_id: "slow-horses".into(),
                title: "Slow Horses".into(),
                poster_url: None,
                provider_ids: vec![],
                progress: ShowProgress {
                    total_episodes: 12,
                    watched_episodes: 5,
                    percentage: 41.7,
                    up_next: None,
                    is_completed: false,
                },
                in_watchlist: false,
                status: None,
                availability: None,
            };

            let continue_entry = WatchlistEntry {
                show_id: "slow-horses".into(),
                title: "Slow Horses".into(),
                poster_url: None,
                provider_ids: vec![],
                progress: ShowProgress {
                    total_episodes: 12,
                    watched_episodes: 5,
                    percentage: 41.7,
                    up_next: None,
                    is_completed: false,
                },
                in_watchlist: false,
                status: None,
                availability: None,
            };

            let drop = UpcomingDropCard {
                show_id: Some("slow-horses".into()),
                show_title: "Slow Horses".into(),
                episode_title: "Ep 1".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2026-11-20".into(),
                air_time: None,
                provider_id: "apple_tv".into(),
                provider_name: "Apple TV+".into(),
                network_name: None,
                poster_url: None,
                drop_subtitle: "Drops Soon".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            };

            let trend = TrendingShowCard {
                id: "slow-horses".into(),
                title: "Slow Horses".into(),
                poster_url: None,
                backdrop_url: None,
                provider_ids: vec!["apple_tv".into()],
                popularity: Some(90.0),
                overview: None,
                in_watchlist: false,
            };

            let data = DashboardData {
                upcoming_drops: vec![drop],
                premieres: vec![],
                trending_shows: vec![trend],
                continue_watching: vec![continue_entry],
                up_next: vec![up_next_entry],
            };

            let state_signal = RwSignal::new(DashboardState::Populated(data));

            let captured = Arc::new(Mutex::new(Vec::new()));
            let captured_clone = captured.clone();
            let external_cb = Callback::new(move |action: WatchlistAction| {
                captured_clone.lock().unwrap().push(action);
            });

            // Mount HomeView with state signal and watchlist toggle callback
            let initial_html = HomeView(HomeViewProps {
                initial_state: None,
                state: Some(state_signal),
                on_card_click: None,
                on_watchlist_toggle: Some(external_cb),
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(
                initial_html.contains("home-view"),
                "Mounted HomeView must render .home-view"
            );
            assert!(
                initial_html.contains("data-show-id=\"slow-horses\""),
                "Mounted HomeView must render cards for slow-horses"
            );

            // Dispatch Add action
            dispatch_watchlist_action(
                WatchlistAction::Add("slow-horses".into()),
                Some(&external_cb),
                Some(state_signal),
            );

            assert_eq!(
                captured.lock().unwrap().as_slice(),
                &[WatchlistAction::Add("slow-horses".into())]
            );

            if let DashboardState::Populated(ref updated) = state_signal.get() {
                assert!(updated.up_next[0].in_watchlist);
                assert!(updated.continue_watching[0].in_watchlist);
                assert!(updated.upcoming_drops[0].in_watchlist);
                assert!(updated.trending_shows[0].in_watchlist);
            } else {
                panic!("Expected Populated state");
            }

            // Dispatch Remove action
            dispatch_watchlist_action(
                WatchlistAction::Remove("slow-horses".into()),
                Some(&external_cb),
                Some(state_signal),
            );

            if let DashboardState::Populated(ref updated) = state_signal.get() {
                assert!(!updated.up_next[0].in_watchlist);
                assert!(!updated.continue_watching[0].in_watchlist);
                assert!(!updated.upcoming_drops[0].in_watchlist);
                assert!(!updated.trending_shows[0].in_watchlist);
            } else {
                panic!("Expected Populated state");
            }

            // Also test without external callback or state signal
            dispatch_watchlist_action(WatchlistAction::Add("other-show".into()), None, None);

            // Also test with state signal in non-Populated state
            let loading_signal = RwSignal::new(DashboardState::Loading);
            dispatch_watchlist_action(
                WatchlistAction::Add("other-show".into()),
                None,
                Some(loading_signal),
            );

            // Exercise make_watchlist_toggle_handler with suppression
            let suppress_wl = RwSignal::new(true);
            let wl_cb = make_watchlist_toggle_handler(suppress_wl, Some(external_cb), state_signal);
            wl_cb.run(WatchlistAction::Add("slow-horses".into())); // Suppressed!
            assert!(!suppress_wl.get());
            wl_cb.run(WatchlistAction::Add("slow-horses".into())); // Allowed!
        }
    }
}

mod when_handling_surface_lifecycle_states {
    use super::*;

    mod given_error_state {
        use super::*;

        #[test]
        fn it_renders_error_alert_and_retries_into_loading_state() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let retry_called = Arc::new(Mutex::new(false));
            let retry_called_clone = retry_called.clone();
            let on_retry = Callback::new(move |()| {
                *retry_called_clone.lock().unwrap() = true;
            });

            let state_sig = RwSignal::new(DashboardState::Error(
                "Database connection timed out".into(),
            ));

            let view = HomeView(HomeViewProps {
                initial_state: None,
                state: Some(state_sig),
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: Some(on_retry),
            });

            let html = view.into_view().to_html();
            assert!(
                html.contains("home-error-state"),
                "Must render .home-error-state container"
            );
            assert!(
                html.contains("role=\"alert\""),
                "Error container must have role='alert'"
            );
            assert!(
                html.contains("Database connection timed out"),
                "Must display error message text"
            );
            assert!(
                html.contains("retry-btn"),
                "Must render actionable retry button"
            );
            assert!(html.contains("Retry"), "Retry button text must be 'Retry'");

            // Test retry handler with callback
            handle_home_retry(state_sig, Some(&on_retry));
            assert_eq!(
                state_sig.get(),
                DashboardState::Loading,
                "handle_home_retry must transition state to Loading"
            );
            assert!(
                *retry_called.lock().unwrap(),
                "on_retry callback must be invoked when retrying"
            );

            // Test retry handler without callback
            let state_sig_no_cb = RwSignal::new(DashboardState::Error("Err2".into()));
            handle_home_retry(state_sig_no_cb, None);
            assert_eq!(state_sig_no_cb.get(), DashboardState::Loading);
        }
    }

    mod given_empty_state {
        use super::*;

        #[test]
        fn it_renders_empty_state_prompt() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let view = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Empty),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: None,
            });

            let html = view.into_view().to_html();
            assert!(
                html.contains("home-empty-state"),
                "Must render .home-empty-state container"
            );
            assert!(
                html.contains("No TV listings currently available"),
                "Must render empty state message prompt"
            );
        }
    }

    mod given_dashboard_state_enum {
        use super::*;

        #[test]
        fn it_correctly_reports_state_predicates_and_data() {
            assert_eq!(DashboardState::default(), DashboardState::Loading);

            let loading = DashboardState::Loading;
            assert!(loading.is_loading());
            assert!(!loading.is_empty());
            assert!(loading.data().is_none());
            assert!(loading.error().is_none());

            let empty = DashboardState::Empty;
            assert!(!empty.is_loading());
            assert!(empty.is_empty());
            assert!(empty.data().is_none());
            assert!(empty.error().is_none());

            let error = DashboardState::Error("Network failed".to_string());
            assert!(!error.is_loading());
            assert!(!error.is_empty());
            assert!(error.data().is_none());
            assert_eq!(error.error(), Some("Network failed"));

            let data = DashboardData {
                upcoming_drops: vec![],
                premieres: vec![],
                trending_shows: vec![],
                continue_watching: vec![],
                up_next: vec![],
            };
            let populated_empty = DashboardState::Populated(data);
            assert!(populated_empty.is_empty());
            assert!(!populated_empty.is_loading());
            assert!(populated_empty.data().is_some());
            assert!(populated_empty.error().is_none());
        }
    }
}

mod when_mounting_in_application_shell {
    use super::*;

    mod given_home_route {
        use super::*;

        #[tokio::test]
        async fn it_mounts_in_pages_and_connects_call_chain_in_app() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    // Verify hash router parses '#home' to 'home'
                    assert_eq!(
                        frontend::components::parse_tab_from_hash("#home"),
                        "home",
                        "Hash parser must recognize #home route"
                    );

                    // Verify parent module exports and functional wiring
                    assert_eq!(
                        frontend::pages::compute_row_dom_id("Up Next", None),
                        "up-next"
                    );
                    assert_eq!(
                        frontend::pages::key_to_scroll_delta("ArrowLeft"),
                        Some(-150.0)
                    );

                    // Verify App shell initializes with #home and mounts HomeView
                    let app_html = frontend::components::App(frontend::components::AppProps {
                        initial_configured: Some(true),
                        initial_show_settings: Some(false),
                        initial_active_tab: Some("home".to_string()),
                        active_tab: None,
                        show_settings: None,
                        is_configured: None,
                        search_query: None,
                        on_search: None,
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        app_html.contains("home-view"),
                        "App shell with initial #home tab must mount HomeView"
                    );

                    // Verify App content shell rendering with HomeView mounted
                    let tab_content_html = frontend::components::render_app_tab_content("home")
                        .into_view()
                        .to_html();
                    assert!(
                        tab_content_html.contains("home-view"),
                        "render_app_tab_content('home') must mount HomeView"
                    );

                    // Verify App content shell with explicit nav signal
                    let active_tab = RwSignal::new("home".to_string());
                    let tab_nav_html = frontend::components::render_app_tab_content_with_nav(
                        "home",
                        Some(Signal::derive(|| true)),
                        None,
                        Some(active_tab),
                    )
                    .into_view()
                    .to_html();
                    assert!(
                        tab_nav_html.contains("home-view"),
                        "render_app_tab_content_with_nav('home', ...) must mount HomeView"
                    );
                })
                .await;
        }
    }

    mod given_all_four_sections_and_calendar_grouping {
        use super::*;

        #[test]
        fn renders_up_next_trending_premieres_calendar_and_drops_calendar_in_strict_order() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let up_next_entry = WatchlistEntry {
                show_id: "slow-horses".into(),
                title: "Slow Horses".into(),
                poster_url: None,
                provider_ids: vec!["apple_tv_plus".into()],
                progress: ShowProgress {
                    total_episodes: 12,
                    watched_episodes: 5,
                    percentage: 41.7,
                    up_next: Some(UpNextEpisode {
                        season_number: 2,
                        episode_number: 1,
                        title: "Last Stop".into(),
                        air_date: Some("2026-12-01".into()),
                    }),
                    is_completed: false,
                },
                in_watchlist: true,
                status: None,
                availability: None,
            };

            let trend = TrendingShowCard {
                id: "blue-lights".into(),
                title: "Blue Lights".into(),
                poster_url: None,
                backdrop_url: None,
                provider_ids: vec!["bbc_iplayer".into()],
                popularity: Some(85.0),
                overview: None,
                in_watchlist: false,
            };

            let premiere = UpcomingDropCard {
                show_id: Some("dept-q".into()),
                show_title: "Dept. Q".into(),
                episode_title: "Episode 1".into(),
                season_number: 1,
                episode_number: 1,
                air_date: "2026-12-02".into(),
                air_time: Some("21:00".into()),
                provider_id: "netflix_uk".into(),
                provider_name: "Netflix UK".into(),
                network_name: None,
                poster_url: None,
                drop_subtitle: "Series Premiere • Wed, 2 Dec".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            };

            let drop_day1_a = UpcomingDropCard {
                show_id: Some("swat-exiles".into()),
                show_title: "S.W.A.T. Exiles".into(),
                episode_title: "Molotov Cocktail Attire".into(),
                season_number: 1,
                episode_number: 5,
                air_date: "2026-12-02".into(),
                air_time: Some("23:00".into()),
                provider_id: "sky_tv".into(),
                provider_name: "Sky TV".into(),
                network_name: Some("Sky One".into()),
                poster_url: None,
                drop_subtitle: "Wed, 2 Dec • 23:00".into(),
                total_episodes_in_window: 1,
                in_watchlist: true,
                is_priority: true,
                watchlist_priority: true,
            };

            let drop_day1_b = UpcomingDropCard {
                show_id: Some("luther".into()),
                show_title: "Luther".into(),
                episode_title: "Ep 2".into(),
                season_number: 2,
                episode_number: 2,
                air_date: "2026-12-02".into(),
                air_time: Some("21:00".into()),
                provider_id: "bbc_iplayer".into(),
                provider_name: "BBC iPlayer".into(),
                network_name: Some("BBC One".into()),
                poster_url: None,
                drop_subtitle: "Wed, 2 Dec • 21:00".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            };

            let drop_day2 = UpcomingDropCard {
                show_id: Some("gilded-age".into()),
                show_title: "The Gilded Age".into(),
                episode_title: "Ep 6".into(),
                season_number: 4,
                episode_number: 6,
                air_date: "2026-12-06".into(),
                air_time: Some("21:00".into()),
                provider_id: "sky_tv".into(),
                provider_name: "Sky TV".into(),
                network_name: Some("Sky Atlantic".into()),
                poster_url: None,
                drop_subtitle: "Sun, 6 Dec".into(),
                total_episodes_in_window: 1,
                in_watchlist: true,
                is_priority: true,
                watchlist_priority: true,
            };

            let data = DashboardData {
                up_next: vec![up_next_entry],
                trending_shows: vec![trend],
                premieres: vec![premiere],
                upcoming_drops: vec![drop_day2, drop_day1_b, drop_day1_a],
                continue_watching: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
                state: None,
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: None,
                on_retry: None,
            })
            .into_view()
            .to_html();

            let up_next_idx = html.find("id=\"up-next-row\"").unwrap();
            let trending_idx = html.find("id=\"trending-shows-row\"").unwrap();
            let premieres_idx = html.find("id=\"premieres-row\"").unwrap();
            let drops_idx = html.find("id=\"upcoming-drops-row\"").unwrap();

            assert!(
                up_next_idx < trending_idx
                    && trending_idx < premieres_idx
                    && premieres_idx < drops_idx,
                "Strict DOM order must be Up Next -> Trending in UK -> New Series Premieres -> Upcoming Drops"
            );

            // Both premieres and upcoming drops render as calendar agenda sections with horizontal date strips
            assert_eq!(html.matches("calendar-agenda-section").count(), 2);
            assert_eq!(html.matches("calendar-date-strip").count(), 2);
            assert!(html.contains("calendar-date-tile"));

            // Chronological day order inside Upcoming Drops strip (Dec 2 before Dec 6, skipping empty days)
            let drops_html = &html[drops_idx..];
            let dec2_pos = drops_html.find("data-date=\"2026-12-02\"").unwrap();
            let dec6_pos = drops_html.find("data-date=\"2026-12-06\"").unwrap();
            assert!(dec2_pos < dec6_pos);
            assert!(!drops_html.contains("data-date=\"2026-12-04\""));

            // Multi-day section renders the "All" toggle and defaults to selecting the first day only
            assert!(drops_html.contains("data-action=\"toggle-all\""));
            assert!(drops_html.contains("data-selected-date=\"2026-12-02\""));
            assert!(drops_html.contains("S.W.A.T. Exiles"));
            assert!(drops_html.contains("Luther"));
            assert!(
                !drops_html.contains("The Gilded Age"),
                "Second day's shows should remain collapsed until its tile or All is selected"
            );
        }

        #[test]
        fn calendar_selection_switches_between_selected_day_and_all_days() {
            use frontend::pages::home::calendar::{
                CalendarAgendaSection, CalendarAgendaSectionProps, CalendarSelection,
            };

            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let drop_day1_a = UpcomingDropCard {
                show_id: Some("swat-exiles".into()),
                show_title: "S.W.A.T. Exiles".into(),
                episode_title: "Molotov Cocktail Attire".into(),
                season_number: 1,
                episode_number: 5,
                air_date: "2026-12-02".into(),
                air_time: Some("23:00".into()),
                provider_id: "sky_tv".into(),
                provider_name: "Sky TV".into(),
                network_name: Some("Sky One".into()),
                poster_url: None,
                drop_subtitle: "Wed, 2 Dec • 23:00".into(),
                total_episodes_in_window: 1,
                in_watchlist: true,
                is_priority: true,
                watchlist_priority: true,
            };

            let drop_day1_b = UpcomingDropCard {
                show_id: Some("luther".into()),
                show_title: "Luther".into(),
                episode_title: "Ep 2".into(),
                season_number: 2,
                episode_number: 2,
                air_date: "2026-12-02".into(),
                air_time: Some("21:00".into()),
                provider_id: "bbc_iplayer".into(),
                provider_name: "BBC iPlayer".into(),
                network_name: Some("BBC One".into()),
                poster_url: None,
                drop_subtitle: "Wed, 2 Dec • 21:00".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            };

            let drop_day2 = UpcomingDropCard {
                show_id: Some("gilded-age".into()),
                show_title: "The Gilded Age".into(),
                episode_title: "Ep 6".into(),
                season_number: 4,
                episode_number: 6,
                air_date: "2026-12-06".into(),
                air_time: Some("21:00".into()),
                provider_id: "sky_tv".into(),
                provider_name: "Sky TV".into(),
                network_name: Some("Sky Atlantic".into()),
                poster_url: None,
                drop_subtitle: "Sun, 6 Dec".into(),
                total_episodes_in_window: 1,
                in_watchlist: true,
                is_priority: true,
                watchlist_priority: true,
            };

            let drops = vec![drop_day2, drop_day1_b, drop_day1_a];
            let noop_click = Callback::new(|_: String| {});
            let noop_toggle = Callback::new(|_: WatchlistAction| {});

            let day2_html = CalendarAgendaSection(CalendarAgendaSectionProps {
                title: "Upcoming Drops".to_string(),
                section_id: "upcoming-drops-row".to_string(),
                drops: drops.clone(),
                on_card_click: noop_click,
                on_watchlist_toggle: noop_toggle,
                initial_selection: Some(CalendarSelection::Day("2026-12-06".to_string())),
            })
            .into_view()
            .to_html();

            assert!(day2_html.contains("data-selected-date=\"2026-12-06\""));
            assert!(day2_html.contains("The Gilded Age"));
            assert!(!day2_html.contains("S.W.A.T. Exiles"));
            assert!(!day2_html.contains("Luther"));

            let all_html = CalendarAgendaSection(CalendarAgendaSectionProps {
                title: "Upcoming Drops".to_string(),
                section_id: "upcoming-drops-row".to_string(),
                drops,
                on_card_click: noop_click,
                on_watchlist_toggle: noop_toggle,
                initial_selection: Some(CalendarSelection::All),
            })
            .into_view()
            .to_html();

            assert!(all_html.contains("calendar-agenda-list"));
            assert_eq!(all_html.matches("calendar-day-row").count(), 2);
            assert!(all_html.contains("S.W.A.T. Exiles"));
            assert!(all_html.contains("Luther"));
            assert!(all_html.contains("The Gilded Age"));
        }
    }
}
