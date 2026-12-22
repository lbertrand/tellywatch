use any_spawner::Executor;
use frontend::pages::show_detail::hero::{
    is_non_uk_show, lacks_confirmed_uk_schedule, HeroBanner, HeroBannerProps,
};
use frontend::pages::show_detail::seasons::{
    EpisodeCardGrid, EpisodeCardGridProps, SeasonTabsSelector, SeasonTabsSelectorProps,
};
use frontend::pages::show_detail::{ShowDetailPage, ShowDetailPageProps};
use leptos::prelude::*;
use shared::models::{EpisodeDetail, ProviderDeepLink, RichShowDetail, SeasonDetail};

fn create_test_episode(season: u32, ep: u32, watched: bool) -> EpisodeDetail {
    EpisodeDetail {
        season_number: season,
        episode_number: ep,
        name: format!("Episode {ep}"),
        air_date: Some("2026-05-01".into()),
        overview: Some(format!("Synopsis for season {season} episode {ep}.")),
        watched,
        still_path: Some(format!("/stills/s{season}_e{ep}.jpg")),
        runtime: Some(48),
        regional_date: None,
    }
}

fn create_test_season(season: u32, ep_count: u32) -> SeasonDetail {
    let episodes = (1..=ep_count)
        .map(|ep| create_test_episode(season, ep, false))
        .collect();
    SeasonDetail {
        season_number: season,
        episode_count: ep_count,
        name: format!("Season {season}"),
        episodes,
    }
}

mod when_navigating_back_to_home {
    use super::*;

    #[test]
    fn mounts_back_to_home_link_routing_to_hash_home() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            ..Default::default()
        };

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "slow-horses".into(),
            initial_detail: Some(detail),
            initial_seasons: Some(vec![create_test_season(1, 2)]),
            initial_in_watchlist: Some(false),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("href=\"#home\""),
            "ShowDetailPage back link must route to #home: {}",
            html
        );
        assert!(
            !html.contains("href=\"#discover\""),
            "ShowDetailPage must NOT route back to #discover: {}",
            html
        );
        assert!(
            html.contains("Back to Home"),
            "ShowDetailPage back link must display Back to Home label: {}",
            html
        );
    }
}

mod when_rendering_origin_country_attribution {
    use super::*;

    #[test]
    fn helper_evaluates_uk_vs_non_uk_origin() {
        assert!(!is_non_uk_show(Some("GB")));
        assert!(!is_non_uk_show(Some("gb")));
        assert!(!is_non_uk_show(Some("UK")));
        assert!(!is_non_uk_show(Some("uk")));
        assert!(!is_non_uk_show(None));
        assert!(!is_non_uk_show(Some("")));
        assert!(is_non_uk_show(Some("US")));
        assert!(is_non_uk_show(Some("CA")));
        assert!(is_non_uk_show(Some("FR")));
        assert!(is_non_uk_show(Some("JP")));
    }

    #[test]
    fn helper_evaluates_confirmed_uk_schedule_presence() {
        let mut detail = RichShowDetail::default();
        assert!(lacks_confirmed_uk_schedule(&detail));

        detail.provider_ids.push("sky_tv".into());
        assert!(!lacks_confirmed_uk_schedule(&detail));

        detail.provider_ids.clear();
        detail.provider_links.push(ProviderDeepLink {
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            icon_slug: None,
            url: "https://tv.apple.com".into(),
        });
        assert!(!lacks_confirmed_uk_schedule(&detail));
    }

