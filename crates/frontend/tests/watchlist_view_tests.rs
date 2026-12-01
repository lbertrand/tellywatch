use frontend::components::render_app_tab_content;
use frontend::components::watchlist::{
    execute_watchlist_untick, filter_and_sort_watchlist_entries, sort_watchlist_entries,
    WatchlistCardItem, WatchlistCardItemProps, WatchlistFilterMode, WatchlistSearchFilterControls,
    WatchlistSearchFilterControlsProps, WatchlistSortOrder, WatchlistView, WatchlistViewProps,
};
use leptos::prelude::*;
use shared::models::{EpisodeRecord, ShowProgress, UpNextEpisode, WatchedEpisode, WatchlistEntry};
use std::sync::{Arc, Mutex};

#[test]
fn test_empty_watchlist_renders_calm_empty_state_with_watchlist_container() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![]),
        initial_query: None,
        initial_filter: None,
        initial_sort: None,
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
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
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
                air_date: Some("2023-01-01".into()),
            }),
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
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
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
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
        initial_query: None,
        initial_filter: None,
        initial_sort: None,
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
    assert!(html.contains("S2:E1 • Last Stop"));
    assert!(html.contains("Available Now"));
}

#[test]
fn test_watchlist_card_renders_uk_date_unconfirmed_badge_when_air_date_is_none() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let entry = WatchlistEntry {
        show_id: "murdoch-1".into(),
        title: "Murdoch Mysteries".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 294,
            watched_episodes: 290,
            percentage: 98.6,
            up_next: Some(UpNextEpisode {
                season_number: 20,
                episode_number: 1,
                title: "Episode 1".into(),
                air_date: None,
            }),
            is_completed: false,
        },
        provider_ids: vec!["sky_tv".into()],
        in_watchlist: true,
        status: Some("Returning Series".into()),
        availability: None,
    };

    let html = WatchlistCardItem(WatchlistCardItemProps {
        entry,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(html.contains("Murdoch Mysteries"));
    assert!(html.contains("S20:E1 • Episode 1"));
    assert!(html.contains("UK Date Unconfirmed"));
    assert!(!html.contains("Available Now"));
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
            provider_ids: vec![],
            in_watchlist: true,
            status: None,
            availability: None,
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
            provider_ids: vec![],
            in_watchlist: true,
            status: None,
            availability: None,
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
            provider_ids: vec![],
            in_watchlist: true,
            status: None,
            availability: None,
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
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let html = WatchlistCardItem(WatchlistCardItemProps {
        entry,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(html.contains("watchlist-card-wrapper"));
    assert!(html.contains("data-show-id=\"slow-horses\""));
    assert!(html.contains("pure-show-card"));
    assert!(html.contains("watchlist-toggle-btn"));
}

#[test]
fn test_watchlist_view_renders_compact_header_without_oversized_hero_banner() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![]),
        initial_query: None,
        initial_filter: None,
        initial_sort: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("watchlist-header") || html.contains("watchlist-title-row"),
        "Must render compact watchlist header / title row"
    );
    assert!(
        html.contains("Your Watchlist"),
        "Must render title Your Watchlist"
    );
    assert!(
        !html.contains("watchlist-hero-content"),
        "Must NOT render oversized watchlist-hero-content"
    );
    assert!(
        !html.contains("hero-subtitle"),
        "Must NOT render oversized hero-subtitle in compact header"
    );
}

#[test]
fn test_execute_watchlist_untick_removes_show_and_dispatches_remove_action() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    use frontend::components::card::WatchlistAction;
    use frontend::components::watchlist::execute_watchlist_untick;

    let entries = vec![
        WatchlistEntry {
            show_id: "show-1".into(),
            title: "Show One".into(),
            poster_url: None,
            progress: ShowProgress::default(),
            provider_ids: vec![],
            in_watchlist: true,
            status: None,
            availability: None,
        },
        WatchlistEntry {
            show_id: "show-2".into(),
            title: "Show Two".into(),
            poster_url: None,
            progress: ShowProgress::default(),
            provider_ids: vec![],
            in_watchlist: true,
            status: None,
            availability: None,
        },
    ];

    let entries_signal = RwSignal::new(entries);
    let captured_action = Arc::new(Mutex::new(None));
    let captured_clone = captured_action.clone();
    let on_toggle = Callback::new(move |action: WatchlistAction| {
        *captured_clone.lock().unwrap() = Some(action);
    });

    let removed = execute_watchlist_untick(entries_signal, "show-1", Some(&on_toggle));
    assert!(removed, "Must report successful removal");
    assert_eq!(entries_signal.with(|list| list.len()), 1);
    assert_eq!(
        entries_signal.with(|list| list[0].show_id.clone()),
        "show-2"
    );
    assert_eq!(
        *captured_action.lock().unwrap(),
        Some(WatchlistAction::Remove("show-1".to_string()))
    );
}

#[test]
fn test_watchlist_view_untick_transitions_to_empty_state_when_last_show_removed() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let entry = WatchlistEntry {
        show_id: "show-sole".into(),
        title: "Sole Show".into(),
        poster_url: None,
        progress: ShowProgress::default(),
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let entries_signal = RwSignal::new(vec![entry]);
    assert_eq!(entries_signal.with(|l| l.len()), 1);

    let removed = execute_watchlist_untick(entries_signal, "show-sole", None);
    assert!(removed);
    assert_eq!(entries_signal.with(|l| l.len()), 0);
}

