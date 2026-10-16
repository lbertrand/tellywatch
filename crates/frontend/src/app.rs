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
