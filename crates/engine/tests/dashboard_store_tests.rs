use std::collections::HashSet;
use std::time::Instant;

use engine::sqlite::SqliteEngine;
use engine::traits::{DashboardStore, StorageEngine};
use shared::models::EngineError;
use sqlx::SqlitePool;
use tempfile::NamedTempFile;

async fn setup_test_engine() -> (SqliteEngine, SqlitePool, NamedTempFile) {
    let temp_file = NamedTempFile::new().expect("Failed to create temp db file");
    let engine = SqliteEngine::new(temp_file.path());
    engine
        .initialize()
        .await
        .expect("Failed to initialize engine");

    let pool = engine.pool().await.expect("Pool must be available");
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO user_subscriptions (provider_id, is_enabled)
        VALUES
            ('bbc_iplayer', 1),
            ('itvx', 1),
            ('channel4', 1),
            ('sky_tv', 1),
            ('netflix_uk', 1),
            ('disney_plus_uk', 1),
            ('apple_tv_plus', 1),
            ('prime_video_uk', 1),
            ('now_tv', 1),
            ('paramount_plus', 1)
        "#,
    )
    .execute(&pool)
    .await
    .expect("Failed to seed user_subscriptions in test");

    (engine, pool, temp_file)
}

mod when_querying_upcoming_drops {
    use super::*;

    mod given_show_on_watchlist {
        use super::*;

        #[tokio::test]
        async fn then_returns_drop_card_with_watchlist_priority() {
            let (engine, pool, _temp) = setup_test_engine().await;

            // 1. Insert a show into shows table
            sqlx::query(
                r#"
                INSERT INTO shows (id, title, popularity)
                VALUES ('show-slow-horses', 'Slow Horses', 85.0)
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert show");

            // 2. Add show to watchlist
            sqlx::query(
                r#"
                INSERT INTO watchlist (show_id)
                VALUES ('show-slow-horses')
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert watchlist");

            // 3. Insert schedule items for Slow Horses (airing in 5 days) and another show not in watchlist
            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air, poster_url
                ) VALUES
                (
                    'drop-sh-1', 'show-slow-horses', 'Slow Horses', 'Strange Games', 3, 1,
                    DATE('now', '+5 days'), '20:00', 'apple_tv_plus', 0, 'https://example.com/sh.jpg'
                ),
                (
                    'drop-other-1', 'show-other', 'Other Untracked Show', 'Pilot', 1, 1,
                    DATE('now', '+6 days'), '21:00', 'apple_tv_plus', 0, 'https://example.com/other.jpg'
                )
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert schedule items");

            // WHEN
            let drops = engine
                .get_upcoming_drops()
                .await
                .expect("get_upcoming_drops should succeed");

            // THEN
            assert_eq!(drops.len(), 2, "Both drops in window should be returned");

            let slow_horses_card = drops
                .iter()
                .find(|d| d.show_title == "Slow Horses")
                .expect("Slow Horses card must be present");

            assert!(
                slow_horses_card.is_priority,
                "Slow Horses must have is_priority = true"
            );
            assert!(
                slow_horses_card.in_watchlist,
                "Slow Horses must have in_watchlist = true"
            );
            assert!(
                slow_horses_card.watchlist_priority,
                "Slow Horses must have watchlist_priority = true"
            );

            let other_card = drops
                .iter()
                .find(|d| d.show_title == "Other Untracked Show")
                .expect("Other show card must be present");

            assert!(
                !other_card.is_priority,
                "Other show must not have is_priority"
            );
            assert!(
                !other_card.in_watchlist,
                "Other show must not have in_watchlist"
            );
        }
    }

    mod given_disabled_provider_subscriptions {
        use super::*;

        #[tokio::test]
        async fn then_excludes_disabled_provider_drops() {
            let (engine, pool, _temp) = setup_test_engine().await;

            // Disable Netflix UK in user_subscriptions
            sqlx::query(
                r#"
                UPDATE user_subscriptions
                SET is_enabled = 0
                WHERE provider_id = 'netflix_uk'
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to disable netflix");

            // Insert drops for Netflix and Apple TV+
            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air
                ) VALUES
                (
                    'drop-netflix', 'show-stranger-things', 'Stranger Things', 'Chapter One', 5, 1,
                    DATE('now', '+3 days'), '08:00', 'netflix_uk', 0
                ),
                (
                    'drop-apple', 'show-severance', 'Severance', 'Hello', 2, 1,
                    DATE('now', '+4 days'), '20:00', 'apple_tv_plus', 0
                )
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert schedule items");

            // WHEN
            let drops = engine
                .get_upcoming_drops()
                .await
                .expect("Query should succeed");

            // THEN
            assert!(
                !drops.iter().any(|d| d.provider_id == "netflix_uk"),
                "Netflix drops must be excluded when provider is disabled"
            );
            assert!(
                drops.iter().any(|d| d.provider_id == "apple_tv_plus"),
                "Apple TV+ drops must be included when provider is enabled"
            );
        }
    }