#[test]
fn test_execute_watchlist_untick_returns_false_for_nonexistent_show() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let entries = vec![WatchlistEntry {
        show_id: "show-1".into(),
        title: "Show One".into(),
        poster_url: None,
        progress: ShowProgress::default(),
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    }];
    let entries_signal = RwSignal::new(entries);
    let removed = execute_watchlist_untick(entries_signal, "nonexistent", None);
    assert!(!removed);
    assert_eq!(entries_signal.with(|l| l.len()), 1);
}

#[test]
fn test_watchlist_view_renders_returning_series_with_upcoming_drop_subtitle() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let episodes = vec![
        EpisodeRecord {
            show_id: "show-slow-horses".into(),
            season_number: 1,
            episode_number: 1,
            name: "Episode 1".into(),
            air_date: Some("2022-04-01".into()),
            overview: None,
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-slow-horses".into(),
            season_number: 1,
            episode_number: 2,
            name: "Episode 2".into(),
            air_date: Some("2022-04-08".into()),
            overview: None,
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-slow-horses".into(),
            season_number: 2,
            episode_number: 1,
            name: "Episode 1".into(),
            air_date: Some("2099-11-20".into()),
            overview: None,
            ..Default::default()
        },
    ];
    let watched = vec![
        WatchedEpisode {
            season_number: 1,
            episode_number: 1,
            watched_at: 1000,
        },
        WatchedEpisode {
            season_number: 1,
            episode_number: 2,
            watched_at: 2000,
        },
    ];
    let progress = engine::pure::UpNextEngine::calculate_progress(&episodes, &watched);

    let returning_entry = WatchlistEntry {
        show_id: "show-slow-horses".into(),
        title: "Slow Horses".into(),
        poster_url: Some("/api/v1/images/posters/slow_horses.jpg".into()),
        progress,
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![returning_entry]),
        initial_query: None,
        initial_filter: None,
        initial_sort: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("Drops Fri, 20 Nov"),
        "WatchlistView must render PureShowCard with upcoming drop subtitle for returning series: {}",
        html
    );
    assert!(
        html.contains("Slow Horses"),
        "WatchlistView must render show title"
    );
}

#[test]
fn test_watchlist_view_renders_in_progress_series_with_past_air_date_without_drops_subtitle() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let episodes = vec![
        EpisodeRecord {
            show_id: "show-slow-horses".into(),
            season_number: 1,
            episode_number: 1,
            name: "Episode 1".into(),
            air_date: Some("2022-04-01".into()),
            overview: None,
            ..Default::default()
        },
        EpisodeRecord {
            show_id: "show-slow-horses".into(),
            season_number: 1,
            episode_number: 2,
            name: "Episode 2".into(),
            air_date: Some("2022-04-08".into()),
            overview: None,
            ..Default::default()
        },
    ];
    let watched = vec![WatchedEpisode {
        season_number: 1,
        episode_number: 1,
        watched_at: 1000,
    }];
    let progress = engine::pure::UpNextEngine::calculate_progress(&episodes, &watched);

    let in_progress_entry = WatchlistEntry {
        show_id: "show-slow-horses".into(),
        title: "Slow Horses".into(),
        poster_url: Some("/api/v1/images/posters/slow_horses.jpg".into()),
        progress,
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![in_progress_entry]),
        initial_query: None,
        initial_filter: None,
        initial_sort: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("S1:E2 • Episode 2"),
        "WatchlistView must render episode subtitle for in-progress series with past air date: {}",
        html
    );
    assert!(
        !html.contains("Drops "),
        "WatchlistView must NOT render 'Drops ' subtitle for past air date: {}",
        html
    );
    assert!(
        html.contains("Slow Horses"),
        "WatchlistView must render show title"
    );
}

#[test]
fn test_filter_and_sort_instant_search_query() {
    let entries = vec![
        WatchlistEntry {
            show_id: "show-1".into(),
            title: "Broadchurch".into(),
            poster_url: None,
            progress: ShowProgress::default(),
            provider_ids: vec![],
            in_watchlist: true,
            status: None,
            availability: None,
        },
        WatchlistEntry {
            show_id: "show-2".into(),
            title: "Slow Horses".into(),
            poster_url: None,
            progress: ShowProgress::default(),
            provider_ids: vec![],
            in_watchlist: true,
            status: None,
            availability: None,
        },
        WatchlistEntry {
            show_id: "show-3".into(),
            title: "Doctor Who".into(),
            poster_url: None,
            progress: ShowProgress::default(),
            provider_ids: vec![],
            in_watchlist: true,
            status: None,
            availability: None,
        },
    ];

    let result = filter_and_sort_watchlist_entries(
        &entries,
        "horses",
        WatchlistFilterMode::All,
        WatchlistSortOrder::Title,
    );

    assert_eq!(result.len(), 1);
    assert_eq!(result[0].title, "Slow Horses");

    let empty_search = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::All,
        WatchlistSortOrder::Title,
    );
    assert_eq!(empty_search.len(), 3);
}

