use any_spawner::Executor;
use frontend::components::card::WatchlistAction;
use frontend::pages::show_detail::hero::{
    compute_watchlist_toggle_action, execute_watchlist_toggle, handle_internal_watchlist_toggle,
    handle_provider_click, resolve_backdrop_url, BbfcBadge, BbfcBadgeProps, HeroBanner,
    HeroBannerProps,
};
use frontend::pages::show_detail::seasons::{
    compute_episode_toggle_action, execute_episode_toggle, EpisodeRow, EpisodeRowProps,
    SeasonAccordion, SeasonAccordionItem, SeasonAccordionItemProps, SeasonAccordionProps,
};
use frontend::pages::show_detail::trailer::{
    format_youtube_nocookie_embed_url, TrailerModal, TrailerModalProps,
};
use frontend::pages::show_detail::{
    render_show_detail_content, ShowDetailPage, ShowDetailPageProps,
};
use frontend::utils::browser::MockBrowserLauncher;
use leptos::prelude::*;
use shared::models::{EpisodeDetail, RichShowDetail, SeasonDetail, TrailerMetadata};
use std::sync::{Arc, Mutex};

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
                        still_path: None,
                        runtime: None,
                        regional_date: None,
                    },
                    EpisodeDetail {
                        season_number: 1,
                        episode_number: 2,
                        name: "Work Drinks".into(),
                        air_date: Some("2022-04-08".into()),
                        overview: None,
                        watched: false,
                        still_path: None,
                        runtime: None,
                        regional_date: None,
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
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                }],
            },
        ];

        let html = SeasonAccordion(SeasonAccordionProps {
            show_id: "slow-horses".into(),
            seasons,
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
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
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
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
                still_path: None,
                runtime: None,
                regional_date: None,
            }],
        }];

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "slow-horses".into(),
            initial_detail: Some(detail),
            initial_seasons: Some(seasons),
            initial_in_watchlist: None,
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
            initial_in_watchlist: None,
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
            initial_in_watchlist: None,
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

    #[test]
    fn renders_show_detail_page_with_initial_detail_and_none_seasons() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            overview: Some("British espionage drama".into()),
            ..Default::default()
        };

        let html = ShowDetailPage(ShowDetailPageProps {
            show_id: "slow-horses".into(),
            initial_detail: Some(detail),
            initial_seasons: None,
            initial_in_watchlist: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("show-detail-container"));
        assert!(html.contains("Slow Horses"));
        assert!(html.contains("British espionage drama"));
    }
}

mod when_resolving_backdrop_url_edges {
    use super::*;

    #[test]
    fn handles_all_url_schemes_and_empty_variants() {
        assert_eq!(
            resolve_backdrop_url("http://example.com/banner.jpg"),
            "http://example.com/banner.jpg"
        );
        assert_eq!(
            resolve_backdrop_url("https://example.com/banner.jpg"),
            "https://example.com/banner.jpg"
        );
        assert_eq!(
            resolve_backdrop_url("/relative/path.jpg"),
            "https://image.tmdb.org/t/p/w1280/relative/path.jpg"
        );
        assert_eq!(
            resolve_backdrop_url("bare_filename.jpg"),
            "https://image.tmdb.org/t/p/w1280/bare_filename.jpg"
        );
        assert_eq!(resolve_backdrop_url("   "), "");
        assert_eq!(resolve_backdrop_url("none"), "");
        assert_eq!(resolve_backdrop_url(""), "");
    }
}

mod when_rendering_bbfc_badge_variations {
    use super::*;

    #[test]
    fn renders_all_official_certificates_and_unrated_fallbacks() {
        let _owner = Owner::new();
        _owner.set();

        let certs = vec!["U", "PG", "12A", "12", "15", "18", "R18"];
        for cert in certs {
            let html = BbfcBadge(BbfcBadgeProps {
                rating: Some(cert.into()),
            })
            .into_view()
            .to_html();

            let expected_class = format!("bbfc-{}", cert.to_ascii_lowercase());
            assert!(
                html.contains(&expected_class),
                "Must contain class {expected_class}"
            );
            assert!(
                html.contains(&format!("data-bbfc=\"{cert}\"")),
                "Must contain data-bbfc={cert}"
            );
            assert!(html.contains(cert), "Must contain cert text {cert}");
        }

        // Whitespace and empty ratings fallback to unrated
        for empty_val in [Some("   ".to_string()), Some("".to_string()), None] {
            let html = BbfcBadge(BbfcBadgeProps { rating: empty_val })
                .into_view()
                .to_html();
            assert!(html.contains("bbfc-unrated"));
            assert!(html.contains("Unrated"));
        }
    }
}

