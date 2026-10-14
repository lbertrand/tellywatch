#![cfg(not(target_arch = "wasm32"))]

use frontend::components::card::{
    format_card_subtitle, handle_watchlist_toggle, PureShowCard, PureShowCardProps, WatchlistAction,
};
use frontend::components::PureShowCard as ExportedPureShowCard;
use leptos::prelude::*;
use shared::models::UpNextEpisode;

#[test]
fn test_pure_show_card_provider_micro_badge_on_artwork() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // GIVEN a show with provider "BBC iPlayer"
    let props = PureShowCardProps {
        id: "show-1".into(),
        title: "Slow Horses".into(),
        poster_url: Some("https://example.com/poster.jpg".into()),
        provider_name: Some("BBC iPlayer".into()),
        provider_id: Some("bbc_iplayer".into()),
        season_count: Some(4),
        up_next: None,
        progress_percentage: None,
        in_watchlist: None,
        on_watchlist_toggle: None,
        on_click: None,
    };

    // WHEN rendered via PureShowCard
    let html = PureShowCard(props).into_view().to_html();

    // THEN a discrete top-left micro-badge "BBC iPlayer" SHALL appear on the artwork
    assert!(
        html.contains("provider-micro-badge"),
        "Card must render provider micro-badge on artwork"
    );
    assert!(
        html.contains("BBC iPlayer"),
        "Card must display provider name in micro-badge"
    );
    assert!(
        html.contains("aspect-[2/3]"),
        "Card must maintain 2:3 aspect ratio"
    );
}

#[test]
fn test_pure_show_card_in_progress_subtitle_and_progress_bar() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // GIVEN a show with an up next episode S03E02 titled "Strange Games"
    let up_next = UpNextEpisode {
        season_number: 3,
        episode_number: 2,
        title: "Strange Games".into(),
        air_date: Some("2023-11-29".into()),
    };

    let props = PureShowCardProps {
        id: "show-slow-horses".into(),
        title: "Slow Horses".into(),
        poster_url: Some("https://example.com/slow_horses.jpg".into()),
        provider_name: Some("Apple TV+".into()),
        provider_id: Some("apple_tv_plus".into()),
        season_count: Some(4),
        up_next: Some(up_next),
        progress_percentage: Some(45.5),
        in_watchlist: Some(true),
        on_watchlist_toggle: None,
        on_click: None,
    };

    // WHEN rendered
    let html = ExportedPureShowCard(props).into_view().to_html();

    // THEN the subtitle SHALL display "S3:E2 • Strange Games" with a proportional progress bar
    assert!(
        html.contains("S3:E2 • Strange Games"),
        "Subtitle must format as S{{s}}:E{{e}} • {{title}}"
    );
    assert!(
        html.contains("card-progress-bar"),
        "In-progress card must include progress bar"
    );
    assert!(
        html.contains("width: 45.5%;"),
        "Progress bar must have proportional width"
    );
}

#[test]
fn test_pure_show_card_unstarted_plural_seasons_omits_progress_bar() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // GIVEN an unstarted show with 3 seasons
    let props = PureShowCardProps {
        id: "show-luther".into(),
        title: "Luther".into(),
        poster_url: Some("https://example.com/luther.jpg".into()),
        provider_name: Some("BBC iPlayer".into()),
        provider_id: Some("bbc_iplayer".into()),
        season_count: Some(3),
        up_next: None,
        progress_percentage: None,
        in_watchlist: Some(false),
        on_watchlist_toggle: None,
        on_click: None,
    };

    // WHEN rendered
    let html = PureShowCard(props).into_view().to_html();

    // THEN the subtitle SHALL display "3 Seasons" and the progress bar SHALL be omitted
    assert!(
        html.contains("3 Seasons"),
        "Unstarted show must display season count"
    );
    assert!(
        !html.contains("card-progress-bar"),
        "Unstarted show must omit progress bar"
    );
    assert!(
        html.contains("no-progress"),
        "Unstarted show must render no-progress placeholder"
    );
}

#[test]
fn test_pure_show_card_unstarted_single_season_singular() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // GIVEN an unstarted show with 1 season
    let props = PureShowCardProps {
        id: "show-bodyguard".into(),
        title: "Bodyguard".into(),
        poster_url: Some("https://example.com/bodyguard.jpg".into()),
        provider_name: Some("BBC iPlayer".into()),
        provider_id: Some("bbc_iplayer".into()),
        season_count: Some(1),
        up_next: None,
        progress_percentage: Some(0.0), // 0% progress
        in_watchlist: Some(false),
        on_watchlist_toggle: None,
        on_click: None,
    };

    let html = PureShowCard(props).into_view().to_html();

    // THEN the subtitle displays "1 Season" and progress bar is omitted cleanly
    assert!(
        html.contains("1 Season"),
        "Single season show must use singular '1 Season'"
    );
    assert!(
        !html.contains("1 Seasons"),
        "Must not pluralize single season"
    );
    assert!(
        !html.contains("card-progress-bar"),
        "0% progress must omit progress bar"
    );
}

