//! Root application shell and tab router.

pub use crate::components::header::{
    compute_stage_views, AmbientStatusDot, Header, HeaderNav, HeaderStatusIndicator, IconMark,
    NavTab, PipelineView, SearchDropdown, SearchFetcher, SearchInput, StatusHysteresisLatch,
};
pub use crate::components::router::{get_document_title, sync_document_title};
pub use crate::components::settings::{
    default_uk_providers, handle_provider_toggle_optimistic, handle_provider_toggle_rollback,
    ProviderToggleGrid, SettingsView,
};
pub use crate::components::watchlist::WatchlistView;
pub use crate::components::{App, AppProps, DashboardStateContext};
pub use crate::pages::home::{
    apply_episode_watched_optimistic, DashboardState, HomeInteractiveDriver, HomeView,
    HomeViewProps, HorizontalRow,
};
pub use crate::pages::show_detail::hero::{
    request_add_to_watchlist, request_check_in_watchlist, request_remove_from_watchlist,
    resolve_backdrop_url, BbfcBadge, HeroBanner, ProviderLauncher, ShowDetailPoster,
    ShowDetailPosterProps, WatchlistToggle,
};
pub use crate::pages::show_detail::seasons::{
    request_toggle_episode_watch, EpisodeRow, SeasonAccordion, SeasonAccordionItem,
};
pub use crate::pages::show_detail::trailer::{format_youtube_nocookie_embed_url, TrailerModal};
pub use crate::pages::show_detail::ShowDetailPage;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use leptos::prelude::*;

    fn init_test_runtime() {
        let _ = any_spawner::Executor::init_tokio();
    }

    #[tokio::test]
    async fn app_reexports_telemetry_and_mounts_root_shell() {
        init_test_runtime();
        let local_set = tokio::task::LocalSet::new();
        local_set
            .run_until(async move {
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                // Verify telemetry indicator re-exports from header
                let _ = HeaderStatusIndicator;
                let _ = AmbientStatusDot;
                let stages: [PipelineView; 3] = compute_stage_views("dot-connected", None);
                assert_eq!(stages.len(), 3);
                assert_eq!(stages[0].name, "Metadata");
                assert_eq!(stages[1].name, "Images");
                assert_eq!(stages[2].name, "Episodes");

                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: None,
                    active_tab: None,
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("app-shell"));
                assert!(html.contains("midnight-header"));
                assert!(
                    html.contains("ambient-status-dot") || html.contains("ambient-dot-indicator")
                );
                assert!(
                    html.contains("home-view"),
                    "Default root mount must render HomeView"
                );
                assert!(
                    html.contains("UK TV Dashboard"),
                    "Default root mount must render UK TV Dashboard"
                );
                assert!(
                    html.contains("Up Next"),
                    "Default root mount must render living Up Next row"
                );
                assert!(
                    !html.contains("Track UK TV Without Compromise"),
                    "Legacy splash hero must be absent from default root mount"
                );
                assert!(
                    !html.contains("schedule-container"),
                    "Legacy ScheduleView must be absent from default root mount"
                );
            })
            .await;
    }

    #[tokio::test]
    async fn app_renders_show_detail_page_when_route_is_show_id() {
        init_test_runtime();
        let local_set = tokio::task::LocalSet::new();
        local_set
            .run_until(async move {
                let _owner = leptos::reactive::owner::Owner::new();
                _owner.set();

                let tab = RwSignal::new("shows/slow-horses".to_string());
                let html = App(AppProps {
                    initial_configured: Some(true),
                    initial_show_settings: Some(false),
                    initial_active_tab: None,
                    active_tab: Some(tab),
                    show_settings: None,
                    is_configured: None,
                    search_query: None,
                    on_search: None,
                })
                .into_view()
                .to_html();

                assert!(html.contains("app-shell"));
                assert!(html.contains("show-detail-container"));
                assert!(html.contains("slow-horses"));
            })
            .await;
    }
}