mod when_rendering_hero_banner_features {
    use super::*;

    #[test]
    fn renders_backdrop_placeholder_when_backdrop_is_missing() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "show-no-bg".into(),
            title: "No Background Show".into(),
            backdrop_url: None,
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

        assert!(html.contains("hero-backdrop-placeholder"));
    }

    #[test]
    fn renders_tagline_when_present_and_omits_when_whitespace_or_none() {
        let _owner = Owner::new();
        _owner.set();

        let detail_with_tagline = RichShowDetail {
            id: "show-tagline".into(),
            title: "Tagline Show".into(),
            tagline: Some("Whatever it takes.".into()),
            ..Default::default()
        };

        let html_tagline = HeroBanner(HeroBannerProps {
            detail: detail_with_tagline,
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
        assert!(html_tagline.contains("hero-tagline"));
        assert!(html_tagline.contains("Whatever it takes."));

        let detail_whitespace = RichShowDetail {
            id: "show-whitespace".into(),
            title: "Whitespace Tagline".into(),
            tagline: Some("   ".into()),
            ..Default::default()
        };
        let html_ws = HeroBanner(HeroBannerProps {
            detail: detail_whitespace,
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
        assert!(html_ws.contains("no-tagline"));
    }

    #[test]
    fn falls_back_to_default_synopsis_when_overview_is_none() {
        let _owner = Owner::new();
        _owner.set();

        let detail_no_overview = RichShowDetail {
            id: "show-no-synopsis".into(),
            title: "No Synopsis Show".into(),
            overview: None,
            ..Default::default()
        };

        let html = HeroBanner(HeroBannerProps {
            detail: detail_no_overview,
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

        assert!(html.contains("No synopsis available for this title in the local catalog."));
    }

    #[test]
    fn falls_back_to_google_search_when_only_provider_ids_exist() {
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "show-pids".into(),
            title: "Slow Horses".into(),
            provider_links: vec![],
            provider_ids: vec!["apple_tv_plus".into(), "bbc_iplayer".into()],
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

        assert!(html.contains("provider-launcher"));
        assert!(html.contains("https://www.google.co.uk/search?q=Slow Horses+watch+online"));
    }

    #[test]
    fn renders_no_providers_placeholder_when_no_streaming_links_or_ids_exist() {
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "show-no-prov".into(),
            title: "Offline Show".into(),
            provider_links: vec![],
            provider_ids: vec![],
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

        assert!(html.contains("no-providers"));
    }

    #[test]
    fn supports_external_and_internal_watchlist_signal_and_callbacks() {
        let _owner = Owner::new();
        _owner.set();

        let external_signal = RwSignal::new(true);
        let captured_action = Arc::new(Mutex::new(None));
        let captured_action_clone = captured_action.clone();

        let on_toggle = Callback::new(move |action: WatchlistAction| {
            *captured_action_clone.lock().unwrap() = Some(action);
        });

        let detail = RichShowDetail {
            id: "show-wl".into(),
            title: "Watchlist Show".into(),
            ..Default::default()
        };

        let html = HeroBanner(HeroBannerProps {
            detail,
            in_watchlist: Some(external_signal.read_only().into()),
            is_caught_up: None,
            is_series_watched: None,
            on_watchlist_toggle: Some(on_toggle),
            on_mark_series_watched: None,
            on_reset_progress: None,
            browser_launcher: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("in-watchlist"));
        assert!(html.contains("✓ In Watchlist"));
    }
}

mod when_computing_watchlist_toggle_action {
    use super::*;

    #[test]
    fn toggles_unwatched_to_watched_and_calls_callback() {
        let captured = Arc::new(Mutex::new(None));
        let captured_clone = captured.clone();
        let cb = Callback::new(move |action: WatchlistAction| {
            *captured_clone.lock().unwrap() = Some(action);
        });

        let (action, next) = compute_watchlist_toggle_action("slow-horses", false, Some(&cb));
        assert_eq!(action, WatchlistAction::Add("slow-horses".to_string()));
        assert!(next);
        assert_eq!(
            *captured.lock().unwrap(),
            Some(WatchlistAction::Add("slow-horses".to_string()))
        );
    }

    #[test]
    fn toggles_watched_to_unwatched_and_calls_callback() {
        let captured = Arc::new(Mutex::new(None));
        let captured_clone = captured.clone();
        let cb = Callback::new(move |action: WatchlistAction| {
            *captured_clone.lock().unwrap() = Some(action);
        });

        let (action, next) = compute_watchlist_toggle_action("slow-horses", true, Some(&cb));
        assert_eq!(action, WatchlistAction::Remove("slow-horses".to_string()));
        assert!(!next);
        assert_eq!(
            *captured.lock().unwrap(),
            Some(WatchlistAction::Remove("slow-horses".to_string()))
        );
    }

    #[test]
    fn works_without_callback() {
        let (action, next) = compute_watchlist_toggle_action("slow-horses", false, None);
        assert_eq!(action, WatchlistAction::Add("slow-horses".to_string()));
        assert!(next);
    }
}

mod when_rendering_episode_row_and_actions {
    use super::*;

    #[test]
    fn renders_episode_row_with_air_date_and_watched_state() {
        let _owner = Owner::new();
        _owner.set();

        let episode = EpisodeDetail {
            season_number: 1,
            episode_number: 5,
            name: "Fiasco".into(),
            air_date: Some("2022-04-29".into()),
            overview: Some("Season finale".into()),
            watched: true,
            still_path: None,
            runtime: None,
            regional_date: None,
        };

        let html = EpisodeRow(EpisodeRowProps {
            show_id: "slow-horses".into(),
            episode,
            on_toggle: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("episode-row"));
        assert!(html.contains("E5"));
        assert!(html.contains("Fiasco"));
        assert!(html.contains("2022-04-29"));
        assert!(html.contains("episode-watch-toggle watched"));
        assert!(html.contains("✓ Watched"));
    }

    #[test]
    fn renders_episode_row_without_air_date_and_unwatched_state() {
        let _owner = Owner::new();
        _owner.set();

        let episode = EpisodeDetail {
            season_number: 2,
            episode_number: 1,
            name: "Last Stop".into(),
            air_date: None,
            overview: None,
            watched: false,
            still_path: None,
            runtime: None,
            regional_date: None,
        };

        let html = EpisodeRow(EpisodeRowProps {
            show_id: "slow-horses".into(),
            episode,
            on_toggle: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("episode-row"));
        assert!(html.contains("E1"));
        assert!(html.contains("Last Stop"));
        assert!(html.contains("no-air-date"));
        assert!(html.contains("episode-watch-toggle unwatched"));
        assert!(html.contains("Mark Watched"));
    }

    #[test]
    fn computes_episode_toggle_action_correctly() {
        let captured = Arc::new(Mutex::new(None));
        let captured_clone = captured.clone();
        let cb = Callback::new(move |tuple: (u32, u32, bool)| {
            *captured_clone.lock().unwrap() = Some(tuple);
        });

        // Toggle from unwatched (false) to watched (true)
        let next_1 = compute_episode_toggle_action(1, 4, false, Some(&cb));
        assert!(next_1);
        assert_eq!(*captured.lock().unwrap(), Some((1, 4, true)));

        // Toggle from watched (true) to unwatched (false)
        let next_2 = compute_episode_toggle_action(1, 4, true, Some(&cb));
        assert!(!next_2);
        assert_eq!(*captured.lock().unwrap(), Some((1, 4, false)));

        // Without callback
        let next_3 = compute_episode_toggle_action(2, 1, false, None);
        assert!(next_3);
    }
}

mod when_rendering_season_accordion_item_states {
    use super::*;

    #[test]
    fn renders_expanded_item_with_chevron_down() {
        let _owner = Owner::new();
        _owner.set();

        let season = SeasonDetail {
            season_number: 1,
            episode_count: 1,
            name: "Season 1".into(),
            episodes: vec![EpisodeDetail {
                season_number: 1,
                episode_number: 1,
                name: "Pilot".into(),
                air_date: Some("2022-04-01".into()),
                overview: None,
                watched: false,
                still_path: None,
                runtime: None,
                regional_date: None,
            }],
        };

        let expanded_signal = RwSignal::new(true);
        let html = SeasonAccordionItem(SeasonAccordionItemProps {
            show_id: "slow-horses".into(),
            season,
            is_expanded: Some(expanded_signal),
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("season-accordion-item"));
        assert!(html.contains("aria-expanded=\"true\""));
        assert!(html.contains("▾"));
        assert!(html.contains("season-episodes-list"));
        assert!(html.contains("Pilot"));
    }

    #[test]
    fn renders_collapsed_item_with_chevron_right() {
        let _owner = Owner::new();
        _owner.set();

        let season = SeasonDetail {
            season_number: 2,
            episode_count: 1,
            name: "Season 2".into(),
            episodes: vec![EpisodeDetail {
                season_number: 2,
                episode_number: 1,
                name: "Last Stop".into(),
                air_date: None,
                overview: None,
                watched: false,
                still_path: None,
                runtime: None,
                regional_date: None,
            }],
        };

        let collapsed_signal = RwSignal::new(false);
        let html = SeasonAccordionItem(SeasonAccordionItemProps {
            show_id: "slow-horses".into(),
            season,
            is_expanded: Some(collapsed_signal),
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(html.contains("season-accordion-item"));
        assert!(html.contains("aria-expanded=\"false\""));
        assert!(html.contains("▸"));
        assert!(html.contains("season-collapsed-placeholder"));
    }

    #[test]
    fn renders_mark_season_watched_button_in_season_header() {
        let _owner = Owner::new();
        _owner.set();

        let season = SeasonDetail {
            season_number: 1,
            episode_count: 2,
            name: "Season 1".into(),
            episodes: vec![
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 1,
                    name: "Pilot".into(),
                    air_date: None,
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
                EpisodeDetail {
                    season_number: 1,
                    episode_number: 2,
                    name: "Second".into(),
                    air_date: None,
                    overview: None,
                    watched: false,
                    still_path: None,
                    runtime: None,
                    regional_date: None,
                },
            ],
        };

        let html = SeasonAccordionItem(SeasonAccordionItemProps {
            show_id: "slow-horses".into(),
            season,
            is_expanded: None,
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("btn-mark-season-watched") || html.contains("season-mark-watched-btn"),
            "Must render Mark Season Watched button in season header"
        );
        assert!(
            html.contains("Mark Season Watched"),
            "Button text must include 'Mark Season Watched'"
        );
    }

    #[test]
    fn clicking_mark_season_watched_updates_all_episodes_to_watched_state() {
        let _owner = Owner::new();
        _owner.set();

        use frontend::pages::show_detail::seasons::execute_mark_season_watched;

        let episodes = vec![
            EpisodeDetail {
                season_number: 1,
                episode_number: 1,
                name: "Pilot".into(),
                air_date: None,
                overview: None,
                watched: false,
                still_path: None,
                runtime: None,
                regional_date: None,
            },
            EpisodeDetail {
                season_number: 1,
                episode_number: 2,
                name: "Work Drinks".into(),
                air_date: None,
                overview: None,
                watched: false,
                still_path: None,
                runtime: None,
                regional_date: None,
            },
        ];

        let episodes_signal = RwSignal::new(episodes);
        let captured_season = Arc::new(Mutex::new(None));
        let captured_clone = captured_season.clone();
        let on_season_watched = Callback::new(move |s_num: u32| {
            *captured_clone.lock().unwrap() = Some(s_num);
        });

        execute_mark_season_watched(episodes_signal, "slow-horses", 1, Some(&on_season_watched));

        assert_eq!(*captured_season.lock().unwrap(), Some(1));
        assert!(episodes_signal.with(|eps| eps.iter().all(|e| e.watched)));
    }

    #[test]
    fn clicking_mark_season_watched_without_callback_updates_all_episodes() {
        let _owner = Owner::new();
        _owner.set();

        use frontend::pages::show_detail::seasons::execute_mark_season_watched;

        let episodes = vec![EpisodeDetail {
            season_number: 2,
            episode_number: 1,
            name: "Test Episode".into(),
            air_date: None,
            overview: None,
            watched: false,
            still_path: None,
            runtime: None,
            regional_date: None,
        }];
        let episodes_signal = RwSignal::new(episodes);
        execute_mark_season_watched(episodes_signal, "test-show", 2, None);
        assert!(episodes_signal.with(|eps| eps[0].watched));
    }

    #[test]
    fn renders_season_accordion_with_on_season_watched_callback() {
        let _owner = Owner::new();
        _owner.set();

        let seasons = vec![SeasonDetail {
            season_number: 1,
            episode_count: 1,
            name: "Season 1".into(),
            episodes: vec![EpisodeDetail {
                season_number: 1,
                episode_number: 1,
                name: "Pilot".into(),
                air_date: None,
                overview: None,
                watched: false,
                still_path: None,
                runtime: None,
                regional_date: None,
            }],
        }];

        let on_season_watched = Callback::new(|_: u32| {});
        let html = SeasonAccordion(SeasonAccordionProps {
            show_id: "slow-horses".into(),
            seasons,
            next_episode_to_air: None,
            on_episode_toggle: None,
            on_season_watched: Some(on_season_watched),
        })
        .into_view()
        .to_html();

        assert!(html.contains("season-accordion-section"));
        assert!(html.contains("btn-mark-season-watched"));
    }
}

mod when_rendering_show_detail_content_directly {
    use super::*;

    #[test]
    fn renders_content_with_both_detail_and_seasons() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            overview: Some("Slough House drama".into()),
            ..Default::default()
        };

        let seasons = vec![SeasonDetail {
            season_number: 1,
            episode_count: 1,
            name: "Season 1".into(),
            episodes: vec![],
        }];

        let html =
            render_show_detail_content("slow-horses", "slow-horses", Some(detail), Some(seasons))
                .into_view()
                .to_html();

        assert!(html.contains("Slow Horses"));
        assert!(html.contains("Season 1"));
    }

    #[test]
    fn renders_content_with_detail_and_none_seasons() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            ..Default::default()
        };

        let html = render_show_detail_content("slow-horses", "slow-horses", Some(detail), None)
            .into_view()
            .to_html();

        assert!(html.contains("Slow Horses"));
        assert!(html.contains("No seasons available for this title."));
    }

    #[test]
    fn renders_content_with_none_detail_showing_empty_fallback() {
        let _owner = Owner::new();
        _owner.set();

        let html = render_show_detail_content("missing-show", "missing-show", None, None)
            .into_view()
            .to_html();

        assert!(html.contains("show-detail-empty"));
        assert!(html.contains("missing-show"));
        assert!(html.contains("Loading show metadata or title not found in local catalog."));
        assert!(html.contains("Return to Catalog"));
    }
}

mod when_handling_internal_watchlist_toggle_and_provider_clicks {
    use super::*;

    #[test]
    fn internal_watchlist_toggle_updates_signal_and_calls_callback() {
        let _owner = Owner::new();
        _owner.set();

        let signal = RwSignal::new(false);
        let captured = Arc::new(Mutex::new(None));
        let captured_clone = captured.clone();

        let callback = Callback::new(move |action: WatchlistAction| {
            *captured_clone.lock().unwrap() = Some(action);
        });

        handle_internal_watchlist_toggle(
            signal,
            WatchlistAction::Add("slow-horses".into()),
            Some(&callback),
        );

        assert!(signal.get());
        assert_eq!(
            *captured.lock().unwrap(),
            Some(WatchlistAction::Add("slow-horses".into()))
        );

        // Second toggle without callback
        handle_internal_watchlist_toggle(
            signal,
            WatchlistAction::Remove("slow-horses".into()),
            None,
        );
        assert!(!signal.get());
    }

    #[test]
    fn handle_provider_click_opens_url_via_launcher() {
        let launcher = MockBrowserLauncher::default();
        let url = "https://tv.apple.com/gb/show/slow-horses";

        let success = handle_provider_click(&launcher, url);
        assert!(success);
        assert_eq!(launcher.opened_urls(), vec![url.to_string()]);
    }

    #[test]
    fn execute_watchlist_toggle_updates_state_and_dispatches_action() {
        let captured = Arc::new(Mutex::new(None));
        let captured_clone = captured.clone();
        let callback = Callback::new(move |action: WatchlistAction| {
            *captured_clone.lock().unwrap() = Some(action);
        });

        let (action, next) = execute_watchlist_toggle("slow-horses", false, Some(&callback));
        assert!(next);
        assert_eq!(action, WatchlistAction::Add("slow-horses".to_string()));
        assert_eq!(
            *captured.lock().unwrap(),
            Some(WatchlistAction::Add("slow-horses".to_string()))
        );

        let (remove_action, remove_next) = execute_watchlist_toggle("slow-horses", true, None);
        assert!(!remove_next);
        assert_eq!(
            remove_action,
            WatchlistAction::Remove("slow-horses".to_string())
        );
    }

    #[test]
    fn execute_episode_toggle_updates_signal_and_calls_callback() {
        let _owner = Owner::new();
        _owner.set();

        let signal = RwSignal::new(false);
        let captured = Arc::new(Mutex::new(None));
        let captured_clone = captured.clone();
        let callback = Callback::new(move |tuple: (u32, u32, bool)| {
            *captured_clone.lock().unwrap() = Some(tuple);
        });

        let next = execute_episode_toggle(signal, "slow-horses", 1, 2, Some(&callback));
        assert!(next);
        assert!(signal.get());
        assert_eq!(*captured.lock().unwrap(), Some((1, 2, true)));

        let unmark_next = execute_episode_toggle(signal, "slow-horses", 1, 2, None);
        assert!(!unmark_next);
        assert!(!signal.get());
    }
}
