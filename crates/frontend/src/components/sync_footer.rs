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
}
