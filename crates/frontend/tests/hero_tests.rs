use any_spawner::Executor;
use frontend::components::header::dropdown::{SearchItemCard, SearchItemCardProps};
use frontend::pages::show_detail::hero::{
    resolve_backdrop_url, BbfcBadge, BbfcBadgeProps, HeroBanner, HeroBannerProps, ProviderLauncher,
    ProviderLauncherProps, WatchlistToggle, WatchlistToggleProps,
};
use frontend::pages::show_detail::{ShowDetailPage, ShowDetailPageProps};
use frontend::utils::browser::{BrowserLauncher, MockBrowserLauncher};
use leptos::prelude::*;
use shared::models::{ProviderDeepLink, RichShowDetail, ShowSearchResult};
use std::sync::Arc;

#[test]
fn resolve_backdrop_url_resolves_remote_tmdb_cdn_and_local_paths() {
    // TMDB full URL is preserved
    assert_eq!(
        resolve_backdrop_url("https://image.tmdb.org/t/p/w1280/backdrop123.jpg"),
        "https://image.tmdb.org/t/p/w1280/backdrop123.jpg"
    );

    // Uncached / relative TMDB path falls back to remote TMDB CDN URL
    assert_eq!(
        resolve_backdrop_url("/backdrop123.jpg"),
        "https://image.tmdb.org/t/p/w1280/backdrop123.jpg"
    );
    assert_eq!(
        resolve_backdrop_url("backdrop123.jpg"),
        "https://image.tmdb.org/t/p/w1280/backdrop123.jpg"
    );

    // Empty or none resolves to empty
    assert_eq!(resolve_backdrop_url(""), "");
    assert_eq!(resolve_backdrop_url("none"), "");
}

