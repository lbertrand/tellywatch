use std::collections::HashSet;

use engine::pure::drops::{format_drop_subtitle, is_within_window, DropDeduplicator};
use shared::models::{
    DashboardData, RawScheduleDrop, ScheduleItem, TrendingShowCard, UpcomingDropCard,
};

mod when_deduplicating_upcoming_drops {
    use super::*;

    mod given_multiple_episodes_for_single_series {
        use super::*;

        #[test]
        fn then_collapses_to_single_card_with_earliest_drop_and_human_friendly_subtitle() {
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
                    poster_url: None, // Missing on earliest drop to verify fallback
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

            // WHEN deduplicate_drops runs with anchor date
            let cards =
                DropDeduplicator::deduplicate_drops(&drops, &enabled_providers, "2026-11-10");

            // THEN exactly 1 card for "Slow Horses" SHALL be returned
            assert_eq!(cards.len(), 1);
            let card = &cards[0];
            assert_eq!(card.show_title, "Slow Horses");
            // AND earliest air date set to the first drop date
            assert_eq!(card.air_date, "2026-11-10");
            assert_eq!(card.air_time.as_deref(), Some("20:00"));
            assert_eq!(card.episode_number, 1);
            assert_eq!(card.episode_title, "Strange Games Part 1");
            // AND human-friendly drop subtitle is formatted exactly
            assert_eq!(card.drop_subtitle, "Drops Tue, 10 Nov");
            // AND poster fallback resolves to available image from subsequent episode
            assert_eq!(
                card.poster_url.as_deref(),
                Some("https://image.tmdb.org/t/p/w500/slow_horses.jpg")
            );
            // AND total episodes in the 14-day window is tracked
            assert_eq!(card.total_episodes_in_window, 4);
        }
    }

    mod given_drops_for_disabled_providers {
        use super::*;

