#![cfg(not(target_arch = "wasm32"))]

use frontend::components::card::{
    format_card_subtitle, handle_card_click, handle_watchlist_toggle,
    handle_watchlist_toggle_click, PureShowCard, PureShowCardProps, WatchlistAction,
};
use frontend::components::PureShowCard as ExportedPureShowCard;
use leptos::prelude::*;
use shared::models::UpNextEpisode;
use std::sync::{Arc, Mutex};

/// Interactive driver simulating user actions and verifying event wiring for PureShowCard.
pub struct PureShowCardInteractiveDriver {
    pub id: String,
    pub title: String,
    pub provider_name: Option<String>,
    pub in_watchlist: RwSignal<bool>,
    pub captured_watchlist_actions: Arc<Mutex<Vec<WatchlistAction>>>,
    pub captured_card_clicks: Arc<Mutex<Vec<String>>>,
    pub on_watchlist_toggle: Callback<WatchlistAction>,
    pub on_click: Callback<String>,
}

impl PureShowCardInteractiveDriver {
    pub fn new(id: &str, title: &str, in_watchlist: bool) -> Self {
        let in_watchlist_signal = RwSignal::new(in_watchlist);
        let captured_watchlist_actions = Arc::new(Mutex::new(Vec::new()));
        let captured_card_clicks = Arc::new(Mutex::new(Vec::new()));

        let actions_clone = captured_watchlist_actions.clone();
        let on_watchlist_toggle = Callback::new(move |action: WatchlistAction| {
            actions_clone.lock().unwrap().push(action);
        });

        let clicks_clone = captured_card_clicks.clone();
        let on_click = Callback::new(move |show_id: String| {
            clicks_clone.lock().unwrap().push(show_id);
        });

        Self {
            id: id.to_string(),
            title: title.to_string(),
            provider_name: None,
            in_watchlist: in_watchlist_signal,
            captured_watchlist_actions,
            captured_card_clicks,
            on_watchlist_toggle,
            on_click,
        }
    }

    pub fn render(&self) -> String {
        let props = PureShowCardProps {
            id: self.id.clone(),
            title: self.title.clone(),
            poster_url: Some("https://example.com/poster.jpg".into()),
            provider_name: self.provider_name.clone(),
            provider_id: Some("default".into()),
            provider_ids: None,
            season_count: Some(2),
            up_next: None,
            upcoming_drop: None,
            progress_percentage: None,
            in_watchlist: Some(self.in_watchlist.get()),
            is_ended: None,
            availability_badge: None,
            on_watchlist_toggle: Some(self.on_watchlist_toggle),
            on_click: Some(self.on_click),
        };
        PureShowCard(props).into_view().to_html()
    }

    pub fn dispatch_card_click(&self) -> bool {
        handle_card_click(&self.id, Some(&self.on_click))
    }

    pub fn dispatch_watchlist_toggle(&self, stop_propagation: bool) -> WatchlistAction {
        handle_watchlist_toggle_click(
            self.in_watchlist,
            &self.id,
            Some(&self.on_watchlist_toggle),
            Some(&self.on_click),
            stop_propagation,
        )
    }

    pub fn get_captured_clicks(&self) -> Vec<String> {
        self.captured_card_clicks.lock().unwrap().clone()
    }

    pub fn get_captured_actions(&self) -> Vec<WatchlistAction> {
        self.captured_watchlist_actions.lock().unwrap().clone()
    }
}

mod when_rendering_pure_show_card {
    use super::*;

    mod given_show_with_provider {
        use super::*;