#[test]
fn test_pure_show_card_strictly_omits_air_times_tags_and_button_links() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // GIVEN show with UK provider
    let props = PureShowCardProps {
        id: "show-broadchurch".into(),
        title: "Broadchurch".into(),
        poster_url: Some("https://example.com/broadchurch.jpg".into()),
        provider_name: Some("ITVX".into()),
        provider_id: Some("itvx".into()),
        season_count: Some(3),
        up_next: None,
        progress_percentage: None,
        in_watchlist: Some(false),
        on_watchlist_toggle: None,
        on_click: None,
    };

    // WHEN rendered
    let html = PureShowCard(props).into_view().to_html();

    // THEN top-left provider micro-badge appears on artwork and zero button links exist
    assert!(html.contains("provider-micro-badge"));
    assert!(html.contains("ITVX"));

    // Strictly omit broadcast clock air times, redundant free-to-air tags, and text CTA button links
    assert!(
        !html.contains("air-time"),
        "Card must strictly omit broadcast clock air times"
    );
    assert!(
        !html.contains("Free-to-Air"),
        "Card must strictly omit redundant free-to-air tags"
    );
    assert!(
        !html.contains("Subscription"),
        "Card must strictly omit redundant subscription tags"
    );
    assert!(
        !html.contains("card-deep-link"),
        "Card must strictly omit deep link buttons"
    );
    assert!(
        !html.contains("Watch on"),
        "Card must strictly omit 'Watch on' text CTA"
    );
    assert!(
        !html.contains("Stream on"),
        "Card must strictly omit 'Stream on' text CTA"
    );
}

#[test]
fn test_pure_show_card_hover_watchlist_action_toggle_and_icons() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // GIVEN not in watchlist
    let props_not_in = PureShowCardProps {
        id: "show-1".into(),
        title: "Slow Horses".into(),
        poster_url: None,
        provider_name: None,
        provider_id: None,
        season_count: None,
        up_next: None,
        progress_percentage: None,
        in_watchlist: Some(false),
        on_watchlist_toggle: None,
        on_click: None,
    };
    let html_not_in = PureShowCard(props_not_in).into_view().to_html();
    assert!(
        html_not_in.contains("watchlist-toggle-btn"),
        "Hover watchlist action button must exist"
    );
    assert!(
        html_not_in.contains("+"),
        "Unselected watchlist button must display '+'"
    );
    assert!(
        !html_not_in.contains("in-watchlist"),
        "Unselected button must not have in-watchlist class"
    );

    // GIVEN in watchlist
    let props_in = PureShowCardProps {
        id: "show-1".into(),
        title: "Slow Horses".into(),
        poster_url: None,
        provider_name: None,
        provider_id: None,
        season_count: None,
        up_next: None,
        progress_percentage: None,
        in_watchlist: Some(true),
        on_watchlist_toggle: None,
        on_click: None,
    };
    let html_in = PureShowCard(props_in).into_view().to_html();
    assert!(
        html_in.contains("watchlist-toggle-btn in-watchlist"),
        "Selected button must have in-watchlist class"
    );
    assert!(
        html_in.contains("✓"),
        "Selected watchlist button must display '✓'"
    );
}

#[test]
fn test_pure_show_card_optimistic_watchlist_toggle_dispatches_action() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let signal = RwSignal::new(false);
    let captured_actions: std::sync::Arc<std::sync::Mutex<Vec<WatchlistAction>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));

    let actions_clone = captured_actions.clone();
    let callback = Callback::new(move |action: WatchlistAction| {
        actions_clone.lock().unwrap().push(action);
    });

    // 1. Initial toggle: false -> true (optimistic <16ms)
    let action1 = handle_watchlist_toggle(signal, "show-99", Some(&callback));
    assert_eq!(signal.get(), true, "Signal must optimistically become true");
    assert_eq!(
        action1,
        WatchlistAction::Add("show-99".into()),
        "Action must be WatchlistAction::Add"
    );
    assert!(action1.is_add());
    assert_eq!(action1.show_id(), "show-99");

    // 2. Second toggle: true -> false (optimistic remove)
    let action2 = handle_watchlist_toggle(signal, "show-99", Some(&callback));
    assert_eq!(
        signal.get(),
        false,
        "Signal must optimistically become false"
    );
    assert_eq!(
        action2,
        WatchlistAction::Remove("show-99".into()),
        "Action must be WatchlistAction::Remove"
    );
    assert!(action2.is_remove());
    assert_eq!(action2.show_id(), "show-99");

    // Verify callback was dispatched twice
    let recorded = captured_actions.lock().unwrap();
    assert_eq!(recorded.len(), 2);
    assert_eq!(recorded[0], WatchlistAction::Add("show-99".into()));
    assert_eq!(recorded[1], WatchlistAction::Remove("show-99".into()));
}

#[test]
fn test_pure_show_card_poster_fallback_when_none() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let props = PureShowCardProps {
        id: "show-no-poster".into(),
        title: "Sherlock".into(),
        poster_url: None,
        provider_name: None,
        provider_id: None,
        season_count: Some(4),
        up_next: None,
        progress_percentage: None,
        in_watchlist: None,
        on_watchlist_toggle: None,
        on_click: None,
    };

    let html = PureShowCard(props).into_view().to_html();
    assert!(
        html.contains("poster-fallback"),
        "Must render poster-fallback when no poster_url is provided"
    );
    assert!(
        html.contains("fallback-title"),
        "Must render fallback title"
    );
    assert!(html.contains("Sherlock"));
}

#[test]
fn test_format_card_subtitle_edge_cases() {
    // Both None -> None
    assert_eq!(format_card_subtitle(None, None), None);

    // 0 Seasons -> "0 Seasons"
    assert_eq!(
        format_card_subtitle(None, Some(0)),
        Some("0 Seasons".to_string())
    );

    // 1 Season -> "1 Season"
    assert_eq!(
        format_card_subtitle(None, Some(1)),
        Some("1 Season".to_string())
    );

    // 5 Seasons -> "5 Seasons"
    assert_eq!(
        format_card_subtitle(None, Some(5)),
        Some("5 Seasons".to_string())
    );

    // Up next takes precedence over season count
    let up_next = UpNextEpisode {
        season_number: 1,
        episode_number: 4,
        title: "The Great Game".into(),
        air_date: None,
    };
    assert_eq!(
        format_card_subtitle(Some(&up_next), Some(4)),
        Some("S1:E4 • The Great Game".to_string())
    );
}