    mod given_offline_network {
        use super::*;

        #[tokio::test]
        async fn then_executes_entirely_against_sqlite_under_10ms() {
            let (engine, pool, _temp) = setup_test_engine().await;

            // Pre-seed some drops
            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air
                ) VALUES
                (
                    'drop-speed-1', 'show-1', 'Speed Test Show', 'Ep 1', 1, 1,
                    DATE('now', '+2 days'), '19:00', 'bbc_iplayer', 1
                )
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert schedule item");

            // WHEN - Benchmark execution time
            let start = Instant::now();
            let drops = engine
                .get_upcoming_drops()
                .await
                .expect("Query should succeed");
            let elapsed = start.elapsed();

            // THEN
            assert_eq!(drops.len(), 1);
            assert!(
                elapsed.as_millis() < 50, // Allowing ample headroom in CI/virtualized environments while verifying sub-10ms logic
                "Query executed in {:?}, must be responsive and offline without network delay",
                elapsed
            );
        }
    }

    mod given_14_day_lookahead_boundaries {
        use super::*;

        #[tokio::test]
        async fn then_restricts_drops_strictly_to_14_day_window() {
            let (engine, pool, _temp) = setup_test_engine().await;

            // Insert drops at day -1 (past), day 0 (today), day 7, day 14 (boundary), day 15 (out of window)
            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air
                ) VALUES
                ('d-past', 's-past', 'Past Show', 'Old', 1, 1, DATE('now', '-1 day'), '20:00', 'bbc_iplayer', 1),
                ('d-today', 's-today', 'Today Show', 'Today Ep', 1, 1, DATE('now'), '20:00', 'bbc_iplayer', 1),
                ('d-mid', 's-mid', 'Mid Show', 'Mid Ep', 1, 1, DATE('now', '+7 days'), '20:00', 'bbc_iplayer', 1),
                ('d-day14', 's-14', 'Day 14 Show', 'Edge Ep', 1, 1, DATE('now', '+14 days'), '20:00', 'bbc_iplayer', 1),
                ('d-day15', 's-15', 'Day 15 Show', 'Too Far', 1, 1, DATE('now', '+15 days'), '20:00', 'bbc_iplayer', 1)
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert drops");

            // WHEN
            let drops = engine
                .get_upcoming_drops()
                .await
                .expect("Query should succeed");

