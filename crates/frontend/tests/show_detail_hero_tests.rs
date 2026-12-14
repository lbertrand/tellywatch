//! BDD Tests for Show Detail Hero Next Episode Countdown, Smart Season Accordions,
//! Caught Up Watch States, and Returning Series Upcoming Drop Subtitles.

use any_spawner::Executor;
use frontend::components::card::{
    format_card_subtitle_with_drop, format_upcoming_drop, PureShowCard, PureShowCardProps,
};
use frontend::pages::show_detail::hero::{
    format_next_episode_countdown, HeroBanner, HeroBannerProps,
};
use frontend::pages::show_detail::seasons::{
    compute_season_watch_status, execute_episode_toggle, is_series_caught_up, SeasonAccordion,
    SeasonAccordionItem, SeasonAccordionItemProps, SeasonAccordionProps, SeasonWatchStatus,
};
use frontend::pages::show_detail::{
    apply_episode_watch_toggle, apply_season_watched, ShowDetailPage, ShowDetailPageProps,
};
use leptos::prelude::*;
use shared::models::{EpisodeDetail, NextEpisodeAirInfo, RichShowDetail, SeasonDetail};

mod when_rendering_show_detail_hero_with_next_episode_to_air {
    use super::*;

    #[test]
    fn bdd_given_show_with_next_episode_to_air_when_viewing_show_detail_page_then_hero_banner_displays_countdown_and_title(
    ) {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            overview: Some("British espionage drama following MI5 rejects.".into()),
            next_episode_to_air: Some(NextEpisodeAirInfo {
                season_number: 4,
                episode_number: 1,
                name: "Identity Theft".into(),
                air_date: "2026-11-20".into(),
                ..Default::default()
            }),
            ..Default::default()
        };

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "slow-horses".into(),
            initial_detail: Some(detail),
            initial_seasons: Some(vec![]),
            initial_in_watchlist: Some(true),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("hero-banner"),
            "Must mount hero banner in ShowDetailPage"
        );
        assert!(
            html.contains("Identity Theft"),
            "Hero banner must display next episode title: Identity Theft"
        );
        assert!(
            html.contains("Airs Fri, 20 Nov (2026-11-20)"),
            "Hero banner must display next episode air date countdown: {}",
            html
        );
        assert!(
            html.contains("next-episode-countdown"),
            "Hero banner must render next episode countdown banner container: {}",
            html
        );
    }

    #[test]
    fn bdd_given_show_without_next_episode_then_hero_banner_omits_countdown_banner() {
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            next_episode_to_air: None,
            ..Default::default()
        };

        let html = HeroBanner(HeroBannerProps {
            detail,
            in_watchlist: None,
            is_caught_up: Some(false),
            is_series_watched: None,
            on_watchlist_toggle: None,
            on_mark_series_watched: None,
            on_reset_progress: None,
            browser_launcher: None,
        })
        .into_view()
        .to_html();

        assert!(
            !html.contains("next-episode-countdown"),
            "Hero banner must not render countdown banner when next_episode_to_air is None"
        );
        assert!(
            html.contains("no-next-episode"),
            "Hero banner renders clean placeholder when next episode absent"
        );
    }
}

mod when_viewing_season_accordion_smart_expansion {
    use super::*;

    fn create_mock_season(season_num: u32, episode_count: u32, watched_count: u32) -> SeasonDetail {
        let episodes = (1..=episode_count)
            .map(|ep_num| EpisodeDetail {
                season_number: season_num,
                episode_number: ep_num,
                name: format!("Episode {ep_num}"),
                air_date: Some("2026-01-01".into()),
                overview: None,
                watched: ep_num <= watched_count,
                still_path: None,
                runtime: None,
                regional_date: None,
            })
            .collect();

        SeasonDetail {
            season_number: season_num,
            episode_count,
            name: format!("Season {season_num}"),
            episodes,
        }
    }

