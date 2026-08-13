pub mod header;
pub mod health_indicator;
pub mod main_container;
pub mod sync_footer;

use header::Header;
use leptos::prelude::*;
use main_container::MainContainer;
use sync_footer::SyncFooter;

#[component]
pub fn App() -> impl IntoView {
    view! {
        <div class="app-shell">
            <Header />
            <MainContainer />
            <SyncFooter />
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
                html.contains("WARP"),
                "Header must render WARP brand accent"
            );
            assert!(
                html.contains("STREAM"),
                "Header must render STREAM brand title"
            );
            assert!(
                html.contains("High-Performance Stream Analytics Engine"),
                "Header must render brand tagline"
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
                html.contains("Workspace Dashboard"),
                "MainContainer must render section heading"
            );
            assert!(
                html.contains("Standalone Execution Shell initialized."),
                "MainContainer must render description"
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
        }
    }
}
