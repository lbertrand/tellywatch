use frontend::components::card::WatchlistAction;
use frontend::pages::home::{
    calculate_drag_scroll_position, calculate_scroll_step, compute_row_dom_id,
    compute_scroll_container_aria_label, dispatch_card_navigation, dispatch_watchlist_action,
    fetch_dashboard_data, get_container_scroll_left, handle_home_retry, handle_scroll_keydown,
    handle_scroll_next, handle_scroll_pointer_down, handle_scroll_pointer_leave,
    handle_scroll_pointer_move, handle_scroll_pointer_up, handle_scroll_prev,
    is_drag_threshold_exceeded, key_to_scroll_delta, scroll_container_by, scroll_container_to,
    DashboardState, DragScrollState, HomeView, HomeViewProps, HorizontalRow, HorizontalRowProps,
    ScrollDirection, DEFAULT_SCROLL_STEP, DRAG_THRESHOLD,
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
        fn it_renders_skeletons_in_all_three_rows() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Loading),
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
                html.contains("Up Next"),
                "WHILE fetching, must display 'Up Next' row header"
            );
            assert!(
                html.contains("Upcoming Drops"),
                "WHILE fetching, must display 'Upcoming Drops' row header"
            );
            assert!(
                html.contains("Trending in UK"),
                "WHILE fetching, must display 'Trending in UK' row header"
            );
            assert!(
                html.contains("skeleton-card"),
                "WHILE fetching, all rows must contain skeleton cards"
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
            };

            let data = DashboardData {
                upcoming_drops: vec![],
                trending_shows: vec![],
                continue_watching: vec![],
                up_next: vec![up_next_entry],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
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
            };

            let data = DashboardData {
                upcoming_drops: vec![],
                trending_shows: vec![],
                continue_watching: vec![continue_entry],
                up_next: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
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
                trending_shows: vec![trending],
                continue_watching: vec![],
                up_next: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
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
                drops_idx < trending_idx,
                "Strict DOM row order requires Upcoming Drops before Trending in UK when Up Next collapses"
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
                trending_shows: vec![],
                continue_watching: vec![],
                up_next: vec![],
            };

            let html = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Populated(data)),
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
    }
}

mod when_navigating_and_interacting {
    use super::*;

    mod given_card_clicks {
        use super::*;

        #[test]
        fn it_navigates_to_show_detail_page_and_updates_app_shell() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let clicked_id = Arc::new(Mutex::new(None));
            let clicked_id_clone = clicked_id.clone();
            let on_click_cb = Callback::new(move |id: String| {
                *clicked_id_clone.lock().unwrap() = Some(id);
            });

            let active_tab = RwSignal::new("home".to_string());

            // Directly execute the HomeView card navigation dispatcher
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

            assert_eq!(ScrollDirection::Left, ScrollDirection::Left);
            assert_ne!(ScrollDirection::Left, ScrollDirection::Right);
            assert_eq!(format!("{:?}", ScrollDirection::Left), "Left");

            let mut drag_state = DragScrollState::new();
            assert_eq!(drag_state, DragScrollState::Idle);
            assert_eq!(DragScrollState::default(), DragScrollState::Idle);
            assert_eq!(format!("{:?}", drag_state), "Idle");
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
                progress: ShowProgress {
                    total_episodes: 12,
                    watched_episodes: 5,
                    percentage: 41.7,
                    up_next: None,
                    is_completed: false,
                },
                in_watchlist: false,
            };

            let continue_entry = WatchlistEntry {
                show_id: "slow-horses".into(),
                title: "Slow Horses".into(),
                poster_url: None,
                progress: ShowProgress {
                    total_episodes: 12,
                    watched_episodes: 5,
                    percentage: 41.7,
                    up_next: None,
                    is_completed: false,
                },
                in_watchlist: false,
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

            let view = HomeView(HomeViewProps {
                initial_state: Some(DashboardState::Error(
                    "Database connection timed out".into(),
                )),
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
            let state_sig = RwSignal::new(DashboardState::Error("Err".into()));
            let retry_cb_called = Arc::new(Mutex::new(false));
            let cb_clone = retry_cb_called.clone();
            let cb = Callback::new(move |()| {
                *cb_clone.lock().unwrap() = true;
            });
            handle_home_retry(state_sig, Some(&cb));
            assert_eq!(state_sig.get(), DashboardState::Loading);
            assert!(*retry_cb_called.lock().unwrap());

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

        #[test]
        fn it_mounts_in_pages_and_connects_call_chain_in_app() {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // Verify parent mount exports in pages::mod
            let _ = frontend::pages::HomeView;
            let _ = frontend::pages::HorizontalRow;
            let _ = frontend::pages::dispatch_card_navigation;
            let _ = frontend::pages::dispatch_watchlist_action;
            let _ = frontend::pages::handle_home_retry;
            let _ = frontend::pages::handle_scroll_prev;
            let _ = frontend::pages::handle_scroll_next;
            let _ = frontend::pages::handle_scroll_keydown;
            let _ = frontend::pages::handle_scroll_pointer_down;
            let _ = frontend::pages::handle_scroll_pointer_move;
            let _ = frontend::pages::handle_scroll_pointer_up;
            let _ = frontend::pages::handle_scroll_pointer_leave;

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
        }
    }
}
