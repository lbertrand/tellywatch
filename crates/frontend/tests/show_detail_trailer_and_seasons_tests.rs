use any_spawner::Executor;
use frontend::pages::show_detail::hero::{HeroBanner, HeroBannerProps};
use frontend::pages::show_detail::seasons::{SeasonAccordion, SeasonAccordionProps};
use frontend::pages::show_detail::trailer::{
    format_youtube_nocookie_embed_url, TrailerModal, TrailerModalProps,
};
use frontend::pages::show_detail::{ShowDetailPage, ShowDetailPageProps};
use leptos::prelude::*;
use shared::models::{EpisodeDetail, RichShowDetail, SeasonDetail, TrailerMetadata};

mod when_formatting_trailer_embed_url {
    use super::*;

    #[test]
    fn enforces_privacy_nocookie_domain_and_autoplay() {
        let url = format_youtube_nocookie_embed_url("dQw4w9WgXcQ");
        assert_eq!(
            url,
            "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?autoplay=1"
        );
    }
}

mod when_rendering_trailer_modal {
    use super::*;

    #[test]
    fn renders_nocookie_iframe_and_close_button_when_open() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let trailer = TrailerMetadata {
            key: "trailer123".into(),
            site: "YouTube".into(),
            name: "Official Teaser".into(),
            official: true,
        };

        let is_open = RwSignal::new(true);

        let html = TrailerModal(TrailerModalProps {
            trailer: trailer.clone(),
            is_open: is_open.read_only().into(),
            on_close: Callback::new(|()| {}),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("trailer-modal-overlay"),
            "Must render modal overlay"
        );
        assert!(
            html.contains("https://www.youtube-nocookie.com/embed/trailer123?autoplay=1"),
            "Iframe must exclusively use youtube-nocookie.com"
        );
        assert!(
            html.contains("trailer-modal-close-btn"),
            "Must render close button"
        );
        assert!(
            html.contains("Official Teaser"),
            "Must display trailer title"
        );
    }

    #[test]
    fn renders_closed_state_when_not_open() {
        let _owner = Owner::new();
        _owner.set();

        let trailer = TrailerMetadata {
            key: "trailer123".into(),
            site: "YouTube".into(),
            name: "Official Teaser".into(),
            official: true,
        };

        let is_open = RwSignal::new(false);

        let html = TrailerModal(TrailerModalProps {
            trailer: trailer.clone(),
            is_open: is_open.read_only().into(),
            on_close: Callback::new(|()| {}),
        })
        .into_view()
        .to_html();

        assert!(
            !html.contains("trailer-iframe"),
            "Must not render iframe when closed"
        );
        assert!(
            html.contains("trailer-modal-closed"),
            "Must render clean closed placeholder"
        );
    }
}

mod when_rendering_hero_banner_trailer_controls {
    use super::*;

    #[test]
    fn displays_watch_trailer_button_when_trailer_is_present() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            trailer: Some(TrailerMetadata {
                key: "trailer_key_1".into(),
                site: "YouTube".into(),
                name: "Series Trailer".into(),
                official: true,
            }),
            ..Default::default()
        };

        let html = HeroBanner(HeroBannerProps {
            detail,
            in_watchlist: None,
            on_watchlist_toggle: None,
            browser_launcher: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("watch-trailer-btn"),
            "Must render watch-trailer-btn when trailer is present"
        );
        assert!(html.contains("Watch Trailer"));
    }

    #[test]
    fn hides_watch_trailer_button_without_layout_shift_when_no_trailer() {
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            trailer: None,
            ..Default::default()
        };

        let html = HeroBanner(HeroBannerProps {
            detail,
            in_watchlist: None,
            on_watchlist_toggle: None,
            browser_launcher: None,
        })
        .into_view()
        .to_html();

        assert!(
            !html.contains("watch-trailer-btn"),
            "Must NOT render watch-trailer-btn when trailer is None"
        );
        assert!(
            html.contains("trailer-btn-placeholder"),
            "Must render invisible placeholder to preserve layout"
        );
    }
}

mod when_rendering_season_accordion {
    use super::*;

