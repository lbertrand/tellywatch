use engine::pure::drops::{format_drop_subtitle, DropDeduplicator, DEFAULT_LOOKAHEAD_DAYS};
use shared::models::{
    DashboardData, RawScheduleDrop, ScheduleItem, TrendingShowCard, UpcomingDropCard,
};
use std::collections::HashSet;

#[test]
fn test_deduplicate_multiple_episodes_single_series() {
    // GIVEN 4 episodes of "Slow Horses" airing across 14 days
    let drops = vec![
        RawScheduleDrop {
            id: "drop-ep3".into(),
            show_id: Some("show-slow-horses".into()),
            show_title: "Slow Horses".into(),
            episode_title: "Strange Games".into(),
            season_number: 3,
            episode_number: 3,
            air_date: "2026-11-17".into(),
            air_time: Some("21:00".into()),
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            network_name: None,
            poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".into()),
            is_free_to_air: false,
        },
        RawScheduleDrop {
            id: "drop-ep1".into(),
            show_id: Some("show-slow-horses".into()),
            show_title: "Slow Horses".into(),
            episode_title: "Strange Games Part 1".into(),
            season_number: 3,
            episode_number: 1,
            air_date: "2026-11-10".into(),
            air_time: Some("20:00".into()),
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            network_name: None,
            poster_url: None, // Test poster fallback
            is_free_to_air: false,
        },
        RawScheduleDrop {
            id: "drop-ep2".into(),
            show_id: Some("show-slow-horses".into()),
            show_title: "Slow Horses".into(),
            episode_title: "Hard Work".into(),
            season_number: 3,
            episode_number: 2,
            air_date: "2026-11-12".into(),
            air_time: Some("21:00".into()),
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            network_name: None,
            poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".into()),
            is_free_to_air: false,
        },
        RawScheduleDrop {
            id: "drop-ep4".into(),
            show_id: Some("show-slow-horses".into()),
            show_title: "Slow Horses".into(),
            episode_title: "Cleaning Up".into(),
            season_number: 3,
            episode_number: 4,
            air_date: "2026-11-20".into(),
            air_time: Some("21:00".into()),
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            network_name: None,
            poster_url: Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg".into()),
            is_free_to_air: false,
        },
    ];

    let mut enabled_providers = HashSet::new();
    enabled_providers.insert("apple_tv_plus".to_string());

    // WHEN deduplicate_drops runs
    let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled_providers);

    // THEN exactly 1 card for "Slow Horses" SHALL be returned
    assert_eq!(cards.len(), 1);
    let card = &cards[0];
    assert_eq!(card.show_title, "Slow Horses");
    // AND earliest air date set to the first drop date
    assert_eq!(card.air_date, "2026-11-10");
    assert_eq!(card.episode_number, 1);
    assert_eq!(card.episode_title, "Strange Games Part 1");
    // AND subtitle formatted
    assert!(card.drop_subtitle.contains("2026-11-10"));
    // AND poster fallback works
    assert_eq!(
        card.poster_url.as_deref(),
        Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg")
    );
    // AND episode count is tracked
    assert_eq!(card.total_episodes_in_window, 4);
}

#[test]
fn test_filter_disabled_providers() {
    // GIVEN drops for disabled providers
    let drops = vec![
        RawScheduleDrop {
            id: "d1".into(),
            show_id: Some("s1".into()),
            show_title: "Line of Duty".into(),
            episode_title: "Episode 1".into(),
            season_number: 6,
            episode_number: 1,
            air_date: "2026-11-10".into(),
            air_time: Some("21:00".into()),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            network_name: Some("BBC One".into()),
            poster_url: None,
            is_free_to_air: true,
        },
        RawScheduleDrop {
            id: "d2".into(),
            show_id: Some("s2".into()),
            show_title: "Stranger Things".into(),
            episode_title: "Chapter One".into(),
            season_number: 5,
            episode_number: 1,
            air_date: "2026-11-11".into(),
            air_time: Some("08:00".into()),
            provider_id: "netflix_uk".into(),
            provider_name: "Netflix UK".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: false,
        },
    ];

    let mut enabled_providers = HashSet::new();
    enabled_providers.insert("bbc_iplayer".to_string());

    // WHEN filtered
    let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled_providers);

    // THEN only drops on active user providers SHALL remain
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].show_title, "Line of Duty");
    assert_eq!(cards[0].provider_id, "bbc_iplayer");
}

#[test]
fn test_empty_drops_returns_empty_list() {
    // GIVEN no upcoming drops in the next 14 days
    let drops: Vec<RawScheduleDrop> = Vec::new();
    let enabled_providers = HashSet::from(["bbc_iplayer".to_string()]);

    // WHEN evaluated
    let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled_providers);

    // THEN an empty list SHALL return without error
    assert!(cards.is_empty());
}

