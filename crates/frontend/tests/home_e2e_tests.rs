//! End-to-end integration tests and capstone walkthrough for the living Home dashboard,
//! shell mounting, and legacy EPG decommissioning (Closed Loop).

use any_spawner::Executor;
use frontend::components::header::handle_tab_navigation;
use frontend::components::{render_app_tab_content_with_nav, App, AppProps};
use frontend::pages::home::{
    apply_episode_watched_optimistic, DashboardState, HomeView, HomeViewProps,
};
use leptos::prelude::*;
use shared::models::{
    DashboardData, ShowProgress, UpNextEpisode, UpcomingDropCard, WatchlistEntry,
};
use std::time::Instant;

fn init_test_runtime() {
    let _ = Executor::init_tokio();
}

fn sample_dashboard_data() -> DashboardData {
    DashboardData {
        upcoming_drops: vec![UpcomingDropCard {
            show_id: Some("doc-who".to_string()),
            show_title: "Doctor Who".to_string(),
            episode_title: "Space Babies".to_string(),
            season_number: 14,
            episode_number: 1,
            air_date: "2026-11-10".to_string(),
            air_time: Some("19:00".to_string()),
            provider_id: "bbc_iplayer".to_string(),
            provider_name: "BBC iPlayer".to_string(),
            network_name: Some("BBC One".to_string()),
            poster_url: Some("/images/doctor_who.jpg".to_string()),
            drop_subtitle: "Drops Nov 10".to_string(),
            total_episodes_in_window: 1,
            in_watchlist: true,
            is_priority: false,
            watchlist_priority: false,
        }],
        premieres: vec![],
        trending_shows: vec![],
        continue_watching: vec![],
        up_next: vec![WatchlistEntry {
            show_id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            poster_url: Some("/images/slow_horses.jpg".to_string()),
            provider_ids: vec![],
            progress: ShowProgress {
                total_episodes: 12,
                watched_episodes: 0,
                percentage: 0.0,
                up_next: Some(UpNextEpisode {
                    season_number: 1,
                    episode_number: 1,
                    title: "Failure's Contagious".to_string(),
                    air_date: Some("2022-04-01".to_string()),
                }),
                is_completed: false,
            },
            in_watchlist: true,
            status: None,
            availability: None,
        }],
    }
}

#[tokio::test]
async fn test_app_launch_renders_home_view_as_primary_root_and_no_splash_hero_exists() {
    init_test_runtime();
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // GIVEN application launch with default route (no initial tab specified)
            let html = App(AppProps {
                initial_configured: Some(true),
                initial_show_settings: Some(false),
                initial_active_tab: None,
                active_tab: None,
                show_settings: None,
                is_configured: None,
                search_query: None,
                on_search: None,
            })
            .into_view()
            .to_html();

            // THEN HomeView SHALL render as the primary root view
            assert!(
                html.contains("home-view"),
                "Root launch must mount HomeView container"
            );
            assert!(
                html.contains("UK TV Dashboard"),
                "Root launch must render UK TV Dashboard aria-label"
            );
            assert!(
                html.contains("Up Next"),
                "Root launch must render Up Next row heading"
            );
            assert!(
                html.contains("Upcoming Drops"),
                "Root launch must render Upcoming Drops row heading"
            );
            assert!(
                html.contains("Trending in UK"),
                "Root launch must render Trending in UK row heading"
            );

            // AND zero marketing splash hero elements exist
            assert!(
                !html.contains("Track UK TV Without Compromise"),
                "Marketing splash hero heading must NOT exist in root view"
            );
            assert!(
                !html.contains("welcome-hero"),
                "Legacy welcome-hero container must NOT exist in root view"
            );
        })
        .await;
}

#[tokio::test]
async fn test_app_shell_eradicates_schedule_view_linear_epg_and_header_has_home_active() {
    init_test_runtime();
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let html = App(AppProps {
                initial_configured: Some(true),
                initial_show_settings: Some(false),
                initial_active_tab: None,
                active_tab: None,
                show_settings: None,
                is_configured: None,
                search_query: None,
                on_search: None,
            })
            .into_view()
            .to_html();

            // THEN zero legacy EPG elements exist in DOM
            assert!(
                !html.contains("schedule-container"),
                "ScheduleView container must be eradicated from shell"
            );
            assert!(
                !html.contains("schedule-grid"),
                "ScheduleView grid must be eradicated from shell"
            );
            assert!(
                !html.contains("schedule-hero"),
                "ScheduleView hero must be eradicated from shell"
            );
            assert!(
                !html.contains("href=\"#schedule\""),
                "Schedule nav tab must NOT exist in header"
            );

            // AND Header navigation renders [Home] as active tab
            assert!(
                html.contains("href=\"#home\" class=\"nav-tab active\""),
                "Header must render [Home] tab as active"
            );
            assert!(
                html.contains("href=\"#watchlist\""),
                "Header must render [Watchlist] tab"
            );
        })
        .await;
}

