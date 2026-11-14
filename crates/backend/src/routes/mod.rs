pub mod catalog;
pub mod config;
pub mod dashboard;
pub mod health;
pub mod images;
pub mod schedule;
pub mod shows;
pub mod status;
pub mod subscriptions;
pub mod watchlist;

pub use dashboard::{get_dashboard_handler, DashboardRouter, DashboardState};
pub use shows::{get_show_detail, ShowsRouter, ShowsState};

pub use catalog::{
    catalog_status_handler, get_catalog_status_handler, get_show_handler, search_handler,
    search_shows_handler, sync_catalog_handler, CatalogState, CatalogStatusResponse, SearchQuery,
    SyncQuery, SyncResponse,
};
pub use config::{get_config_handler, set_config_handler, ConfigState};
pub use health::health_handler;
pub use status::system_status_handler;
pub use images::{get_backdrop_handler, get_poster_handler, get_still_handler, ImageState};
pub use schedule::{get_schedule_handler, sync_schedule_handler, sync_uk_schedule, ScheduleState};
pub use subscriptions::{
    get_subscriptions_handler, update_subscriptions_handler, SubscriptionState,
};
pub use watchlist::{
    add_to_watchlist_handler, get_show_progress_handler, get_show_seasons_handler,
    get_watchlist_handler, remove_from_watchlist_handler, reset_watch_handler,
    toggle_episode_watch_handler, toggle_season_watch_handler, toggle_series_watch_handler,
    EpisodeWatchPayload, ResetWatchPayload, SeasonWatchPayload, SeriesWatchPayload, WatchlistState,
};
