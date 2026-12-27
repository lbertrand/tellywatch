pub mod availability;
pub mod bbfc;
pub mod daily_export;
pub mod drops;
pub mod fts_query;
pub mod provider_normalizer;
pub mod regional_air_date;
pub mod schedule_merger;
pub mod streaming_availability;
pub mod up_next;
pub mod xmltv;

pub use availability::{
    uk_today_date_string, uk_today_from_epoch_secs, EpgFact, EpisodeFact, ScheduleFact,
    ShowAvailabilityInput, ShowAvailabilityResolver,
};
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
pub use regional_air_date::{
    evaluate_regional_air_date, RegionalAirDateStatus, RegionalAirDateValidator,
};
pub use schedule_merger::{merge_schedules, ScheduleMerger};
pub use shared::models::{DashboardData, RawScheduleDrop, TrendingShowCard, UpcomingDropCard};
pub use streaming_availability::{
    extract_tv_tmdb_id, map_motn_service_to_uk_provider, uk_catalogs_for_enabled_providers,
    ParsedChangesPage, StreamingAvailabilityParser, StreamingAvailabilitySyncMetadata,
    StreamingUpcomingDrop,
};
pub use up_next::UpNextEngine;
pub use xmltv::{
    canonicalize_uk_epg_channel, epg_lookup_keys, epg_titles_match,
    match_epg_description_title_to_episode, match_epg_description_to_episode, normalize_epg_title,
    parse_episode_num, parse_xmltv_timestamp, strip_epg_title_prefixes, strip_leading_article,
    EpgSyncMetadata, XmltvChannel, XmltvParser, XmltvProgramme,
};