        #[test]
        fn then_filters_strictly_to_active_user_subscriptions() {
            // GIVEN drops for enabled and disabled providers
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
            let cards =
                DropDeduplicator::deduplicate_drops(&drops, &enabled_providers, "2026-11-10");

            // THEN only drops on active user providers SHALL remain
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].show_title, "Line of Duty");
            assert_eq!(cards[0].provider_id, "bbc_iplayer");
        }
    }

    mod given_no_drops_in_lookahead_window {
        use super::*;

        #[test]
        fn then_returns_empty_list_when_input_is_empty() {
            let drops: Vec<RawScheduleDrop> = Vec::new();
            let enabled = HashSet::from(["bbc_iplayer".to_string()]);

            let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled, "2026-11-10");
            assert!(cards.is_empty());
        }

        #[test]
        fn then_returns_empty_list_when_all_drops_fall_outside_14_day_window() {
            // GIVEN drops that exist in schedule but all fall outside the 14-day window
            let drops = vec![
                RawScheduleDrop {
                    id: "past-drop".into(),
                    show_id: Some("s1".into()),
                    show_title: "Past Show".into(),
                    episode_title: "Ep 1".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-11-09".into(), // Prior to anchor date
                    air_time: Some("20:00".into()),
                    provider_id: "bbc_iplayer".into(),
                    provider_name: "BBC iPlayer".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: true,
                },
                RawScheduleDrop {
                    id: "distant-drop".into(),
                    show_id: Some("s2".into()),
                    show_title: "Future Show".into(),
                    episode_title: "Ep 1".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-12-01".into(), // 21 days out
                    air_time: Some("20:00".into()),
                    provider_id: "bbc_iplayer".into(),
                    provider_name: "BBC iPlayer".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: true,
                },
            ];

            let enabled = HashSet::from(["bbc_iplayer".to_string()]);

            // WHEN evaluated across 14 days from 2026-11-10
            let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled, "2026-11-10");

            // THEN empty list SHALL return without error
            assert!(cards.is_empty());
        }
    }

    mod given_drops_at_lookahead_window_boundaries {
        use super::*;

        #[test]
        fn then_includes_exact_start_and_14_day_boundary_but_excludes_day_15() {
            // Anchor: 2026-11-10. Lookahead: 14 days.
            // 2026-11-10 (Day 0): IN
            // 2026-11-24 (Day 14): IN (inclusive 14-day horizon)
            // 2026-11-25 (Day 15): OUT
            let drops = vec![
                RawScheduleDrop {
                    id: "d0".into(),
                    show_id: Some("s0".into()),
                    show_title: "Start Day Series".into(),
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
                RawScheduleDrop {
                    id: "d14".into(),
                    show_id: Some("s14".into()),
                    show_title: "Fourteenth Day Series".into(),
                    episode_title: "Ep 1".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-11-24".into(),
                    air_time: Some("20:00".into()),
                    provider_id: "p1".into(),
                    provider_name: "P1".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: false,
                },
                RawScheduleDrop {
                    id: "d15".into(),
                    show_id: Some("s15".into()),
                    show_title: "Fifteenth Day Series".into(),
                    episode_title: "Ep 1".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-11-25".into(),
                    air_time: Some("20:00".into()),
                    provider_id: "p1".into(),
                    provider_name: "P1".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: false,
                },
            ];

            let enabled = HashSet::from(["p1".to_string()]);
            let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled, "2026-11-10");

            assert_eq!(cards.len(), 2);
            assert_eq!(cards[0].show_title, "Start Day Series");
            assert_eq!(cards[1].show_title, "Fourteenth Day Series");
        }

        #[test]
        fn then_is_within_window_correctly_evaluates_boundary_days() {
            assert!(is_within_window("2026-11-10", "2026-11-10", 14));
            assert!(is_within_window("2026-11-24", "2026-11-10", 14));
            assert!(!is_within_window("2026-11-25", "2026-11-10", 14));
            assert!(!is_within_window("2026-11-09", "2026-11-10", 14));
            assert!(!is_within_window("invalid", "2026-11-10", 14));
            assert!(!is_within_window("2026-11-10", "invalid", 14));
        }
    }

    mod given_simultaneous_binge_release_episodes {
        use super::*;

        #[test]
        fn then_breaks_ties_by_season_and_episode_number_chronologically() {
            // GIVEN multiple episodes of the same show dropping at identical air_date and air_time (binge drop)
            let drops = vec![
                RawScheduleDrop {
                    id: "d-s2e1".into(),
                    show_id: Some("binge-1".into()),
                    show_title: "Binge Drama".into(),
                    episode_title: "Season 2 Opener".into(),
                    season_number: 2,
                    episode_number: 1,
                    air_date: "2026-11-10".into(),
                    air_time: Some("08:00".into()),
                    provider_id: "netflix_uk".into(),
                    provider_name: "Netflix UK".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: false,
                },
                RawScheduleDrop {
                    id: "d-s1e2".into(),
                    show_id: Some("binge-1".into()),
                    show_title: "Binge Drama".into(),
                    episode_title: "Episode 2".into(),
                    season_number: 1,
                    episode_number: 2,
                    air_date: "2026-11-10".into(),
                    air_time: Some("08:00".into()),
                    provider_id: "netflix_uk".into(),
                    provider_name: "Netflix UK".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: false,
                },
                RawScheduleDrop {
                    id: "d-s1e1".into(),
                    show_id: Some("binge-1".into()),
                    show_title: "Binge Drama".into(),
                    episode_title: "Episode 1".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-11-10".into(),
                    air_time: Some("08:00".into()),
                    provider_id: "netflix_uk".into(),
                    provider_name: "Netflix UK".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: false,
                },
            ];

            let enabled = HashSet::from(["netflix_uk".to_string()]);
            let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled, "2026-11-10");

            assert_eq!(cards.len(), 1);
            let card = &cards[0];
            // Tie-breaker must select Season 1 Episode 1 as earliest
            assert_eq!(card.season_number, 1);
            assert_eq!(card.episode_number, 1);
            assert_eq!(card.episode_title, "Episode 1");
            assert_eq!(card.total_episodes_in_window, 3);
        }
    }

    mod given_multiple_distinct_series_with_tie_breaking {
        use super::*;

        #[test]
        fn then_sorts_by_date_time_and_alphabetical_title() {
            // GIVEN multiple distinct series airing on the same date and time
            let drops = vec![
                RawScheduleDrop {
                    id: "d-zebra".into(),
                    show_id: Some("s-zebra".into()),
                    show_title: "Zebra Crossing".into(),
                    episode_title: "Pilot".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-11-10".into(),
                    air_time: Some("20:00".into()),
                    provider_id: "bbc_iplayer".into(),
                    provider_name: "BBC iPlayer".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: true,
                },
                RawScheduleDrop {
                    id: "d-alpha".into(),
                    show_id: Some("s-alpha".into()),
                    show_title: "Alpha Team".into(),
                    episode_title: "Pilot".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-11-10".into(),
                    air_time: Some("20:00".into()),
                    provider_id: "bbc_iplayer".into(),
                    provider_name: "BBC iPlayer".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: true,
                },
                RawScheduleDrop {
                    id: "d-early".into(),
                    show_id: Some("s-early".into()),
                    show_title: "Early Show".into(),
                    episode_title: "Ep 1".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-11-10".into(),
                    air_time: Some("12:00".into()),
                    provider_id: "bbc_iplayer".into(),
                    provider_name: "BBC iPlayer".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: true,
                },
                RawScheduleDrop {
                    id: "d-no-time".into(),
                    show_id: Some("s-no-time".into()),
                    show_title: "Air Time Missing".into(),
                    episode_title: "Ep 1".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-11-10".into(),
                    air_time: None, // Missing air time sorts first before 12:00
                    provider_id: "bbc_iplayer".into(),
                    provider_name: "BBC iPlayer".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: true,
                },
            ];

            let enabled = HashSet::from(["bbc_iplayer".to_string()]);
            let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled, "2026-11-10");

            assert_eq!(cards.len(), 4);
            assert_eq!(cards[0].show_title, "Air Time Missing");
            assert_eq!(cards[1].show_title, "Early Show");
            // Alphabetical tie-break between Alpha Team and Zebra Crossing at 20:00
            assert_eq!(cards[2].show_title, "Alpha Team");
            assert_eq!(cards[3].show_title, "Zebra Crossing");
        }
    }

    mod given_case_variants_and_whitespace_in_titles {
        use super::*;

        #[test]
        fn then_normalizes_and_deduplicates_to_single_card() {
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
            let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled, "2026-11-10");

            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].show_title, "Doctor Who");
            assert_eq!(cards[0].air_date, "2026-11-12");
            assert_eq!(cards[0].total_episodes_in_window, 2);
        }
    }
}

