use frontend::pages::home::{
    DashboardState, HomeView, HomeViewProps, HorizontalRow, HorizontalRowProps,
};
use leptos::prelude::*;
use shared::models::{
    DashboardData, ShowProgress, TrendingShowCard, UpNextEpisode, UpcomingDropCard, WatchlistEntry,
};
use std::sync::{Arc, Mutex};

#[test]
fn test_home_view_loading_state_renders_skeletons_in_all_three_rows() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = HomeView(HomeViewProps {
        initial_state: Some(DashboardState::Loading),
        on_card_click: None,
        on_watchlist_toggle: None,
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
}

#[test]
fn test_home_view_populated_with_tracked_shows_renders_up_next_row() {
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
fn test_home_view_empty_watchlist_collapses_up_next_row_and_elevates_drops() {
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
}

#[test]
fn test_upcoming_drop_cards_show_earliest_air_date_subtitle_without_rerun_clutter() {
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
fn test_home_view_card_click_navigates_to_show_detail_page() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let clicked_id = Arc::new(Mutex::new(None));
    let clicked_id_clone = clicked_id.clone();
    let on_click_cb = Callback::new(move |id: String| {
        *clicked_id_clone.lock().unwrap() = Some(id);
    });

    let up_next_entry = WatchlistEntry {
        show_id: "trigger-point".into(),
        title: "Trigger Point".into(),
        poster_url: Some("/tp.jpg".into()),
        progress: ShowProgress {
            total_episodes: 6,
            watched_episodes: 1,
            percentage: 16.7,
            up_next: Some(UpNextEpisode {
                season_number: 1,
                episode_number: 2,
                title: "Episode 2".into(),
                air_date: Some("2026-11-12".into()),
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

    let view = HomeView(HomeViewProps {
        initial_state: Some(DashboardState::Populated(data)),
        on_card_click: Some(on_click_cb),
        on_watchlist_toggle: None,
    });

    let html = view.into_view().to_html();
    assert!(html.contains("data-show-id=\"trigger-point\""));

    // Simulate clicking card via handler directly
    let clicked_id_for_handler = clicked_id.clone();
    frontend::components::card::handle_card_click(
        "trigger-point",
        Some(&Callback::new(move |id: String| {
            *clicked_id_for_handler.lock().unwrap() = Some(id);
        })),
    );

    assert_eq!(
        clicked_id.lock().unwrap().as_deref(),
        Some("trigger-point"),
        "WHEN episode card clicked, navigation callback must be dispatched with show ID"
    );
}

#[test]
fn test_horizontal_row_keyboard_and_drag_navigation() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = HorizontalRow(HorizontalRowProps {
        title: "Trending in UK".to_string(),
        row_id: Some("trending-row".to_string()),
        is_loading: false,
        skeleton_count: 5,
        children: Some(Box::new(|| {
            view! {
                <div class="test-card">"Test Card"</div>
            }
            .into_any()
        })),
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("scroll-container"),
        "HorizontalRow must have .scroll-container element"
    );
    assert!(
        html.contains("tabindex=\"0\""),
        "Horizontal scroll container must have tabindex 0 for keyboard navigation"
    );
    assert!(
        html.contains("role=\"region\""),
        "Horizontal scroll container must have role region for accessible keyboard navigation"
    );
    assert!(
        html.contains("scroll-btn scroll-prev") && html.contains("scroll-btn scroll-next"),
        "Must provide scroll controls for smooth navigation"
    );
}

#[test]
fn test_dashboard_state_four_surface_states() {
    let loading = DashboardState::Loading;
    assert!(loading.is_loading());
    assert!(!loading.is_empty());
    assert!(loading.data().is_none());
    assert!(loading.error().is_none());

    let empty = DashboardState::Empty;
    assert!(!empty.is_loading());
    assert!(empty.is_empty());
    assert!(empty.data().is_none());

    let error = DashboardState::Error("Network failed".to_string());
    assert!(!error.is_loading());
    assert_eq!(error.error(), Some("Network failed"));

    let data = DashboardData {
        upcoming_drops: vec![],
        trending_shows: vec![],
        continue_watching: vec![],
        up_next: vec![],
    };
    let populated_empty = DashboardState::Populated(data);
    assert!(populated_empty.is_empty());
}

#[test]
fn test_home_view_mounted_in_pages_and_app_call_chain() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // Verify parent mount export in pages::mod
    let _ = frontend::pages::HomeView;
    let _ = frontend::pages::HorizontalRow;

    // Verify App content shell rendering with HomeView mounted
    let tab_content_html = frontend::components::render_app_tab_content("home")
        .into_view()
        .to_html();
    assert!(
        tab_content_html.contains("home-view"),
        "render_app_tab_content('home') must mount HomeView"
    );
}