    #[test]
    fn renders_origin_country_badge_and_disclaimer_for_foreign_show_without_uk_schedule() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "severance".into(),
            title: "Severance".into(),
            origin_country: Some("US".into()),
            overview: Some("Office thriller.".into()),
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
            html.contains("origin-country-badge"),
            "HeroBanner must render origin-country-badge for non-UK show: {}",
            html
        );
        assert!(
            html.contains("US"),
            "Origin country badge must display country code: {}",
            html
        );
        assert!(
            html.contains("uk-air-date-disclaimer"),
            "HeroBanner must render uk-air-date-disclaimer for foreign show lacking UK schedule: {}",
            html
        );
        assert!(
            html.contains("UK air date unconfirmed"),
            "Disclaimer must contain 'UK air date unconfirmed': {}",
            html
        );
    }

    #[test]
    fn omits_disclaimer_when_uk_providers_or_schedule_confirmed() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "severance".into(),
            title: "Severance".into(),
            origin_country: Some("US".into()),
            provider_ids: vec!["apple_tv_plus".into()],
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
            html.contains("origin-country-badge"),
            "HeroBanner must still render origin country badge for international series"
        );
        assert!(
            !html.contains("uk-air-date-disclaimer"),
            "HeroBanner must omit disclaimer when UK providers exist: {}",
            html
        );
    }

    #[test]
    fn omits_origin_badge_and_disclaimer_for_uk_domestic_shows() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "sherlock".into(),
            title: "Sherlock".into(),
            origin_country: Some("GB".into()),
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
            !html.contains("origin-country-badge"),
            "UK domestic shows must not render origin-country-badge: {}",
            html
        );
        assert!(
            !html.contains("uk-air-date-disclaimer"),
            "UK domestic shows must not render uk-air-date-disclaimer: {}",
            html
        );
    }
}

mod when_rendering_season_tabs_selector {
    use super::*;

    #[test]
    fn renders_horizontal_tabs_for_all_seasons_with_active_highlight() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let s1 = create_test_season(1, 3);
        let s2 = create_test_season(2, 4);

        let active_season = RwSignal::new(2u32);
        let selected_record = RwSignal::new(0u32);
        let on_select = Callback::new(move |s: u32| {
            active_season.set(s);
            selected_record.set(s);
        });

