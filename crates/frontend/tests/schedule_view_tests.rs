use frontend::components::render_app_tab_content;
use frontend::components::schedule::{
    handle_toast_dismiss, ScheduleCard, ScheduleCardProps, ScheduleSkeleton, ScheduleSkeletonGrid,
    ScheduleToast, ScheduleToastProps, ScheduleView, ScheduleViewProps,
};
use frontend::components::skeleton::ScheduleSkeleton as DirectScheduleSkeleton;
use frontend::views::schedule::{ScheduleInteractiveDriver, ScheduleView as ViewsScheduleView};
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
        network_name: None,
        show_id: None,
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
        network_name: None,
        show_id: None,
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
        network_name: None,
        show_id: None,
    }];

    let html = ScheduleView(ScheduleViewProps {
        initial_items: Some(items),
        is_partial: None,
        show_toast: None,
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
        is_partial: None,
        show_toast: None,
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

    let html = ViewsScheduleView(ScheduleViewProps {
        initial_items: None,
        is_partial: None,
        show_toast: None,
    })
    .into_view()
    .to_html();

    assert!(html.contains("schedule-container"));
    assert!(html.contains("UK TV Schedule Loading"));
    assert!(html.contains("skeleton-card"));
}

#[test]
fn test_skeleton_grid_renders_mandated_shimmering_aspect_cards() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let html_grid =
        ScheduleSkeletonGrid(frontend::components::schedule::ScheduleSkeletonGridProps {
            count: 6,
        })
        .into_view()
        .to_html();

    assert!(html_grid.contains("schedule-grid"));
    assert!(html_grid.contains("aria-busy=\"true\""));
    assert_eq!(
        html_grid.matches("skeleton-card aspect-[2/3]").count(),
        6,
        "Must render 6 skeleton cards with aspect-[2/3] for CLS prevention"
    );
    assert_eq!(
        html_grid.matches("skeleton-shimmer").count(),
        6,
        "Must render 6 shimmering placeholder elements"
    );

    let html_direct = DirectScheduleSkeleton().into_view().to_html();
    assert!(html_direct.contains("skeleton-card aspect-[2/3]"));
}

#[test]
fn test_schedule_view_renders_toast_on_partial_rate_limit() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let items = vec![ScheduleItem {
        id: "tvmaze_1".into(),
        show_title: "Doctor Who".into(),
        episode_title: "Space Babies".into(),
        season_number: 14,
        episode_number: 1,
        air_date: "2024-05-11".into(),
        air_time: "19:00".into(),
        provider_id: "bbc_iplayer".into(),
        provider_name: "BBC iPlayer".into(),
        is_free_to_air: true,
        deep_link: None,
        poster_url: None,
        description: None,
        network_name: None,
        show_id: None,
    }];

    // BDD: GIVEN a backend response indicating a TMDB rate limit,
    // WHEN the results render, THEN a toast notification "Partial Schedule: Streaming data temporarily unavailable" SHALL be displayed.
    let html_partial = ScheduleView(ScheduleViewProps {
        initial_items: Some(items.clone()),
        is_partial: Some(true),
        show_toast: None,
    })
    .into_view()
    .to_html();

    assert!(
        html_partial.contains("Doctor Who"),
        "Must render available TVMaze items"
    );
    assert!(
        html_partial.contains("Partial Schedule: Streaming data temporarily unavailable"),
        "Must render toast warning message"
    );
    assert!(
        html_partial.contains("schedule-toast") || html_partial.contains("warning-toast"),
        "Must render toast container with warning styling"
    );

    // Without partial flag, toast must not appear
    let html_normal = ScheduleView(ScheduleViewProps {
        initial_items: Some(items),
        is_partial: Some(false),
        show_toast: None,
    })
    .into_view()
    .to_html();

    assert!(html_normal.contains("Doctor Who"));
    assert!(
        !html_normal.contains("Partial Schedule: Streaming data temporarily unavailable"),
        "Toast must NOT be present when is_partial is false"
    );
}