    #[test]
    fn bdd_given_series_where_user_watched_3_of_8_episodes_in_season_2_when_viewing_accordion_then_season_2_is_uncollapsed_by_default_and_others_collapsed(
    ) {
        let _owner = Owner::new();
        _owner.set();

        // Season 1: 8 episodes, 8 watched (Completed)
        let s1 = create_mock_season(1, 8, 8);
        // Season 2: 8 episodes, 3 watched (In-Progress)
        let s2 = create_mock_season(2, 8, 3);
        // Season 3: 8 episodes, 0 watched (Unstarted)
        let s3 = create_mock_season(3, 8, 0);

        let seasons = vec![s1, s2, s3];

        let html = SeasonAccordion(SeasonAccordionProps {
            show_id: "slow-horses".into(),
            seasons,
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        // Season 2 is in-progress: must be uncollapsed
        assert!(
            html.contains(r#"data-season="2""#),
            "Must render Season 2 item"
        );

        let s2_pos = html
            .find(r#"data-season="2""#)
            .expect("Season 2 item must exist");
        let s1_pos = html
            .find(r#"data-season="1""#)
            .expect("Season 1 item must exist");
        let s3_pos = html
            .find(r#"data-season="3""#)
            .expect("Season 3 item must exist");

        // Verify reverse numerical order: Season 3 rendered first, then Season 2, then Season 1
        assert!(
            s3_pos < s2_pos,
            "Season 3 must precede Season 2 in reverse numerical order"
        );
        assert!(
            s2_pos < s1_pos,
            "Season 2 must precede Season 1 in reverse numerical order"
        );

        // Find aria-expanded within Season 2's item block
        let s2_block = &html[s2_pos..s1_pos];
        assert!(
            s2_block.contains(r#"aria-expanded="true""#),
            "Season 2 (in-progress) must be uncollapsed (aria-expanded=true)"
        );
        assert!(
            s2_block.contains("season-episodes-list"),
            "Season 2 must render visible episode list"
        );

        // Season 3 and Season 1 are collapsed
        let s3_block = &html[s3_pos..s2_pos];
        assert!(
            s3_block.contains(r#"aria-expanded="false""#),
            "Season 3 (unstarted) must be collapsed (aria-expanded=false)"
        );
        assert!(
            s3_block.contains("season-collapsed-placeholder"),
            "Season 3 must render collapsed placeholder"
        );

        let s1_block = &html[s1_pos..];
        assert!(
            s1_block.contains(r#"aria-expanded="false""#),
            "Season 1 (completed) must be collapsed (aria-expanded=false)"
        );
    }

    #[test]
    fn bdd_given_series_with_zero_in_progress_seasons_when_viewing_accordion_then_all_seasons_are_collapsed_by_default(
    ) {
        let _owner = Owner::new();
        _owner.set();

        // All unstarted
        let s1 = create_mock_season(1, 6, 0);
        let s2 = create_mock_season(2, 6, 0);

        let seasons = vec![s1, s2];

        let html = SeasonAccordion(SeasonAccordionProps {
            show_id: "unstarted-show".into(),
            seasons,
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(
            !html.contains(r#"aria-expanded="true""#),
            "When zero seasons are in-progress, no season should be expanded: {}",
            html
        );
        assert!(
            !html.contains("season-episodes-list"),
            "No episode list should be visible when all seasons are collapsed"
        );
    }

    #[test]
    fn bdd_given_series_with_all_completed_seasons_when_viewing_accordion_then_all_seasons_are_collapsed_by_default(
    ) {
        let _owner = Owner::new();
        _owner.set();

        let s1 = create_mock_season(1, 4, 4);
        let s2 = create_mock_season(2, 4, 4);

        let html_all_completed = SeasonAccordion(SeasonAccordionProps {
            show_id: "test-show".into(),
            seasons: vec![s1, s2],
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(
            !html_all_completed.contains(r#"aria-expanded="true""#),
            "All seasons must be collapsed by default when all seasons are completed: {}",
            html_all_completed
        );
    }

    #[test]
    fn bdd_given_season_accordion_item_without_injected_signal_then_defaults_to_collapsed() {
        let _owner = Owner::new();
        _owner.set();

        let s2 = create_mock_season(2, 4, 2);
        let html_item = SeasonAccordionItem(SeasonAccordionItemProps {
            show_id: "test-show".into(),
            season: s2,
            is_expanded: None,
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(
            html_item.contains(r#"aria-expanded="false""#),
            "SeasonAccordionItem defaults to collapsed when is_expanded is omitted"
        );
    }
}

mod when_evaluating_caught_up_vs_completed_watch_status {
    use super::*;

    #[test]
    fn bdd_given_active_season_with_all_aired_episodes_watched_and_upcoming_remaining_then_displays_caught_up_badge(
    ) {
        let _owner = Owner::new();
        _owner.set();

        let s4 = SeasonDetail {
            season_number: 4,
            episode_count: 6,
            name: "Season 4".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 4,
                    episode_number: 1,
                    name: "Ep 1".into(),
                    air_date: Some("2026-11-01".into()),
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 4,
                    episode_number: 2,
                    name: "Ep 2".into(),
                    air_date: Some("2026-11-08".into()),
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 4,
                    episode_number: 3,
                    name: "Ep 3".into(),
                    air_date: Some("2099-11-15".into()),
                    overview: None,
                    watched: false, // upcoming unreleased
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };

        let next_ep = NextEpisodeAirInfo {
            season_number: 4,
            episode_number: 3,
            name: "Ep 3".into(),
            air_date: "2099-11-15".into(),
            ..Default::default()
        };

        let status = compute_season_watch_status(&s4, Some(&next_ep));
        assert_eq!(
            status,
            SeasonWatchStatus::CaughtUp,
            "Season must be CaughtUp when all aired episodes are watched and upcoming remaining"
        );

        let html = SeasonAccordionItem(SeasonAccordionItemProps {
            show_id: "slow-horses".into(),
            season: s4,
            is_expanded: None,
            next_episode_to_air: Some(next_ep),
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("Caught Up"),
            "SeasonAccordionItem must display Caught Up badge: {}",
            html
        );
        assert!(
            html.contains("badge-caught-up"),
            "SeasonAccordionItem must include badge-caught-up CSS class"
        );
        assert!(
            !html.contains("Completed"),
            "Active caught-up season must NOT display Completed badge"
        );
    }

    #[test]
    fn bdd_given_season_with_all_episodes_watched_and_no_upcoming_episodes_then_displays_completed_state(
    ) {
        let _owner = Owner::new();
        _owner.set();

        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 2,
            name: "Season 1".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 1,
                    name: "Ep 1".into(),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 2,
                    name: "Ep 2".into(),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };

        let status = compute_season_watch_status(&s1, None);
        assert_eq!(status, SeasonWatchStatus::Completed);

        let html = SeasonAccordionItem(SeasonAccordionItemProps {
            show_id: "slow-horses".into(),
            season: s1,
            is_expanded: None,
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("Completed"),
            "Completed season must display Completed badge: {}",
            html
        );
        assert!(
            html.contains("badge-completed"),
            "Completed season must have badge-completed class"
        );
    }

    #[test]
    fn bdd_series_caught_up_helper_evaluates_entire_series_state() {
        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 1,
            name: "Season 1".into(),
            episodes: vec![EpisodeDetail {
                season_number: 1,
                episode_number: 1,
                name: "Pilot".into(),
                air_date: None,
                overview: None,
                watched: true,
                still_path: None,
                runtime: None,
                regional_date: None,
            }],
        };
        let s2 = SeasonDetail {
            season_number: 2,
            episode_count: 1,
            name: "Season 2".into(),
            episodes: vec![EpisodeDetail {
                season_number: 2,
                episode_number: 1,
                name: "S2E1".into(),
                air_date: None,
                overview: None,
                watched: true,
                still_path: None,
                runtime: None,
                regional_date: None,
            }],
        };

        let next_ep = NextEpisodeAirInfo {
            season_number: 2,
            episode_number: 2,
            name: "S2E2".into(),
            air_date: "2099-11-20".into(),
            ..Default::default()
        };

        let is_cu = is_series_caught_up(&[s1, s2], Some(&next_ep));
        assert!(
            is_cu,
            "Series with all aired episodes watched and upcoming scheduled must be caught up"
        );
    }

    #[test]
    fn bdd_case_a_series_caught_up_when_previous_seasons_completed_and_upcoming_season_unstarted() {
        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 6,
            name: "Season 1".into(),
            episodes: (1..=6)
                .map(|e| EpisodeDetail {
                    season_number: 1,
                    episode_number: e,
                    name: format!("S1E{e}"),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                })
                .collect(),
        };
        let s2 = SeasonDetail {
            season_number: 2,
            episode_count: 6,
            name: "Season 2".into(),
            episodes: (1..=6)
                .map(|e| EpisodeDetail {
                    season_number: 2,
                    episode_number: e,
                    name: format!("S2E{e}"),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                })
                .collect(),
        };
        let s3 = SeasonDetail {
            season_number: 3,
            episode_count: 6,
            name: "Season 3".into(),
            episodes: (1..=6)
                .map(|e| EpisodeDetail {
                    season_number: 3,
                    episode_number: e,
                    name: format!("S3E{e}"),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                })
                .collect(),
        };
        let s4 = SeasonDetail {
            season_number: 4,
            episode_count: 6,
            name: "Season 4".into(),
            episodes: (1..=6)
                .map(|e| EpisodeDetail {
                    season_number: 4,
                    episode_number: e,
                    name: format!("S4E{e}"),
                    air_date: Some("2099-11-20".into()),
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                })
                .collect(),
        };

        let next_ep = NextEpisodeAirInfo {
            season_number: 4,
            episode_number: 1,
            name: "S4E1".into(),
            air_date: "2099-11-20".into(),
            ..Default::default()
        };

        let is_cu = is_series_caught_up(&[s1, s2, s3, s4], Some(&next_ep));
        assert!(
            is_cu,
            "User who watched all aired S1-S3 episodes with S4E1 upcoming must be caught up"
        );
    }

    #[test]
    fn bdd_case_b_series_caught_up_ignores_unwatched_specials_season_zero() {
        let s0 = SeasonDetail {
            season_number: 0,
            episode_count: 3,
            name: "Specials".into(),
            episodes: (1..=3)
                .map(|e| EpisodeDetail {
                    season_number: 0,
                    episode_number: e,
                    name: format!("Special {e}"),
                    air_date: None,
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                })
                .collect(),
        };
        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 4,
            name: "Season 1".into(),
            episodes: (1..=4)
                .map(|e| EpisodeDetail {
                    season_number: 1,
                    episode_number: e,
                    name: format!("S1E{e}"),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                })
                .collect(),
        };
        let next_ep = NextEpisodeAirInfo {
            season_number: 2,
            episode_number: 1,
            name: "S2E1".into(),
            air_date: "2099-12-01".into(),
            ..Default::default()
        };
        let s2 = SeasonDetail {
            season_number: 2,
            episode_count: 4,
            name: "Season 2".into(),
            episodes: (1..=4)
                .map(|e| EpisodeDetail {
                    season_number: 2,
                    episode_number: e,
                    name: format!("S2E{e}"),
                    air_date: Some("2099-12-01".into()),
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                })
                .collect(),
        };

        let is_cu = is_series_caught_up(&[s0, s1, s2], Some(&next_ep));
        assert!(
            is_cu,
            "Unwatched specials in season 0 must not prevent series from being caught up"
        );
    }

    #[test]
    fn bdd_case_c_series_not_caught_up_when_aired_episode_in_upcoming_season_unwatched() {
        // Case C: S1 completed, S2 has E1 aired and unwatched, next is S2E2 -> NOT caught up
        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 2,
            name: "Season 1".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 1,
                    name: "S1E1".into(),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 2,
                    name: "S1E2".into(),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };
        let s2 = SeasonDetail {
            season_number: 2,
            episode_count: 2,
            name: "Season 2".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 2,
                    episode_number: 1,
                    name: "S2E1".into(),
                    air_date: Some("2026-10-01".into()),
                    overview: None,
                    watched: false, // E1 aired but unwatched!
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 2,
                    episode_number: 2,
                    name: "S2E2".into(),
                    air_date: Some("2026-11-20".into()),
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };
        let next_ep = NextEpisodeAirInfo {
            season_number: 2,
            episode_number: 2,
            name: "S2E2".into(),
            air_date: "2099-11-20".into(),
            ..Default::default()
        };

        let is_cu = is_series_caught_up(&[s1, s2], Some(&next_ep));
        assert!(
            !is_cu,
            "Series must NOT be caught up when an aired episode in active season is unwatched"
        );
    }

    #[test]
    fn bdd_case_d_series_not_caught_up_when_entire_prior_season_unstarted() {
        // Case D: S1 watched, S2 unstarted, next is S3E1 -> NOT caught up
        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 2,
            name: "Season 1".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 1,
                    name: "S1E1".into(),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 2,
                    name: "S1E2".into(),
                    air_date: None,
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };
        let s2 = SeasonDetail {
            season_number: 2,
            episode_count: 2,
            name: "Season 2".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 2,
                    episode_number: 1,
                    name: "S2E1".into(),
                    air_date: None,
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 2,
                    episode_number: 2,
                    name: "S2E2".into(),
                    air_date: None,
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };
        let s3 = SeasonDetail {
            season_number: 3,
            episode_count: 2,
            name: "Season 3".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 3,
                    episode_number: 1,
                    name: "S3E1".into(),
                    air_date: Some("2026-12-01".into()),
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 3,
                    episode_number: 2,
                    name: "S3E2".into(),
                    air_date: Some("2026-12-08".into()),
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };
        let next_ep = NextEpisodeAirInfo {
            season_number: 3,
            episode_number: 1,
            name: "S3E1".into(),
            air_date: "2026-12-01".into(),
            ..Default::default()
        };

        let is_cu = is_series_caught_up(&[s1, s2, s3], Some(&next_ep));
        assert!(
            !is_cu,
            "Series must NOT be caught up when a prior aired season was completely unstarted"
        );
    }

    #[test]
    fn bdd_case_e_series_not_caught_up_when_unstarted_with_first_episode_upcoming() {
        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 8,
            name: "Season 1".into(),
            episodes: (1..=8)
                .map(|episode_number| EpisodeDetail {
                    season_number: 1,
                    episode_number,
                    name: format!("S1E{episode_number}"),
                    air_date: Some("2026-11-20".into()),
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                })
                .collect(),
        };
        let next_episode = NextEpisodeAirInfo {
            season_number: 1,
            episode_number: 1,
            name: "S1E1".into(),
            air_date: "2026-11-20".into(),
            ..Default::default()
        };

        let is_caught_up = is_series_caught_up(&[s1], Some(&next_episode));
        assert!(
            !is_caught_up,
            "Unstarted series with zero watched episodes must NOT be marked caught up"
        );
    }

    #[test]
    fn bdd_case_f_returning_series_without_confirmed_uk_next_episode_is_caught_up_when_prior_seasons_completed(
    ) {
        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 2,
            name: "Season 1".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 1,
                    name: "S1E1".into(),
                    air_date: Some("2020-01-01".into()),
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 2,
                    name: "S1E2".into(),
                    air_date: Some("2020-01-08".into()),
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };
        let s2 = SeasonDetail {
            season_number: 2,
            episode_count: 2,
            name: "Season 2".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 2,
                    episode_number: 1,
                    name: "S2E1".into(),
                    air_date: None,
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 2,
                    episode_number: 2,
                    name: "S2E2".into(),
                    air_date: None,
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };

        // When next_episode_to_air is None (UK air date unconfirmed / TBA), but prior season 1 is completed
        let is_cu = is_series_caught_up(&[s1, s2], None);
        assert!(
            is_cu,
            "Series must be marked Caught Up when all prior released seasons are completed and upcoming season is unstarted"
        );
    }

    #[test]
    fn bdd_case_g_returning_series_without_next_episode_not_caught_up_when_prior_season_in_progress(
    ) {
        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 2,
            name: "Season 1".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 1,
                    name: "S1E1".into(),
                    air_date: Some("2020-01-01".into()),
                    overview: None,
                    watched: true,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 2,
                    name: "S1E2".into(),
                    air_date: Some("2020-01-08".into()),
                    overview: None,
                    watched: false, // unwatched!
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };
        let s2 = SeasonDetail {
            season_number: 2,
            episode_count: 2,
            name: "Season 2".into(),
            episodes: vec![EpisodeDetail {
                season_number: 2,
                episode_number: 1,
                name: "S2E1".into(),
                air_date: None,
                overview: None,
                watched: false,
                still_path: None,
                runtime: None,
                regional_date: None,
            }],
        };

        let is_cu = is_series_caught_up(&[s1, s2], None);
        assert!(
            !is_cu,
            "Series must NOT be marked Caught Up when a prior season is still in progress"
        );
    }

    #[test]
    fn bdd_case_h_returning_series_with_all_seasons_completed_and_no_next_episode_is_caught_up() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let s1 = SeasonDetail {
            season_number: 1,
            episode_count: 1,
            name: "Season 1".into(),
            episodes: vec![EpisodeDetail {
                season_number: 1,
                episode_number: 1,
                name: "S1E1".into(),
                air_date: Some("2023-04-27".into()),
                overview: None,
                watched: true,
                still_path: None,
                runtime: None,
                regional_date: None,
            }],
        };
        let s2 = SeasonDetail {
            season_number: 2,
            episode_count: 1,
            name: "Season 2".into(),
            episodes: vec![EpisodeDetail {
                season_number: 2,
                episode_number: 1,
                name: "S2E1".into(),
                air_date: Some("2026-05-06".into()),
                overview: None,
                watched: true,
                still_path: None,
                runtime: None,
                regional_date: None,
            }],
        };

        assert!(
            is_series_caught_up(&[s1.clone(), s2.clone()], None),
            "Ongoing Returning Series with all released seasons watched (Citadel #114922) must be Caught Up"
        );

        let detail = RichShowDetail {
            id: "114922".into(),
            title: "Citadel".into(),
            status: Some("Returning Series".into()),
            next_episode_to_air: None,
            ..Default::default()
        };

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "114922".into(),
            initial_detail: Some(detail),
            initial_seasons: Some(vec![s1, s2]),
            initial_in_watchlist: Some(true),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("hero-caught-up-badge"),
            "ShowDetailPage must render hero-caught-up-badge for ongoing Citadel (#114922) once all seasons are watched: {html}"
        );
    }
}

mod when_formatting_upcoming_drop_subtitles_on_cards {
    use super::*;

    #[test]
    fn bdd_given_returning_series_with_upcoming_drop_then_pure_show_card_formats_drop_subtitle() {
        let _owner = Owner::new();
        _owner.set();

        let props = PureShowCardProps {
            id: "show-slow-horses".into(),
            title: "Slow Horses".into(),
            poster_url: Some("https://example.com/poster.jpg".into()),
            provider_name: Some("Apple TV+".into()),
            provider_id: Some("apple_tv_plus".into()),
            provider_ids: None,
            season_count: Some(4),
            up_next: None,
            upcoming_drop: Some("2026-11-20".into()),
            progress_percentage: None,
            in_watchlist: Some(true),
            is_ended: None,
            availability_badge: None,
            on_watchlist_toggle: None,
            on_click: None,
        };

        let html = PureShowCard(props).into_view().to_html();

        assert!(
            html.contains("Drops Fri, 20 Nov"),
            "PureShowCard must format upcoming drop subtitle for returning series: {}",
            html
        );
        assert!(
            html.contains("card-subtitle"),
            "Card must render card-subtitle element"
        );
    }

    #[test]
    fn formats_custom_and_explicit_drop_strings() {
        assert_eq!(
            format_upcoming_drop("Drops Tue, 10 Nov"),
            "Drops Tue, 10 Nov"
        );
        assert_eq!(format_upcoming_drop("2026-11-20"), "Drops Fri, 20 Nov");
        let sub = format_card_subtitle_with_drop(None, Some(4), Some("2026-11-20"));
        assert_eq!(sub, Some("Drops Fri, 20 Nov".into()));
    }

    #[test]
    fn formats_leap_years_and_validates_civil_calendar_boundaries() {
        // Leap year 2024 Feb 29
        assert_eq!(format_upcoming_drop("2024-02-29"), "Drops Thu, 29 Feb");
        // Leap year 2000 Feb 29 (divisible by 400)
        assert_eq!(format_upcoming_drop("2000-02-29"), "Drops Tue, 29 Feb");
        // Non-leap century 1900 Feb 29 (not leap year -> fallback)
        assert_eq!(format_upcoming_drop("1900-02-29"), "Drops 1900-02-29");
        // Common non-leap year 2025 Feb 29 -> fallback
        assert_eq!(format_upcoming_drop("2025-02-29"), "Drops 2025-02-29");
        // Month boundary: April has 30 days -> day 31 invalid
        assert_eq!(format_upcoming_drop("2026-04-31"), "Drops 2026-04-31");

        // Verify all 12 calendar months and all 7 weekdays map correctly
        let test_months = [
            ("2026-01-01", "Thu, 1 Jan"),
            ("2026-02-01", "Sun, 1 Feb"),
            ("2026-03-01", "Sun, 1 Mar"),
            ("2026-04-01", "Wed, 1 Apr"),
            ("2026-05-01", "Fri, 1 May"),
            ("2026-06-01", "Mon, 1 Jun"),
            ("2026-07-01", "Wed, 1 Jul"),
            ("2026-08-01", "Sat, 1 Aug"),
            ("2026-09-01", "Tue, 1 Sep"),
            ("2026-10-01", "Thu, 1 Oct"),
            ("2026-11-01", "Sun, 1 Nov"),
            ("2026-12-01", "Tue, 1 Dec"),
        ];
        for (date_str, expected_sub) in test_months {
            assert!(
                format_upcoming_drop(date_str).contains(expected_sub),
                "Expected {} to contain {}",
                date_str,
                expected_sub
            );
        }
    }

    #[test]
    fn handles_malformed_and_edge_case_dates_safely() {
        assert_eq!(format_upcoming_drop("2026-00-10"), "Drops 2026-00-10");
        assert_eq!(format_upcoming_drop("2026-13-40"), "Drops 2026-13-40");
        assert_eq!(format_upcoming_drop(""), "");
        assert_eq!(format_upcoming_drop("   "), "");
        assert_eq!(format_upcoming_drop("TBA"), "Drops TBA");
    }
}

mod when_formatting_hero_next_episode_countdown {
    use super::*;

    #[test]
    fn formats_valid_upcoming_air_dates() {
        assert_eq!(
            format_next_episode_countdown("2026-11-20"),
            "Airs Fri, 20 Nov (2026-11-20)"
        );
        assert_eq!(
            format_next_episode_countdown("2024-02-29"),
            "Airs Thu, 29 Feb (2024-02-29)"
        );
    }

    #[test]
    fn handles_malformed_and_missing_countdown_dates() {
        assert_eq!(format_next_episode_countdown(""), "");
        assert_eq!(format_next_episode_countdown("   "), "");
        assert_eq!(format_next_episode_countdown("TBA"), "Airs TBA");
        assert_eq!(
            format_next_episode_countdown("2026-13-40"),
            "Airs 2026-13-40"
        );
        assert_eq!(
            format_next_episode_countdown("2025-02-29"),
            "Airs 2025-02-29"
        );
    }
}

mod when_exercising_interactive_wiring_and_app_mounting {
    use super::*;
    use frontend::pages::show_detail::seasons::execute_mark_season_watched;

    fn create_mock_season(season_num: u32, episode_count: u32, watched_count: u32) -> SeasonDetail {
        let episodes = (1..=episode_count)
            .map(|ep_num| EpisodeDetail {
                season_number: season_num,
                episode_number: ep_num,
                name: format!("Episode {ep_num}"),
                air_date: Some("2026-01-01".into()),
                overview: None,
                watched: ep_num <= watched_count,
                still_path: None,
                runtime: None,
                regional_date: None,
            })
            .collect();

        SeasonDetail {
            season_number: season_num,
            episode_count,
            name: format!("Season {season_num}"),
            episodes,
        }
    }

    #[test]
    fn bdd_midnight_theme_defines_hero_next_episode_banner_and_status_badges_in_main_css() {
        let css = std::fs::read_to_string("style/main.css")
            .or_else(|_| std::fs::read_to_string("crates/frontend/style/main.css"))
            .expect("main.css must exist");

        let required_classes = [
            ".hero-next-episode-banner",
            ".next-episode-countdown",
            ".next-episode-tag",
            ".next-episode-badge",
            ".next-episode-title",
            ".next-episode-air-date",
            ".hero-caught-up-badge",
            ".series-caught-up-badge",
            ".season-status-badge",
            ".badge-caught-up",
            ".badge-completed",
        ];

        for class_name in &required_classes {
            assert!(
                css.contains(class_name),
                "crates/frontend/style/main.css must define {class_name}"
            );
        }
    }

    #[test]
    fn bdd_interactive_episode_toggle_and_mark_season_watched_propagate_via_production_handlers() {
        let _owner = Owner::new();
        _owner.set();

        // 1. Prove execute_episode_toggle executes real production action and dispatches callback
        let watched_signal = RwSignal::new(false);
        let captured_toggle = RwSignal::new(None);
        let toggle_cb = Callback::new(move |args: (u32, u32, bool)| {
            captured_toggle.set(Some(args));
        });

        let next_state =
            execute_episode_toggle(watched_signal, "test-show", 2, 2, Some(&toggle_cb));
        assert!(
            next_state,
            "execute_episode_toggle must transition false -> true"
        );
        assert!(watched_signal.get(), "watched_signal must be true");
        assert_eq!(
            captured_toggle.get(),
            Some((2, 2, true)),
            "execute_episode_toggle must run on_toggle callback with (season, episode, true)"
        );

        // 2. Prove SeasonAccordionItem derives status reactively from its episodes
        let next_ep = NextEpisodeAirInfo {
            season_number: 2,
            episode_number: 3,
            name: "Episode 3".into(),
            air_date: "2099-11-20".into(),
            ..Default::default()
        };

        // When Season 2 has all aired episodes watched and upcoming ep 3 remaining
        let caught_up_season = create_mock_season(2, 2, 2);
        let html_caught_up = SeasonAccordionItem(SeasonAccordionItemProps {
            show_id: "test-show".into(),
            season: caught_up_season,
            is_expanded: None,
            next_episode_to_air: Some(next_ep.clone()),
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(
            html_caught_up.contains("badge-caught-up"),
            "SeasonAccordionItem must display badge-caught-up when all aired episodes watched"
        );

        // 3. Prove execute_mark_season_watched marks all episodes watched and invokes callback
        let unstarted_season = create_mock_season(2, 3, 0);
        let unstarted_signal = RwSignal::new(unstarted_season.episodes.clone());
        let captured_season = RwSignal::new(None);
        let season_cb = Callback::new(move |s_num: u32| {
            captured_season.set(Some(s_num));
        });

        execute_mark_season_watched(unstarted_signal, "test-show", 2, Some(&season_cb));
        assert!(
            unstarted_signal.get().iter().all(|e| e.watched),
            "execute_mark_season_watched must set all episodes watched in signal"
        );
        assert_eq!(
            captured_season.get(),
            Some(2),
            "execute_mark_season_watched must run on_season_watched callback with season number 2"
        );
    }

    #[test]
    fn bdd_interactive_mark_season_watched_propagates_to_hero_series_caught_up_badge() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        // S1 is completed (2 of 2 watched). S2 is in progress (1 of 2 watched).
        // Next episode to air is S2E3.
        let s1 = create_mock_season(1, 2, 2);
        let s2 = create_mock_season(2, 2, 1);

        let next_ep = NextEpisodeAirInfo {
            season_number: 2,
            episode_number: 3,
            name: "Episode 3".into(),
            air_date: "2099-11-20".into(),
            ..Default::default()
        };

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            next_episode_to_air: Some(next_ep.clone()),
            ..Default::default()
        };

        let seasons_init = vec![s1.clone(), s2.clone()];
        let seasons_signal = RwSignal::new(seasons_init);

        // Initially S2 has unwatched episode 2 -> Series is NOT caught up
        assert!(
            !is_series_caught_up(&seasons_signal.get(), detail.next_episode_to_air.as_ref()),
            "Series must not be caught up while S2 has unwatched aired episodes"
        );

        // Clicking "Mark Season Watched" runs production apply_season_watched for season 2
        apply_season_watched(seasons_signal, 2);

        // Series is now caught up because all aired episodes in S1 and S2 are watched
        assert!(
            is_series_caught_up(&seasons_signal.get(), detail.next_episode_to_air.as_ref()),
            "Series must be caught up after marking Season 2 watched via apply_season_watched"
        );

        // Also verify production apply_episode_watch_toggle toggles watch state in seasons_signal
        apply_episode_watch_toggle(seasons_signal, 2, 2, false);
        assert!(
            !is_series_caught_up(&seasons_signal.get(), detail.next_episode_to_air.as_ref()),
            "Series must not be caught up after apply_episode_watch_toggle unmarks an episode"
        );
        apply_episode_watch_toggle(seasons_signal, 2, 2, true);
        assert!(
            is_series_caught_up(&seasons_signal.get(), detail.next_episode_to_air.as_ref()),
            "Series must be caught up after apply_episode_watch_toggle re-marks episode watched"
        );

        let hero_html = HeroBanner(HeroBannerProps {
            detail,
            in_watchlist: Some(RwSignal::new(true).into()),
            is_caught_up: Some(is_series_caught_up(&seasons_signal.get(), Some(&next_ep))),
            is_series_watched: None,
            on_watchlist_toggle: None,
            on_mark_series_watched: None,
            on_reset_progress: None,
            browser_launcher: None,
        })
        .into_view()
        .to_html();

        assert!(
            hero_html.contains("hero-caught-up-badge"),
            "HeroBanner must render hero-caught-up-badge once series is caught up: {}",
            hero_html
        );
        assert!(
            hero_html.contains("badge-caught-up"),
            "HeroBanner must render badge-caught-up class"
        );
    }

    #[test]
    fn bdd_e2e_show_detail_page_mounts_hero_countdown_series_caught_up_and_season_accordions() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let s1 = create_mock_season(1, 4, 4); // Completed
        let s2 = create_mock_season(2, 4, 4); // Completed

        let next_ep = NextEpisodeAirInfo {
            season_number: 3,
            episode_number: 1,
            name: "The Final Round".into(),
            air_date: "2099-11-20".into(),
            ..Default::default()
        };

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            overview: Some("British espionage drama.".into()),
            next_episode_to_air: Some(next_ep.clone()),
            ..Default::default()
        };

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "slow-horses".into(),
            initial_detail: Some(detail),
            initial_seasons: Some(vec![s1, s2]),
            initial_in_watchlist: Some(true),
        })
        .into_view()
        .to_html();

        // 1. Root page container
        assert!(
            html.contains("show-detail-container"),
            "Must mount root show detail container: {}",
            html
        );

        // 2. Hero banner next episode countdown
        assert!(
            html.contains("next-episode-countdown"),
            "Hero banner must mount countdown banner: {}",
            html
        );
        assert!(
            html.contains("The Final Round"),
            "Hero banner must display upcoming episode title"
        );
        assert!(
            html.contains("Airs Fri, 20 Nov (2099-11-20)"),
            "Hero banner must format countdown air date"
        );

        // 3. Hero banner series Caught Up badge (EARS 5)
        assert!(
            html.contains("hero-caught-up-badge"),
            "Hero banner must render hero-caught-up-badge for caught-up series: {}",
            html
        );
        assert!(
            html.contains("series-caught-up-badge"),
            "Hero banner must render series-caught-up-badge for caught-up series: {}",
            html
        );
        assert!(
            html.contains("Caught Up"),
            "Hero banner must display Caught Up text: {}",
            html
        );

        // 4. SeasonAccordion reverse order
        let s2_pos = html
            .find(r#"data-season="2""#)
            .expect("Season 2 item must exist");
        let s1_pos = html
            .find(r#"data-season="1""#)
            .expect("Season 1 item must exist");
        assert!(
            s2_pos < s1_pos,
            "Season 2 must precede Season 1 in reverse numerical order"
        );

        // 5. When all seasons are completed/caught up, all are collapsed by default
        let s2_block = &html[s2_pos..s1_pos];
        assert!(
            s2_block.contains(r#"aria-expanded="false""#),
            "Season 2 (completed) must be collapsed by default: {}",
            s2_block
        );
        let s1_block = &html[s1_pos..];
        assert!(
            s1_block.contains(r#"aria-expanded="false""#),
            "Season 1 (completed) must be collapsed by default: {}",
            s1_block
        );
    }

    #[test]
    fn bdd_e2e_show_detail_page_with_in_progress_season_does_not_render_hero_caught_up_badge() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let s1 = create_mock_season(1, 4, 4); // Completed
        let s2 = create_mock_season(2, 4, 2); // In-progress (2 of 4 watched)

        let next_ep = NextEpisodeAirInfo {
            season_number: 3,
            episode_number: 1,
            name: "The Final Round".into(),
            air_date: "2026-11-20".into(),
            ..Default::default()
        };

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            overview: Some("British espionage drama.".into()),
            next_episode_to_air: Some(next_ep.clone()),
            ..Default::default()
        };

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "slow-horses".into(),
            initial_detail: Some(detail),
            initial_seasons: Some(vec![s1, s2]),
            initial_in_watchlist: Some(true),
        })
        .into_view()
        .to_html();

        // Hero banner must NOT render series Caught Up badge when an in-progress season has unwatched episodes
        assert!(
            !html.contains("hero-caught-up-badge") && !html.contains("series-caught-up-badge"),
            "Hero banner must not render series Caught Up badge when series has unwatched episodes: {}",
            html
        );

        // Season 2 (in-progress) must be uncollapsed by default
        let s2_pos = html.find(r#"data-season="2""#).unwrap();
        let s1_pos = html.find(r#"data-season="1""#).unwrap();
        let s2_block = &html[s2_pos..s1_pos];
        assert!(
            s2_block.contains(r#"aria-expanded="true""#),
            "Season 2 (in-progress) must be uncollapsed by default"
        );
    }

    #[tokio::test]
    async fn bdd_app_shell_routes_to_show_detail_page_and_mounts_hero_container() {
        let _ = Executor::init_tokio();
        let local_set = tokio::task::LocalSet::new();
        local_set
            .run_until(async move {
                let _owner = Owner::new();
                _owner.set();

                let tab = RwSignal::new("shows/slow-horses".to_string());
                let html = frontend::components::App(frontend::components::AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: None,
                    active_tab: Some(tab),
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();

                assert!(
                    html.contains("app-shell"),
                    "App must mount app-shell container"
                );
                assert!(
                    html.contains("show-detail-container"),
                    "App routing to shows/slow-horses must mount ShowDetailPage"
                );
            })
            .await;
    }
}

mod when_verifying_four_state_surface_completeness {
    use super::*;
    use frontend::pages::show_detail::render_show_detail_content_with_watchlist;

    #[test]
    fn bdd_four_state_empty_seasons_renders_countdown_hero_and_graceful_empty_accordions() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "empty-seasons-show".into(),
            title: "Upcoming Show".into(),
            next_episode_to_air: Some(NextEpisodeAirInfo {
                season_number: 1,
                episode_number: 1,
                name: "Premiere".into(),
                air_date: "2026-11-20".into(),
                ..Default::default()
            }),
            ..Default::default()
        };

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "empty-seasons-show".into(),
            initial_detail: Some(detail),
            initial_seasons: Some(vec![]),
            initial_in_watchlist: Some(false),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("next-episode-countdown"),
            "Hero countdown must render even when seasons list is empty"
        );
        assert!(
            html.contains("Premiere"),
            "Upcoming episode title must be displayed"
        );
        assert!(
            html.contains("season-accordion-empty"),
            "Empty season accordion container must mount cleanly without panic"
        );
        assert!(
            html.contains("No seasons available for this title."),
            "Empty season accordion displays clear empty message"
        );
    }

    #[test]
    fn bdd_four_state_loading_transition_renders_hero_and_seasons_loading_skeleton() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "async-show".into(),
            title: "Async Show".into(),
            next_episode_to_air: Some(NextEpisodeAirInfo {
                season_number: 1,
                episode_number: 1,
                name: "Pilot".into(),
                air_date: "2026-11-20".into(),
                ..Default::default()
            }),
            ..Default::default()
        };

        // When initial_seasons is None, seasons_resource triggers the Transition fallback
        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "async-show".into(),
            initial_detail: Some(detail),
            initial_seasons: None,
            initial_in_watchlist: Some(false),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("next-episode-countdown"),
            "Hero banner countdown renders during seasons loading"
        );
        assert!(
            html.contains("seasons-loading"),
            "Loading state must render .seasons-loading fallback skeleton"
        );
    }

    #[test]
    fn bdd_four_state_error_or_missing_detail_renders_show_detail_empty_surface() {
        let _owner = Owner::new();
        _owner.set();

        let html = render_show_detail_content_with_watchlist(
            "missing-show",
            "missing-show",
            None,
            None,
            None,
            None,
        )
        .into_view()
        .to_html();

        assert!(
            html.contains("show-detail-empty"),
            "Must render show-detail-empty error surface when detail is None: {}",
            html
        );
        assert!(
            html.contains("Loading show metadata or title not found in local catalog."),
            "Must display empty/error message"
        );
        assert!(
            html.contains("Return to Catalog"),
            "Must render Return to Catalog link"
        );
    }

    #[test]
    fn bdd_hero_banner_renders_air_time_and_network_name_for_linear_broadcast() {
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "race-across-the-world".into(),
            title: "Celebrity Race Across the World".into(),
            next_episode_to_air: Some(NextEpisodeAirInfo {
                season_number: 4,
                episode_number: 3,
                name: "Episode 3".into(),
                air_date: "2099-11-20".into(),
                air_time: Some("20:00".into()),
                network_name: Some("BBC One".into()),
            }),
            ..Default::default()
        };

        let html = HeroBanner(HeroBannerProps {
            detail,
            in_watchlist: None,
            is_caught_up: None,
            is_series_watched: None,
            on_watchlist_toggle: None,
            on_mark_series_watched: None,
            on_reset_progress: None,
            browser_launcher: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("at 20:00"),
            "Must render broadcast time 'at 20:00'"
        );
        assert!(
            html.contains("BBC One"),
            "Must render broadcast network 'BBC One'"
        );
        assert!(
            html.contains("data-provider=\"BBC One\""),
            "Must bind provider attribute to BBC One"
        );
    }

    #[test]
    fn test_hero_banner_renders_detail_ended_icon_when_status_is_ended() {
        let detail = RichShowDetail {
            id: "ended-show-1".into(),
            title: "Succession".into(),
            status: Some("Ended".into()),
            ..Default::default()
        };

        let html = HeroBanner(HeroBannerProps {
            detail,
            in_watchlist: None,
            is_caught_up: None,
            is_series_watched: None,
            on_watchlist_toggle: None,
            on_mark_series_watched: None,
            on_reset_progress: None,
            browser_launcher: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("detail-ended-icon"),
            "HeroBanner must render .detail-ended-icon when status is Ended: {html}"
        );
        assert!(
            html.contains("ended-flag-icon"),
            "HeroBanner must render .ended-flag-icon SVG flag when status is Ended: {html}"
        );
    }

    #[test]
    fn test_hero_banner_renders_detail_ended_icon_when_status_is_canceled() {
        let detail = RichShowDetail {
            id: "canceled-show-1".into(),
            title: "1899".into(),
            status: Some("Canceled".into()),
            ..Default::default()
        };

        let html = HeroBanner(HeroBannerProps {
            detail,
            in_watchlist: None,
            is_caught_up: None,
            is_series_watched: None,
            on_watchlist_toggle: None,
            on_mark_series_watched: None,
            on_reset_progress: None,
            browser_launcher: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("detail-ended-icon"),
            "HeroBanner must render .detail-ended-icon when status is Canceled: {html}"
        );
    }

    #[test]
    fn test_hero_banner_omits_detail_ended_icon_when_status_is_returning_series() {
        let detail = RichShowDetail {
            id: "ongoing-show-1".into(),
            title: "Slow Horses".into(),
            status: Some("Returning Series".into()),
            ..Default::default()
        };

        let html = HeroBanner(HeroBannerProps {
            detail,
            in_watchlist: None,
            is_caught_up: None,
            is_series_watched: None,
            on_watchlist_toggle: None,
            on_mark_series_watched: None,
            on_reset_progress: None,
            browser_launcher: None,
        })
        .into_view()
        .to_html();

        assert!(
            !html.contains("detail-ended-icon"),
            "HeroBanner must omit .detail-ended-icon when status is Returning Series: {html}"
        );
    }
}