#[test]
fn test_filter_and_sort_filter_pills_all_modes() {
    let unstarted = WatchlistEntry {
        show_id: "show-unstarted".into(),
        title: "Broadchurch".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 10,
            watched_episodes: 0,
            percentage: 0.0,
            up_next: None,
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: Some("Returning Series".into()),
        availability: None,
    };
    let in_progress = WatchlistEntry {
        show_id: "show-in-progress".into(),
        title: "Slow Horses".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 10,
            watched_episodes: 4,
            percentage: 40.0,
            up_next: None,
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: Some("Returning Series".into()),
        availability: None,
    };
    let completed = WatchlistEntry {
        show_id: "show-completed".into(),
        title: "Happy Valley".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 10,
            watched_episodes: 10,
            percentage: 100.0,
            up_next: None,
            is_completed: true,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: Some("Ended".into()),
        availability: None,
    };

    let entries = vec![unstarted.clone(), in_progress.clone(), completed.clone()];

    // All
    let all = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::All,
        WatchlistSortOrder::Title,
    );
    assert_eq!(all.len(), 3);

    // Ongoing
    let ongoing = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::Ongoing,
        WatchlistSortOrder::Title,
    );
    assert_eq!(ongoing.len(), 2);
    assert_eq!(ongoing[0].show_id, "show-unstarted");
    assert_eq!(ongoing[1].show_id, "show-in-progress");

    // Ended
    let ended = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::Ended,
        WatchlistSortOrder::Title,
    );
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].show_id, "show-completed");

    // InProgress
    let prog = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::InProgress,
        WatchlistSortOrder::Title,
    );
    assert_eq!(prog.len(), 1);
    assert_eq!(prog[0].show_id, "show-in-progress");

    // Unstarted
    let un = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::Unstarted,
        WatchlistSortOrder::Title,
    );
    assert_eq!(un.len(), 1);
    assert_eq!(un[0].show_id, "show-unstarted");

    // Completed
    let comp = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::Completed,
        WatchlistSortOrder::Title,
    );
    assert_eq!(comp.len(), 1);
    assert_eq!(comp[0].show_id, "show-completed");
}

#[test]
fn test_filter_and_sort_multi_sort_orders() {
    let show_a = WatchlistEntry {
        show_id: "show-a".into(),
        title: "Doctor Who".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 10,
            watched_episodes: 2,
            percentage: 20.0,
            up_next: Some(UpNextEpisode {
                season_number: 1,
                episode_number: 3,
                title: "Ep 3".into(),
                air_date: Some("2026-12-25".into()),
            }),
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };
    let show_b = WatchlistEntry {
        show_id: "show-b".into(),
        title: "Slow Horses".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 10,
            watched_episodes: 8,
            percentage: 80.0,
            up_next: Some(UpNextEpisode {
                season_number: 2,
                episode_number: 1,
                title: "Ep 1".into(),
                air_date: Some("2026-11-20".into()),
            }),
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };
    let show_c = WatchlistEntry {
        show_id: "show-c".into(),
        title: "Broadchurch".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 10,
            watched_episodes: 0,
            percentage: 0.0,
            up_next: None,
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let entries = vec![show_a.clone(), show_b.clone(), show_c.clone()];

    // Title sort: Broadchurch, Doctor Who, Slow Horses
    let by_title = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::All,
        WatchlistSortOrder::Title,
    );
    assert_eq!(by_title[0].title, "Broadchurch");
    assert_eq!(by_title[1].title, "Doctor Who");
    assert_eq!(by_title[2].title, "Slow Horses");

    // Progress sort descending: Slow Horses (80%), Doctor Who (20%), Broadchurch (0%)
    let by_progress = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::All,
        WatchlistSortOrder::ProgressPercentage,
    );
    assert_eq!(by_progress[0].title, "Slow Horses");
    assert_eq!(by_progress[1].title, "Doctor Who");
    assert_eq!(by_progress[2].title, "Broadchurch");

    // NextAirDate sort: Slow Horses (2026-11-20), Doctor Who (2026-12-25), Broadchurch (None)
    let by_air = filter_and_sort_watchlist_entries(
        &entries,
        "",
        WatchlistFilterMode::All,
        WatchlistSortOrder::NextAirDate,
    );
    assert_eq!(by_air[0].title, "Slow Horses");
    assert_eq!(by_air[1].title, "Doctor Who");
    assert_eq!(by_air[2].title, "Broadchurch");
}

#[test]
fn test_watchlist_view_renders_search_filter_sort_controls() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let entry = WatchlistEntry {
        show_id: "show-1".into(),
        title: "Slow Horses".into(),
        poster_url: None,
        progress: ShowProgress::default(),
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![entry]),
        initial_query: None,
        initial_filter: None,
        initial_sort: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("watchlist-controls-panel"),
        "Must render .watchlist-controls-panel"
    );
    assert!(
        html.contains("watchlist-search-input"),
        "Must render .watchlist-search-input"
    );
    assert!(
        html.contains("watchlist-pills-bar"),
        "Must render single-line .watchlist-pills-bar container"
    );
    assert!(
        html.contains("watchlist-filter-pills"),
        "Must render .watchlist-filter-pills"
    );
    assert!(
        html.contains("In Progress"),
        "Must render In Progress filter pill"
    );
    assert!(
        html.contains("watchlist-count-badge"),
        "Must render .watchlist-count-badge"
    );
}

#[test]
fn test_watchlist_view_zero_matches_renders_reset_query_state() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let entry = WatchlistEntry {
        show_id: "show-1".into(),
        title: "Slow Horses".into(),
        poster_url: None,
        progress: ShowProgress::default(),
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![entry]),
        initial_query: Some("nonexistent-show-xyz".to_string()),
        initial_filter: Some(WatchlistFilterMode::All),
        initial_sort: Some(WatchlistSortOrder::Title),
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("watchlist-no-matches"),
        "Zero matches state must render .watchlist-no-matches container: {}",
        html
    );
    assert!(
        html.contains("No matching shows found"),
        "Must render 'No matching shows found' empty title: {}",
        html
    );
    assert!(
        html.contains("No shows match your search query or filter selection."),
        "Must render empty description: {}",
        html
    );
    assert!(
        html.contains("watchlist-reset-query-btn"),
        "Must render .watchlist-reset-query-btn action button: {}",
        html
    );
    assert!(
        html.contains("Reset Search &amp; Filters") || html.contains("Reset Search & Filters"),
        "Must render 'Reset Search & Filters' button text: {}",
        html
    );
    assert!(
        !html.contains("data-show-id=\"show-1\""),
        "Must NOT render non-matching card in zero-match state: {}",
        html
    );
    assert!(
        html.contains("0 of 1 shows"),
        "Must render filtered count badge reflecting zero matches: {}",
        html
    );
}