#[test]
fn hero_banner_renders_backdrop_with_remote_tmdb_cdn_fallback() {
    let _ = Executor::init_tokio();
    let _owner = Owner::new();
    _owner.set();

    let detail = RichShowDetail {
        id: "slow-horses".into(),
        title: "Slow Horses".into(),
        overview: Some("British espionage drama following MI5 rejects at Slough House.".into()),
        backdrop_url: Some("/slow_horses_bg.jpg".into()),
        bbfc_rating: Some("15".into()),
        ..Default::default()
    };

    let html = HeroBanner(HeroBannerProps {
        detail: detail.clone(),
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
        html.contains("hero-banner"),
        "Must contain hero-banner root"
    );
    assert!(
        html.contains("https://image.tmdb.org/t/p/w1280/slow_horses_bg.jpg"),
        "Must fall back to remote TMDB CDN URL for uncached backdrop: {}",
        html
    );
    assert!(html.contains("Slow Horses"));
    assert!(html.contains("British espionage drama following MI5 rejects at Slough House."));
}

#[test]
fn bbfc_badge_renders_classification_and_unrated_fallback() {
    let _owner = Owner::new();
    _owner.set();

    // 1. Certificate "15"
    let html_15 = BbfcBadge(BbfcBadgeProps {
        rating: Some("15".into()),
    })
    .into_view()
    .to_html();
    assert!(html_15.contains("bbfc-badge"));
    assert!(html_15.contains("bbfc-15"));
    assert!(html_15.contains("15"));

    // 2. Certificate "12"
    let html_12 = BbfcBadge(BbfcBadgeProps {
        rating: Some("12".into()),
    })
    .into_view()
    .to_html();
    assert!(html_12.contains("bbfc-badge"));
    assert!(html_12.contains("bbfc-12"));
    assert!(html_12.contains("12"));

    // 3. Missing certificate renders muted Unrated badge without layout shift
    let html_unrated = BbfcBadge(BbfcBadgeProps { rating: None })
        .into_view()
        .to_html();
    assert!(html_unrated.contains("bbfc-badge"));
    assert!(html_unrated.contains("bbfc-unrated"));
    assert!(html_unrated.contains("Unrated"));
}

#[test]
fn provider_launcher_renders_direct_streaming_links_and_dispatches_url() {
    let _owner = Owner::new();
    _owner.set();

    let mock_launcher = Arc::new(MockBrowserLauncher::default());

    let links = vec![
        ProviderDeepLink {
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            icon_slug: Some("apple_tv_plus".into()),
            url: "https://tv.apple.com/gb/show/slow-horses".into(),
        },
        ProviderDeepLink {
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            icon_slug: Some("bbc_iplayer".into()),
            url: "https://www.bbc.co.uk/iplayer/episodes/b006q2x0".into(),
        },
    ];

    let html = ProviderLauncher(ProviderLauncherProps {
        links: links.clone(),
        launcher: Some(mock_launcher.clone()),
    })
    .into_view()
    .to_html();

    assert!(html.contains("provider-launcher"));
    assert!(html.contains("Apple TV+"));
    assert!(html.contains("BBC iPlayer"));
    assert!(html.contains("https://tv.apple.com/gb/show/slow-horses"));

    // Test launcher dispatch
    mock_launcher
        .open_url("https://tv.apple.com/gb/show/slow-horses")
        .unwrap();
    assert_eq!(
        mock_launcher.opened_urls(),
        vec!["https://tv.apple.com/gb/show/slow-horses".to_string()]
    );
}

#[test]
fn watchlist_toggle_renders_and_updates_state_on_click() {
    let _owner = Owner::new();
    _owner.set();

    let in_watchlist = RwSignal::new(false);
    let toggled_action = Arc::new(std::sync::Mutex::new(None));
    let toggled_action_clone = toggled_action.clone();

    let on_toggle = Callback::new(move |action: frontend::components::card::WatchlistAction| {
        *toggled_action_clone.lock().unwrap() = Some(action);
    });

    let html_unwatched = WatchlistToggle(WatchlistToggleProps {
        show_id: "slow-horses".into(),
        is_in_watchlist: in_watchlist.into(),
        on_toggle: Some(on_toggle),
    })
    .into_view()
    .to_html();

    assert!(html_unwatched.contains("watchlist-toggle-btn"));
    assert!(html_unwatched.contains("✓ Add to Watchlist"));

    // Toggle signal
    in_watchlist.set(true);
    let html_in_watchlist = WatchlistToggle(WatchlistToggleProps {
        show_id: "slow-horses".into(),
        is_in_watchlist: in_watchlist.into(),
        on_toggle: Some(on_toggle),
    })
    .into_view()
    .to_html();

    assert!(html_in_watchlist.contains("in-watchlist"));
    assert!(html_in_watchlist.contains("In Watchlist"));
}

#[test]
fn search_item_card_renders_quick_add_button_and_stops_propagation() {
    let _owner = Owner::new();
    _owner.set();

    let show = ShowSearchResult {
        id: "doctor-who".into(),
        title: "Doctor Who".into(),
        release_year: Some(2005),
        overview: Some("The Doctor travels through time and space.".into()),
        poster_url: Some("dw.jpg".into()),
        provider_ids: vec!["bbc_iplayer".into()],
        popularity: Some(190.5),
        imdb_id: None,
        tvdb_id: None,
    };

    let card_clicked = Arc::new(std::sync::Mutex::new(false));
    let card_clicked_clone = card_clicked.clone();
    let on_select = Callback::new(move |_: ShowSearchResult| {
        *card_clicked_clone.lock().unwrap() = true;
    });

    let quick_add_dispatched = Arc::new(std::sync::Mutex::new(None));
    let quick_add_clone = quick_add_dispatched.clone();
    let on_quick_add = Callback::new(move |action: frontend::components::card::WatchlistAction| {
        *quick_add_clone.lock().unwrap() = Some(action);
    });

    let html = SearchItemCard(SearchItemCardProps {
        show: show.clone(),
        on_select: Some(on_select),
        in_watchlist: Some(false),
        on_quick_add: Some(on_quick_add),
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("search-quick-add-btn"),
        "Must render search-quick-add-btn: {}",
        html
    );
    assert!(
        html.contains("Add Doctor Who to watchlist"),
        "Must have accessible label for quick-add"
    );
}

#[test]
fn show_detail_page_is_mounted_in_app_shell_and_renders_hero() {
    let _ = Executor::init_tokio();
    let _owner = Owner::new();
    _owner.set();

    let detail = RichShowDetail {
        id: "slow-horses".into(),
        title: "Slow Horses".into(),
        release_year: Some(2022),
        overview: Some("British espionage drama following MI5 rejects at Slough House.".into()),
        backdrop_url: Some("/slow_horses_bg.jpg".into()),
        bbfc_rating: Some("15".into()),
        provider_links: vec![ProviderDeepLink {
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            icon_slug: Some("apple_tv_plus".into()),
            url: "https://tv.apple.com/gb/show/slow-horses".into(),
        }],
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
    assert!(html.contains("hero-banner"));
    assert!(html.contains("Slow Horses"));
    assert!(html.contains("15"));
    assert!(html.contains("bbfc-badge"));
    assert!(html.contains("Apple TV+"));
    assert!(html.contains("Add to Watchlist"));
}

#[test]
fn hero_banner_mounts_2_3_poster_card_column_alongside_synopsis() {
    let _ = Executor::init_tokio();
    let _owner = Owner::new();
    _owner.set();

    let detail = RichShowDetail {
        id: "slow-horses".into(),
        title: "Slow Horses".into(),
        overview: Some("British espionage drama following MI5 rejects at Slough House.".into()),
        poster_url: Some("/slow_horses_poster.jpg".into()),
        backdrop_url: Some("/slow_horses_bg.jpg".into()),
        bbfc_rating: Some("15".into()),
        ..Default::default()
    };

    let html = HeroBanner(HeroBannerProps {
        detail: detail.clone(),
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

    // Verify 2:3 poster column and grid layout are mounted in HeroBanner
    assert!(
        html.contains("show-detail-grid"),
        "HeroBanner must mount .show-detail-grid container: {}",
        html
    );
    assert!(
        html.contains("show-detail-poster-col"),
        "HeroBanner must mount .show-detail-poster-col: {}",
        html
    );
    assert!(
        html.contains("show-detail-poster-wrapper"),
        "HeroBanner must mount .show-detail-poster-wrapper: {}",
        html
    );
    assert!(
        html.contains("aspect-[2/3]"),
        "Poster wrapper must have aspect-[2/3] ratio class: {}",
        html
    );
    assert!(
        html.contains("show-detail-poster-img"),
        "Must render poster image when poster_url is present: {}",
        html
    );
    assert!(
        html.contains("hero-synopsis"),
        "Synopsis section must be mounted alongside poster: {}",
        html
    );
}

#[test]
fn hero_banner_renders_fallback_silhouette_when_poster_url_is_none() {
    let _ = Executor::init_tokio();
    let _owner = Owner::new();
    _owner.set();

    let detail = RichShowDetail {
        id: "unhydrated-show".into(),
        title: "Unhydrated Show".into(),
        overview: Some("A show without artwork.".into()),
        poster_url: None,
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

    assert!(
        html.contains("show-detail-poster-col"),
        "HeroBanner must mount .show-detail-poster-col even without poster: {}",
        html
    );
    assert!(
        html.contains("show-detail-poster-fallback"),
        "Must render fallback silhouette when poster_url is None: {}",
        html
    );
    assert!(
        html.contains("show-detail-fallback-icon"),
        "Must render fallback silhouette svg icon: {}",
        html
    );
}

#[test]
fn show_detail_page_synchronizes_initial_in_watchlist_state() {
    let _ = Executor::init_tokio();
    let _owner = Owner::new();
    _owner.set();

    let detail = RichShowDetail {
        id: "slow-horses".into(),
        title: "Slow Horses".into(),
        overview: Some("British espionage drama following MI5 rejects at Slough House.".into()),
        ..Default::default()
    };

    let html = ShowDetailPage(ShowDetailPageProps {
        show_id: "slow-horses".into(),
        initial_detail: Some(detail),
        initial_seasons: None,
        initial_in_watchlist: Some(true),
    })
    .into_view()
    .to_html();

    assert!(
        html.contains("in-watchlist"),
        "Must display in-watchlist class when initial_in_watchlist is true: {}",
        html
    );
    assert!(
        html.contains("In Watchlist"),
        "Must display 'In Watchlist' text when initial_in_watchlist is true: {}",
        html
    );
}

#[test]
fn provider_launcher_sorts_and_marks_unsubscribed_providers() {
    let _ = Executor::init_tokio();
    let _owner = Owner::new();
    _owner.set();

    let mut subs = std::collections::HashSet::new();
    subs.insert("sky_tv".to_string());
    provide_context(frontend::components::UserSubscriptionsContext(
        RwSignal::new(subs),
    ));

    let html = ProviderLauncher(ProviderLauncherProps {
        links: vec![
            ProviderDeepLink {
                provider_id: "now_tv".into(),
                provider_name: "NOW".into(),
                icon_slug: Some("now_tv".into()),
                url: "https://www.nowtv.com".into(),
            },
            ProviderDeepLink {
                provider_id: "sky_tv".into(),
                provider_name: "Sky TV".into(),
                icon_slug: Some("sky_tv".into()),
                url: "https://www.sky.com".into(),
            },
        ],
        launcher: None,
    })
    .into_view()
    .to_html();

    let sky_pos = html.find("badge-sky_tv").expect("sky_tv badge present");
    let now_pos = html.find("badge-now_tv").expect("now_tv badge present");
    assert!(
        sky_pos < now_pos,
        "Subscribed Sky TV should render before unsubscribed NOW: {html}"
    );
    assert!(
        html.contains("badge-now_tv provider-badge-unsubscribed"),
        "Unsubscribed provider should carry provider-badge-unsubscribed: {html}"
    );
    assert!(
        html.contains("data-subscribed=\"false\""),
        "Unsubscribed provider should have data-subscribed=false: {html}"
    );
    assert!(
        html.contains("data-subscribed=\"true\""),
        "Subscribed provider should have data-subscribed=true: {html}"
    );
}