        let html = SeasonTabsSelector(SeasonTabsSelectorProps {
            seasons: vec![s1, s2],
            active_season: active_season.read_only().into(),
            on_select_season: on_select,
            next_episode_to_air: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("season-tabs-bar"),
            "Must render horizontal season-tabs-bar: {}",
            html
        );
        assert!(html.contains("Season 1"), "Must render tab for Season 1");
        assert!(html.contains("Season 2"), "Must render tab for Season 2");
        assert!(
            html.contains(r#"data-season="2""#),
            "Must contain data-season attribute: {}",
            html
        );
        // Active tab must be highlighted
        assert!(
            html.contains("active") || html.contains(r#"aria-selected="true""#),
            "Active season tab must be highlighted: {}",
            html
        );
    }

    #[test]
    fn renders_specials_tab_for_season_zero_at_end_with_specials_label() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let mut s0 = create_test_season(0, 2);
        s0.name = "Season 0".to_string();
        let s1 = create_test_season(1, 3);
        let s2 = create_test_season(2, 4);

        let active_season = RwSignal::new(2u32);
        let on_select = Callback::new(move |s: u32| active_season.set(s));
        let on_watched = Callback::new(move |_: u32| {});

        let html = SeasonTabsSelector(SeasonTabsSelectorProps {
            seasons: vec![s0, s1, s2],
            active_season: active_season.read_only().into(),
            on_select_season: on_select,
            next_episode_to_air: None,
            on_season_watched: Some(on_watched),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains(r#"data-season="0""#),
            "Must render data-season=0 tab: {html}"
        );
        assert!(
            html.contains("Specials"),
            "Must render 'Specials' label for Season 0: {html}"
        );
        assert!(
            !html.contains(">Season 0<"),
            "Must normalize 'Season 0' tab label to 'Specials': {html}"
        );
        assert!(
            html.contains(r#"aria-label="Mark Specials Watched""#),
            "Must label Season 0 tick button for Specials: {html}"
        );
        let s1_pos = html.find(r#"data-season="1""#).unwrap();
        let s0_pos = html.find(r#"data-season="0""#).unwrap();
        assert!(
            s0_pos > s1_pos,
            "Specials tab (season 0) should appear after Season 1: {html}"
        );
    }
}

mod when_rendering_episode_card_grid {
    use super::*;

    #[test]
    fn renders_responsive_16_by_9_episode_cards_with_stills_runtimes_synopses_and_toggles() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let season = create_test_season(1, 2);
        let toggle_event = RwSignal::new(None::<(u32, u32, bool)>);
        let on_toggle = Callback::new(move |evt: (u32, u32, bool)| {
            toggle_event.set(Some(evt));
        });

        let html = EpisodeCardGrid(EpisodeCardGridProps {
            show_id: "test-show".into(),
            season,
            on_episode_toggle: Some(on_toggle),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("episode-card-grid"),
            "Must render episode-card-grid container: {}",
            html
        );
        assert!(
            html.contains("episode-card"),
            "Must render individual episode cards: {}",
            html
        );
        assert!(
            html.contains("aspect-[16/9]")
                || html.contains("aspect-16-9")
                || html.contains("episode-still-container"),
            "Episode card must render 16:9 still container: {}",
            html
        );
        assert!(
            html.contains("48 min") || html.contains("48m"),
            "Episode card must render runtime: {}",
            html
        );
        assert!(
            html.contains("Synopsis for season 1 episode 1"),
            "Episode card must render episode synopsis: {}",
            html
        );
        assert!(
            html.contains("episode-watch-toggle"),
            "Episode card must render watch toggle button: {}",
            html
        );
    }

    #[test]
    fn renders_graceful_fallback_when_still_path_is_none() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let mut season = create_test_season(1, 1);
        season.episodes[0].still_path = None;
        season.episodes[0].runtime = None;

        let html = EpisodeCardGrid(EpisodeCardGridProps {
            show_id: "test-show".into(),
            season,
            on_episode_toggle: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("episode-still-fallback"),
            "Must render graceful 16:9 fallback when still is missing: {}",
            html
        );
    }

    #[test]
    fn renders_tiered_uk_hero_statuses_and_episode_dates() {
        use frontend::pages::show_detail::seasons::{EpisodeRow, EpisodeRowProps};
        use shared::models::{
            AvailabilityBadge, DateSource, EpisodeDetail, RegionalDate, ShowAvailability,
            WatchCategory,
        };
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let streaming_detail = RichShowDetail {
            id: "81723".into(),
            title: "The Gilded Age".into(),
            origin_country: Some("US".into()),
            availability: Some(ShowAvailability {
                show_id: "81723".into(),
                category: WatchCategory::AvailableNow { in_progress: true },
                badge: AvailabilityBadge::StreamingOnUk("NOW / Sky".into()),
                lacks_confirmed_uk_schedule: false,
                ..Default::default()
            }),
            ..Default::default()
        };
        let streaming_html = HeroBanner(HeroBannerProps {
            detail: streaming_detail,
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
        assert!(streaming_html.contains("Streaming on NOW / Sky"));
        assert!(!streaming_html.contains("UK air date unconfirmed"));

        let origin_detail = RichShowDetail {
            id: "290826".into(),
            title: "DIG".into(),
            origin_country: Some("US".into()),
            availability: Some(ShowAvailability {
                show_id: "290826".into(),
                category: WatchCategory::AwaitingUkDate { in_progress: false },
                badge: AvailabilityBadge::OriginDateFallback {
                    origin_country: "US".into(),
                    air_date: "2026-11-23".into(),
                    has_aired: true,
                },
                lacks_confirmed_uk_schedule: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        let origin_html = HeroBanner(HeroBannerProps {
            detail: origin_detail,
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
        assert!(origin_html.contains("US Aired: 2026-11-23 • UK Date TBA"));

        let epg_ep_html = EpisodeRow(EpisodeRowProps {
            show_id: "292742".into(),
            episode: EpisodeDetail {
                season_number: 1,
                episode_number: 1,
                name: "Clean Entry".into(),
                air_date: Some("2026-12-03".into()),
                overview: None,
                watched: false,
                still_path: None,
                runtime: None,
                regional_date: Some(RegionalDate::Confirmed {
                    date: "2026-12-03".into(),
                    air_time: Some("21:00".into()),
                    network_or_provider: Some("Sky One".into()),
                    source: DateSource::UkEpg,
                }),
            },
            on_toggle: None,
        })
        .into_view()
        .to_html();
        assert!(epg_ep_html.contains("Sky One • Thu, 21:00"));
    }
}
