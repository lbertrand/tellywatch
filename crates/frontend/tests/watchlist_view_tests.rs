use frontend::components::render_app_tab_content;
use frontend::components::watchlist::{
    handle_reset_progress, sort_watchlist_entries, WatchlistView, WatchlistViewProps,
};
use leptos::prelude::*;
use shared::models::{ShowProgress, UpNextEpisode, WatchlistEntry};
use std::sync::{Arc, Mutex};

#[test]
fn test_empty_watchlist_renders_calm_empty_state_with_watchlist_container() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![]),
        on_reset_progress: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("watchlist-container"),
        "WatchlistView must preserve .watchlist-container root class"
    );
    assert!(
        html.contains("Your Watchlist is Empty"),
        "Empty watchlist must render 'Your Watchlist is Empty'"
    );
    assert!(
        html.contains("watchlist-empty-state"),
        "Must render .watchlist-empty-state container"
    );
}

#[test]
fn test_render_app_tab_content_mounts_watchlist_view_at_watchlist_route() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = render_app_tab_content("watchlist").into_view().to_html();
    assert!(
        html.contains("watchlist-container"),
        "render_app_tab_content('watchlist') must mount WatchlistView with .watchlist-container"
    );
    assert!(
        html.contains("Your Watchlist"),
        "Watchlist hero must render 'Your Watchlist'"
    );
    assert!(
        html.contains("skeleton-grid"),
        "WHILE fetching without initial data, must render skeleton grid"
    );
}

#[test]
fn test_populated_watchlist_sorts_in_progress_shows_first() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let unstarted_show = WatchlistEntry {
        show_id: "show-unstarted".into(),
        title: "Broadchurch".into(),
        poster_url: Some("/api/v1/images/posters/broadchurch.jpg".into()),
        progress: ShowProgress {
            total_episodes: 24,
            watched_episodes: 0,
            percentage: 0.0,
            up_next: Some(UpNextEpisode {
                season_number: 1,
                episode_number: 1,
                title: "Episode 1".into(),
                air_date: None,
            }),
            is_completed: false,
        },
        in_watchlist: true,
    };

    let in_progress_show = WatchlistEntry {
        show_id: "show-in-progress".into(),
        title: "Slow Horses".into(),
        poster_url: Some("/api/v1/images/posters/slow_horses.jpg".into()),
        progress: ShowProgress {
            total_episodes: 18,
            watched_episodes: 6,
            percentage: 33.3,
            up_next: Some(UpNextEpisode {
                season_number: 2,
                episode_number: 1,
                title: "Last Stop".into(),
                air_date: None,
            }),
            is_completed: false,
        },
        in_watchlist: true,
    };

    let completed_show = WatchlistEntry {
        show_id: "show-completed".into(),
        title: "Happy Valley".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 18,
            watched_episodes: 18,
            percentage: 100.0,
            up_next: None,
            is_completed: true,
        },
        in_watchlist: true,
    };

    let mut entries = vec![
        unstarted_show.clone(),
        completed_show.clone(),
        in_progress_show.clone(),
    ];
    sort_watchlist_entries(&mut entries);

    // In-progress must be first
    assert_eq!(entries[0].show_id, "show-in-progress");
    assert_eq!(entries[1].show_id, "show-unstarted");
    assert_eq!(entries[2].show_id, "show-completed");

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![unstarted_show, in_progress_show]),
        on_reset_progress: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(html.contains("watchlist-container"));
    assert!(html.contains("Slow Horses"));
    assert!(html.contains("Broadchurch"));
    assert!(html.contains("pure-show-card"));
    assert!(html.contains("card-progress-bar"));
    assert!(html.contains("S2 E1 Next"));
}

#[test]
fn test_reset_progress_dispatches_action() {
    let captured = Arc::new(Mutex::new(None));
    let captured_clone = captured.clone();
    let on_reset = Callback::new(move |id: String| {
        *captured_clone.lock().unwrap() = Some(id);
    });

    let handled = handle_reset_progress("show-slow-horses", Some(&on_reset));
    assert!(handled);
    assert_eq!(
        *captured.lock().unwrap(),
        Some("show-slow-horses".to_string())
    );
}

#[test]
fn test_handle_reset_progress_returns_false_when_callback_none() {
    let handled = handle_reset_progress("show-slow-horses", None);
    assert!(!handled);
}

#[test]
fn test_watchlist_skeleton_grid_renders_expected_skeletons() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    use frontend::components::watchlist::{WatchlistSkeletonGrid, WatchlistSkeletonGridProps};
    let html = WatchlistSkeletonGrid(WatchlistSkeletonGridProps { count: 3 })
        .into_view()
        .to_html();

    assert!(html.contains("watchlist-grid"));
    assert!(html.contains("skeleton-grid"));
    assert!(html.contains("aria-busy=\"true\""));
}

#[test]
fn test_sort_watchlist_entries_alphabetical_tie_breaker_and_case_insensitive() {
    let mut entries = vec![
        WatchlistEntry {
            show_id: "show-z".into(),
            title: "Zulu".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 10,
                watched_episodes: 3,
                percentage: 30.0,
                up_next: None,
                is_completed: false,
            },
            in_watchlist: true,
        },
        WatchlistEntry {
            show_id: "show-a".into(),
            title: "alpha".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 10,
                watched_episodes: 2,
                percentage: 20.0,
                up_next: None,
                is_completed: false,
            },
            in_watchlist: true,
        },
        WatchlistEntry {
            show_id: "show-b".into(),
            title: "Bravo".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 10,
                watched_episodes: 0,
                percentage: 0.0,
                up_next: None,
                is_completed: false,
            },
            in_watchlist: true,
        },
    ];

    sort_watchlist_entries(&mut entries);

    // In-progress: "alpha", then "Zulu". Unstarted: "Bravo".
    assert_eq!(entries[0].title, "alpha");
    assert_eq!(entries[1].title, "Zulu");
    assert_eq!(entries[2].title, "Bravo");
}

#[test]
fn test_watchlist_card_item_renders_card_and_action_buttons() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    use frontend::components::watchlist::{WatchlistCardItem, WatchlistCardItemProps};

    let entry = WatchlistEntry {
        show_id: "slow-horses".into(),
        title: "Slow Horses".into(),
        poster_url: Some("/api/v1/images/posters/slow_horses.jpg".into()),
        progress: ShowProgress {
            total_episodes: 12,
            watched_episodes: 0,
            percentage: 0.0,
            up_next: Some(UpNextEpisode {
                season_number: 1,
                episode_number: 1,
                title: "Episode 1".into(),
                air_date: None,
            }),
            is_completed: false,
        },
        in_watchlist: true,
    };

    let html = WatchlistCardItem(WatchlistCardItemProps {
        entry,
        on_reset_progress: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(html.contains("watchlist-card-wrapper"));
    assert!(html.contains("data-show-id=\"slow-horses\""));
    assert!(html.contains("btn-reset-progress"));
    assert!(html.contains("btn-mark-season-watched"));
    assert!(html.contains("Mark S1 Watched"));
}
