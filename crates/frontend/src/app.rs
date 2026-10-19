//! Root application shell and tab router.

pub use crate::components::header::{
    Header, HeaderNav, IconMark, NavTab, SearchDropdown, SearchFetcher, SearchInput,
};
pub use crate::components::router::{get_document_title, sync_document_title};
pub use crate::components::schedule::{ScheduleCard, ScheduleSkeleton, ScheduleView};
pub use crate::components::settings::{
    default_uk_providers, handle_provider_toggle_optimistic, handle_provider_toggle_rollback,
    ProviderToggleGrid, SettingsView,
};
pub use crate::components::watchlist::WatchlistView;
pub use crate::components::App;
pub use crate::pages::show_detail::hero::{
    request_add_to_watchlist, request_remove_from_watchlist, resolve_backdrop_url, BbfcBadge,
    HeroBanner, ProviderLauncher, WatchlistToggle,
};
pub use crate::pages::show_detail::seasons::{
    request_toggle_episode_watch, EpisodeRow, SeasonAccordion, SeasonAccordionItem,
};
pub use crate::pages::show_detail::trailer::{format_youtube_nocookie_embed_url, TrailerModal};
pub use crate::pages::show_detail::ShowDetailPage;