#[tokio::test]
async fn test_header_nav_provides_persistent_access_to_home_dashboard_from_any_view() {
    init_test_runtime();
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let active_tab = RwSignal::new("shows/slow-horses".to_string());
            let emitted = RwSignal::new(String::new());
            let on_tab_select = Callback::new(move |t: String| emitted.set(t));

            // GIVEN user currently on show detail page
            let html_show =
                render_app_tab_content_with_nav(&active_tab.get(), None, None, Some(active_tab))
                    .into_view()
                    .to_html();
            assert!(html_show.contains("show-detail-container"));

            // WHEN user clicks [Home] navigation tab
            handle_tab_navigation("home", Some(active_tab), Some(on_tab_select));

            // THEN active tab signal updates to "home"
            assert_eq!(active_tab.get(), "home");
            assert_eq!(emitted.get(), "home");

            // AND rendering active tab displays HomeView dashboard
            let html_home =
                render_app_tab_content_with_nav(&active_tab.get(), None, None, Some(active_tab))
                    .into_view()
                    .to_html();
            assert!(html_home.contains("home-view"));
            assert!(html_home.contains("UK TV Dashboard"));
        })
        .await;
}

#[test]
fn test_marking_episode_complete_updates_up_next_optimistically_under_16ms_without_reload() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let initial_data = sample_dashboard_data();
    let state_signal = RwSignal::new(DashboardState::Populated(initial_data));

    // Verify initial state: Slow Horses S1 E1
    if let DashboardState::Populated(ref data) = state_signal.get() {
        let up_next = data.up_next[0].progress.up_next.as_ref().unwrap();
        assert_eq!(up_next.season_number, 1);
        assert_eq!(up_next.episode_number, 1);
        assert_eq!(data.up_next[0].progress.watched_episodes, 0);
    } else {
        panic!("Expected populated state");
    }

    // WHEN an episode is marked watched anywhere in the app
    let start = Instant::now();
    apply_episode_watched_optimistic(state_signal, "slow-horses", 1, 1, true);
    let duration = start.elapsed();

    // THEN the update SHALL execute optimistically in under 16ms
    assert!(
        duration.as_millis() < 16,
        "Optimistic episode watch update must complete under 16ms, took {:?}",
        duration
    );

    // AND the Up Next row on the Home dashboard displays the next episode immediately without reload
    if let DashboardState::Populated(ref data) = state_signal.get() {
        let up_next = data.up_next[0].progress.up_next.as_ref().unwrap();
        assert_eq!(
            up_next.season_number, 1,
            "Season number should remain season 1"
        );
        assert_eq!(
            up_next.episode_number, 2,
            "Episode number should increment to episode 2"
        );
        assert_eq!(
            data.up_next[0].progress.watched_episodes, 1,
            "Watched episodes counter must increment to 1"
        );
    } else {
        panic!("Expected populated state after optimistic update");
    }
}

#[tokio::test]
async fn test_closed_loop_capstone_walkthrough_home_to_show_detail_to_watch_and_back() {
    init_test_runtime();
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            // 1. Initial Launch: App Shell mounts HomeView as root
            let active_tab = RwSignal::new("home".to_string());
            let dashboard_state = RwSignal::new(DashboardState::Populated(sample_dashboard_data()));

            let home_html = HomeView(HomeViewProps {
                initial_state: None,
                state: Some(dashboard_state),
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: Some(active_tab),
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(home_html.contains("home-view"));
            assert!(home_html.contains("Slow Horses"));
            assert!(home_html.contains("S1:E1"));
            assert!(home_html.contains("Available Now"));

            // 2. User navigates to show detail for slow-horses
            active_tab.set("show/slow-horses".to_string());
            assert_eq!(active_tab.get(), "show/slow-horses");

            // 3. User marks Episode 1 as watched
            apply_episode_watched_optimistic(dashboard_state, "slow-horses", 1, 1, true);

            // 4. User navigates back to Home tab via persistent header
            handle_tab_navigation("home", Some(active_tab), None);
            assert_eq!(active_tab.get(), "home");

            // 5. Re-rendering HomeView immediately displays next episode (S1 E2) without reload
            let updated_home_html = HomeView(HomeViewProps {
                initial_state: None,
                state: Some(dashboard_state),
                on_card_click: None,
                on_watchlist_toggle: None,
                active_tab: Some(active_tab),
                on_retry: None,
            })
            .into_view()
            .to_html();

            assert!(updated_home_html.contains("home-view"));
            assert!(updated_home_html.contains("Slow Horses"));
            assert!(
                updated_home_html.contains("S1:E2"),
                "Home dashboard must immediately reflect S1:E2 without reload"
            );
            assert!(updated_home_html.contains("Available Now"));
        })
        .await;
}
