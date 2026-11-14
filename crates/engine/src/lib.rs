pub mod cache;
pub mod config;
pub mod mock;
pub mod pure;
pub mod shell;
pub mod sqlite;
pub mod tmdb;
pub mod traits;
pub mod tvmaze;

pub use cache::{ImageCacheStore, LocalImageStore, MockImageStore};
pub use config::fs::FsConfigStore;
pub use config::mock::MockConfigStore;
pub use mock::{
    MockCatalogStore, MockDashboardStore, MockQueueStore, MockScheduleStore, MockShowDetailStore,
    MockStorageEngine, MockSubscriptionStore, MockTmdbSeeder, MockWatchlistStore,
};

pub use pure::{
    evaluate_regional_air_date, extract_bbfc_rating, format_drop_subtitle, merge_schedules,
    parse_bbfc_rating, sanitize_fts_query, BbfcRating, CanonicalProvider, DailyExportParser,
    DropDeduplicator, FtsQuerySanitizer, GroupedProvider, ProviderNormalizer, RawProviderVariant,
    RegionalAirDateStatus, RegionalAirDateValidator, ScheduleMerger, UpNextEngine,
    DEFAULT_LOOKAHEAD_DAYS,
};
pub use shell::{MockMetadataProvider, TmdbScheduleAdapter, TmdbWatchProvider};
pub use sqlite::SqliteEngine;
pub use tmdb::changes::TmdbChangesClient;
pub use tmdb::client::TmdbClient;
pub use tmdb::details::{
    HydratedShowPayload, RichHydrationOutcome, TmdbRichHydrator, MAX_APPENDED_SEASONS,
};
pub use tmdb::episodes::EpisodePrefetcher;
pub use tmdb::mock::MockTmdbValidator;
pub use tmdb::mock_enricher::MockCatalogEnricher;
pub use tmdb::prefetch::TmdbPrefetcher;
pub use tmdb::seeder::TmdbExportSeeder;
pub use tmdb::trending::TrendingProvider;

pub use traits::{
    CatalogEnricher, CatalogStore, ConfigStore, DashboardStore, ExternalProviderSource, ImageJob,
    MetadataProvider, PosterStatus, QueueStats, QueueStore, RichShowHydrator, ScheduleProvider,
    ScheduleStore, SeasonProviderRecord, ShowArtworkTarget, ShowDetailStore, ShowMetadataUpdate,
    ShowSyncStatus, StorageEngine, SubscriptionStore, TmdbChangesProvider, TmdbJob, TmdbSeeder,
    TmdbValidator, ValidatorError, WatchlistStore,
};

pub use tvmaze::{MockScheduleProvider, TvMazeClient};
