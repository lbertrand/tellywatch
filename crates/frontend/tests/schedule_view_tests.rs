use frontend::components::render_app_tab_content;
use frontend::components::schedule::{
    ScheduleCard, ScheduleCardProps, ScheduleSkeleton, ScheduleView, ScheduleViewProps,
};
use leptos::prelude::*;
use shared::models::ScheduleItem;

#[test]
fn test_schedule_card_enforces_2_3_aspect_ratio_and_renders_badges() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let item = ScheduleItem {
        id: "sched_101".into(),
        show_title: "Doctor Who".into(),
        episode_title: "Space Babies".into(),
        season_number: 14,
        episode_number: 1,
        air_date: "2024-05-11".into(),
        air_time: "19:00".into(),
        provider_id: "bbc_iplayer".into(),
        provider_name: "BBC iPlayer".into(),
        is_free_to_air: true,
        deep_link: Some("https://www.bbc.co.uk/iplayer/episodes/b006q2x0".into()),
        poster_url: Some("https://static.tvmaze.com/docwho.jpg".into()),
        description: None,
    };

    let html = ScheduleCard(ScheduleCardProps { item })
        .into_view()
        .to_html();

    // P-3: Strict 2:3 aspect ratio enforcement
    assert!(
        html.contains("aspect-[2/3]"),
        "Card must enforce 2:3 aspect ratio with aspect-[2/3] class"
    );
    assert!(html.contains("Doctor Who"));
    assert!(html.contains("Space Babies"));
    assert!(html.contains("19:00"));
    assert!(html.contains("BBC iPlayer"));
    assert!(html.contains("Free-to-Air"));
    assert!(html.contains("https://www.bbc.co.uk/iplayer/episodes/b006q2x0"));
    assert!(html.contains("Watch on BBC iPlayer"));
}

#[test]
fn test_schedule_card_subscription_without_poster_renders_fallback() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let item = ScheduleItem {
        id: "sched_102".into(),
        show_title: "Slow Horses".into(),
        episode_title: "Bad Dates".into(),
        season_number: 1,
        episode_number: 1,
        air_date: "2024-06-01".into(),
        air_time: "20:00".into(),
        provider_id: "apple_tv_plus".into(),
        provider_name: "Apple TV+".into(),
        is_free_to_air: false,
        deep_link: Some("https://tv.apple.com/slow-horses".into()),
        poster_url: None,
        description: None,
    };

    let html = ScheduleCard(ScheduleCardProps { item })
        .into_view()
        .to_html();

    assert!(html.contains("aspect-[2/3]"));
    assert!(html.contains("poster-fallback"));
    assert!(html.contains("Subscription"));
    assert!(html.contains("Stream on Apple TV+"));
}

#[test]
fn test_schedule_skeleton_enforces_2_3_aspect_ratio_and_shimmer() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = ScheduleSkeleton().into_view().to_html();

    assert!(
        html.contains("aspect-[2/3]"),
        "Skeleton must enforce 2:3 aspect ratio with aspect-[2/3] class"
    );
    assert!(
        html.contains("skeleton-shimmer"),
        "Skeleton must render shimmering placeholder"
    );
}

#[test]
fn test_schedule_view_renders_cards_with_initial_items() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let items = vec![ScheduleItem {
        id: "s1".into(),
        show_title: "Test Show".into(),
        episode_title: "Test Ep".into(),
        season_number: 1,
        episode_number: 1,
        air_date: "2024-05-11".into(),
        air_time: "21:00".into(),
        provider_id: "channel4".into(),
        provider_name: "Channel 4".into(),
        is_free_to_air: true,
        deep_link: None,
        poster_url: None,
        description: None,
    }];

    let html = ScheduleView(ScheduleViewProps {
        initial_items: Some(items),
    })
    .into_view()
    .to_html();

    assert!(html.contains("schedule-container"));
    assert!(html.contains("Test Show"));
    assert!(html.contains("aspect-[2/3]"));
}

#[test]
fn test_schedule_view_renders_empty_state_when_no_items() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = ScheduleView(ScheduleViewProps {
        initial_items: Some(vec![]),
    })
    .into_view()
    .to_html();

    assert!(html.contains("schedule-empty-state"));
    assert!(html.contains("No Scheduled Drops Found"));
}

#[test]
fn test_schedule_view_mounted_in_app_shell_tab_content() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = render_app_tab_content("schedule").into_view().to_html();
    assert!(html.contains("schedule-container"));
    assert!(
        html.contains("UK TV Broadcast &amp; Streaming Schedule")
            || html.contains("UK TV Broadcast & Streaming Schedule")
    );
}

#[test]
fn test_schedule_view_default_renders_skeletons_during_load() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html = ScheduleView(ScheduleViewProps {
        initial_items: None,
    })
    .into_view()
    .to_html();

    assert!(html.contains("schedule-container"));
    assert!(html.contains("UK TV Schedule Loading"));
    assert!(html.contains("skeleton-card"));
}
