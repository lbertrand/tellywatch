pub mod backup;
pub mod catalog;
pub mod config;
pub mod dashboard;
pub mod health;
pub mod ignored;
pub mod schedule;
pub mod shows;
pub mod status;
pub mod subscriptions;
pub mod watchlist;

pub use backup::{
    get_backup_status_handler, google_auth_url_handler, google_disconnect_handler,
    google_oauth_callback_handler, restore_db_snapshot_handler, restore_user_data_handler,
    sync_db_snapshot_handler, sync_user_data_handler, update_backup_config_handler, BackupState,
};
pub use dashboard::{get_dashboard_handler, DashboardRouter, DashboardState};
pub use shows::{get_show_detail, ShowsRouter, ShowsState};

pub use catalog::{
    catalog_status_handler, get_catalog_status_handler, search_handler, search_shows_handler,
    sync_catalog_handler, CatalogState, CatalogStatusResponse, SearchQuery, SyncQuery,
    SyncResponse,
};
pub use config::{
    get_config_handler, get_epg_config_handler, get_streaming_availability_config_handler,
    set_config_handler, set_epg_config_handler, set_streaming_availability_config_handler,
    ConfigState,
};
pub use health::health_handler;
pub use ignored::{
    add_ignored_show_handler, get_ignored_shows_handler, remove_ignored_show_by_key_handler,
    remove_ignored_show_handler, IgnoredShowState,
};
pub use schedule::{
    get_schedule_handler, sync_epg_handler, sync_schedule_handler, sync_streaming_availability,
    sync_streaming_availability_handler, sync_uk_epg, sync_uk_schedule, ScheduleState,
};
pub use status::system_status_handler;
pub use subscriptions::{
    get_subscriptions_handler, update_subscriptions_handler, SubscriptionState,
};
pub use watchlist::{
    add_to_watchlist_handler, get_show_progress_handler, get_show_seasons_handler,
    get_watchlist_handler, remove_from_watchlist_handler, reset_watch_handler,
    toggle_episode_watch_handler, toggle_season_watch_handler, toggle_series_watch_handler,
    EpisodeWatchPayload, ResetWatchPayload, SeasonWatchPayload, SeriesWatchPayload, WatchlistState,
};