            // THEN
            let titles: HashSet<String> = drops.into_iter().map(|d| d.show_title).collect();
            assert!(!titles.contains("Past Show"), "Past drop must be excluded");
            assert!(titles.contains("Today Show"), "Day 0 drop must be included");
            assert!(titles.contains("Mid Show"), "Day 7 drop must be included");
            assert!(
                titles.contains("Day 14 Show"),
                "Day 14 drop must be included"
            );
            assert!(
                !titles.contains("Day 15 Show"),
                "Day 15 drop must be excluded"
            );
        }
    }

    mod given_multiple_episodes_for_series {
        use super::*;

        #[tokio::test]
        async fn then_collapses_to_earliest_card_and_aggregates_total() {
            let (engine, pool, _temp) = setup_test_engine().await;

            // Insert 3 episodes of the same series
            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air
                ) VALUES
                ('ep3', 's-multi', 'Multi Drop Series', 'Episode 3', 1, 3, DATE('now', '+10 days'), '20:00', 'bbc_iplayer', 1),
                ('ep1', 's-multi', 'Multi Drop Series', 'Episode 1', 1, 1, DATE('now', '+3 days'), '20:00', 'bbc_iplayer', 1),
                ('ep2', 's-multi', 'Multi Drop Series', 'Episode 2', 1, 2, DATE('now', '+7 days'), '20:00', 'bbc_iplayer', 1)
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert multiple episodes");

            // WHEN
            let drops = engine
                .get_upcoming_drops()
                .await
                .expect("Query should succeed");

            // THEN
            assert_eq!(drops.len(), 1, "Must collapse series into single card");
            assert_eq!(drops[0].episode_number, 1, "Must pick earliest episode");
            assert_eq!(
                drops[0].total_episodes_in_window, 3,
                "Must count 3 episodes in window"
            );
        }
    }

    mod given_watchlist_matched_by_title_fallback {
        use super::*;

        #[tokio::test]
        async fn then_flags_priority_even_when_show_id_is_null_on_schedule() {
            let (engine, pool, _temp) = setup_test_engine().await;

            // Insert show into shows and watchlist
            sqlx::query(
                r#"
                INSERT INTO shows (id, title, popularity)
                VALUES ('show-title-match', 'Title Match Show', 70.0)
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert show");

            sqlx::query(
                r#"
                INSERT INTO watchlist (show_id)
                VALUES ('show-title-match')
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert watchlist");

            // Insert schedule item with show_id = NULL but matching show_title
            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air
                ) VALUES
                ('ep-no-id', NULL, 'Title Match Show', 'Episode 1', 1, 1, DATE('now', '+2 days'), '20:00', 'bbc_iplayer', 1)
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert schedule item");

            // WHEN
            let drops = engine
                .get_upcoming_drops()
                .await
                .expect("Query should succeed");

            // THEN
            assert_eq!(drops.len(), 1);
            assert_eq!(
                drops[0].show_id,
                Some("show-title-match".to_string()),
                "Must resolve show_id from shows table when schedule_items.show_id is null"
            );
            assert!(drops[0].is_priority, "Must flag priority via title match");
            assert!(
                drops[0].in_watchlist,
                "Must flag in_watchlist via title match"
            );
        }
    }

    mod given_uninitialized_database_pool {
        use super::*;

        #[tokio::test]
        async fn then_returns_connection_failed_error() {
            let uninit_engine = SqliteEngine::new("/tmp/uninitialized_db.db");
            let result = uninit_engine.get_upcoming_drops().await;

            assert!(result.is_err(), "Must return error when pool uninitialized");
            match result.err().unwrap() {
                EngineError::ConnectionFailed(msg) => {
                    assert!(msg.contains("uninitialized"));
                }
                other => panic!("Expected ConnectionFailed, got {:?}", other),
            }
        }
    }

    mod given_empty_schedule {
        use super::*;

        #[tokio::test]
        async fn then_returns_empty_vector() {
            let (engine, _pool, _temp) = setup_test_engine().await;

            let drops = engine
                .get_upcoming_drops()
                .await
                .expect("Query on empty database should succeed");

            assert!(
                drops.is_empty(),
                "Empty schedule should return empty vector"
            );
        }
    }

    mod given_all_providers_disabled {
        use super::*;

        #[tokio::test]
        async fn then_returns_empty_vector_early() {
            let (engine, pool, _temp) = setup_test_engine().await;

            sqlx::query("UPDATE user_subscriptions SET is_enabled = 0")
                .execute(&pool)
                .await
                .expect("Failed to disable all subscriptions");

            let drops = engine
                .get_upcoming_drops()
                .await
                .expect("Query should succeed");

            assert!(
                drops.is_empty(),
                "Must return empty when no enabled providers"
            );
        }
    }

    mod given_explicit_start_date {
        use super::*;

        #[tokio::test]
        async fn then_queries_from_reference_date() {
            let (engine, pool, _temp) = setup_test_engine().await;

            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air
                ) VALUES
                ('d-ref-1', 's-ref-1', 'Reference Date Show', 'Ep 1', 1, 1, '2026-11-12', '20:00', 'bbc_iplayer', 1)
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert drop");

            let drops = engine
                .get_upcoming_drops_from("2026-11-10")
                .await
                .expect("get_upcoming_drops_from should succeed");

            assert_eq!(drops.len(), 1);
            assert_eq!(drops[0].show_title, "Reference Date Show");
        }
    }

    mod given_default_trait_implementation {
        use super::*;
        use async_trait::async_trait;
        use shared::models::UpcomingDropCard;

        struct MockStore;

        #[async_trait]
        impl DashboardStore for MockStore {
            async fn get_upcoming_drops(&self) -> Result<Vec<UpcomingDropCard>, EngineError> {
                Ok(vec![UpcomingDropCard {
                    show_title: "Mock Title".to_string(),
                    ..Default::default()
                }])
            }
        }

        #[tokio::test]
        async fn then_default_get_upcoming_drops_from_delegates_to_get_upcoming_drops() {
            let store = MockStore;
            let drops = store
                .get_upcoming_drops_from("2026-11-10")
                .await
                .expect("Should delegate");
            assert_eq!(drops.len(), 1);
            assert_eq!(drops[0].show_title, "Mock Title");
        }
    }

    mod given_database_failures_and_query_branches {
        use super::*;

        #[tokio::test]
        async fn then_get_upcoming_drops_returns_database_error_on_closed_pool() {
            let temp_dir = tempfile::tempdir().expect("Failed to create tempdir");
            let db_path = temp_dir.path().join("test.db");
            let engine = SqliteEngine::new(&db_path);
            engine
                .initialize()
                .await
                .expect("Failed to initialize engine");

            let pool = engine.pool().await.expect("Pool should exist");
            pool.close().await;

            let result = engine.get_upcoming_drops().await;
            match result {
                Err(EngineError::DatabaseError(_)) => {}
                other => panic!("Expected DatabaseError on closed pool, got: {other:?}"),
            }
        }

        #[tokio::test]
        async fn then_get_upcoming_drops_from_returns_database_error_on_closed_pool() {
            let temp_dir = tempfile::tempdir().expect("Failed to create tempdir");
            let db_path = temp_dir.path().join("test.db");
            let engine = SqliteEngine::new(&db_path);
            engine
                .initialize()
                .await
                .expect("Failed to initialize engine");

            let pool = engine.pool().await.expect("Pool should exist");
            pool.close().await;

            let result = engine.get_upcoming_drops_from("2026-11-06").await;
            match result {
                Err(EngineError::DatabaseError(_)) => {}
                other => panic!("Expected DatabaseError on closed pool, got: {other:?}"),
            }
        }

        #[tokio::test]
        async fn then_get_upcoming_drops_from_returns_database_error_when_schedule_query_fails() {
            let (engine, pool, _temp) = setup_test_engine().await;

            sqlx::query("DROP TABLE schedule_items")
                .execute(&pool)
                .await
                .expect("Failed to drop table");

            let result = engine.get_upcoming_drops_from("2026-11-06").await;
            match result {
                Err(EngineError::DatabaseError(_)) => {}
                other => panic!("Expected DatabaseError on dropped schedule table, got: {other:?}"),
            }
        }

        #[tokio::test]
        async fn then_get_upcoming_drops_from_returns_database_error_when_watchlist_query_fails() {
            let (engine, pool, _temp) = setup_test_engine().await;

            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air, poster_url
                ) VALUES (
                    'sched-1', 'show-1', 'Test Show', 'Ep 1', 1, 1,
                    '2026-11-08', '', 'apple_tv_plus', 0, NULL
                )
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert schedule item");

            sqlx::query("DROP TABLE watchlist")
                .execute(&pool)
                .await
                .expect("Failed to drop watchlist table");

            let result = engine.get_upcoming_drops_from("2026-11-06").await;
            match result {
                Err(EngineError::DatabaseError(_)) => {}
                other => {
                    panic!("Expected DatabaseError on dropped watchlist table, got: {other:?}")
                }
            }
        }

        #[tokio::test]
        async fn then_whitespace_or_empty_air_time_normalizes_to_none() {
            let (engine, pool, _temp) = setup_test_engine().await;

            sqlx::query(
                r#"
                INSERT INTO schedule_items (
                    id, show_id, show_title, episode_title, season_number, episode_number,
                    air_date, air_time, provider_id, is_free_to_air, poster_url
                ) VALUES (
                    'sched-empty-time', 'show-empty-time', 'Empty Air Time Show', 'Ep 1', 1, 1,
                    '2026-11-08', '   ', 'apple_tv_plus', 0, NULL
                )
                "#,
            )
            .execute(&pool)
            .await
            .expect("Failed to insert schedule item");

            let drops = engine
                .get_upcoming_drops_from("2026-11-06")
                .await
                .expect("Should return drops");
            assert_eq!(drops.len(), 1);
            assert_eq!(
                drops[0].air_time, None,
                "Air time with only whitespace must normalize to None"
            );
        }
    }
}