#[test]
fn test_watchlist_view_search_query_filters_rendered_cards_in_dom() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let slow_horses = WatchlistEntry {
        show_id: "show-slow-horses".into(),
        title: "Slow Horses".into(),
        poster_url: None,
        progress: ShowProgress::default(),
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };
    let broadchurch = WatchlistEntry {
        show_id: "show-broadchurch".into(),
        title: "Broadchurch".into(),
        poster_url: None,
        progress: ShowProgress::default(),
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![slow_horses, broadchurch]),
        initial_query: Some("Horses".to_string()),
        initial_filter: Some(WatchlistFilterMode::All),
        initial_sort: Some(WatchlistSortOrder::Title),
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("Slow Horses"),
        "Must render matching show title in DOM"
    );
    assert!(
        html.contains("data-show-id=\"show-slow-horses\""),
        "Must render matching card element"
    );
    assert!(
        !html.contains("Broadchurch"),
        "Must filter out non-matching show from DOM"
    );
    assert!(
        !html.contains("data-show-id=\"show-broadchurch\""),
        "Must filter out non-matching card element from DOM"
    );
    assert!(
        html.contains("1 of 2 shows"),
        "Count badge must reflect filtered count (1 of 2 shows)"
    );
}

#[test]
fn test_watchlist_view_filter_pills_filter_rendered_cards_in_dom() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let in_progress = WatchlistEntry {
        show_id: "show-in-progress".into(),
        title: "Slow Horses".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 12,
            watched_episodes: 4,
            percentage: 33.3,
            up_next: None,
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };
    let unstarted = WatchlistEntry {
        show_id: "show-unstarted".into(),
        title: "Broadchurch".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 24,
            watched_episodes: 0,
            percentage: 0.0,
            up_next: None,
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };
    let completed = WatchlistEntry {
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
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    // Filter InProgress: only Slow Horses in DOM
    let html_in_progress = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![
            in_progress.clone(),
            unstarted.clone(),
            completed.clone(),
        ]),
        initial_query: None,
        initial_filter: Some(WatchlistFilterMode::InProgress),
        initial_sort: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(html_in_progress.contains("Slow Horses"));
    assert!(!html_in_progress.contains("Broadchurch"));
    assert!(!html_in_progress.contains("Happy Valley"));
    assert!(html_in_progress.contains("1 of 3 shows"));

    // Filter Completed: only Happy Valley in DOM
    let html_completed = WatchlistView(WatchlistViewProps {
        initial_entries: Some(vec![in_progress, unstarted, completed]),
        initial_query: None,
        initial_filter: Some(WatchlistFilterMode::Completed),
        initial_sort: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(html_completed.contains("Happy Valley"));
    assert!(!html_completed.contains("Slow Horses"));
    assert!(!html_completed.contains("Broadchurch"));
    assert!(html_completed.contains("1 of 3 shows"));
}

#[test]
fn test_watchlist_search_filter_controls_component_renders_structure() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let query_signal = RwSignal::new("Horses".to_string());
    let filter_signal = RwSignal::new(WatchlistFilterMode::InProgress);
    let sort_signal = RwSignal::new(WatchlistSortOrder::ProgressPercentage);

    let html = WatchlistSearchFilterControls(WatchlistSearchFilterControlsProps {
        query_signal,
        filter_signal,
        sort_signal,
        total_count: 5.into(),
        filtered_count: 2.into(),
    })
    .into_view()
    .to_html();

    assert!(html.contains("watchlist-controls-panel"));
    assert!(html.contains("2 of 5 shows"));
    assert!(html.contains("watchlist-search-clear-btn"));
}

#[test]
fn test_call_chain_mount_trace_from_app_shell_to_controls_and_menu() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // Trace call-chain: render_app_tab_content("watchlist") -> WatchlistView
    let html = render_app_tab_content("watchlist").into_view().to_html();
    assert!(
        html.contains("watchlist-container"),
        "render_app_tab_content('watchlist') must mount WatchlistView"
    );
    assert!(
        html.contains("Your Watchlist"),
        "Must render watchlist heading"
    );
}

