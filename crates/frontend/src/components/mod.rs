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
    }
}
