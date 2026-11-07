//! BDD Tests for Show Detail Hero Next Episode Countdown, Smart Season Accordions,
//! Caught Up Watch States, and Returning Series Upcoming Drop Subtitles.

use any_spawner::Executor;
use frontend::components::card::{
    format_card_subtitle, format_card_subtitle_with_drop, format_upcoming_drop, PureShowCard,
    PureShowCardProps,
};
use frontend::pages::show_detail::hero::{
    format_next_episode_countdown, HeroBanner, HeroBannerProps,
};
use frontend::pages::show_detail::seasons::{
    compute_season_watch_status, is_series_caught_up, SeasonAccordion, SeasonAccordionItem,
    SeasonAccordionItemProps, SeasonAccordionProps, SeasonWatchStatus,
};
use frontend::pages::show_detail::{ShowDetailPage, ShowDetailPageProps};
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
            html.contains("2026-11-20") || html.contains("20 Nov"),
            "Hero banner must display next episode air date countdown: {}",
            html
        );
        assert!(
            html.contains("next-episode-banner") || html.contains("next-episode-countdown"),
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
            on_watchlist_toggle: None,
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
                },
                EpisodeDetail {
                    season_number: 4,
                    episode_number: 2,
                    name: "Ep 2".into(),
                    air_date: Some("2026-11-08".into()),
                    overview: None,
                    watched: true,
                },
                EpisodeDetail {
                    season_number: 4,
                    episode_number: 3,
                    name: "Ep 3".into(),
                    air_date: Some("2026-11-15".into()),
                    overview: None,
                    watched: false, // upcoming unreleased
                },
            ],
        };

        let next_ep = NextEpisodeAirInfo {
            season_number: 4,
            episode_number: 3,
            name: "Ep 3".into(),
            air_date: "2026-11-15".into(),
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
            status: Some(status),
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
                },
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 2,
                    name: "Ep 2".into(),
                    air_date: None,
                    overview: None,
                    watched: true,
                },
            ],
        };

        let status = compute_season_watch_status(&s1, None);
        assert_eq!(status, SeasonWatchStatus::Completed);

        let html = SeasonAccordionItem(SeasonAccordionItemProps {
            show_id: "slow-horses".into(),
            season: s1,
            is_expanded: None,
            status: Some(status),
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
            }],
        };

        let next_ep = NextEpisodeAirInfo {
            season_number: 2,
            episode_number: 2,
            name: "S2E2".into(),
            air_date: "2026-11-20".into(),
        };

        let is_cu = is_series_caught_up(&[s1, s2], Some(&next_ep));
        assert!(
            is_cu,
            "Series with all aired episodes watched and upcoming scheduled must be caught up"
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
            season_count: Some(4),
            up_next: None,
            upcoming_drop: Some("2026-11-20".into()),
            progress_percentage: None,
            in_watchlist: Some(true),
            on_watchlist_toggle: None,
            on_click: None,
        };

        let html = PureShowCard(props).into_view().to_html();

        assert!(
            html.contains("Drops Fri, 20 Nov") || html.contains("Drops 2026-11-20"),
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
        assert_eq!(
            format_card_subtitle(None, Some(2)),
            Some("2 Seasons".into())
        );
        assert_eq!(
            format_next_episode_countdown("2026-11-20"),
            "Airs Fri, 20 Nov (2026-11-20)"
        );
    }
}