#[test]
fn test_watchlist_card_item_renders_clean_layout_without_3dot_menu() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let entry = WatchlistEntry {
        show_id: "show-slow-horses".into(),
        title: "Slow Horses".into(),
        poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".into()),
        progress: ShowProgress {
            total_episodes: 12,
            watched_episodes: 0,
            percentage: 0.0,
            up_next: None,
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let html_card = WatchlistCardItem(WatchlistCardItemProps {
        entry,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html_card.contains("watchlist-card-wrapper"),
        "Must render .watchlist-card-wrapper root"
    );
    assert!(
        html_card.contains("pure-show-card"),
        "Must render .pure-show-card child"
    );
    assert!(
        html_card.contains("watchlist-toggle-btn"),
        "Must render unified watchlist-toggle-btn"
    );
    assert!(
        !html_card.contains("menu-3dot-btn"),
        "Must NOT render 3-dot trigger on clean show card"
    );
}

#[test]
fn test_watchlist_filter_mode_and_sort_order_all_variants_and_labels() {
    use frontend::components::watchlist::{WatchlistFilterMode, WatchlistSortOrder};

    // Filter modes
    assert_eq!(WatchlistFilterMode::All.as_str(), "all");
    assert_eq!(WatchlistFilterMode::All.label(), "All");
    assert_eq!(WatchlistFilterMode::Ongoing.as_str(), "ongoing");
    assert_eq!(WatchlistFilterMode::Ongoing.label(), "Ongoing");
    assert_eq!(WatchlistFilterMode::Ended.as_str(), "ended");
    assert_eq!(WatchlistFilterMode::Ended.label(), "Ended");
    assert_eq!(WatchlistFilterMode::InProgress.as_str(), "in-progress");
    assert_eq!(WatchlistFilterMode::InProgress.label(), "In Progress");
    assert_eq!(WatchlistFilterMode::Unstarted.as_str(), "unstarted");
    assert_eq!(WatchlistFilterMode::Unstarted.label(), "Unstarted");
    assert_eq!(WatchlistFilterMode::Completed.as_str(), "completed");
    assert_eq!(WatchlistFilterMode::Completed.label(), "Completed");

    // Sort orders
    assert_eq!(WatchlistSortOrder::InProgressFirst.as_str(), "active-first");
    assert_eq!(WatchlistSortOrder::InProgressFirst.label(), "Active First");
    assert_eq!(WatchlistSortOrder::NextAirDate.as_str(), "airing-soonest");
    assert_eq!(WatchlistSortOrder::NextAirDate.label(), "Airing Soonest");
    assert_eq!(
        WatchlistSortOrder::ProgressPercentage.as_str(),
        "most-watched"
    );
    assert_eq!(
        WatchlistSortOrder::ProgressPercentage.label(),
        "Most Watched"
    );
    assert_eq!(WatchlistSortOrder::Title.as_str(), "a-z");
    assert_eq!(WatchlistSortOrder::Title.label(), "A–Z");
}

#[test]
fn test_watchlist_search_controls_parse_sort_order() {
    use frontend::components::watchlist::{parse_watchlist_sort_order, WatchlistSortOrder};

    assert_eq!(
        parse_watchlist_sort_order("airing-soonest"),
        WatchlistSortOrder::NextAirDate
    );
    assert_eq!(
        parse_watchlist_sort_order("next-air-date"),
        WatchlistSortOrder::NextAirDate
    );
    assert_eq!(
        parse_watchlist_sort_order("most-watched"),
        WatchlistSortOrder::ProgressPercentage
    );
    assert_eq!(
        parse_watchlist_sort_order("progress"),
        WatchlistSortOrder::ProgressPercentage
    );
    assert_eq!(parse_watchlist_sort_order("a-z"), WatchlistSortOrder::Title);
    assert_eq!(
        parse_watchlist_sort_order("title"),
        WatchlistSortOrder::Title
    );
    assert_eq!(
        parse_watchlist_sort_order("active-first"),
        WatchlistSortOrder::InProgressFirst
    );
    assert_eq!(
        parse_watchlist_sort_order("in-progress"),
        WatchlistSortOrder::InProgressFirst
    );
    assert_eq!(
        parse_watchlist_sort_order("unknown-fallback"),
        WatchlistSortOrder::InProgressFirst
    );
}

#[test]
fn test_watchlist_card_navigation_callback_and_fallback() {
    use frontend::components::watchlist::handle_watchlist_card_navigation;

    let navigated_show = Arc::new(Mutex::new(None));
    let navigated_show_clone = navigated_show.clone();
    let on_card_click = Callback::new(move |id: String| {
        *navigated_show_clone.lock().unwrap() = Some(id);
    });

    let handled_callback = handle_watchlist_card_navigation("show-123", Some(&on_card_click));
    assert!(
        handled_callback,
        "Must return true when custom callback is handled"
    );
    assert_eq!(
        *navigated_show.lock().unwrap(),
        Some("show-123".to_string())
    );

    let handled_hash = handle_watchlist_card_navigation("show-456", None);
    assert!(
        !handled_hash,
        "Must return false when falling back to hash navigation"
    );
}

#[tokio::test]
async fn test_watchlist_fetch_watchlist_non_wasm_stub_returns_ok_vec() {
    use frontend::components::watchlist::fetch_watchlist;

    let result = fetch_watchlist().await;
    assert!(result.is_ok(), "Non-wasm stub must return Ok");
    assert!(
        result.unwrap().is_empty(),
        "Non-wasm stub must return empty vector"
    );
}

#[test]
fn test_watchlist_content_body_direct_rendering() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    use frontend::components::watchlist::{WatchlistContentBody, WatchlistContentBodyProps};

    // 1. Empty entries test
    let html_empty = WatchlistContentBody(WatchlistContentBodyProps {
        all_entries: vec![],
        query_signal: RwSignal::new(String::new()),
        filter_signal: RwSignal::new(WatchlistFilterMode::All),
        sort_signal: RwSignal::new(WatchlistSortOrder::InProgressFirst),
        on_card_click: None,
        on_watchlist_toggle: None,
        entries_signal: None,
    })
    .into_view()
    .to_html();

    assert!(html_empty.contains("Your Watchlist is Empty"));

    // 2. Populated entries with match
    let entry = WatchlistEntry {
        show_id: "show-slow-horses".into(),
        title: "Slow Horses".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 12,
            watched_episodes: 3,
            percentage: 25.0,
            up_next: None,
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: None,
        availability: None,
    };

    let html_populated = WatchlistContentBody(WatchlistContentBodyProps {
        all_entries: vec![entry.clone()],
        query_signal: RwSignal::new(String::new()),
        filter_signal: RwSignal::new(WatchlistFilterMode::All),
        sort_signal: RwSignal::new(WatchlistSortOrder::InProgressFirst),
        on_card_click: None,
        on_watchlist_toggle: None,
        entries_signal: None,
    })
    .into_view()
    .to_html();

    assert!(html_populated.contains("Slow Horses"));
    assert!(html_populated.contains("watchlist-controls-panel"));

    // 3. Populated entries with zero query match
    let html_zero = WatchlistContentBody(WatchlistContentBodyProps {
        all_entries: vec![entry],
        query_signal: RwSignal::new("nonexistent-title".into()),
        filter_signal: RwSignal::new(WatchlistFilterMode::All),
        sort_signal: RwSignal::new(WatchlistSortOrder::InProgressFirst),
        on_card_click: None,
        on_watchlist_toggle: None,
        entries_signal: None,
    })
    .into_view()
    .to_html();

    assert!(html_zero.contains("watchlist-no-matches"));
    assert!(html_zero.contains("watchlist-reset-query-btn"));
}

#[test]
fn test_watchlist_controls_count_badge_reflects_signals() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let query_signal = RwSignal::new(String::new());
    let filter_signal = RwSignal::new(WatchlistFilterMode::All);
    let sort_signal = RwSignal::new(WatchlistSortOrder::InProgressFirst);
    let total_sig = RwSignal::new(10usize);
    let filtered_sig = RwSignal::new(4usize);

    let html = WatchlistSearchFilterControls(WatchlistSearchFilterControlsProps {
        query_signal,
        filter_signal,
        sort_signal,
        total_count: total_sig.into(),
        filtered_count: filtered_sig.into(),
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("4 of 10 shows"),
        "Count badge must display '4 of 10 shows': {}",
        html
    );

    total_sig.set(4);
    filtered_sig.set(4);

    let html_all = WatchlistSearchFilterControls(WatchlistSearchFilterControlsProps {
        query_signal,
        filter_signal,
        sort_signal,
        total_count: total_sig.into(),
        filtered_count: filtered_sig.into(),
    })
    .into_view()
    .to_html();

    assert!(
        html_all.contains("4 shows"),
        "Count badge must display '4 shows' when filtered equals total: {}",
        html_all
    );
}

#[test]
fn test_partition_watchlist_keeps_uncompleted_ended_in_active_and_moves_completed_ended_to_archive()
{
    use frontend::components::watchlist::{
        is_show_ended_and_completed, partition_watchlist_entries,
    };

    let entries = vec![
        // 1. Ongoing in-progress show
        WatchlistEntry {
            show_id: "slow-horses".into(),
            title: "Slow Horses".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 24,
                watched_episodes: 10,
                percentage: 41.6,
                up_next: Some(UpNextEpisode {
                    season_number: 2,
                    episode_number: 5,
                    title: "Ep 5".into(),
                    air_date: Some("2024-01-01".into()),
                }),
                is_completed: false,
            },
            provider_ids: vec![],
            in_watchlist: true,
            status: Some("Returning Series".into()),
            availability: None,
        },
        // 2. Ended show BUT NOT completed (user still watching!)
        WatchlistEntry {
            show_id: "the-wire".into(),
            title: "The Wire".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 60,
                watched_episodes: 15,
                percentage: 25.0,
                up_next: Some(UpNextEpisode {
                    season_number: 2,
                    episode_number: 3,
                    title: "Ep 3".into(),
                    air_date: Some("2003-06-15".into()),
                }),
                is_completed: false,
            },
            provider_ids: vec![],
            in_watchlist: true,
            status: Some("Ended".into()),
            availability: None,
        },
        // 3. Ended show that IS completed (finished in full)
        WatchlistEntry {
            show_id: "succession".into(),
            title: "Succession".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 39,
                watched_episodes: 39,
                percentage: 100.0,
                up_next: None,
                is_completed: true,
            },
            provider_ids: vec![],
            in_watchlist: true,
            status: Some("Ended".into()),
            availability: None,
        },
    ];

    assert!(!is_show_ended_and_completed(&entries[0]));
    assert!(!is_show_ended_and_completed(&entries[1]));
    assert!(is_show_ended_and_completed(&entries[2]));

    let (active, archive) = partition_watchlist_entries(entries);

    // Active contains both the ongoing show and the uncompleted ended show!
    assert_eq!(active.len(), 2);
    let active_titles: Vec<&str> = active.iter().map(|e| e.title.as_str()).collect();
    assert!(active_titles.contains(&"Slow Horses"));
    assert!(active_titles.contains(&"The Wire"));

    // Archive contains ONLY the completed ended show!
    assert_eq!(archive.len(), 1);
    assert_eq!(archive[0].title, "Succession");
}

