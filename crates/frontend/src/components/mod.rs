pub mod header;
pub mod health_indicator;
pub mod main_container;
pub mod onboarding;
pub mod sync_footer;

use gloo_net::http::Request;
use header::Header;
use leptos::prelude::*;
use main_container::MainContainer;
use onboarding::OnboardingModal;
use shared::models::ConfigResponse;
use sync_footer::SyncFooter;

#[component]
pub fn App(#[prop(optional)] initial_configured: Option<bool>) -> impl IntoView {
    let is_configured = RwSignal::new(initial_configured.unwrap_or(false));

    let config_resource = LocalResource::new(move || async move {
        match Request::get("/api/v1/config").send().await {
            Ok(resp) if resp.ok() => {
                let conf = resp
                    .json::<ConfigResponse>()
                    .await
                    .unwrap_or(ConfigResponse {
                        is_configured: false,
                    });
                conf.is_configured
            }
            _ => false,
        }
    });

    Effect::new(move |_| {
        if let Some(configured) = config_resource.get() {
            is_configured.set(*configured);
        }
    });

    let on_configured_cb = Callback::new(move |()| {
        is_configured.set(true);
    });

    view! {
        <div class="app-shell">
            <Header />
            <MainContainer />
            <SyncFooter />
            {move || {
                if !is_configured.get() {
                    view! {
                        <OnboardingModal on_configured=on_configured_cb />
                    }.into_any()
                } else {
                    view! { <span class="onboarding-completed" /> }.into_any()
                }
            }}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod when_rendering_component_views {
        use super::*;

        #[test]
        fn renders_header_view_with_brand_and_tagline() {
            let html = header::Header().into_view().to_html();
            assert!(
                html.contains("midnight-header"),
                "Header must render midnight-header class"
            );
            assert!(
                html.contains("warpstream-logo.png"),
                "Header must render brand logo image"
            );
            assert!(
                html.contains("UK TV Tracker") || html.contains("UK TV"),
                "Header must render UK TV tracker tagline"
            );
            assert!(
                html.contains("Discover"),
                "Header must render Discover navigation tab"
            );
            assert!(
                html.contains("Schedule"),
                "Header must render Schedule navigation tab"
            );
            assert!(
                html.contains("Watchlist"),
                "Header must render Watchlist navigation tab"
            );
            assert!(
                html.contains("Settings"),
                "Header must render Settings navigation tab"
            );
            assert!(
                html.contains("search") || html.contains("Search"),
                "Header must render search input placeholder"
            );
        }

        #[test]
        fn renders_main_container_view_with_dashboard_hero() {
            let html = main_container::MainContainer().into_view().to_html();
            assert!(
                html.contains("midnight-main"),
                "MainContainer must render midnight-main class"
            );
            assert!(
                html.contains("welcome-hero") || html.contains("dashboard-hero"),
                "MainContainer must render welcome hero container"
            );
            assert!(
                html.contains("UK TV") || html.contains("WarpStream"),
                "MainContainer must render welcome hero heading"
            );
            assert!(
                html.contains("local-first") || html.contains("Local-first"),
                "MainContainer must render description describing local-first UK TV tracking"
            );
        }

        #[tokio::test]
        async fn renders_health_indicator_fallback_view() {
            let _ = any_spawner::Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let html = health_indicator::HealthIndicator().into_view().to_html();
            assert!(
                html.contains("health-indicator"),
                "HealthIndicator must render container div"
            );
            assert!(
                html.contains("badge-loading"),
                "HealthIndicator initial fallback must render loading badge"
            );
            assert!(
                html.contains("Checking health status..."),
                "HealthIndicator initial fallback must render loading text"
            );
        }

        #[tokio::test]
        async fn renders_sync_footer_view_with_health_indicator() {
            let _ = any_spawner::Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let html = sync_footer::SyncFooter().into_view().to_html();
            assert!(
                html.contains("midnight-footer"),
                "SyncFooter must render footer element"
            );
            assert!(
                html.contains("Sync Status:"),
                "SyncFooter must render label"
            );
            assert!(
                html.contains("health-indicator"),
                "SyncFooter must contain embedded HealthIndicator"
            );
        }

        #[tokio::test]
        async fn renders_app_view_with_all_subcomponents() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();
                    let html = App(AppProps {
                        initial_configured: None,
                    })
                    .into_view()
                    .to_html();
                    assert!(
                        html.contains("app-shell"),
                        "App view must render app-shell wrapper"
                    );
                    assert!(
                        html.contains("midnight-header"),
                        "App view must render Header component"
                    );
                    assert!(
                        html.contains("midnight-main"),
                        "App view must render MainContainer component"
                    );
                    assert!(
                        html.contains("midnight-footer"),
                        "App view must render SyncFooter component"
                    );
                    assert!(
                        html.contains("onboarding-overlay"),
                        "App view must render OnboardingModal overlay when unconfigured"
                    );
                    assert!(
                        html.contains("onboarding-card"),
                        "App view must render OnboardingModal card when unconfigured"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn modal_blocks_dashboard_when_not_configured() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = App(AppProps {
                        initial_configured: Some(false),
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        html.contains("onboarding-overlay"),
                        "Modal overlay must be present blocking dashboard"
                    );
                    assert!(
                        html.contains("onboarding-card"),
                        "Modal card must be present blocking dashboard"
                    );
                    assert!(
                        html.contains("FIRST-RUN SETUP"),
                        "Setup badge must be visible in modal"
                    );
                    assert!(
                        !html.contains("onboarding-completed"),
                        "Completed marker must not be present when unconfigured"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn modal_dismisses_and_displays_dashboard_when_configured() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = App(AppProps {
                        initial_configured: Some(true),
                    })
                    .into_view()
                    .to_html();

                    assert!(
                        !html.contains("onboarding-overlay"),
                        "Modal overlay must be dismissed when configured"
                    );
                    assert!(
                        !html.contains("onboarding-card"),
                        "Modal card must not be present when configured"
                    );
                    assert!(
                        html.contains("onboarding-completed"),
                        "Completed marker must be rendered when configured"
                    );
                    assert!(
                        html.contains("midnight-main"),
                        "Dashboard container must be rendered"
                    );
                    assert!(
                        html.contains("welcome-hero") || html.contains("dashboard-hero"),
                        "Dashboard hero must be accessible"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn app_reactively_dismisses_modal_and_unlocks_dashboard_when_key_is_configured() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let is_configured = RwSignal::new(false);
                    let on_configured_cb = Callback::new(move |()| {
                        is_configured.set(true);
                    });

                    let is_submitting = RwSignal::new(false);
                    let error_message = RwSignal::new(None::<String>);

                    let render_app_view = move || {
                        view! {
                            <div class="app-shell">
                                <Header />
                                <MainContainer />
                                <SyncFooter />
                                {move || {
                                    if !is_configured.get() {
                                        view! {
                                            <OnboardingModal on_configured=on_configured_cb />
                                        }.into_any()
                                    } else {
                                        view! { <span class="onboarding-completed" /> }.into_any()
                                    }
                                }}
                            </div>
                        }
                        .to_html()
                    };

                    let html_before = render_app_view();
                    assert!(
                        html_before.contains("onboarding-overlay"),
                        "Modal overlay must be visible and blocking before submission"
                    );
                    assert!(
                        html_before.contains("onboarding-card"),
                        "Modal card must be visible before submission"
                    );
                    assert!(
                        !html_before.contains("onboarding-completed"),
                        "Onboarding must not be completed before submission"
                    );

                    // Execute key submission through the actual form submission state machine
                    let success = onboarding::execute_key_submission(
                        "valid_test_tmdb_key",
                        is_submitting,
                        error_message,
                        Some(on_configured_cb),
                        |_req| async {
                            onboarding::SubmitKeyResult::Success(ConfigResponse {
                                is_configured: true,
                            })
                        },
                    )
                    .await;

                    assert!(success, "Key submission must succeed");
                    assert_eq!(
                        is_configured.get(),
                        true,
                        "is_configured signal must become true"
                    );

                    let html_after = render_app_view();
                    assert!(
                        !html_after.contains("onboarding-overlay"),
                        "Modal overlay must be dismissed after valid key submission"
                    );
                    assert!(
                        !html_after.contains("onboarding-card"),
                        "Modal card must not be present after valid key submission"
                    );
                    assert!(
                        html_after.contains("onboarding-completed"),
                        "Completed marker must be rendered after valid key submission"
                    );
                    assert!(
                        html_after.contains("midnight-main"),
                        "Main dashboard container must be accessible"
                    );
                    assert!(
                        html_after.contains("welcome-hero")
                            || html_after.contains("dashboard-hero"),
                        "Dashboard hero must be accessible to the user"
                    );
                })
                .await;
        }

        #[tokio::test]
        async fn app_modal_remains_open_when_key_submission_fails_with_400() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let is_configured = RwSignal::new(false);
                    let on_configured_cb = Callback::new(move |()| {
                        is_configured.set(true);
                    });

                    let is_submitting = RwSignal::new(false);
                    let error_message = RwSignal::new(None::<String>);

                    let render_app_view = move || {
                        view! {
                            <div class="app-shell">
                                <Header />
                                <MainContainer />
                                <SyncFooter />
                                {move || {
                                    if !is_configured.get() {
                                        view! {
                                            <OnboardingModal on_configured=on_configured_cb />
                                        }.into_any()
                                    } else {
                                        view! { <span class="onboarding-completed" /> }.into_any()
                                    }
                                }}
                            </div>
                        }
                        .to_html()
                    };

                    let html_before = render_app_view();
                    assert!(html_before.contains("onboarding-overlay"));

                    let success = onboarding::execute_key_submission(
                        "invalid_test_key",
                        is_submitting,
                        error_message,
                        Some(on_configured_cb),
                        |_req| async { onboarding::SubmitKeyResult::ApiError(400, None) },
                    )
                    .await;

                    assert!(!success, "Invalid key submission must fail");
                    assert_eq!(
                        is_configured.get(),
                        false,
                        "is_configured signal must remain false"
                    );
                    assert_eq!(
                        error_message.get(),
                        Some("Invalid TMDB API key, please verify".to_string())
                    );

                    let html_after = render_app_view();
                    assert!(
                        html_after.contains("onboarding-overlay"),
                        "Modal overlay must remain visible after 400 Bad Request"
                    );
                    assert!(
                        !html_after.contains("onboarding-completed"),
                        "Onboarding must not be completed after failed submission"
                    );
                })
                .await;
        }
    }
}