mod when_formatting_drop_subtitles {
    use super::*;

    #[test]
    fn then_formats_human_friendly_weekday_day_and_short_month() {
        assert_eq!(format_drop_subtitle("2026-11-10"), "Drops Tue, 10 Nov");
        assert_eq!(format_drop_subtitle("2026-11-11"), "Drops Wed, 11 Nov");
        assert_eq!(format_drop_subtitle("2026-11-12"), "Drops Thu, 12 Nov");
        assert_eq!(format_drop_subtitle("2026-11-13"), "Drops Fri, 13 Nov");
        assert_eq!(format_drop_subtitle("2026-11-14"), "Drops Sat, 14 Nov");
        assert_eq!(format_drop_subtitle("2026-11-15"), "Drops Sun, 15 Nov");
        assert_eq!(format_drop_subtitle("2026-11-16"), "Drops Mon, 16 Nov");
    }

    #[test]
    fn then_falls_back_gracefully_when_date_string_is_unparseable() {
        assert_eq!(format_drop_subtitle("2026-99-99"), "Drops 2026-99-99");
        assert_eq!(format_drop_subtitle("not-a-date"), "Drops not-a-date");
    }
}

mod when_converting_schedule_items {
    use super::*;

    #[test]
    fn then_converts_from_owned_schedule_item() {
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
    fn then_converts_from_referenced_schedule_item_with_empty_air_time_as_none() {
        let item = ScheduleItem {
            id: "item-ref".into(),
            show_title: "Ref Title".into(),
            episode_title: "Ref Ep".into(),
            season_number: 1,
            episode_number: 2,
            air_date: "2026-11-11".into(),
            air_time: "   ".into(),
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
}

mod when_building_dashboard_data {
    use super::*;

    #[test]
    fn then_serializes_and_deserializes_integrated_payload() {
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
                drop_subtitle: "Drops Tue, 10 Nov".into(),
                total_episodes_in_window: 1,
                in_watchlist: false,
                is_priority: false,
                watchlist_priority: false,
            }],
            premieres: vec![],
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
            up_next: vec![],
        };

        let json = serde_json::to_string(&dashboard).expect("serialize");
        let deserialized: DashboardData = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(deserialized.upcoming_drops.len(), 1);
        assert_eq!(
            deserialized.upcoming_drops[0].drop_subtitle,
            "Drops Tue, 10 Nov"
        );
        assert_eq!(deserialized.trending_shows.len(), 1);
        assert_eq!(deserialized.trending_shows[0].title, "Rivals");
        assert_eq!(deserialized.trending_shows[0].id, "show-1");
    }

    mod when_exercising_all_date_and_formatting_branches {
        use super::*;
        use engine::pure::drops::{format_drop_subtitle, is_within_window};

