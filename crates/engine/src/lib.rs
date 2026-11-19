pub mod cloud;
pub mod config;
pub mod mock;
pub mod pure;
pub mod shell;
pub mod sqlite;
pub mod tmdb;
pub mod traits;
pub mod tvmaze;

pub use cloud::GoogleDriveClient;
pub use config::fs::FsConfigStore;
pub use config::mock::MockConfigStore;
pub use mock::{
    MockCatalogStore, MockCloudDriveProvider, MockDashboardStore, MockQueueStore,
    MockScheduleStore, MockShowDetailStore, MockStorageEngine, MockSubscriptionStore,
    MockTmdbSeeder, MockUserBackupStore, MockWatchlistStore,
};

pub use pure::{
    evaluate_regional_air_date, extract_bbfc_rating, format_drop_subtitle, merge_schedules,
    parse_bbfc_rating, sanitize_fts_query, uk_today_date_string, uk_today_from_epoch_secs,
    BbfcRating, CanonicalProvider, DailyExportParser, DropDeduplicator, EpisodeFact,
    FtsQuerySanitizer, GroupedProvider, ProviderNormalizer, RawProviderVariant,
    RegionalAirDateStatus, RegionalAirDateValidator, ScheduleFact, ScheduleMerger,
    ShowAvailabilityInput, ShowAvailabilityResolver, UpNextEngine, DEFAULT_LOOKAHEAD_DAYS,
};
pub use shell::{MockMetadataProvider, TmdbScheduleAdapter, TmdbWatchProvider};
pub use sqlite::SqliteEngine;
pub use tmdb::changes::TmdbChangesClient;
pub use tmdb::client::TmdbClient;
pub use tmdb::details::{HydratedShowPayload, RichHydrationOutcome, TmdbRichHydrator};
pub use tmdb::mock::MockTmdbValidator;
pub use tmdb::mock_enricher::MockCatalogEnricher;
pub use tmdb::prefetch::TmdbPrefetcher;
pub use tmdb::seeder::TmdbExportSeeder;
pub use tmdb::trending::TrendingProvider;

pub use traits::{
    generate_random_token, has_required_drive_scope, is_permanent_auth_error, CatalogEnricher,
    CatalogStore, CloudDriveProvider, ConfigStore, DashboardStore, DriveFileHandle,
    ExternalProviderSource, GoogleOAuthTokens, MetadataProvider, QueueStats, QueueStore,
    RichShowHydrator, ScheduleProvider, ScheduleStore, ShowAvailabilityStore, ShowDetailStore,
    ShowMetadataUpdate, SnapshotExportArtifact, StorageEngine, SubscriptionStore,
    TmdbChangesProvider, TmdbJob, TmdbSeeder, TmdbValidator, UserBackupStore, ValidatorError,
    WatchlistStore, GOOGLE_DRIVE_FILE_SCOPE,
};

pub use tvmaze::{MockScheduleProvider, TvMazeClient};
