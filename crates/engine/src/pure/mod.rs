pub mod bbfc;
pub mod daily_export;
pub mod drops;
pub mod fts_query;
pub mod provider_normalizer;
pub mod schedule_merger;
pub mod up_next;

pub use bbfc::{extract_bbfc_rating, parse_bbfc_rating, BbfcRating};
pub use daily_export::DailyExportParser;
pub use drops::{
    format_drop_subtitle, is_within_window, normalize_series_title, DropDeduplicator,
    DEFAULT_LOOKAHEAD_DAYS,
};
pub use fts_query::{sanitize as sanitize_fts_query, FtsQuerySanitizer};
pub use provider_normalizer::{
    CanonicalProvider, GroupedProvider, ProviderNormalizer, RawProviderVariant,
};
pub use schedule_merger::{merge_schedules, ScheduleMerger};
pub use shared::models::{DashboardData, RawScheduleDrop, TrendingShowCard, UpcomingDropCard};
pub use up_next::UpNextEngine;
