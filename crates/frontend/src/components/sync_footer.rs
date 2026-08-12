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
