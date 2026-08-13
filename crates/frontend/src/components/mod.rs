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

    mod when_instantiating_views {
        use super::*;

        #[test]
        fn instantiates_pure_component_views() {
            let _header_view = header::Header();
            let _main_view = main_container::MainContainer();
        }

        #[tokio::test]
        async fn instantiates_health_indicator_sync_footer_and_app_views() {
            let _ = any_spawner::Executor::init_tokio();
            let _owner = leptos::reactive::owner::Owner::new();
            _owner.set();
            let _health_view = health_indicator::HealthIndicator();
            let _sync_footer_view = sync_footer::SyncFooter();
            let _app_view = App();
        }
    }
}