#[test]
fn test_smart_sorting_prioritizes_netflix_past_air_date_over_future_airing() {
    use frontend::components::watchlist::{
        classify_active_entry, sort_active_watchlist_entries, ActiveWatchlistPriority,
    };

    let mut entries = vec![
        // Future broadcast airing in 2030 (far future)
        WatchlistEntry {
            show_id: "future-show".into(),
            title: "Future Airing Series".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 10,
                watched_episodes: 1,
                percentage: 10.0,
                up_next: Some(UpNextEpisode {
                    season_number: 1,
                    episode_number: 2,
                    title: "Episode 2".into(),
                    air_date: Some("2030-01-01".into()),
                }),
                is_completed: false,
            },
            provider_ids: vec![],
            in_watchlist: true,
            status: Some("Returning Series".into()),
            availability: None,
        },
        // Netflix binge drop: all episodes dropped in past, user on ep 3 (ready to watch right now!)
        WatchlistEntry {
            show_id: "netflix-binge".into(),
            title: "Netflix Binge Drop".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 8,
                watched_episodes: 2,
                percentage: 25.0,
                up_next: Some(UpNextEpisode {
                    season_number: 1,
                    episode_number: 3,
                    title: "Chapter 3".into(),
                    air_date: Some("2024-05-01".into()),
                }),
                is_completed: false,
            },
            provider_ids: vec![],
            in_watchlist: true,
            status: Some("Returning Series".into()),
            availability: None,
        },
    ];

    let (prio_future, _) = classify_active_entry(&entries[0]);
    let (prio_netflix, _) = classify_active_entry(&entries[1]);

    assert_eq!(prio_future, ActiveWatchlistPriority::AiringSoon);
    assert_eq!(prio_netflix, ActiveWatchlistPriority::ReadyInProgress);

    sort_active_watchlist_entries(&mut entries);

    // Netflix ready-to-watch must be first!
    assert_eq!(entries[0].title, "Netflix Binge Drop");
    assert_eq!(entries[1].title, "Future Airing Series");
}

