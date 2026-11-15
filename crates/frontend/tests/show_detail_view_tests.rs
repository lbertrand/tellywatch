use any_spawner::Executor;
use frontend::components::render_app_tab_content;
use frontend::views::show_detail::{
    format_provider_name, ShowDetailPoster, ShowDetailPosterProps, ShowDetailView,
    ShowDetailViewProps,
};
use leptos::prelude::*;
use shared::models::ShowSearchResult;

#[test]
fn format_provider_name_correctly_maps_all_uk_platforms() {
    assert_eq!(format_provider_name("bbc_iplayer"), "BBC iPlayer");
    assert_eq!(format_provider_name("itvx"), "ITVX");
    assert_eq!(format_provider_name("channel4"), "Channel 4");
    assert_eq!(format_provider_name("sky_tv"), "Sky TV");
    assert_eq!(format_provider_name("Sky_TV"), "Sky TV");
    assert_eq!(format_provider_name("Sky TV"), "Sky TV");
    assert_eq!(format_provider_name("netflix_uk"), "Netflix UK");
    assert_eq!(format_provider_name("disney_plus_uk"), "Disney+ UK");
    assert_eq!(format_provider_name("amazon_prime_uk"), "Prime Video UK");
    assert_eq!(format_provider_name("prime_video_uk"), "Prime Video UK");
    assert_eq!(format_provider_name("apple_tv_plus"), "Apple TV+");
    assert_eq!(format_provider_name("now_tv"), "NOW");
    assert_eq!(format_provider_name("paramount_plus_uk"), "Paramount+ UK");
}

#[test]
fn format_provider_name_handles_unknown_slugs() {
    assert_eq!(format_provider_name("channel-5"), "Channel 5");
    assert_eq!(format_provider_name("uktv_play"), "Uktv Play");
}

mod when_rendering_show_detail_poster {
    use super::*;

    #[test]
    fn renders_img_when_valid_poster_url_provided() {
        let _owner = Owner::new();
        _owner.set();

        let html = ShowDetailPoster(ShowDetailPosterProps {
            poster_url: Some("poster123.jpg".into()),
            title: "Line of Duty".into(),
        })
        .into_view()
        .to_html();

        assert!(html.contains("<img"), "Must render <img> tag");
        assert!(
            html.contains("https://image.tmdb.org/t/p/w500/poster123.jpg"),
            "Must resolve relative filename to TMDB CDN URL"
        );
        assert!(
            html.contains("alt=\"Line of Duty\""),
            "Must bind alt text to title"
        );
    }

    #[test]
    fn renders_fallback_silhouette_when_poster_is_none() {
        let _owner = Owner::new();
        _owner.set();

        let html = ShowDetailPoster(ShowDetailPosterProps {
            poster_url: None,
            title: "Line of Duty".into(),
        })
        .into_view()
        .to_html();

        assert!(!html.contains("<img"), "Must not render <img> tag");
        assert!(
            html.contains("show-detail-poster-fallback"),
            "Must render fallback container"
        );
        assert!(
            html.contains("Line of Duty"),
            "Must display show title in fallback container"
        );
    }

    #[test]
    fn renders_fallback_silhouette_when_poster_is_none_string() {
        let _owner = Owner::new();
        _owner.set();

        let html = ShowDetailPoster(ShowDetailPosterProps {
            poster_url: Some("none".into()),
            title: "Happy Valley".into(),
        })
        .into_view()
        .to_html();

        assert!(
            !html.contains("<img"),
            "Must not render <img> tag when poster_url is 'none'"
        );
        assert!(
            html.contains("show-detail-poster-fallback"),
            "Must render fallback container"
        );
    }
}

mod when_navigating_to_show_tab {
    use super::*;

    #[test]
    fn mounts_show_detail_container_for_show_route() {
        let _owner = Owner::new();
        _owner.set();

        let html = render_app_tab_content("show/slow-horses")
            .into_view()
            .to_html();

        assert!(
            html.contains("show-detail-container"),
            "Must mount .show-detail-container"
        );
        assert!(
            html.contains("data-show-id=\"slow-horses\""),
            "Must set data-show-id attribute"
        );
        assert!(
            html.contains("Show Details"),
            "Must render 'Show Details' heading / eyebrow"
        );
        assert!(html.contains("slow-horses"), "Must display show ID badge");
        assert!(
            html.contains("Back to Catalog"),
            "Must provide navigation back link to catalog"
        );
    }