#[test]
fn test_schedule_toast_component_dismissal() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let is_visible = RwSignal::new(true);
    let html_visible = ScheduleToast(ScheduleToastProps {
        is_visible,
        message: None,
        auto_dismiss_ms: None,
    })
    .into_view()
    .to_html();

    assert!(html_visible.contains("Partial Schedule: Streaming data temporarily unavailable"));
    assert!(html_visible.contains("toast-dismiss-btn"));

    // Event-driven dismissal via handle_toast_dismiss (RE-81)
    handle_toast_dismiss(is_visible);
    let html_hidden = ScheduleToast(ScheduleToastProps {
        is_visible,
        message: None,
        auto_dismiss_ms: None,
    })
    .into_view()
    .to_html();

    assert!(
        !html_hidden.contains("Partial Schedule: Streaming data temporarily unavailable"),
        "Toast content must disappear when is_visible is false"
    );
}

#[test]
fn test_schedule_interactive_driver_lifecycle_and_shell_mounting() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let items = vec![ScheduleItem {
        id: "driver_1".into(),
        show_title: "Line of Duty".into(),
        episode_title: "Ep 1".into(),
        season_number: 1,
        episode_number: 1,
        air_date: "2024-05-12".into(),
        air_time: "21:00".into(),
        provider_id: "bbc_iplayer".into(),
        provider_name: "BBC iPlayer".into(),
        is_free_to_air: true,
        deep_link: None,
        poster_url: None,
        description: None,
        network_name: None,
        show_id: None,
    }];

    let driver = ScheduleInteractiveDriver::new(Some(items.clone()), true);
    assert!(driver.is_partial.get());
    assert!(driver.show_toast.get());

    let rendered = driver.render();
    assert!(rendered.contains("Line of Duty"));
    assert!(rendered.contains("Partial Schedule: Streaming data temporarily unavailable"));

    // Dismiss toast through driver
    driver.dismiss_toast();
    assert!(!driver.show_toast.get());

    let rendered_after_dismiss = driver.render();
    assert!(rendered_after_dismiss.contains("Line of Duty"));
    assert!(!rendered_after_dismiss
        .contains("Partial Schedule: Streaming data temporarily unavailable"));

    // Test driver in loading state
    let loading_driver = ScheduleInteractiveDriver::new(None, false);
    let loading_html = loading_driver.render();
    assert!(loading_html.contains("skeleton-card aspect-[2/3]"));

    // Trigger partial response via driver
    loading_driver.trigger_partial_response(items);
    assert!(loading_driver.is_partial.get());
    assert!(loading_driver.show_toast.get());
    let loaded_partial_html = loading_driver.render();
    assert!(loaded_partial_html.contains("Line of Duty"));
    assert!(
        loaded_partial_html.contains("Partial Schedule: Streaming data temporarily unavailable")
    );
}

#[test]
fn test_schedule_card_without_deep_link_renders_no_link_span() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let item = ScheduleItem {
        id: "sched_no_link".into(),
        show_title: "Silent Witness".into(),
        episode_title: "Part 1".into(),
        season_number: 27,
        episode_number: 1,
        air_date: "2024-05-15".into(),
        air_time: "21:00".into(),
        provider_id: "bbc_iplayer".into(),
        provider_name: "BBC iPlayer".into(),
        is_free_to_air: true,
        deep_link: None,
        poster_url: None,
        description: None,
        network_name: None,
        show_id: None,
    };

    let html = ScheduleCard(ScheduleCardProps { item })
        .into_view()
        .to_html();

    assert!(html.contains("no-link"));
    assert!(!html.contains("card-deep-link"));
}

#[test]
fn test_schedule_toast_with_custom_message_and_empty_state_partial() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let is_visible = RwSignal::new(true);
    let html_custom = ScheduleToast(ScheduleToastProps {
        is_visible,
        message: Some("Custom TMDB Rate Limit Alert"),
        auto_dismiss_ms: None,
    })
    .into_view()
    .to_html();

    assert!(html_custom.contains("Custom TMDB Rate Limit Alert"));

    // Empty state with partial toast
    let html_empty_partial = ViewsScheduleView(ScheduleViewProps {
        initial_items: Some(vec![]),
        is_partial: Some(true),
        show_toast: None,
    })
    .into_view()
    .to_html();

    assert!(html_empty_partial.contains("schedule-empty-state"));
    assert!(html_empty_partial.contains("No Scheduled Drops Found"));
    assert!(html_empty_partial.contains("Partial Schedule: Streaming data temporarily unavailable"));
}

