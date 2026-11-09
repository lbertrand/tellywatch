mod when_calculating_progress_and_up_next {
    use engine::pure::up_next::UpNextEngine;
    use shared::models::{EpisodeRecord, UpNextEpisode, WatchedEpisode};

    mod given_partially_watched_season {
        use super::*;

        #[test]
        fn then_identifies_lowest_unwatched_episode_and_computes_percentage() {
            let episodes = vec![
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 1,
                    name: "Pilot".into(),
                    air_date: Some("2026-01-01".into()),
                    overview: None,
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 2,
                    name: "Second".into(),
                    air_date: Some("2026-01-08".into()),
                    overview: None,
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 3,
                    name: "Third".into(),
                    air_date: Some("2026-01-15".into()),
                    overview: None,
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 4,
                    name: "Fourth".into(),
                    air_date: Some("2026-01-22".into()),
                    overview: None,
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 5,
                    name: "Fifth".into(),
                    air_date: Some("2026-01-29".into()),
                    overview: None,
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 6,
                    name: "Finale".into(),
                    air_date: Some("2026-02-05".into()),
                    overview: None,
                    ..Default::default()
                },
            ];

            let watched = vec![
                WatchedEpisode {
                    season_number: 1,
                    episode_number: 1,
                    watched_at: 100,
                },
                WatchedEpisode {
                    season_number: 1,
                    episode_number: 2,
                    watched_at: 200,
                },
            ];

            let progress = UpNextEngine::calculate_progress(&episodes, &watched);
            assert_eq!(progress.total_episodes, 6);
            assert_eq!(progress.watched_episodes, 2);
            assert!((progress.percentage - 33.333336).abs() < 0.01);
            assert!(!progress.is_completed);
            assert_eq!(
                progress.up_next,
                Some(UpNextEpisode {
                    season_number: 1,
                    episode_number: 3,
                    title: "Third".into(),
                    air_date: Some("2026-01-15".into()),
                })
            );
        }
    }

    mod given_all_episodes_watched {
        use super::*;

        #[test]
        fn then_percentage_is_100_and_completed_is_true() {
            let episodes = vec![
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 1,
                    name: "Pilot".into(),
                    air_date: Some("2026-01-01".into()),
                    overview: None,
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 2,
                    name: "Finale".into(),
                    air_date: Some("2026-01-08".into()),
                    overview: None,
                    ..Default::default()
                },
            ];

            let watched = vec![
                WatchedEpisode {
                    season_number: 1,
                    episode_number: 1,
                    watched_at: 100,
                },
                WatchedEpisode {
                    season_number: 1,
                    episode_number: 2,
                    watched_at: 200,
                },
            ];

            let progress = UpNextEngine::calculate_progress(&episodes, &watched);
            assert_eq!(progress.total_episodes, 2);
            assert_eq!(progress.watched_episodes, 2);
            assert_eq!(progress.percentage, 100.0);
            assert!(progress.is_completed);
            assert_eq!(progress.up_next, None);
        }
    }

    mod given_zero_episodes {
        use super::*;

        #[test]
        fn then_percentage_is_zero_and_up_next_is_none() {
            let episodes = vec![];
            let watched = vec![];

            let progress = UpNextEngine::calculate_progress(&episodes, &watched);
            assert_eq!(progress.total_episodes, 0);
            assert_eq!(progress.watched_episodes, 0);
            assert_eq!(progress.percentage, 0.0);
            assert!(!progress.is_completed);
            assert_eq!(progress.up_next, None);
        }
    }

    mod given_multiple_seasons_unordered {
        use super::*;

        #[test]
        fn then_orders_by_season_and_episode_ascending() {
            let episodes = vec![
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 2,
                    episode_number: 1,
                    name: "S02E01".into(),
                    air_date: Some("2027-01-01".into()),
                    overview: None,
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 2,
                    name: "S01E02".into(),
                    air_date: Some("2026-01-08".into()),
                    overview: None,
                    ..Default::default()
                },
                EpisodeRecord {
                    show_id: "show-1".into(),
                    season_number: 1,
                    episode_number: 1,
                    name: "S01E01".into(),
                    air_date: Some("2026-01-01".into()),
                    overview: None,
                    ..Default::default()
                },
            ];

            let watched = vec![WatchedEpisode {
                season_number: 1,
                episode_number: 1,
                watched_at: 100,
            }];

            let progress = UpNextEngine::calculate_progress(&episodes, &watched);
            assert_eq!(progress.total_episodes, 3);
            assert_eq!(progress.watched_episodes, 1);
            assert_eq!(
                progress.up_next,
                Some(UpNextEpisode {
                    season_number: 1,
                    episode_number: 2,
                    title: "S01E02".into(),
                    air_date: Some("2026-01-08".into()),
                })
            );

            let up_next = UpNextEngine::compute_up_next(&episodes, &watched);
            assert_eq!(
                up_next,
                Some(UpNextEpisode {
                    season_number: 1,
                    episode_number: 2,
                    title: "S01E02".into(),
                    air_date: Some("2026-01-08".into()),
                })
            );
        }
    }
}
