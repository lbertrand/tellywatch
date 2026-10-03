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
    assert_eq!(format_provider_name("netflix_uk"), "Netflix UK");
    assert_eq!(format_provider_name("disney_plus_uk"), "Disney+ UK");
    assert_eq!(format_provider_name("amazon_prime_uk"), "Prime Video UK");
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
            html.contains("/api/v1/images/posters/poster123.jpg"),
            "Must resolve relative filename to poster API route"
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
