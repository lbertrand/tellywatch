//! Application page views.

pub mod home;
pub mod show_detail;

pub use home::{DashboardState, HomeView, HomeViewProps, HorizontalRow, HorizontalRowProps};
pub use show_detail::{BbfcBadge, HeroBanner, ProviderLauncher, ShowDetailPage, WatchlistToggle};