#[tokio::test]
async fn test_schedule_view_async_resource_execution() {
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            let _ = any_spawner::Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();

            let show_toast = RwSignal::new(false);
            let view = ScheduleView(ScheduleViewProps {
                initial_items: None,
                is_partial: Some(false),
                show_toast: Some(show_toast),
            });
            let html = view.into_view().to_html();
            assert!(html.contains("schedule-container"));
            assert!(html.contains("skeleton-card aspect-[2/3]"));
        })
        .await;
}

#[test]
fn test_schedule_card_linear_broadcast_renders_exact_channel_badge_and_air_time() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let item = ScheduleItem {
        id: "sched_tvmaze_bbc1".into(),
        show_title: "Doctor Who".into(),
        episode_title: "Boom".into(),
        season_number: 14,
        episode_number: 3,
        air_date: "2024-05-18".into(),
        air_time: "18:50".into(),
        provider_id: "bbc_iplayer".into(),
        provider_name: "BBC iPlayer".into(),
        is_free_to_air: true,
        deep_link: Some("https://www.bbc.co.uk/iplayer/episode/p0hsx123".into()),
        poster_url: Some("https://static.tvmaze.com/docwho_boom.jpg".into()),
        description: None,
        network_name: Some("BBC One".into()),
        show_id: None,
    };

    let html = ScheduleCard(ScheduleCardProps { item })
        .into_view()
        .to_html();

    assert!(
        html.contains("channel-badge"),
        "Card must render channel-badge class for linear broadcast drops"
    );
    assert!(
        html.contains("BBC One"),
        "Badge must display linear network name BBC One"
    );
    assert!(
        html.contains("18:50"),
        "Card must display air time alongside badge"
    );
    assert!(
        html.contains("Watch on BBC iPlayer"),
        "Card must preserve deep link button with umbrella catch-up provider"
    );
}

#[test]
fn test_schedule_card_tmdb_streaming_renders_provider_badge_fallback() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // BDD: GIVEN a TMDB streaming drop with network_name = None and provider_name = "Netflix"
    // WHEN rendered in ScheduleCard THEN the badge displays "Netflix"
    let item = ScheduleItem {
        id: "sched_tmdb_netflix".into(),
        show_title: "Stranger Things".into(),
        episode_title: "Chapter One".into(),
        season_number: 5,
        episode_number: 1,
        air_date: "2024-11-06".into(),
        air_time: "08:00".into(),
        provider_id: "netflix".into(),
        provider_name: "Netflix".into(),
        is_free_to_air: false,
        deep_link: Some("https://www.netflix.com/watch/123456".into()),
        poster_url: Some("https://image.tmdb.org/t/p/w500/stranger.jpg".into()),
        description: None,
        network_name: None,
        show_id: None,
    };

    let html = ScheduleCard(ScheduleCardProps { item })
        .into_view()
        .to_html();

    assert!(
        html.contains("provider-badge"),
        "Card must render provider-badge class for streaming drops"
    );
    assert!(
        !html.contains("channel-badge"),
        "Card must not render channel-badge class when network_name is None"
    );
    assert!(
        html.contains("Netflix"),
        "Badge must display streaming provider Netflix"
    );
    assert!(html.contains("08:00"));
    assert!(html.contains("Stream on Netflix"));
}

#[test]
fn test_schedule_card_empty_or_whitespace_network_name_falls_back_to_provider() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // Empty string network_name
    let item_empty = ScheduleItem {
        id: "sched_empty_net".into(),
        show_title: "Slow Horses".into(),
        episode_title: "Episode 1".into(),
        season_number: 1,
        episode_number: 1,
        air_date: "2024-06-01".into(),
        air_time: "20:00".into(),
        provider_id: "apple_tv_plus".into(),
        provider_name: "Apple TV+".into(),
        is_free_to_air: false,
        deep_link: None,
        poster_url: None,
        description: None,
        network_name: Some("".into()),
        show_id: None,
    };

    let html_empty = ScheduleCard(ScheduleCardProps { item: item_empty })
        .into_view()
        .to_html();

    assert!(html_empty.contains("provider-badge"));
    assert!(!html_empty.contains("channel-badge"));
    assert!(html_empty.contains("Apple TV+"));

    // Whitespace-only network_name
    let item_whitespace = ScheduleItem {
        id: "sched_ws_net".into(),
        show_title: "Slow Horses".into(),
        episode_title: "Episode 2".into(),
        season_number: 1,
        episode_number: 2,
        air_date: "2024-06-08".into(),
        air_time: "20:00".into(),
        provider_id: "apple_tv_plus".into(),
        provider_name: "Apple TV+".into(),
        is_free_to_air: false,
        deep_link: None,
        poster_url: None,
        description: None,
        network_name: Some("   \t\n  ".into()),
        show_id: None,
    };

    let html_ws = ScheduleCard(ScheduleCardProps {
        item: item_whitespace,
    })
    .into_view()
    .to_html();

    assert!(html_ws.contains("provider-badge"));
    assert!(!html_ws.contains("channel-badge"));
    assert!(html_ws.contains("Apple TV+"));
}

