pub mod cloud;
pub mod config;
pub mod epg;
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
pub use epg::{XmltvEpgClient, DEFAULT_UK_XMLTV_EPG_URL};
pub use mock::{
    MockCatalogStore, MockCloudDriveProvider, MockDashboardStore, MockEpgStore, MockQueueStore,
    MockScheduleStore, MockShowDetailStore, MockStorageEngine, MockSubscriptionStore,
    MockTmdbSeeder, MockUserBackupStore, MockWatchlistStore,
};

pub use pure::{
    evaluate_regional_air_date, extract_bbfc_rating, format_drop_subtitle, merge_schedules,
    parse_bbfc_rating, sanitize_fts_query, uk_today_date_string, uk_today_from_epoch_secs,
    BbfcRating, CanonicalProvider, DailyExportParser, DropDeduplicator, EpgFact, EpisodeFact,
    FtsQuerySanitizer, GroupedProvider, ProviderNormalizer, RawProviderVariant,
    RegionalAirDateStatus, RegionalAirDateValidator, ScheduleFact, ScheduleMerger,
    ShowAvailabilityInput, ShowAvailabilityResolver, UpNextEngine, XmltvParser, XmltvProgramme,
    DEFAULT_LOOKAHEAD_DAYS, EpgSyncMetadata,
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
pub use tmdb::watch_providers::ShowWatchProvidersResult;

pub use traits::{
    generate_random_token, has_required_drive_scope, is_permanent_auth_error, CatalogEnricher,
    CatalogStore, CloudDriveProvider, ConfigStore, DashboardStore, DriveFileHandle, EpgStore,
    ExternalProviderSource, GoogleOAuthTokens, MetadataProvider, QueueStats, QueueStore,
    RichShowHydrator, ScheduleProvider, ScheduleStore, ShowAvailabilityStore, ShowDetailStore,
    ShowMetadataUpdate, SnapshotExportArtifact, StorageEngine, SubscriptionStore,
    TmdbChangesProvider, TmdbJob, TmdbSeeder, TmdbValidator, UserBackupStore, ValidatorError,
    WatchProviderCacheStore, WatchlistStore, GOOGLE_DRIVE_FILE_SCOPE,
};

pub use tvmaze::{MockScheduleProvider, TvMazeClient};