        #[test]
        fn renders_discrete_provider_micro_badge_on_artwork() {
            let _owner = Owner::new();
            _owner.set();

            let clicked_show = Arc::new(Mutex::new(None));
            let clicked_clone = clicked_show.clone();
            let on_click = Callback::new(move |id: String| {
                *clicked_clone.lock().unwrap() = Some(id);
            });

            // GIVEN a show with provider "BBC iPlayer"
            let props = PureShowCardProps {
                id: "show-1".into(),
                title: "Slow Horses".into(),
                poster_url: Some("https://example.com/poster.jpg".into()),
                provider_name: Some("BBC iPlayer".into()),
                provider_id: Some("bbc_iplayer".into()),
                provider_ids: None,
                season_count: Some(4),
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: None,
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: Some(on_click),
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
        fn strictly_omits_clock_air_times_tags_and_cta_button_links() {
            let _owner = Owner::new();
            _owner.set();

            let clicked = Arc::new(Mutex::new(None));
            let clicked_clone = clicked.clone();
            let on_click = Callback::new(move |id: String| {
                *clicked_clone.lock().unwrap() = Some(id);
            });

            // GIVEN show with UK provider
            let props = PureShowCardProps {
                id: "show-broadchurch".into(),
                title: "Broadchurch".into(),
                poster_url: Some("https://example.com/broadchurch.jpg".into()),
                provider_name: Some("ITVX".into()),
                provider_id: Some("itvx".into()),
                provider_ids: None,
                season_count: Some(3),
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: Some(false),
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: Some(on_click),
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
        fn normalizes_raw_or_slug_provider_names_consistently() {
            let _owner = Owner::new();
            _owner.set();

            // GIVEN a card with raw "Sky_TV" provider name
            let props = PureShowCardProps {
                id: "show-sky".into(),
                title: "Gangs of London".into(),
                poster_url: None,
                provider_name: Some("Sky_TV".into()),
                provider_id: Some("sky_tv".into()),
                provider_ids: None,
                season_count: None,
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: None,
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: None,
            };

            let html = PureShowCard(props).into_view().to_html();
            assert!(
                html.contains("Sky TV"),
                "Raw 'Sky_TV' must be normalized to canonical 'Sky TV' in micro-badge: {}",
                html
            );
            assert!(
                !html.contains("Sky_TV"),
                "Must not display raw 'Sky_TV' with underscores: {}",
                html
            );
        }

        #[test]
        fn renders_primary_provider_with_overflow_badge_for_multiple_providers() {
            let _owner = Owner::new();
            _owner.set();

            // GIVEN a card with multiple providers (Netflix UK, BBC iPlayer, Sky TV)
            // BBC iPlayer has display priority 1, Sky TV has 4, Netflix UK has 5
            let props = PureShowCardProps {
                id: "show-multi".into(),
                title: "Bodyguard".into(),
                poster_url: None,
                provider_name: None,
                provider_id: None,
                provider_ids: Some(vec![
                    "netflix_uk".into(),
                    "bbc_iplayer".into(),
                    "sky_tv".into(),
                ]),
                season_count: None,
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: None,
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: None,
            };

            let html = PureShowCard(props).into_view().to_html();
            assert!(
                html.contains("BBC iPlayer"),
                "Primary provider must be top-ranked BBC iPlayer: {}",
                html
            );
            assert!(
                html.contains("+2"),
                "Overflow pill must show +2 for two extra providers: {}",
                html
            );
            assert!(
                html.contains("badge-extra"),
                "Must render .badge-extra container: {}",
                html
            );
        }

        #[test]
        fn bumps_subscribed_provider_over_canonical_priority() {
            let _owner = Owner::new();
            _owner.set();

            // Provide user subscriptions containing NOW only (not Sky TV)
            let mut subs = std::collections::HashSet::new();
            subs.insert("now_tv".to_string());
            provide_context(frontend::components::UserSubscriptionsContext(
                RwSignal::new(subs),
            ));

            let props = PureShowCardProps {
                id: "walking-dead-dead-city".into(),
                title: "The Walking Dead: Dead City".into(),
                poster_url: None,
                provider_name: None,
                provider_id: None,
                provider_ids: Some(vec!["sky_tv".into(), "now_tv".into()]),
                season_count: None,
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: None,
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: None,
            };

            let html = PureShowCard(props).into_view().to_html();
            assert!(
                html.contains("NOW"),
                "Subscribed provider NOW must be bumped to primary badge: {}",
                html
            );
            assert!(
                html.contains("+1"),
                "Overflow pill must show +1 for Sky TV: {}",
                html
            );
        }
    }

    mod given_in_progress_show {
        use super::*;

        #[test]
        fn renders_season_episode_subtitle_and_proportional_progress_bar() {
            let _owner = Owner::new();
            _owner.set();

            let up_next = UpNextEpisode {
                season_number: 3,
                episode_number: 2,
                title: "Strange Games".into(),
                air_date: Some("2023-11-29".into()),
            };

            let clicked = Arc::new(Mutex::new(None));
            let clicked_clone = clicked.clone();
            let on_click = Callback::new(move |id: String| {
                *clicked_clone.lock().unwrap() = Some(id);
            });

            let props = PureShowCardProps {
                id: "show-slow-horses".into(),
                title: "Slow Horses".into(),
                poster_url: Some("https://example.com/slow_horses.jpg".into()),
                provider_name: Some("Apple TV+".into()),
                provider_id: Some("apple_tv_plus".into()),
                provider_ids: None,
                season_count: Some(4),
                up_next: Some(up_next),
                upcoming_drop: None,
                progress_percentage: Some(45.5),
                in_watchlist: Some(true),
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: Some(on_click),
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
    }

    mod given_unstarted_show {
        use super::*;

        #[test]
        fn renders_plural_season_count_and_omits_progress_bar() {
            let _owner = Owner::new();
            _owner.set();

            let clicked = Arc::new(Mutex::new(None));
            let clicked_clone = clicked.clone();
            let on_click = Callback::new(move |id: String| {
                *clicked_clone.lock().unwrap() = Some(id);
            });

            let props = PureShowCardProps {
                id: "show-luther".into(),
                title: "Luther".into(),
                poster_url: Some("https://example.com/luther.jpg".into()),
                provider_name: Some("BBC iPlayer".into()),
                provider_id: Some("bbc_iplayer".into()),
                provider_ids: None,
                season_count: Some(3),
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: Some(false),
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: Some(on_click),
            };

            let html = PureShowCard(props).into_view().to_html();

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
        fn renders_ended_icon_when_is_ended_is_true_and_no_upcoming_drop() {
            let _owner = Owner::new();
            _owner.set();

            let props = PureShowCardProps {
                id: "show-succession".into(),
                title: "Succession".into(),
                poster_url: Some("https://example.com/succession.jpg".into()),
                provider_name: Some("NOW".into()),
                provider_id: Some("now_tv".into()),
                provider_ids: None,
                season_count: Some(4),
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: Some(false),
                is_ended: Some(true),
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: None,
            };

            let html = PureShowCard(props).into_view().to_html();
            assert!(
                html.contains("card-ended-icon"),
                "Must render ended icon when show is ended and has no upcoming drop"
            );
            assert!(
                html.contains("Series Ended"),
                "Ended indicator must have 'Series Ended' aria-label/title"
            );
        }

        #[test]
        fn omits_ended_icon_when_upcoming_drop_present_even_if_is_ended() {
            let _owner = Owner::new();
            _owner.set();

            let props = PureShowCardProps {
                id: "show-special".into(),
                title: "Special Reunion".into(),
                poster_url: None,
                provider_name: None,
                provider_id: None,
                provider_ids: None,
                season_count: Some(1),
                up_next: None,
                upcoming_drop: Some("2026-12-01".into()),
                progress_percentage: None,
                in_watchlist: Some(false),
                is_ended: Some(true),
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: None,
            };

            let html = PureShowCard(props).into_view().to_html();
            assert!(
                !html.contains("card-ended-icon"),
                "Must not render ended icon when upcoming drop is present"
            );
        }

        #[test]
        fn renders_singular_season_count_for_single_season() {
            let _owner = Owner::new();
            _owner.set();

            let clicked = Arc::new(Mutex::new(None));
            let clicked_clone = clicked.clone();
            let on_click = Callback::new(move |id: String| {
                *clicked_clone.lock().unwrap() = Some(id);
            });

            let props = PureShowCardProps {
                id: "show-bodyguard".into(),
                title: "Bodyguard".into(),
                poster_url: Some("https://example.com/bodyguard.jpg".into()),
                provider_name: Some("BBC iPlayer".into()),
                provider_id: Some("bbc_iplayer".into()),
                provider_ids: None,
                season_count: Some(1),
                up_next: None,
                upcoming_drop: None,
                progress_percentage: Some(0.0), // 0% progress
                in_watchlist: Some(false),
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: Some(on_click),
            };

            let html = PureShowCard(props).into_view().to_html();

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
        fn renders_poster_fallback_silhouette_when_artwork_missing() {
            let _owner = Owner::new();
            _owner.set();

            let clicked = Arc::new(Mutex::new(None));
            let clicked_clone = clicked.clone();
            let on_click = Callback::new(move |id: String| {
                *clicked_clone.lock().unwrap() = Some(id);
            });

            let props = PureShowCardProps {
                id: "show-no-poster".into(),
                title: "Sherlock".into(),
                poster_url: None,
                provider_name: None,
                provider_id: None,
                provider_ids: None,
                season_count: Some(4),
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: None,
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: Some(on_click),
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
    }

    mod given_watchlist_hover_button {
        use super::*;

        #[test]
        fn renders_plus_icon_when_not_in_watchlist() {
            let _owner = Owner::new();
            _owner.set();

            let clicked = Arc::new(Mutex::new(None));
            let clicked_clone = clicked.clone();
            let on_click = Callback::new(move |id: String| {
                *clicked_clone.lock().unwrap() = Some(id);
            });

            let props_not_in = PureShowCardProps {
                id: "show-1".into(),
                title: "Slow Horses".into(),
                poster_url: None,
                provider_name: None,
                provider_id: None,
                provider_ids: None,
                season_count: None,
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: Some(false),
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: Some(on_click),
            };
            let html_not_in = PureShowCard(props_not_in).into_view().to_html();
            assert!(
                html_not_in.contains("watchlist-toggle-btn"),
                "Hover watchlist action button must exist"
            );
            assert!(
                html_not_in.contains("✓"),
                "Unselected watchlist button must display tick '✓'"
            );
            assert!(
                !html_not_in.contains("in-watchlist"),
                "Unselected button must not have in-watchlist class"
            );
        }

        #[test]
        fn renders_checkmark_icon_when_in_watchlist() {
            let _owner = Owner::new();
            _owner.set();

            let clicked = Arc::new(Mutex::new(None));
            let clicked_clone = clicked.clone();
            let on_click = Callback::new(move |id: String| {
                *clicked_clone.lock().unwrap() = Some(id);
            });

            let props_in = PureShowCardProps {
                id: "show-1".into(),
                title: "Slow Horses".into(),
                poster_url: None,
                provider_name: None,
                provider_id: None,
                provider_ids: None,
                season_count: None,
                up_next: None,
                upcoming_drop: None,
                progress_percentage: None,
                in_watchlist: Some(true),
                is_ended: None,
                availability_badge: None,
                on_watchlist_toggle: None,
                on_click: Some(on_click),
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
    }
}

mod when_clicking_card_body {
    use super::*;

    mod given_navigation_callback {
        use super::*;

        #[test]
        fn dispatches_show_id_to_card_click_callback() {
            let _owner = Owner::new();
            _owner.set();

            let captured = Arc::new(Mutex::new(Vec::new()));
            let captured_clone = captured.clone();
            let on_click = Callback::new(move |show_id: String| {
                captured_clone.lock().unwrap().push(show_id);
            });

            let dispatched = handle_card_click("show-42", Some(&on_click));

            assert!(
                dispatched,
                "handle_card_click must return true when callback invoked"
            );
            let clicks = captured.lock().unwrap();
            assert_eq!(clicks.len(), 1);
            assert_eq!(clicks[0], "show-42");
        }

        #[test]
        fn dispatches_multiple_clicks_with_same_show_id() {
            let _owner = Owner::new();
            _owner.set();

            let captured = Arc::new(Mutex::new(Vec::new()));
            let captured_clone = captured.clone();
            let on_click = Callback::new(move |show_id: String| {
                captured_clone.lock().unwrap().push(show_id);
            });

            handle_card_click("show-slow-horses", Some(&on_click));
            handle_card_click("show-slow-horses", Some(&on_click));
            handle_card_click("show-slow-horses", Some(&on_click));

            let clicks = captured.lock().unwrap();
            assert_eq!(clicks.len(), 3);
            assert_eq!(
                *clicks,
                vec![
                    "show-slow-horses".to_string(),
                    "show-slow-horses".to_string(),
                    "show-slow-horses".to_string()
                ]
            );
        }
    }

    mod given_no_navigation_callback {
        use super::*;

        #[test]
        fn safely_ignores_click_when_callback_is_none() {
            let _owner = Owner::new();
            _owner.set();

            let dispatched = handle_card_click("show-unhandled", None);

            assert!(
                !dispatched,
                "handle_card_click must return false safely when on_click is None"
            );
        }
    }
}

mod when_toggling_watchlist_action {
    use super::*;

    mod given_interactive_click_isolation {
        use super::*;

        #[test]
        fn isolates_watchlist_toggle_click_from_card_click_callback() {
            let _owner = Owner::new();
            _owner.set();

            let signal = RwSignal::new(false);
            let captured_actions = Arc::new(Mutex::new(Vec::new()));
            let actions_clone = captured_actions.clone();
            let on_toggle = Callback::new(move |action: WatchlistAction| {
                actions_clone.lock().unwrap().push(action);
            });

            let captured_clicks = Arc::new(Mutex::new(Vec::new()));
            let clicks_clone = captured_clicks.clone();
            let on_click = Callback::new(move |id: String| {
                clicks_clone.lock().unwrap().push(id);
            });

            // GIVEN user clicks the watchlist toggle button
            // WHEN stop_propagation is true (as guaranteed by the button on:click handler)
            let action = handle_watchlist_toggle_click(
                signal,
                "show-isolated",
                Some(&on_toggle),
                Some(&on_click),
                true, // stop_propagation = true
            );

            // THEN watchlist action is dispatched
            assert_eq!(action, WatchlistAction::Add("show-isolated".into()));
            assert!(signal.get());
            let recorded_actions = captured_actions.lock().unwrap();
            assert_eq!(recorded_actions.len(), 1);

            // AND card-level navigation click callback is NOT invoked (isolated)
            let recorded_clicks = captured_clicks.lock().unwrap();
            assert!(
                recorded_clicks.is_empty(),
                "Card click callback must not be invoked when watchlist toggle event propagation is stopped"
            );
        }

        #[test]
        fn documents_propagation_leakage_if_event_not_isolated() {
            let _owner = Owner::new();
            _owner.set();

            let signal = RwSignal::new(true);
            let captured_actions = Arc::new(Mutex::new(Vec::new()));
            let actions_clone = captured_actions.clone();
            let on_toggle = Callback::new(move |action: WatchlistAction| {
                actions_clone.lock().unwrap().push(action);
            });

            let captured_clicks = Arc::new(Mutex::new(Vec::new()));
            let clicks_clone = captured_clicks.clone();
            let on_click = Callback::new(move |id: String| {
                clicks_clone.lock().unwrap().push(id);
            });

            // If stop_propagation were false, click WOULD leak to the card body
            let action = handle_watchlist_toggle_click(
                signal,
                "show-leaked",
                Some(&on_toggle),
                Some(&on_click),
                false, // stop_propagation = false
            );

            assert_eq!(action, WatchlistAction::Remove("show-leaked".into()));
            let recorded_clicks = captured_clicks.lock().unwrap();
            assert_eq!(
                recorded_clicks.len(),
                1,
                "Demonstrates that unstopped propagation triggers card navigation"
            );
            assert_eq!(recorded_clicks[0], "show-leaked");
        }
    }

    mod given_optimistic_toggle_sequence {
        use super::*;

        #[test]
        fn updates_signal_and_dispatches_add_and_remove_actions() {
            let _owner = Owner::new();
            _owner.set();

            let signal = RwSignal::new(false);
            let captured_actions = Arc::new(Mutex::new(Vec::new()));
            let actions_clone = captured_actions.clone();
            let callback = Callback::new(move |action: WatchlistAction| {
                actions_clone.lock().unwrap().push(action);
            });

            // 1. Initial toggle: false -> true (optimistic <16ms)
            let action1 = handle_watchlist_toggle(signal, "show-99", Some(&callback));
            assert!(signal.get(), "Signal must optimistically become true");
            assert_eq!(
                action1,
                WatchlistAction::Add("show-99".into()),
                "Action must be WatchlistAction::Add"
            );
            assert!(action1.is_add());
            assert_eq!(action1.show_id(), "show-99");

            // 2. Second toggle: true -> false (optimistic remove)
            let action2 = handle_watchlist_toggle(signal, "show-99", Some(&callback));
            assert!(!signal.get(), "Signal must optimistically become false");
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
    }
}

mod when_formatting_card_subtitle {
    use super::*;

    mod given_edge_case_inputs {
        use super::*;

        #[test]
        fn returns_none_when_both_up_next_and_seasons_are_none() {
            assert_eq!(format_card_subtitle(None, None), None);
        }

        #[test]
        fn formats_zero_seasons() {
            assert_eq!(
                format_card_subtitle(None, Some(0)),
                Some("0 Seasons".to_string())
            );
        }

        #[test]
        fn formats_single_season_singular() {
            assert_eq!(
                format_card_subtitle(None, Some(1)),
                Some("1 Season".to_string())
            );
        }

        #[test]
        fn formats_multiple_seasons_plural() {
            assert_eq!(
                format_card_subtitle(None, Some(5)),
                Some("5 Seasons".to_string())
            );
        }

        #[test]
        fn prioritizes_up_next_over_season_count() {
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
    }
}

mod when_exercising_card_interactive_driver {
    use super::*;

    mod given_mounted_card_with_callbacks {
        use super::*;

        #[test]
        fn renders_html_with_interactive_callbacks_wired() {
            let _owner = Owner::new();
            _owner.set();

            let driver =
                PureShowCardInteractiveDriver::new("show-line-of-duty", "Line of Duty", false);
            let html = driver.render();

            assert!(html.contains("Line of Duty"));
            assert!(html.contains("pure-show-card"));
            assert!(html.contains("data-id=\"show-line-of-duty\""));
            assert!(html.contains("watchlist-toggle-btn"));
        }

        #[test]
        fn driver_tracks_card_clicks_and_watchlist_actions_independently() {
            let _owner = Owner::new();
            _owner.set();

            let driver = PureShowCardInteractiveDriver::new("show-sherlock", "Sherlock", false);

            // 1. Dispatch card click
            let clicked = driver.dispatch_card_click();
            assert!(clicked);
            assert_eq!(
                driver.get_captured_clicks(),
                vec!["show-sherlock".to_string()]
            );
            assert!(driver.get_captured_actions().is_empty());

            // 2. Dispatch watchlist toggle with isolated propagation
            let action = driver.dispatch_watchlist_toggle(true);
            assert_eq!(action, WatchlistAction::Add("show-sherlock".into()));
            assert!(driver.in_watchlist.get());
            assert_eq!(
                driver.get_captured_actions(),
                vec![WatchlistAction::Add("show-sherlock".into())]
            );

            // Clicks must NOT have increased because propagation was stopped
            assert_eq!(
                driver.get_captured_clicks(),
                vec!["show-sherlock".to_string()]
            );
        }

        #[test]
        fn test_watchlist_action_constructors_and_inspectors() {
            let add_act = WatchlistAction::add("show-1");
            assert_eq!(add_act.show_id(), "show-1");
            assert!(add_act.is_add());
            assert!(!add_act.is_remove());

            let rem_act = WatchlistAction::remove("show-2");
            assert_eq!(rem_act.show_id(), "show-2");
            assert!(!rem_act.is_add());
            assert!(rem_act.is_remove());
        }
    }
}