#[test]
fn test_schedule_card_linear_deep_link_attributes_and_navigation_target() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    // BDD: GIVEN a linear schedule drop with deep-link https://www.bbc.co.uk/iplayer/...
    // WHEN rendered THEN deep link button navigates to the BBC iPlayer player
    let item = ScheduleItem {
        id: "sched_deep_link".into(),
        show_title: "EastEnders".into(),
        episode_title: "Episode 6890".into(),
        season_number: 40,
        episode_number: 15,
        air_date: "2024-05-20".into(),
        air_time: "19:30".into(),
        provider_id: "bbc_iplayer".into(),
        provider_name: "BBC iPlayer".into(),
        is_free_to_air: true,
        deep_link: Some("https://www.bbc.co.uk/iplayer/episode/m001zxyz/eastenders-2024".into()),
        poster_url: None,
        description: None,
        network_name: Some("BBC One".into()),
        show_id: None,
    };

    let html = ScheduleCard(ScheduleCardProps { item })
        .into_view()
        .to_html();

    assert!(html.contains("BBC One"));
    assert!(html.contains("19:30"));
    assert!(
        html.contains("href=\"https://www.bbc.co.uk/iplayer/episode/m001zxyz/eastenders-2024\"")
    );
    assert!(html.contains("target=\"_blank\""));
    assert!(html.contains("rel=\"noopener noreferrer\""));
    assert!(html.contains("class=\"card-deep-link\""));
    assert!(html.contains("Watch on BBC iPlayer"));
}

#[test]
fn test_schedule_view_renders_both_linear_channel_and_streaming_provider_badges() {
    let _owner = leptos::reactive::owner::Owner::new();
    _owner.set();

    let items = vec![
        ScheduleItem {
            id: "sched_linear".into(),
            show_title: "Coronation Street".into(),
            episode_title: "Ep 10500".into(),
            season_number: 65,
            episode_number: 100,
            air_date: "2024-05-22".into(),
            air_time: "20:00".into(),
            provider_id: "itvx".into(),
            provider_name: "ITVX".into(),
            is_free_to_air: true,
            deep_link: Some("https://www.itv.com/watch/coronation-street".into()),
            poster_url: None,
            description: None,
            network_name: Some("ITV1".into()),
            show_id: None,
        },
        ScheduleItem {
            id: "sched_streaming".into(),
            show_title: "The Crown".into(),
            episode_title: "Sleep, Dearie Sleep".into(),
            season_number: 6,
            episode_number: 10,
            air_date: "2024-05-22".into(),
            air_time: "08:00".into(),
            provider_id: "netflix".into(),
            provider_name: "Netflix".into(),
            is_free_to_air: false,
            deep_link: Some("https://www.netflix.com/the-crown".into()),
            poster_url: None,
            description: None,
            network_name: None,
            show_id: None,
        },
    ];

    let html = ScheduleView(ScheduleViewProps {
        initial_items: Some(items),
        is_partial: None,
        show_toast: None,
    })
    .into_view()
    .to_html();

    assert!(html.contains("Coronation Street"));
    assert!(html.contains("ITV1"));
    assert!(html.contains("channel-badge"));
    assert!(html.contains("Watch on ITVX"));

    assert!(html.contains("The Crown"));
    assert!(html.contains("Netflix"));
    assert!(html.contains("provider-badge"));
    assert!(html.contains("Stream on Netflix"));
}
