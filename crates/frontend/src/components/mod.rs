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
pub fn App() -> impl IntoView {
    let is_configured = RwSignal::new(false);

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
                    let html = App().into_view().to_html();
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
    }
}