#[test]
fn test_watchlist_view_renders_collapsible_archive_section_for_completed_ended_shows() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    use frontend::components::watchlist::{WatchlistView, WatchlistViewProps};

    let entries = vec![
        WatchlistEntry {
            show_id: "show-active".into(),
            title: "Active Show".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 10,
                watched_episodes: 5,
                percentage: 50.0,
                up_next: Some(UpNextEpisode {
                    season_number: 1,
                    episode_number: 6,
                    title: "Ep 6".into(),
                    air_date: Some("2024-01-01".into()),
                }),
                is_completed: false,
            },
            provider_ids: vec![],
            in_watchlist: true,
            status: Some("Returning Series".into()),
            availability: None,
        },
        WatchlistEntry {
            show_id: "show-ended-done".into(),
            title: "Finished Classic".into(),
            poster_url: None,
            progress: ShowProgress {
                total_episodes: 5,
                watched_episodes: 5,
                percentage: 100.0,
                up_next: None,
                is_completed: true,
            },
            provider_ids: vec![],
            in_watchlist: true,
            status: Some("Ended".into()),
            availability: None,
        },
    ];

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(entries),
        initial_query: None,
        initial_filter: None,
        initial_sort: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("watchlist-archive-section"),
        "Must render .watchlist-archive-section for completed ended shows"
    );
    assert!(
        html.contains("watchlist-archive-toggle-btn"),
        "Must render .watchlist-archive-toggle-btn"
    );
    assert!(
        html.contains("Ended &amp; Completed") || html.contains("Ended & Completed"),
        "Must render 'Ended & Completed' title"
    );
    assert!(
        html.contains("1 shows"),
        "Archive toggle badge must indicate 1 show"
    );
}

#[test]
fn test_watchlist_card_renders_ended_flag_icon_alongside_title() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    use frontend::components::watchlist::{WatchlistCardItem, WatchlistCardItemProps};

    let entry = WatchlistEntry {
        show_id: "the-wire".into(),
        title: "The Wire".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 60,
            watched_episodes: 10,
            percentage: 16.6,
            up_next: Some(UpNextEpisode {
                season_number: 1,
                episode_number: 11,
                title: "Ep 11".into(),
                air_date: Some("2002-09-01".into()),
            }),
            is_completed: false,
        },
        provider_ids: vec![],
        in_watchlist: true,
        status: Some("Ended".into()),
        availability: None,
    };

    let html = WatchlistCardItem(WatchlistCardItemProps {
        entry,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("card-ended-icon"),
        "Must render .card-ended-icon alongside title when show is ended"
    );
    assert!(
        html.contains("Series Ended"),
        "Must have 'Series Ended' title/aria-label"
    );
    assert!(
        !html.contains("card-ended-badge"),
        "Must NOT render the old bulky gray card-ended-badge bar"
    );
}