    #[test]
    fn mounts_show_detail_container_for_shows_plural_route() {
        let _owner = Owner::new();
        _owner.set();

        let html = render_app_tab_content("shows/tmdb-60625")
            .into_view()
            .to_html();

        assert!(
            html.contains("show-detail-container"),
            "Must mount .show-detail-container"
        );
        assert!(
            html.contains("data-show-id=\"tmdb-60625\""),
            "Must set data-show-id attribute"
        );
        assert!(html.contains("tmdb-60625"), "Must display show ID badge");
    }
}

mod when_rendering_show_detail_view {
    use super::*;

    #[test]
    fn renders_all_database_data_points_completely() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let show = ShowSearchResult {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            release_year: Some(2022),
            overview: Some("British espionage drama following MI5 rejects at Slough House.".into()),
            poster_url: Some("/api/v1/images/posters/slow_horses.jpg".into()),
            provider_ids: vec!["apple_tv_plus".into(), "bbc_iplayer".into()],
            popularity: Some(152.8),
            imdb_id: None,
            tvdb_id: None,
        };

        let html = ShowDetailView(ShowDetailViewProps {
            show_id: "slow-horses".into(),
            initial_show: Some(show),
        })
        .into_view()
        .to_html();

        // 1. Container and ID
        assert!(html.contains("show-detail-container"));
        assert!(html.contains("data-show-id=\"slow-horses\""));
        assert!(html.contains("Show Details"));

        // 2. Title
        assert!(html.contains("<h1 class=\"show-title\">Slow Horses</h1>"));

        // 3. Release Year
        assert!(html.contains("2022"));
        assert!(html.contains("year-badge"));

        // 4. Popularity
        assert!(html.contains("152.8"));
        assert!(html.contains("popularity-badge"));
        assert!(html.contains("Popularity"));

        // 5. Providers
        assert!(html.contains("Apple TV+"));
        assert!(html.contains("BBC iPlayer"));
        assert!(html.contains("badge-apple_tv_plus"));
        assert!(html.contains("badge-bbc_iplayer"));

        // 6. Overview
        assert!(html.contains("British espionage drama following MI5 rejects at Slough House."));
        assert!(html.contains("Overview"));

        // 7. Poster
        assert!(html.contains("src=\"/api/v1/images/posters/slow_horses.jpg\""));
        assert!(html.contains("alt=\"Slow Horses\""));

        // 8. Navigation
        assert!(html.contains("Back to Catalog"));
        assert!(html.contains("href=\"#discover\""));
    }

    #[test]
    fn renders_fallback_text_when_overview_is_missing() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let show = ShowSearchResult {
            id: "minimal-show".into(),
            title: "Minimal Show".into(),
            release_year: None,
            overview: None,
            poster_url: None,
            provider_ids: vec![],
            popularity: None,
            imdb_id: None,
            tvdb_id: None,
        };

        let html = ShowDetailView(ShowDetailViewProps {
            show_id: "minimal-show".into(),
            initial_show: Some(show),
        })
        .into_view()
        .to_html();

        assert!(html.contains("Minimal Show"));
        assert!(html.contains("No synopsis available for this title in the local catalog."));
        assert!(!html.contains("UK Streaming & Broadcast"));
    }
}

mod when_evaluating_jit_hydration_backoff_and_decisions {
    use frontend::pages::show_detail::{
        compute_backoff_delay_ms, evaluate_polling_decision, is_unhydrated, PollingDecision,
        INITIAL_POLL_DELAY_MS, MAX_POLL_ATTEMPTS,
    };
    use shared::models::RichShowDetail;

    #[test]
    fn computes_exponential_backoff_starting_at_500ms_up_to_3_attempts() {
        assert_eq!(INITIAL_POLL_DELAY_MS, 500);
        assert_eq!(MAX_POLL_ATTEMPTS, 3);
        assert_eq!(compute_backoff_delay_ms(0), Some(500));
        assert_eq!(compute_backoff_delay_ms(1), Some(1000));
        assert_eq!(compute_backoff_delay_ms(2), Some(2000));
        assert_eq!(compute_backoff_delay_ms(3), None);
        assert_eq!(compute_backoff_delay_ms(4), None);
    }

