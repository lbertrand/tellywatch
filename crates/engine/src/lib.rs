pub mod cloud;
pub mod config;
pub mod epg;
pub mod mock;
pub mod pure;
pub mod shell;
pub mod sqlite;
pub mod streaming_availability;
pub mod tmdb;
pub mod traits;
pub mod tvmaze;

pub use cloud::GoogleDriveClient;
pub use config::fs::FsConfigStore;
pub use config::mock::MockConfigStore;
pub use epg::{XmltvEpgClient, DEFAULT_UK_FREEVIEW_EPG_URL, DEFAULT_UK_XMLTV_EPG_URL};
pub use mock::{
    MockCatalogStore, MockCloudDriveProvider, MockDashboardStore, MockEpgStore,
    MockIgnoredShowStore, MockQueueStore, MockScheduleStore, MockShowDetailStore,
    MockStorageEngine, MockStreamingAvailabilityStore, MockSubscriptionStore, MockTmdbSeeder,
    MockUserBackupStore, MockWatchlistStore,
};

pub use pure::{
    evaluate_regional_air_date, extract_bbfc_rating, extract_tv_tmdb_id, format_drop_subtitle,
    map_motn_service_to_uk_provider, merge_schedules, parse_bbfc_rating, sanitize_fts_query,
    uk_catalogs_for_enabled_providers, uk_today_date_string, uk_today_from_epoch_secs, BbfcRating,
    CanonicalProvider, DailyExportParser, DropDeduplicator, EpgFact, EpgSyncMetadata, EpisodeFact,
    FtsQuerySanitizer, GroupedProvider, ParsedChangesPage, ProviderNormalizer, RawProviderVariant,
    RegionalAirDateStatus, RegionalAirDateValidator, ScheduleFact, ScheduleMerger,
    ShowAvailabilityInput, ShowAvailabilityResolver, StreamingAvailabilityParser,
    StreamingAvailabilitySyncMetadata, StreamingUpcomingDrop, UpNextEngine, XmltvParser,
    XmltvProgramme, DEFAULT_LOOKAHEAD_DAYS,
};
pub use shell::{MockMetadataProvider, TmdbScheduleAdapter, TmdbWatchProvider};
pub use sqlite::SqliteEngine;
pub use streaming_availability::{
    StreamingAvailabilityClient, DEFAULT_MOTN_BASE_URL, RAPIDAPI_MOTN_BASE_URL,
    STREAMING_AVAILABILITY_COOLDOWN_SECS,
};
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
    ExternalProviderSource, GoogleOAuthTokens, IgnoredShowStore, MetadataProvider, QueueStats,
    QueueStore, RichShowHydrator, ScheduleProvider, ScheduleStore, ShowAvailabilityStore,
    ShowDetailStore, ShowMetadataUpdate, SnapshotExportArtifact, StorageEngine,
    StreamingAvailabilityStore, SubscriptionStore, TmdbChangesProvider, TmdbJob, TmdbSeeder,
    TmdbValidator, UserBackupStore, ValidatorError, WatchProviderCacheStore, WatchlistStore,
    GOOGLE_DRIVE_FILE_SCOPE,
};

pub use tvmaze::{MockScheduleProvider, TvMazeClient};