#[test]
fn test_multiple_series_sorted_chronologically_by_air_date_and_time() {
    let drops = vec![
        RawScheduleDrop {
            id: "d1".into(),
            show_id: Some("s1".into()),
            show_title: "Later Show".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-11-15".into(),
            air_time: Some("20:00".into()),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: true,
        },
        RawScheduleDrop {
            id: "d2".into(),
            show_id: Some("s2".into()),
            show_title: "Earlier Show".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-11-08".into(),
            air_time: Some("19:00".into()),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: true,
        },
        RawScheduleDrop {
            id: "d3".into(),
            show_id: Some("s3".into()),
            show_title: "Midday Show Same Day".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-11-08".into(),
            air_time: Some("12:00".into()),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: true,
        },
    ];

    let enabled = HashSet::from(["bbc_iplayer".to_string()]);
    let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled);

    assert_eq!(cards.len(), 3);
    assert_eq!(cards[0].show_title, "Midday Show Same Day");
    assert_eq!(cards[1].show_title, "Earlier Show");
    assert_eq!(cards[2].show_title, "Later Show");
}

#[test]
fn test_case_insensitive_and_whitespace_title_deduplication() {
    let drops = vec![
        RawScheduleDrop {
            id: "d1".into(),
            show_id: None,
            show_title: "Doctor Who".into(),
            episode_title: "Episode 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-11-12".into(),
            air_time: Some("18:30".into()),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: true,
        },
        RawScheduleDrop {
            id: "d2".into(),
            show_id: None,
            show_title: "  doctor who  ".into(),
            episode_title: "Episode 2".into(),
            season_number: 1,
            episode_number: 2,
            air_date: "2026-11-19".into(),
            air_time: Some("18:30".into()),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: true,
        },
    ];

    let enabled = HashSet::from(["bbc_iplayer".to_string()]);
    let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled);

    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].show_title, "Doctor Who");
    assert_eq!(cards[0].air_date, "2026-11-12");
    assert_eq!(cards[0].total_episodes_in_window, 2);
}

#[test]
fn test_conversion_from_schedule_item() {
    let item = ScheduleItem {
        id: "item-1".into(),
        show_title: "Trigger Point".into(),
        episode_title: "Ep 1".into(),
        season_number: 2,
        episode_number: 1,
        air_date: "2026-11-10".into(),
        air_time: "21:00".into(),
        provider_id: "itvx".into(),
        provider_name: "ITVX".into(),
        is_free_to_air: true,
        deep_link: Some("https://itv.com/watch/1".into()),
        poster_url: Some("/poster.jpg".into()),
        description: Some("Bomb disposal drama".into()),
        network_name: Some("ITV1".into()),
        show_id: Some("tp-1".into()),
    };

    let raw: RawScheduleDrop = item.into();
    assert_eq!(raw.id, "item-1");
    assert_eq!(raw.show_title, "Trigger Point");
    assert_eq!(raw.air_time.as_deref(), Some("21:00"));
    assert_eq!(raw.provider_id, "itvx");
    assert_eq!(raw.network_name.as_deref(), Some("ITV1"));
}

#[test]
fn test_dashboard_data_and_trending_show_card_serde() {
    let dashboard = DashboardData {
        upcoming_drops: vec![UpcomingDropCard {
            show_id: Some("s1".into()),
            show_title: "Slow Horses".into(),
            episode_title: "Strange Games".into(),
            season_number: 3,
            episode_number: 1,
            air_date: "2026-11-10".into(),
            air_time: Some("20:00".into()),
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            network_name: None,
            poster_url: Some("/poster.jpg".into()),
            drop_subtitle: "Drops 2026-11-10".into(),
            total_episodes_in_window: 1,
        }],
        trending_shows: vec![TrendingShowCard {
            id: "show-1".into(),
            title: "Rivals".into(),
            poster_url: Some("/rivals.jpg".into()),
            backdrop_url: Some("/rivals-bd.jpg".into()),
            provider_ids: vec!["disney_plus_uk".into()],
            popularity: Some(94.5),
            overview: Some("Drama series".into()),
            in_watchlist: true,
        }],
        continue_watching: vec![],
    };

    let json = serde_json::to_string(&dashboard).expect("serialize");
    let deserialized: DashboardData = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(deserialized.upcoming_drops.len(), 1);
    assert_eq!(deserialized.trending_shows.len(), 1);
    assert_eq!(deserialized.trending_shows[0].title, "Rivals");
    assert!(deserialized.trending_shows[0].in_watchlist);
    assert_eq!(deserialized.trending_shows[0].show_id(), "show-1");
}

#[test]
fn test_default_lookahead_constant() {
    assert_eq!(DEFAULT_LOOKAHEAD_DAYS, 14);
}

#[test]
fn test_format_drop_subtitle() {
    assert_eq!(format_drop_subtitle("2026-11-10"), "Drops 2026-11-10");
}

