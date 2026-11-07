//! Application page views.

pub mod show_detail;

pub use show_detail::{
    compute_season_watch_status, is_series_caught_up, BbfcBadge, HeroBanner, ProviderLauncher,
    SeasonAccordion, SeasonAccordionItem, SeasonWatchStatus, ShowDetailPage, WatchlistToggle,
};
