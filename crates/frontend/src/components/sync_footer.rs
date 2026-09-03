use super::health_indicator::HealthIndicator;
use leptos::prelude::*;

#[component]
pub fn SyncFooter() -> impl IntoView {
    view! {
        <footer class="midnight-footer">
            <div class="footer-content">
                <span class="footer-sync-label">"Sync Status:"</span>
                <HealthIndicator />
            </div>
        </footer>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn renders_sync_footer_elements() {
        let _ = any_spawner::Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = SyncFooter().into_view().to_html();
        assert!(html.contains("midnight-footer"));
        assert!(html.contains("Sync Status:"));
        assert!(html.contains("health-indicator"));
    }

    #[tokio::test]
    async fn renders_sync_footer_contains_structural_containers() {
        let _ = any_spawner::Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = SyncFooter().into_view().to_html();
        assert!(html.contains("footer-content"));
        assert!(html.contains("badge-loading"));
    }

    #[tokio::test]
    async fn renders_sync_footer_with_full_dom_verification() {
        let _ = any_spawner::Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = SyncFooter().into_view().to_html();
        assert!(html.contains("<footer"));
        assert!(html.contains("</footer>"));
        assert!(html.contains("<div"));
        assert!(html.contains("</div>"));
        assert!(html.contains("<span"));
        assert!(html.contains("</span>"));
        assert!(html.contains("footer-sync-label"));
        assert!(html.contains("Checking health status..."));
    }

    #[tokio::test]
    async fn sync_footer_props_and_hierarchy() {
        let _ = any_spawner::Executor::init_tokio();
        let _owner = leptos::reactive::owner::Owner::new();
        _owner.set();

        let html = SyncFooter().into_view().to_html();
        assert!(html.contains("midnight-footer"));
        assert!(html.contains("footer-content"));
    }
}