    #[test]
    fn renders_populated_state_with_seasons_and_episodes_and_watch_toggles() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let seasons = vec![
            SeasonDetail {
                season_number: 1,
                episode_count: 2,
                name: "Season 1".into(),
                episodes: vec![
                    EpisodeDetail {
                        season_number: 1,
                        episode_number: 1,
                        name: "Pilot".into(),
                        air_date: Some("2022-04-01".into()),
                        overview: Some("Intro episode".into()),
                        watched: true,
                    },
                    EpisodeDetail {
                        season_number: 1,
                        episode_number: 2,
                        name: "Work Drinks".into(),
                        air_date: Some("2022-04-08".into()),
                        overview: None,
                        watched: false,
                    },
                ],
            },
            SeasonDetail {
                season_number: 2,
                episode_count: 1,
                name: "Season 2".into(),
                episodes: vec![EpisodeDetail {
                    season_number: 2,
                    episode_number: 1,
                    name: "Last Stop".into(),
                    air_date: Some("2022-12-02".into()),
                    overview: None,
                    watched: false,
                }],
            },
        ];

        let html = SeasonAccordion(SeasonAccordionProps {
            show_id: "slow-horses".into(),
            seasons,
            on_episode_toggle: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("season-accordion-section"),
            "Must render season accordion section"
        );
        assert!(html.contains("Season 1"));
        assert!(html.contains("Season 2"));
        assert!(html.contains("Pilot"));
        assert!(html.contains("Work Drinks"));
        assert!(
            html.contains("episode-watch-toggle"),
            "Must render episode watch toggles"
        );
        assert!(
            html.contains("watched"),
            "Must reflect watched state on pilot episode"
        );
    }

    #[test]
    fn renders_empty_state_when_seasons_list_is_empty() {
        let _owner = Owner::new();
        _owner.set();

        let html = SeasonAccordion(SeasonAccordionProps {
            show_id: "empty-show".into(),
            seasons: vec![],
            on_episode_toggle: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("season-accordion-section empty"),
            "Must render empty section class when no seasons exist"
        );
        assert!(
            html.contains("season-accordion-empty"),
            "Must render empty message container"
        );
        assert!(
            html.contains("No seasons available for this title."),
            "Must display clear empty state message"
        );
    }
}

mod when_rendering_show_detail_page {
    use super::*;

    #[test]
    fn renders_populated_state_with_hero_and_season_accordion() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            overview: Some("MI5 rejects".into()),
            bbfc_rating: Some("15".into()),
            trailer: Some(TrailerMetadata {
                key: "trailer_key_abc".into(),
                site: "YouTube".into(),
                name: "Trailer".into(),
                official: true,
            }),
            ..Default::default()
        };

        let seasons = vec![SeasonDetail {
            season_number: 1,
            episode_count: 1,
            name: "Season 1".into(),
            episodes: vec![EpisodeDetail {
                season_number: 1,
                episode_number: 1,
                name: "Episode 1".into(),
                air_date: None,
                overview: None,
                watched: false,
            }],
        }];

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "slow-horses".into(),
            initial_detail: Some(detail),
            initial_seasons: Some(seasons),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("show-detail-container"),
            "Must contain show-detail-container"
        );
        assert!(html.contains("Slow Horses"));
        assert!(html.contains("watch-trailer-btn"));
        assert!(html.contains("season-accordion-section"));
        assert!(html.contains("Season 1"));
    }

    #[test]
    fn renders_loading_state_skeleton_when_initial_detail_is_none() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "loading-show".into(),
            initial_detail: None,
            initial_seasons: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("show-detail-skeleton"),
            "Must render loading skeleton when data is pending"
        );
        assert!(
            html.contains("show-detail-poster-skeleton"),
            "Must render poster skeleton shimmer"
        );
        assert!(
            html.contains("loading-show"),
            "Must render show id badge during loading"
        );
    }

    #[test]
    fn renders_empty_missing_show_state_when_detail_is_empty_default() {
        let _owner = Owner::new();
        _owner.set();

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "missing-show-999".into(),
            initial_detail: Some(RichShowDetail::default()),
            initial_seasons: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("show-detail-empty"),
            "Must render empty/missing show container"
        );
        assert!(
            html.contains("show-empty-message"),
            "Must render show-empty-message"
        );
        assert!(
            html.contains("Loading show metadata or title not found in local catalog."),
            "Must display clear missing show message"
        );
        assert!(
            html.contains("Return to Catalog"),
            "Must render return to catalog action button"
        );
    }
}