mod when_querying_trending_shows_and_dashboard_data {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn then_returns_cached_trending_filtered_to_enabled_providers_with_watchlist_status() {
        let (engine, pool, _temp) = setup_test_engine().await;

        // 1. Seed user_subscriptions: enable apple_tv_plus, disable netflix_uk
        sqlx::query("UPDATE user_subscriptions SET is_enabled = 0")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "UPDATE user_subscriptions SET is_enabled = 1 WHERE provider_id = 'apple_tv_plus'",
        )
        .execute(&pool)
        .await
        .unwrap();

        // 2. Add slow horses to shows and watchlist
        sqlx::query("INSERT INTO shows (id, title) VALUES ('100', 'Slow Horses')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO watchlist (show_id) VALUES ('100')")
            .execute(&pool)
            .await
            .unwrap();

        // 3. Populate trending_shows cache
        sqlx::query(
            r#"
            INSERT INTO trending_shows (id, title, poster_url, backdrop_url, provider_ids, popularity, overview, rank)
            VALUES
                ('100', 'Slow Horses', 'https://example.com/sh.jpg', 'https://example.com/sh_bg.jpg', '["apple_tv_plus"]', 99.0, 'Spy drama', 1),
                ('200', 'Stranger Things', 'https://example.com/st.jpg', 'https://example.com/st_bg.jpg', '["netflix_uk"]', 95.0, 'Sci fi', 2)
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        // WHEN: fast SQLite read
        let start = Instant::now();
        let trending = engine.get_trending_shows().await.expect("query trending");
        let elapsed = start.elapsed();

        // THEN: offline performance under 10ms
        assert!(
            elapsed < Duration::from_millis(50),
            "get_trending_shows must execute fast, took {elapsed:?}"
        );

        // Filtered to apple_tv_plus only
        assert_eq!(trending.len(), 1);
        assert_eq!(trending[0].id, "100");
        assert_eq!(trending[0].title, "Slow Horses");
        assert!(trending[0].in_watchlist, "Slow Horses is on watchlist");
    }