#[test]
fn test_deduplicate_drops_all_and_slice() {
    let drops = vec![
        RawScheduleDrop {
            id: "d1".into(),
            show_id: Some("s1".into()),
            show_title: "Show One".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-11-10".into(),
            air_time: None,
            provider_id: "p1".into(),
            provider_name: "Provider 1".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: false,
        },
        RawScheduleDrop {
            id: "d2".into(),
            show_id: Some("s2".into()),
            show_title: "Show Two".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-11-11".into(),
            air_time: None,
            provider_id: "p2".into(),
            provider_name: "Provider 2".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: false,
        },
    ];

    let all_cards = DropDeduplicator::deduplicate_drops_all(&drops);
    assert_eq!(all_cards.len(), 2);

    let slice_cards = DropDeduplicator::deduplicate_drops_slice(&drops, &["p1".to_string()]);
    assert_eq!(slice_cards.len(), 1);
    assert_eq!(slice_cards[0].show_title, "Show One");
}

#[test]
fn test_window_filtering_and_date_helpers() {
    use engine::pure::drops::{days_from_civil, is_within_window, parse_ymd};

    assert_eq!(parse_ymd("2026-11-10"), Some((2026, 11, 10)));
    assert_eq!(parse_ymd("invalid"), None);
    assert_eq!(parse_ymd("2026-13-10"), None);
    assert_eq!(parse_ymd("2026-11-32"), None);
    assert_eq!(parse_ymd("2026-00-10"), None);

    let days1 = days_from_civil(2026, 11, 10);
    let days2 = days_from_civil(2026, 11, 24);
    assert_eq!(days2 - days1, 14);

    // Leap year handling in February
    let leap_days1 = days_from_civil(2024, 2, 28);
    let leap_days2 = days_from_civil(2024, 3, 1);
    assert_eq!(leap_days2 - leap_days1, 2);

    // Negative civil year branch
    let bce_days = days_from_civil(-100, 1, 1);
    assert!(bce_days < 0);

    assert!(is_within_window("2026-11-10", "2026-11-10", 14));
    assert!(is_within_window("2026-11-24", "2026-11-10", 14));
    assert!(!is_within_window("2026-11-25", "2026-11-10", 14));
    assert!(!is_within_window("2026-11-09", "2026-11-10", 14));
    assert!(!is_within_window("invalid", "2026-11-10", 14));
    assert!(!is_within_window("2026-11-10", "invalid", 14));

    let drops = vec![
        RawScheduleDrop {
            id: "in-window".into(),
            show_id: Some("s1".into()),
            show_title: "In Window".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-11-15".into(),
            air_time: None,
            provider_id: "p1".into(),
            provider_name: "P1".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: false,
        },
        RawScheduleDrop {
            id: "out-of-window".into(),
            show_id: Some("s2".into()),
            show_title: "Out Of Window".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-12-01".into(),
            air_time: None,
            provider_id: "p1".into(),
            provider_name: "P1".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: false,
        },
    ];

    let enabled = HashSet::from(["p1".to_string()]);
    let windowed =
        DropDeduplicator::deduplicate_drops_in_window(&drops, &enabled, "2026-11-10", 14);
    assert_eq!(windowed.len(), 1);
    assert_eq!(windowed[0].show_title, "In Window");
}

#[test]
fn test_same_series_same_day_different_times() {
    let drops = vec![
        RawScheduleDrop {
            id: "d2".into(),
            show_id: Some("s1".into()),
            show_title: "Same Day Show".into(),
            episode_title: "Ep 2".into(),
            season_number: 1,
            episode_number: 2,
            air_date: "2026-11-10".into(),
            air_time: Some("21:00".into()),
            provider_id: "p1".into(),
            provider_name: "P1".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: false,
        },
        RawScheduleDrop {
            id: "d1".into(),
            show_id: Some("s1".into()),
            show_title: "Same Day Show".into(),
            episode_title: "Ep 1".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2026-11-10".into(),
            air_time: Some("20:00".into()),
            provider_id: "p1".into(),
            provider_name: "P1".into(),
            network_name: None,
            poster_url: None,
            is_free_to_air: false,
        },
    ];

    let enabled = HashSet::from(["p1".to_string()]);
    let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled);
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].episode_number, 1);
    assert_eq!(cards[0].air_time.as_deref(), Some("20:00"));
}

#[test]
fn test_conversion_from_schedule_item_ref() {
    let item = ScheduleItem {
        id: "item-ref".into(),
        show_title: "Ref Title".into(),
        episode_title: "Ref Ep".into(),
        season_number: 1,
        episode_number: 2,
        air_date: "2026-11-11".into(),
        air_time: "".into(),
        provider_id: "sky_tv".into(),
        provider_name: "Sky TV".into(),
        is_free_to_air: false,
        deep_link: None,
        poster_url: None,
        description: None,
        network_name: None,
        show_id: None,
    };

    let raw: RawScheduleDrop = (&item).into();
    assert_eq!(raw.id, "item-ref");
    assert_eq!(raw.air_time, None);
    assert_eq!(raw.provider_id, "sky_tv");
}