#[test]
fn test_partition_watchlist_sections_moves_caught_up_without_confirmed_drop_into_collapsible_bar() {
    use frontend::components::watchlist::{
        is_show_caught_up_awaiting_drop, partition_watchlist_sections,
    };
    use shared::models::{AvailabilityBadge, ShowAvailability, WatchCategory};

    let citadel_caught_up = WatchlistEntry {
        show_id: "114922".into(),
        title: "Citadel".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 13,
            watched_episodes: 13,
            percentage: 100.0,
            up_next: None,
            is_completed: true,
        },
        provider_ids: vec!["prime_video_uk".into()],
        in_watchlist: true,
        status: Some("Returning Series".into()),
        availability: Some(ShowAvailability {
            show_id: "114922".into(),
            category: WatchCategory::CaughtUp,
            badge: AvailabilityBadge::CaughtUp,
            is_caught_up: true,
            ..Default::default()
        }),
    };

    let murdoch_awaiting = WatchlistEntry {
        show_id: "12786".into(),
        title: "Murdoch Mysteries".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 1,
            watched_episodes: 1,
            percentage: 100.0,
            up_next: Some(UpNextEpisode {
                season_number: 20,
                episode_number: 1,
                title: "Ep 1".into(),
                air_date: None,
            }),
            is_completed: true,
        },
        provider_ids: vec!["sky_tv".into()],
        in_watchlist: true,
        status: Some("Returning Series".into()),
        availability: Some(ShowAvailability {
            show_id: "12786".into(),
            category: WatchCategory::AwaitingUkDate { in_progress: true },
            badge: AvailabilityBadge::UkDateUnconfirmed,
            is_caught_up: true,
            lacks_confirmed_uk_schedule: true,
            ..Default::default()
        }),
    };

    let high_potential_dropping = WatchlistEntry {
        show_id: "226637".into(),
        title: "High Potential".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 2,
            watched_episodes: 2,
            percentage: 100.0,
            up_next: Some(UpNextEpisode {
                season_number: 3,
                episode_number: 1,
                title: "Garage Band".into(),
                air_date: Some("2027-01-05".into()),
            }),
            is_completed: true,
        },
        provider_ids: vec!["disney_plus_uk".into()],
        in_watchlist: true,
        status: Some("Returning Series".into()),
        availability: Some(ShowAvailability {
            show_id: "226637".into(),
            category: WatchCategory::AiringSoon {
                date: "2027-01-05".into(),
            },
            badge: AvailabilityBadge::Drops("2027-01-05".into()),
            is_caught_up: true,
            ..Default::default()
        }),
    };

    let ended_completed = WatchlistEntry {
        show_id: "1396".into(),
        title: "Breaking Bad".into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 62,
            watched_episodes: 62,
            percentage: 100.0,
            up_next: None,
            is_completed: true,
        },
        provider_ids: vec!["netflix_uk".into()],
        in_watchlist: true,
        status: Some("Ended".into()),
        availability: Some(ShowAvailability {
            show_id: "1396".into(),
            category: WatchCategory::Completed,
            badge: AvailabilityBadge::Ended,
            is_caught_up: false,
            ..Default::default()
        }),
    };

    assert!(is_show_caught_up_awaiting_drop(&citadel_caught_up));
    assert!(is_show_caught_up_awaiting_drop(&murdoch_awaiting));
    assert!(!is_show_caught_up_awaiting_drop(&high_potential_dropping));
    assert!(!is_show_caught_up_awaiting_drop(&ended_completed));

    let entries = vec![
        murdoch_awaiting,
        ended_completed,
        high_potential_dropping,
        citadel_caught_up,
    ];
    let (active, caught_up, archive) = partition_watchlist_sections(entries.clone());

    assert_eq!(
        active
            .iter()
            .map(|e| e.show_id.as_str())
            .collect::<Vec<_>>(),
        vec!["226637"],
        "Show with confirmed future drop stays in active grid"
    );
    assert_eq!(
        caught_up
            .iter()
            .map(|e| e.show_id.as_str())
            .collect::<Vec<_>>(),
        vec!["114922", "12786"],
        "Caught-up shows awaiting UK drop move to caught-up section sorted A-Z"
    );
    assert_eq!(
        archive
            .iter()
            .map(|e| e.show_id.as_str())
            .collect::<Vec<_>>(),
        vec!["1396"],
        "Ended & Completed show moves to archive section"
    );

    let html = WatchlistView(WatchlistViewProps {
        initial_entries: Some(entries),
        initial_query: None,
        initial_filter: None,
        initial_sort: None,
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();

    assert!(html.contains("watchlist-active-section"));
    assert!(html.contains("High Potential"));
    assert!(html.contains("watchlist-caught-up-section"));
    assert!(html.contains("watchlist-caught-up-toggle-btn"));
    assert!(html.contains("Caught Up"));
    assert!(html.contains("2 shows"));
    assert!(html.contains("caught-up-collapsed"));
    assert!(html.contains("watchlist-archive-section"));
    assert!(html.contains("Ended &amp; Completed") || html.contains("Ended & Completed"));
    assert!(html.contains("1 shows"));
}

#[test]
fn test_watchlist_card_renders_tiered_uk_schedule_badges() {
    use shared::models::{AvailabilityBadge, ShowAvailability, WatchCategory};
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let make_entry = |id: &str, title: &str, badge: AvailabilityBadge| WatchlistEntry {
        show_id: id.into(),
        title: title.into(),
        poster_url: None,
        progress: ShowProgress {
            total_episodes: 10,
            watched_episodes: 0,
            percentage: 0.0,
            up_next: Some(UpNextEpisode {
                season_number: 1,
                episode_number: 1,
                title: "Pilot".into(),
                air_date: None,
            }),
            is_completed: false,
        },
        provider_ids: vec!["sky_tv".into()],
        in_watchlist: true,
        status: Some("Returning Series".into()),
        availability: Some(ShowAvailability {
            show_id: id.into(),
            category: WatchCategory::AwaitingUkDate { in_progress: false },
            badge,
            ..Default::default()
        }),
    };

    let linear_html = WatchlistCardItem(WatchlistCardItemProps {
        entry: make_entry(
            "292742",
            "S.W.A.T. Exiles",
            AvailabilityBadge::LinearBroadcast {
                channel: "Sky One".into(),
                air_date: "2026-12-03".into(),
                air_time: "21:00".into(),
            },
        ),
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();
    assert!(linear_html.contains("Sky One • Thu, 21:00"));
    assert!(linear_html.contains("card-linear-badge"));

    let streaming_html = WatchlistCardItem(WatchlistCardItemProps {
        entry: make_entry(
            "81723",
            "The Gilded Age",
            AvailabilityBadge::StreamingOnUk("NOW / Sky".into()),
        ),
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();
    assert!(streaming_html.contains("Streaming on NOW / Sky"));
    assert!(streaming_html.contains("card-streaming-badge"));

    let origin_html = WatchlistCardItem(WatchlistCardItemProps {
        entry: make_entry(
            "290826",
            "DIG",
            AvailabilityBadge::OriginDateFallback {
                origin_country: "US".into(),
                air_date: "2026-11-23".into(),
                has_aired: true,
            },
        ),
        on_card_click: None,
        on_watchlist_toggle: None,
    })
    .into_view()
    .to_html();
    assert!(origin_html.contains("US Aired: 2026-11-23 • UK Date TBA"));
    assert!(origin_html.contains("card-origin-date-badge"));
}