    #[test]
    fn evaluates_unhydrated_show_to_poll_with_backoff_until_max_attempts() {
        let unhydrated = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            is_hydrated: false,
            is_pending_hydration: true,
            status: None,
            backdrop_url: None,
            trailer: None,
            ..Default::default()
        };
        assert!(is_unhydrated(&unhydrated));

        assert_eq!(
            evaluate_polling_decision(Some(Ok(&unhydrated)), 0),
            PollingDecision::PollAfter(500)
        );
        assert_eq!(
            evaluate_polling_decision(Some(Ok(&unhydrated)), 1),
            PollingDecision::PollAfter(1000)
        );
        assert_eq!(
            evaluate_polling_decision(Some(Ok(&unhydrated)), 2),
            PollingDecision::PollAfter(2000)
        );
        assert_eq!(
            evaluate_polling_decision(Some(Ok(&unhydrated)), 3),
            PollingDecision::CeaseMaxAttemptsReached
        );
    }

    #[test]
    fn evaluates_hydrated_show_to_cease_polling_immediately() {
        let hydrated = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            is_hydrated: true,
            is_pending_hydration: false,
            status: Some("Returning Series".into()),
            backdrop_url: Some("https://image.tmdb.org/t/p/w1280/backdrop.jpg".into()),
            ..Default::default()
        };
        assert!(!is_unhydrated(&hydrated));

        assert_eq!(
            evaluate_polling_decision(Some(Ok(&hydrated)), 0),
            PollingDecision::CeaseHydrated
        );
        assert_eq!(
            evaluate_polling_decision(Some(Ok(&hydrated)), 1),
            PollingDecision::CeaseHydrated
        );
    }

    #[test]
    fn evaluates_404_not_found_to_cease_polling_immediately() {
        assert_eq!(
            evaluate_polling_decision(Some(Err(404)), 0),
            PollingDecision::CeaseNotFound
        );
        assert_eq!(
            evaluate_polling_decision(Some(Err(404)), 1),
            PollingDecision::CeaseNotFound
        );
    }
}

mod when_rendering_show_detail_page_transition_stability {
    use super::*;
    use frontend::pages::show_detail::{ShowDetailPage, ShowDetailPageProps};
    use shared::models::RichShowDetail;

    #[test]
    fn renders_existing_metadata_without_flicker_or_remounting_skeletons() {
        let _ = Executor::init_tokio();
        let _owner = Owner::new();
        _owner.set();

        let detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            release_year: Some(2022),
            overview: Some("Slough house rejects.".into()),
            is_hydrated: false,
            is_pending_hydration: true,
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
        assert!(
            !html.contains("show-detail-skeleton"),
            "ShowDetailPage with metadata must never render skeleton loaders"
        );
        assert!(
            html.contains("seasons-loading"),
            "Seasons inside Transition render transition placeholder without replacing hero"
        );
    }

    #[test]
    fn memoized_detail_preserves_metadata_during_simulated_background_refetch() {
        let _owner = Owner::new();
        _owner.set();

        let (memoized_detail, set_memoized_detail) =
            signal::<Option<RichShowDetail>>(Some(RichShowDetail {
                id: "slow-horses".into(),
                title: "Slow Horses".into(),
                is_hydrated: false,
                is_pending_hydration: true,
                ..Default::default()
            }));

        // Simulate transient in-flight state during background refetch
        let in_flight_resource_val: Option<Option<Result<RichShowDetail, u16>>> = None;
        let active_detail = match in_flight_resource_val {
            Some(Some(Ok(d))) => Some(d),
            Some(Some(Err(_))) => None,
            _ => memoized_detail.get(),
        };

        assert!(
            active_detail.is_some(),
            "Must fall back to memoized detail when refetch is in flight"
        );
        assert_eq!(active_detail.unwrap().title, "Slow Horses");

        // Simulate completed background refetch with hydrated metadata
        let hydrated_detail = RichShowDetail {
            id: "slow-horses".into(),
            title: "Slow Horses".into(),
            is_hydrated: true,
            is_pending_hydration: false,
            status: Some("Returning Series".into()),
            ..Default::default()
        };
        set_memoized_detail.set(Some(hydrated_detail));

        let updated_detail = memoized_detail.get();
        assert!(updated_detail.is_some());
        assert_eq!(
            updated_detail.as_ref().unwrap().status.as_deref(),
            Some("Returning Series")
        );
        assert!(updated_detail.unwrap().is_hydrated);
    }
}
