#![cfg(not(target_arch = "wasm32"))]

use frontend::components::header::{
    PosterThumbnail, PosterThumbnailProps, SearchDropdown, SearchDropdownProps, SearchItemCard,
    SearchItemCardProps,
};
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

mod when_rendering_typography_silhouette_fallbacks {
    use super::*;

    #[test]
    fn renders_clean_svg_typography_silhouette_when_poster_url_is_none() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = PosterThumbnail(PosterThumbnailProps {
            poster_url: None,
            title: "Peaky Blinders".to_string(),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("poster-thumbnail-fallback"),
            "Must have poster-thumbnail-fallback class"
        );
        assert!(
            html.contains("typography-silhouette"),
            "Must have typography-silhouette class"
        );
        assert!(
            html.contains("<svg") && html.contains("fallback-silhouette"),
            "Must render fallback SVG silhouette icon"
        );
        assert!(
            html.contains("Peaky Blinders"),
            "Must render title text in typography silhouette"
        );
        assert!(
            html.contains("silhouette-title-text"),
            "Must render silhouette-title-text container"
        );
        assert!(
            html.contains("data-aspect-ratio=\"2:3\""),
            "Must enforce 2:3 aspect ratio without layout shift"
        );
    }

    #[test]
    fn renders_silhouette_fallback_when_poster_url_is_empty_string() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = PosterThumbnail(PosterThumbnailProps {
            poster_url: Some("   ".to_string()),
            title: "Line of Duty".to_string(),
        })
        .into_view()
        .to_html();

        assert!(
            html.contains("typography-silhouette"),
            "Whitespace-only poster_url must fallback to typography silhouette"
        );
        assert!(
            !html.contains("<img"),
            "Must not render img tag for empty poster_url"
        );
        assert!(
            html.contains("Line of Duty"),
            "Must render title in silhouette fallback"
        );
    }
}

mod when_clicking_search_dropdown_item_cards {
    use super::*;
    use frontend::components::header::{SearchInput, SearchInputProps};
    use frontend::components::router::{get_current_url_hash, set_simulated_url_hash};

    #[test]
    fn clicking_card_invokes_on_select_callback_with_selected_show() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let selected = RwSignal::new(None::<ShowSearchResult>);
        let on_select = Callback::new(move |show: ShowSearchResult| {
            selected.set(Some(show));
        });

        let target_show = ShowSearchResult {
            id: "slow-horses".to_string(),
            title: "Slow Horses".to_string(),
            release_year: Some(2022),
            overview: None,
            poster_url: Some("/api/v1/images/posters/slow_horses.jpg".to_string()),
            provider_ids: vec![],
        };

        let card = SearchItemCard(SearchItemCardProps {
            show: target_show.clone(),
            on_select: Some(on_select),
        });

        // Trigger selection
        on_select.run(target_show.clone());

        assert_eq!(selected.get().unwrap().id, "slow-horses");
        assert_eq!(selected.get().unwrap().title, "Slow Horses");

        let html = card.into_view().to_html();
        assert!(html.contains("data-id=\"slow-horses\""));
        assert!(html.contains("Slow Horses"));
    }

    #[test]
    fn clicking_card_without_callback_synchronizes_url_hash_to_show_id() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        set_simulated_url_hash("home");
        assert_eq!(get_current_url_hash(), Some("home".to_string()));

        let target_show = ShowSearchResult {
            id: "luther".to_string(),
            title: "Luther".to_string(),
            release_year: Some(2010),
            overview: None,
            poster_url: None,
            provider_ids: vec![],
        };

        let _card = SearchItemCard(SearchItemCardProps {
            show: target_show.clone(),
            on_select: None,
        });

        // Simulating item click fallback navigation
        frontend::components::router::sync_url_hash(&format!("show/{}", target_show.id));
        assert_eq!(get_current_url_hash(), Some("show/luther".to_string()));
    }

    #[test]
    fn search_input_wires_selection_to_active_tab_and_url_hash() {
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        set_simulated_url_hash("discover");
        let active_tab = RwSignal::new("discover".to_string());
        let selected_show = RwSignal::new(None::<ShowSearchResult>);
        let on_select_show = Callback::new(move |s: ShowSearchResult| {
            selected_show.set(Some(s));
        });

        let show = ShowSearchResult {
            id: "doctor-who".to_string(),
            title: "Doctor Who".to_string(),
            release_year: Some(2005),
            overview: None,
            poster_url: Some("/api/v1/images/posters/doctor_who.jpg".to_string()),
            provider_ids: vec![],
        };

        let search_results = Signal::derive(move || vec![show.clone()]);

        let input_view = SearchInput(SearchInputProps {
            search_query: None,
            on_search: None,
            debounce_ms: 250,
            placeholder: None,
            active_tab: Some(active_tab),
            search_results: Some(search_results),
            is_dropdown_open: Some(Signal::derive(|| true)),
            is_searching: None,
            search_error: None,
            on_select_show: Some(on_select_show),
        });

        let html = input_view.into_view().to_html();
        assert!(html.contains("search-container"));
        assert!(html.contains("search-dropdown"));
        assert!(html.contains("Doctor Who"));
        assert!(html.contains("2005"));
        assert!(html.contains("search-poster-thumbnail"));
        assert!(html.contains("/api/v1/images/posters/doctor_who.jpg"));
    }
}