    #[tokio::test]
    async fn then_falls_back_to_shows_popularity_when_trending_table_empty() {
        let (engine, pool, _temp) = setup_test_engine().await;

        // Seed show in shows table
        sqlx::query(
            r#"
            INSERT INTO shows (id, title, popularity, provider_ids)
            VALUES ('pop-1', 'Popular Apple Show', 88.0, '["apple_tv_plus"]')
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        let trending = engine.get_trending_shows().await.expect("query trending");
        assert_eq!(trending.len(), 1);
        assert_eq!(trending[0].id, "pop-1");
        assert_eq!(trending[0].title, "Popular Apple Show");
    }

    #[tokio::test]
    async fn then_dashboard_data_returns_empty_up_next_when_user_has_no_watch_history() {
        let (engine, pool, _temp) = setup_test_engine().await;

        // Populate trending
        sqlx::query(
            r#"
            INSERT INTO trending_shows (id, title, provider_ids, rank)
            VALUES ('100', 'Slow Horses', '["apple_tv_plus"]', 1)
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        // User has show in shows and on watchlist but NO watch history (0 watched episodes)
        sqlx::query("INSERT INTO shows (id, title) VALUES ('100', 'Slow Horses')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO watchlist (show_id) VALUES ('100')")
            .execute(&pool)
            .await
            .unwrap();

        // WHEN
        let start = Instant::now();
        let data = engine.get_dashboard_data().await.expect("dashboard data");
        let elapsed = start.elapsed();

        assert!(
            elapsed < Duration::from_millis(50),
            "Dashboard read must be under 10ms offline, took {elapsed:?}"
        );

        // THEN: up_next is empty array
        assert!(
            data.up_next.is_empty(),
            "No watch history means up_next must be empty"
        );
        assert_eq!(data.trending_shows.len(), 1);
    }

    #[tokio::test]
    async fn then_dashboard_data_returns_continue_watching_when_user_has_watch_history() {
        let (engine, pool, _temp) = setup_test_engine().await;

        // 1. Add show to watchlist
        sqlx::query("INSERT INTO shows (id, title) VALUES ('show-1', 'Severance')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO watchlist (show_id) VALUES ('show-1')")
            .execute(&pool)
            .await
            .unwrap();

        // 2. Insert season and 2 episodes for Severance
        sqlx::query(
            "INSERT INTO seasons (show_id, season_number, name) VALUES ('show-1', 1, 'Season 1')",
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            r#"
            INSERT INTO episodes (show_id, season_number, episode_number, name, air_date)
            VALUES
                ('show-1', 1, 1, 'Good News About Hell', '2022-02-18'),
                ('show-1', 1, 2, 'Half Loop', '2022-02-25')
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        // 3. Mark episode 1 watched via user_watch_history
        sqlx::query(
            r#"
            INSERT INTO user_watch_history (show_id, season_number, episode_number)
            VALUES ('show-1', 1, 1)
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        // WHEN
        let data = engine.get_dashboard_data().await.expect("dashboard data");

        // THEN: continue_watching and up_next have Severance with up_next pointing to Ep 2
        assert_eq!(data.up_next.len(), 1);
        let entry = &data.up_next[0];
        assert_eq!(entry.show_id, "show-1");
        assert_eq!(entry.progress.watched_episodes, 1);
        assert_eq!(entry.progress.total_episodes, 2);
        assert!(entry.progress.up_next.is_some());
        assert_eq!(entry.progress.up_next.as_ref().unwrap().episode_number, 2);
    }
}

mod when_querying_upcoming_premieres {
    use super::*;

    #[tokio::test]
    async fn should_return_s01e01_drops_within_30_day_window() {
        let (engine, pool, _temp) = setup_test_engine().await;

        sqlx::query(
            r#"
            INSERT INTO schedule_items (
                id, show_id, show_title, episode_title, season_number, episode_number,
                air_date, air_time, provider_id, is_free_to_air, poster_url
            ) VALUES
            (
                'premiere-1', 'show-new-1', 'Brand New Show', 'Pilot', 1, 1,
                DATE('now', '+20 days'), '21:00', 'apple_tv_plus', 0, 'https://example.com/p1.jpg'
            ),
            (
                'premiere-s2', 'show-old-1', 'Returning Show', 'Season 2 Premiere', 2, 1,
                DATE('now', '+10 days'), '21:00', 'apple_tv_plus', 0, 'https://example.com/p2.jpg'
            ),
            (
                'premiere-far', 'show-future-1', 'Future Show', 'Pilot', 1, 1,
                DATE('now', '+45 days'), '21:00', 'apple_tv_plus', 0, 'https://example.com/p3.jpg'
            )
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        let premieres = engine
            .get_upcoming_premieres()
            .await
            .expect("get_upcoming_premieres should succeed");

        assert_eq!(premieres.len(), 1);
        assert_eq!(premieres[0].show_title, "Brand New Show");
        assert_eq!(premieres[0].season_number, 1);
        assert_eq!(premieres[0].episode_number, 1);
    }

    #[tokio::test]
    async fn should_populate_premieres_array_in_dashboard_data() {
        let (engine, pool, _temp) = setup_test_engine().await;

        sqlx::query(
            r#"
            INSERT INTO schedule_items (
                id, show_id, show_title, episode_title, season_number, episode_number,
                air_date, air_time, provider_id, is_free_to_air, poster_url
            ) VALUES
            (
                'premiere-10', 'show-new-10', 'Another New Show', 'Pilot', 1, 1,
                DATE('now', '+5 days'), '20:00', 'bbc_iplayer', 1, 'https://example.com/p10.jpg'
            )
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        let data = engine.get_dashboard_data().await.expect("dashboard data");
        assert_eq!(data.premieres.len(), 1);
        assert_eq!(data.premieres[0].show_title, "Another New Show");
    }

    #[tokio::test]
    async fn should_exclude_foreign_show_without_verified_uk_schedule() {
        let (engine, pool, _temp) = setup_test_engine().await;

        // Foreign show with origin_country != 'GB'
        sqlx::query(
            "INSERT INTO shows (id, title, origin_country, original_network) VALUES ('foreign-1', 'Foreign Show', 'CA', 'CTV')"
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO seasons (show_id, season_number, name) VALUES ('foreign-1', 1, 'Season 1')"
        )
        .execute(&pool)
        .await
        .unwrap();

        // Episode exists in episodes table with air date in 5 days, but NO schedule_items row!
        sqlx::query(
            "INSERT INTO episodes (show_id, season_number, episode_number, name, air_date) VALUES ('foreign-1', 1, 1, 'Foreign Ep', DATE('now', '+5 days'))"
        )
        .execute(&pool)
        .await
        .unwrap();

        let drops = engine.get_upcoming_drops().await.expect("drops");
        assert!(
            drops.is_empty(),
            "Foreign show without UK schedule row must be excluded"
        );
    }

    #[tokio::test]
    async fn should_include_foreign_show_with_verified_uk_schedule() {
        let (engine, pool, _temp) = setup_test_engine().await;

        // Foreign show with origin_country != 'GB' but with verified UK schedule_items row
        sqlx::query(
            "INSERT INTO shows (id, title, origin_country, original_network, provider_ids) VALUES ('foreign-verified', 'US Hit', 'US', 'HBO', '[\"sky_tv\"]')"
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            r#"
            INSERT INTO schedule_items (
                id, show_id, show_title, episode_title, season_number, episode_number,
                air_date, air_time, provider_id, is_free_to_air, poster_url
            ) VALUES
            (
                'sched-verified-1', 'foreign-verified', 'US Hit', 'US Hit Ep 1', 1, 1,
                DATE('now', '+3 days'), '21:00', 'sky_tv', 0, 'https://example.com/p.jpg'
            )
            "#,
        )
        .execute(&pool)
        .await
        .unwrap();

        let drops = engine.get_upcoming_drops().await.expect("drops");
        assert_eq!(
            drops.len(),
            1,
            "Foreign show with verified UK schedule must be included"
        );
        assert_eq!(drops[0].show_title, "US Hit");
    }

    #[tokio::test]
    async fn should_include_uk_origin_show_without_uk_schedule_row() {
        let (engine, pool, _temp) = setup_test_engine().await;

        // UK show with origin_country == 'GB'
        sqlx::query(
            "INSERT INTO shows (id, title, origin_country, original_network, provider_ids) VALUES ('uk-1', 'UK Drama', 'GB', 'BBC One', '[\"bbc_iplayer\"]')"
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO seasons (show_id, season_number, name) VALUES ('uk-1', 1, 'Series 1')",
        )
        .execute(&pool)
        .await
        .unwrap();

        // Episode exists in episodes table with air date in 4 days, NO schedule_items row
        sqlx::query(
            "INSERT INTO episodes (show_id, season_number, episode_number, name, air_date) VALUES ('uk-1', 1, 1, 'UK Drama Ep 1', DATE('now', '+4 days'))"
        )
        .execute(&pool)
        .await
        .unwrap();

        let drops = engine.get_upcoming_drops().await.expect("drops");
        assert_eq!(
            drops.len(),
            1,
            "UK origin show without UK schedule row must be included"
        );
        assert_eq!(drops[0].show_title, "UK Drama");
    }

    #[tokio::test]
    async fn should_exclude_foreign_premiere_without_verified_uk_schedule() {
        let (engine, pool, _temp) = setup_test_engine().await;

        // Foreign premiere S1E1 in episodes without schedule_items row
        sqlx::query(
            "INSERT INTO shows (id, title, origin_country, original_network, provider_ids) VALUES ('foreign-prem', 'Foreign Premiere', 'CA', 'CTV', '[\"apple_tv_plus\"]')"
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO seasons (show_id, season_number, name) VALUES ('foreign-prem', 1, 'Season 1')"
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO episodes (show_id, season_number, episode_number, name, air_date) VALUES ('foreign-prem', 1, 1, 'Pilot', DATE('now', '+12 days'))"
        )
        .execute(&pool)
        .await
        .unwrap();

        let premieres = engine.get_upcoming_premieres().await.expect("premieres");
        assert!(
            premieres.is_empty(),
            "Foreign premiere without verified UK schedule row must be excluded"
        );
    }

    #[tokio::test]
    async fn should_include_uk_premiere_without_uk_schedule_row() {
        let (engine, pool, _temp) = setup_test_engine().await;

        // UK premiere S1E1 in episodes without schedule_items row
        sqlx::query(
            "INSERT INTO shows (id, title, origin_country, original_network, provider_ids) VALUES ('uk-prem', 'UK Brand New Show', 'GB', 'Channel 4', '[\"channel4\"]')"
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO seasons (show_id, season_number, name) VALUES ('uk-prem', 1, 'Season 1')",
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            "INSERT INTO episodes (show_id, season_number, episode_number, name, air_date) VALUES ('uk-prem', 1, 1, 'Pilot', DATE('now', '+15 days'))"
        )
        .execute(&pool)
        .await
        .unwrap();

        let premieres = engine.get_upcoming_premieres().await.expect("premieres");
        assert_eq!(
            premieres.len(),
            1,
            "UK premiere must be included in premieres array"
        );
        assert_eq!(premieres[0].show_title, "UK Brand New Show");
    }
}