        #[test]
        fn then_covers_all_calendar_months_and_weekdays() {
            let dates = [
                ("2026-01-01", "Drops Thu, 1 Jan"),
                ("2026-02-01", "Drops Sun, 1 Feb"),
                ("2026-03-01", "Drops Sun, 1 Mar"),
                ("2026-04-01", "Drops Wed, 1 Apr"),
                ("2026-05-01", "Drops Fri, 1 May"),
                ("2026-06-01", "Drops Mon, 1 Jun"),
                ("2026-07-01", "Drops Wed, 1 Jul"),
                ("2026-08-01", "Drops Sat, 1 Aug"),
                ("2026-09-01", "Drops Tue, 1 Sep"),
                ("2026-10-01", "Drops Thu, 1 Oct"),
                ("2026-11-01", "Drops Sun, 1 Nov"),
                ("2026-12-01", "Drops Tue, 1 Dec"),
                ("2026-11-06", "Drops Fri, 6 Nov"),
                ("2026-11-07", "Drops Sat, 7 Nov"),
                ("2026-11-09", "Drops Mon, 9 Nov"),
                ("2026-11-10", "Drops Tue, 10 Nov"),
                ("2026-11-11", "Drops Wed, 11 Nov"),
            ];
            for (date, expected) in dates {
                assert_eq!(format_drop_subtitle(date), expected);
            }
            assert_eq!(format_drop_subtitle("not-a-date"), "Drops not-a-date");
        }

        #[test]
        fn then_validates_window_boundaries_and_invalid_date_branches() {
            assert!(is_within_window("2024-02-29", "2024-02-20", 14));
            assert!(!is_within_window("invalid", "2026-11-10", 14));
            assert!(!is_within_window("2026-11-10", "invalid", 14));
            assert!(!is_within_window("2026-02-29", "2026-02-20", 14)); // 2026 not leap
            assert!(!is_within_window("1900-02-29", "1900-02-20", 14)); // 1900 not leap
            assert!(!is_within_window("2026-04-31", "2026-04-20", 14)); // Apr has 30 days
            assert!(!is_within_window("2026-00-10", "2026-01-01", 14)); // month 0
            assert!(!is_within_window("2026-13-10", "2026-01-01", 14)); // month 13
            assert!(!is_within_window("2026-01-00", "2026-01-01", 14)); // day 0
            assert!(!is_within_window("2026-01-32", "2026-01-01", 14)); // day 32
            assert!(!is_within_window("0000-01-01", "2026-01-01", 14)); // year 0
            assert!(!is_within_window("10000-01-01", "2026-01-01", 14)); // year 10000
            assert!(!is_within_window("not-three-parts", "2026-01-01", 14));
            assert!(!is_within_window("aa-bb-cc", "2026-01-01", 14));
        }

        #[test]
        fn then_backfills_missing_metadata_from_group_drops() {
            let drops = vec![
                RawScheduleDrop {
                    id: "ep1".into(),
                    show_id: None,
                    show_title: "Backfill Show".into(),
                    episode_title: "Ep 1".into(),
                    season_number: 1,
                    episode_number: 1,
                    air_date: "2026-11-10".into(),
                    air_time: None,
                    provider_id: "p1".into(),
                    provider_name: "P1".into(),
                    network_name: None,
                    poster_url: None,
                    is_free_to_air: false,
                },
                RawScheduleDrop {
                    id: "ep2".into(),
                    show_id: Some("show-bf".into()),
                    show_title: "Backfill Show".into(),
                    episode_title: "Ep 2".into(),
                    season_number: 1,
                    episode_number: 2,
                    air_date: "2026-11-17".into(),
                    air_time: Some("20:00".into()),
                    provider_id: "p1".into(),
                    provider_name: "P1".into(),
                    network_name: Some("Network X".into()),
                    poster_url: Some("https://example.com/poster.jpg".into()),
                    is_free_to_air: false,
                },
            ];
            let enabled = HashSet::from(["p1".to_string()]);
            let cards = DropDeduplicator::deduplicate_drops(&drops, &enabled, "2026-11-10");
            assert_eq!(cards.len(), 1);
            assert_eq!(cards[0].show_id, Some("show-bf".into()));
            assert_eq!(cards[0].network_name, Some("Network X".into()));
            assert_eq!(
                cards[0].poster_url,
                Some("https://example.com/poster.jpg".into())
            );
            assert_eq!(cards[0].total_episodes_in_window, 2);
        }
    }
}
