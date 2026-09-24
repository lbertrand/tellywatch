#![cfg(not(target_arch = "wasm32"))]

use frontend::components::header::{PosterThumbnail, PosterThumbnailProps, SearchDropdown, SearchDropdownProps, SearchItemCard, SearchItemCardProps};
use leptos::prelude::*;
use shared::models::ShowSearchResult;

mod when_rendering_poster_thumbnails_in_search_dropdown {
    use super::*;

    #[test]
    fn renders_2_to_3_aspect_ratio_poster_pointing_to_local_image_route() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let show = ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: Some("Slough House espionage drama".to_string()),
            poster_url: Some("/api/v1/images/posters/slow_horses.jpg".to_string()),
            provider_ids: vec!["apple-tv".to_string()],
        };

        let results = vec![show];
        let html = SearchDropdown(SearchDropdownProps {
            results: Signal::derive(move || results.clone()),
            is_open: Some(Signal::derive(|| true)),
            is_loading: None,
            error_message: None,
            on_select_show: None,
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("search-poster-thumbnail"),
            "Must render search-poster-thumbnail class"
        );
        assert!(
            html.contains("src=\"/api/v1/images/posters/slow_horses.jpg\""),
            "Must point to local image route /api/v1/images/posters/slow_horses.jpg"
        );
        assert!(
            html.contains("data-aspect-ratio=\"2:3\"") || html.contains("aspect-ratio: 2 / 3"),
            "Must have 2:3 aspect ratio indicator"
        );
    }
}

mod when_rendering_release_year_badges {
    use super::*;

    #[test]
    fn renders_release_year_badge_beneath_title_when_present() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let show = ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
        };

        let item_html = SearchItemCard(SearchItemCardProps {
            show: show.clone(),
            on_select: None,
        })
        .into_view()
        .to_html();

        assert!(
            item_html.contains("Slow Horses"),
            "Card must render show title"
        );
        assert!(
            item_html.contains("search-result-title"),
            "Card must render search-result-title class"
        );
        assert!(
            item_html.contains("release-year-badge"),
            "Card must render release-year-badge class"
        );
        assert!(
            item_html.contains("2022"),
            "Card must render the release year 2022"
        );

        let title_pos = item_html.find("search-result-title").unwrap();
        let badge_pos = item_html.find("release-year-badge").unwrap();
        assert!(
            badge_pos > title_pos,
            "Release year badge must appear beneath title in DOM hierarchy"
        );
    }

    #[test]
    fn renders_cleanly_without_badge_when_release_year_is_none() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let show = ShowSearchResult {
            id: "mystery-show".to_string(),
            title: "Mystery Show".to_string(),
            release_year: None,
            overview: None,
            poster_url: None,
            provider_ids: vec![],
        };

        let item_html = SearchItemCard(SearchItemCardProps {
            show,
            on_select: None,
        })
        .into_view()
        .to_html();

        assert!(item_html.contains("Mystery Show"));
        assert!(!item_html.contains("release-year-badge"));
        assert!(item_html.contains("no-year"));
    }
}

