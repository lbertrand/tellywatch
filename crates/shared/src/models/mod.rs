pub mod availability;
pub mod backup;
pub mod common;
pub mod dashboard;
pub mod details;
pub mod ignored;
pub mod watchlist;

pub use availability::*;
pub use backup::*;
pub use common::*;
pub use dashboard::*;
pub use details::*;
pub use ignored::*;
pub use watchlist::*;

use serde::{Deserialize, Serialize};

/// Provider subscription information for UK TV networks and streaming services.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub provider_type: String,
    pub is_enabled: bool,
    pub icon_slug: Option<String>,
    #[serde(default = "default_display_priority")]
    pub display_priority: u32,
}

pub fn default_display_priority() -> u32 {
    100
}

/// Returns true if the network name represents a global simultaneous SVOD platform
/// that releases original series day-and-date in the UK.
pub fn is_global_svod_network(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.contains("netflix")
        || lower.contains("apple tv")
        || lower == "apple"
        || lower.contains("prime video")
        || lower.contains("amazon")
        || lower.contains("disney")
        || lower.contains("hulu")
        || lower == "fx"
        || lower == "fxx"
        || lower == "national geographic"
        || lower.starts_with("nat geo")
        || lower.contains("paramount+")
        || lower.contains("paramount plus")
        || lower.contains("mgm+")
        || lower.contains("mgm plus")
        || lower.contains("hbo max")
        || lower == "hbo"
        || lower == "max"
}

/// Returns true if the provider ID is a global simultaneous SVOD service in the UK.
pub fn is_global_svod_provider(id: &str) -> bool {
    let clean = id.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    matches!(
        clean.as_str(),
        "netflix_uk"
            | "netflix"
            | "apple_tv_plus"
            | "apple_tv"
            | "prime_video_uk"
            | "prime_video"
            | "amazon_prime"
            | "amazon_prime_uk"
            | "disney_plus_uk"
            | "disney_plus"
            | "paramount_plus"
            | "paramount_plus_uk"
            | "paramount"
            | "hbo_max"
            | "max"
            | "mgm_plus"
            | "mgm"
    )
}

/// Returns true if the network name represents a UK domestic broadcaster or commission channel.
pub fn is_uk_domestic_network(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.contains("america") || lower.contains("canada") || lower.contains("australia") {
        return false;
    }
    lower.starts_with("bbc")
        || lower == "cbbc"
        || lower == "cbeebies"
        || lower.starts_with("itv")
        || lower == "stv"
        || lower == "stv player"
        || lower.contains("channel 4")
        || lower == "e4"
        || lower == "more4"
        || lower == "film4"
        || lower == "4seven"
        || lower.contains("channel 5")
        || lower == "5"
        || lower == "my5"
        || lower == "5star"
        || lower == "5usa"
        || lower == "5action"
        || lower == "5drama"
        || lower == "5select"
        || lower.starts_with("sky")
        || lower.contains("u&alibi")
        || lower == "alibi"
        || lower == "u&gold"
        || lower.contains("u&dave")
        || lower == "dave"
        || lower == "u&w"
        || lower == "u&yesterday"
        || lower == "u&drama"
        || lower == "u&eden"
        || lower == "uktv play"
        || lower == "u"
        || lower == "now"
        || lower == "now tv"
        || lower == "now entertainment"
        || lower.starts_with("now ")
}

/// Infers canonical UK provider ID from a network or service name if well-known.
pub fn infer_uk_provider_from_network(
    network_name: &str,
    origin_country: Option<&str>,
) -> Option<&'static str> {
    let lower = network_name.trim().to_ascii_lowercase();
    let is_uk_domestic = origin_country
        .map(str::trim)
        .map(|c| c.eq_ignore_ascii_case("GB") || c.eq_ignore_ascii_case("UK"))
        .unwrap_or(false);

    // Global simultaneous SVOD platforms (valid regardless of country of production)
    if lower.contains("netflix") {
        return Some("netflix_uk");
    }
    if lower.contains("apple tv") || lower == "apple" {
        return Some("apple_tv_plus");
    }
    if lower.contains("prime video") || lower.contains("amazon") {
        return Some("prime_video_uk");
    }
    if lower.contains("disney")
        || lower.contains("hulu")
        || lower == "fx"
        || lower == "fxx"
        || lower == "national geographic"
        || lower.starts_with("nat geo")
    {
        return Some("disney_plus_uk");
    }
    if lower.contains("paramount+") || lower.contains("paramount plus") {
        return Some("paramount_plus");
    }
    if lower.contains("mgm+") || lower.contains("mgm plus") {
        return Some("mgm_plus");
    }
    if lower.contains("hbo max") || lower == "max" || lower == "hbo" {
        return Some("hbo_max");
    }

    // UK domestic broadcasters (valid for UK shows or explicitly UK networks)
    if is_uk_domestic || is_uk_domestic_network(network_name) {
        if lower.starts_with("bbc") || lower == "cbbc" || lower == "cbeebies" {
            return Some("bbc_iplayer");
        }
        if lower.starts_with("itv") || lower == "stv" || lower == "stv player" {
            return Some("itvx");
        }
        if lower.contains("channel 4")
            || lower == "e4"
            || lower == "more4"
            || lower == "film4"
            || lower == "4seven"
        {
            return Some("channel4");
        }
        if lower.contains("channel 5")
            || lower == "5"
            || lower == "my5"
            || lower == "5star"
            || lower == "5usa"
            || lower == "5action"
            || lower == "5drama"
            || lower == "5select"
        {
            return Some("channel5");
        }
        if lower.starts_with("sky")
            || lower.contains("sky atlantic")
            || lower.contains("sky max")
            || lower.contains("u&alibi")
            || lower == "alibi"
            || lower == "u&gold"
        {
            return Some("sky_tv");
        }
        if lower == "uktv play"
            || lower == "u"
            || lower == "u&w"
            || lower == "u&yesterday"
            || lower == "u&drama"
            || lower.contains("u&dave")
            || lower == "dave"
            || lower == "u&eden"
        {
            return Some("uktv_play");
        }
        if lower == "now"
            || lower == "now tv"
            || lower == "now entertainment"
            || lower.starts_with("now ")
        {
            return Some("now_tv");
        }
    }

    None
}

/// Returns the canonical display priority (< 50) for primary UK broadcast and streaming services.
pub fn canonical_display_priority(id: &str) -> u32 {
    match id {
        "bbc_iplayer" => 1,
        "itvx" => 2,
        "channel4" => 3,
        "sky_tv" => 4,
        "netflix_uk" => 5,
        "disney_plus_uk" => 6,
        "apple_tv_plus" => 7,
        "prime_video_uk" => 8,
        "now_tv" => 9,
        "paramount_plus" => 10,
        "channel5" | "channel_5" => 11,
        "hbo_max" | "max" => 12,
        "uktv_play" => 13,
        "discovery_plus" => 14,
        "mgm_plus" => 15,
        _ => 100,
    }
}

/// Returns the human-readable UK service name for a canonical or aliased provider ID.
pub fn canonical_provider_display_name(id: &str) -> Option<&'static str> {
    let clean = id.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    match clean.as_str() {
        "bbc_iplayer" | "bbc" => Some("BBC iPlayer"),
        "itvx" | "itv" | "stv" => Some("ITVX"),
        "channel4" | "channel_4" => Some("Channel 4"),
        "channel5" | "channel_5" | "5" | "my5" => Some("Channel 5"),
        "sky_tv" | "sky" => Some("Sky TV"),
        "netflix_uk" | "netflix" => Some("Netflix UK"),
        "disney_plus_uk" | "disney_plus" => Some("Disney+ UK"),
        "apple_tv_plus" | "apple_tv" => Some("Apple TV+"),
        "prime_video_uk" | "prime_video" | "amazon_prime" | "amazon_prime_uk" => {
            Some("Prime Video UK")
        }
        "now_tv" | "now" => Some("NOW"),
        "paramount_plus" | "paramount_plus_uk" | "paramount" => Some("Paramount+"),
        "hbo_max" | "max" => Some("HBO Max"),
        "discovery_plus" | "discovery" => Some("Discovery+"),
        "uktv_play" | "u" => Some("UKTV Play"),
        "mgm_plus" | "mgm" => Some("MGM+"),
        _ => None,
    }
}

/// Returns true if the given provider ID is an identifier for a curated UK provider.
pub fn is_curated_uk_provider_id(id: &str) -> bool {
    matches!(
        id,
        "bbc_iplayer"
            | "itvx"
            | "channel4"
            | "channel_4"
            | "channel5"
            | "channel_5"
            | "sky_tv"
            | "sky"
            | "netflix_uk"
            | "netflix"
            | "disney_plus_uk"
            | "disney_plus"
            | "apple_tv_plus"
            | "apple_tv"
            | "prime_video_uk"
            | "prime_video"
            | "now_tv"
            | "now"
            | "paramount_plus"
            | "paramount"
            | "uktv_play"
            | "hbo_max"
            | "max"
            | "discovery_plus"
            | "mgm_plus"
    )
}

/// Returns true if the given provider ID represents a UK free-to-air broadcaster or catch-up service.
pub fn is_uk_free_to_air_provider(id: &str) -> bool {
    let clean = id.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    matches!(
        clean.as_str(),
        "bbc_iplayer"
            | "bbc"
            | "itvx"
            | "itv"
            | "stv"
            | "channel4"
            | "channel_4"
            | "channel5"
            | "channel_5"
            | "5"
            | "my5"
            | "uktv_play"
            | "u"
    )
}

/// Returns all equivalent provider IDs in the same canonical UK provider family.
pub fn provider_id_aliases(clean: &str) -> &'static [&'static str] {
    match clean {
        "now" | "now_tv" => &["now", "now_tv"],
        "netflix" | "netflix_uk" => &["netflix", "netflix_uk"],
        "prime_video" | "prime_video_uk" | "amazon_prime" | "amazon_prime_uk" => &[
            "prime_video",
            "prime_video_uk",
            "amazon_prime",
            "amazon_prime_uk",
        ],
        "disney_plus" | "disney_plus_uk" => &["disney_plus", "disney_plus_uk"],
        "apple_tv" | "apple_tv_plus" => &["apple_tv", "apple_tv_plus"],
        "paramount_plus" | "paramount_plus_uk" | "paramount" => {
            &["paramount_plus", "paramount_plus_uk", "paramount"]
        }
        "channel4" | "channel_4" => &["channel4", "channel_4"],
        "channel5" | "channel_5" | "5" | "my5" => &["channel5", "channel_5", "5", "my5"],
        "sky" | "sky_tv" => &["sky", "sky_tv"],
        "hbo_max" | "max" => &["hbo_max", "max"],
        "mgm_plus" | "mgm" => &["mgm_plus", "mgm"],
        "uktv_play" | "u" => &["uktv_play", "u"],
        "discovery_plus" | "discovery" => &["discovery_plus", "discovery"],
        _ => &[],
    }
}

/// Checks whether a provider ID matches any enabled provider in the user's subscriptions,
/// handling common canonical ID aliases (e.g. `now` vs `now_tv`, `netflix` vs `netflix_uk`, `5` vs `channel5`).
pub fn matches_subscription(
    provider_id: &str,
    subscriptions: &std::collections::HashSet<String>,
) -> bool {
    let clean = provider_id
        .trim()
        .to_ascii_lowercase()
        .replace(['-', ' '], "_");
    if subscriptions.contains(&clean) {
        return true;
    }
    provider_id_aliases(&clean)
        .iter()
        .any(|alias| subscriptions.contains(*alias))
}

/// Returns true if the provider ID represents a UK Sky / NOW OTT or pay-TV platform.
pub fn is_uk_ott_sky_provider(id: &str) -> bool {
    let clean = id.trim().to_ascii_lowercase().replace(['-', ' '], "_");
    matches!(
        clean.as_str(),
        "now_tv" | "now" | "now_entertainment" | "sky_tv" | "sky" | "sky_go"
    )
}

/// Checks whether a linear UK channel provider matches the user's subscriptions,
/// treating Sky linear channels (`sky_tv` / `sky`) as covered when `now_tv` is enabled.
pub fn matches_sky_linear_subscription(
    provider_id: &str,
    subscriptions: &std::collections::HashSet<String>,
) -> bool {
    if matches_subscription(provider_id, subscriptions) {
        return true;
    }
    let clean = provider_id
        .trim()
        .to_ascii_lowercase()
        .replace(['-', ' '], "_");
    matches!(clean.as_str(), "sky_tv" | "sky" | "sky_go")
        && matches_subscription("now_tv", subscriptions)
}

/// Checks whether a Sky/NOW UK provider matches the user's subscriptions in either direction:
/// a `sky_tv` subscriber also matches `now_tv` drops, and a `now_tv` subscriber also matches `sky_tv`.
pub fn matches_sky_or_now_subscription(
    provider_id: &str,
    subscriptions: &std::collections::HashSet<String>,
) -> bool {
    if matches_subscription(provider_id, subscriptions) {
        return true;
    }
    is_uk_ott_sky_provider(provider_id)
        && (matches_subscription("sky_tv", subscriptions)
            || matches_subscription("now_tv", subscriptions))
}

/// Formats a concise UK streaming label from a list of matched Sky/NOW provider IDs.
pub fn format_uk_streaming_label(providers: &[String]) -> String {
    let mut has_now = false;
    let mut has_sky = false;
    for p in providers {
        let clean = p.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match clean.as_str() {
            "now_tv" | "now" | "now_entertainment" => has_now = true,
            "sky_tv" | "sky" | "sky_go" => has_sky = true,
            _ => {}
        }
    }
    match (has_now, has_sky) {
        (true, true) => "NOW / Sky".to_string(),
        (true, false) => "NOW".to_string(),
        (false, true) => "Sky".to_string(),
        (false, false) => providers
            .first()
            .and_then(|p| canonical_provider_display_name(p).map(str::to_string))
            .or_else(|| providers.first().cloned())
            .unwrap_or_else(|| "NOW / Sky".to_string()),
    }
}

/// Returns true if the given title corresponds to a curated primary UK service.
pub fn is_curated_uk_title(title: &str) -> bool {
    matches!(
        title,
        "BBC iPlayer"
            | "ITVX"
            | "Channel 4"
            | "Channel 5"
            | "Sky TV"
            | "Netflix UK"
            | "Disney+ UK"
            | "Apple TV+"
            | "Prime Video UK"
            | "NOW"
            | "Paramount+"
            | "UKTV Play"
            | "HBO Max"
            | "Discovery+"
            | "MGM+"
    )
}

impl ProviderInfo {
    /// Returns true if this provider is a curated primary UK provider.
    pub fn is_curated_uk(&self) -> bool {
        is_curated_uk_provider_id(&self.id) || is_curated_uk_title(&self.clean_title())
    }

    /// Returns true if this provider is a channel suffix or flavour duplicate.
    pub fn is_flavour_or_channel_variant(&self) -> bool {
        if is_curated_uk_provider_id(&self.id) {
            return false;
        }
        let lower = self.name.to_lowercase();
        const SUFFIXES: &[&str] = &[
            " amazon channel",
            " apple tv channel",
            " on prime video",
            " roku channel",
            " on apple tv",
            " on amazon",
            " standard with ads",
            " basic with ads",
            " free with ads",
            " (free with ads)",
            " (with ads)",
            " ad-supported",
            " with ads",
        ];
        SUFFIXES.iter().any(|s| lower.ends_with(s))
            || self.id.ends_with("_amazon_channel")
            || self.id.ends_with("_apple_channel")
            || self.id.ends_with("_roku_channel")
    }

    /// Returns the cleaned display title for this provider (e.g. "Paramount Plus" -> "Paramount+").
    pub fn clean_title(&self) -> String {
        let name = self.name.trim();
        let lower = name.to_ascii_lowercase();
        match lower.as_str() {
            "paramount plus" | "paramount+" | "paramount" => return "Paramount+".to_string(),
            "bbc iplayer" | "bbc iplayer hd" => return "BBC iPlayer".to_string(),
            "itvx" | "itv hub" => return "ITVX".to_string(),
            "channel 4" | "channel4" | "all 4" | "all4" => return "Channel 4".to_string(),
            "channel 5" | "channel5" | "my5" | "my 5" => return "Channel 5".to_string(),
            "sky tv" | "sky go" | "sky" => return "Sky TV".to_string(),
            "now" | "now tv" => return "NOW".to_string(),
            "netflix" | "netflix uk" => return "Netflix UK".to_string(),
            "disney+" | "disney plus" | "disney+ uk" => return "Disney+ UK".to_string(),
            "apple tv+" | "apple tv plus" | "apple tv" => return "Apple TV+".to_string(),
            "amazon prime video" | "prime video" | "prime video uk" | "amazon prime" => {
                return "Prime Video UK".to_string();
            }
            "mgm plus" | "mgm+" => return "MGM+".to_string(),
            "hbo max" | "max" => return "HBO Max".to_string(),
            "discovery+" | "discovery plus" => return "Discovery+".to_string(),
            "uktv play" | "u" => return "UKTV Play".to_string(),
            _ => {}
        }

        match self.id.as_str() {
            "paramount_plus" | "paramount" => return "Paramount+".to_string(),
            "bbc_iplayer" => return "BBC iPlayer".to_string(),
            "itvx" => return "ITVX".to_string(),
            "channel4" | "channel_4" => return "Channel 4".to_string(),
            "channel5" | "channel_5" => return "Channel 5".to_string(),
            "sky_tv" | "sky" => return "Sky TV".to_string(),
            "now_tv" | "now" => return "NOW".to_string(),
            "netflix_uk" | "netflix" => return "Netflix UK".to_string(),
            "disney_plus_uk" | "disney_plus" => return "Disney+ UK".to_string(),
            "apple_tv_plus" | "apple_tv" => return "Apple TV+".to_string(),
            "prime_video_uk" | "prime_video" => return "Prime Video UK".to_string(),
            "mgm_plus" | "mgm" => return "MGM+".to_string(),
            "hbo_max" | "max" => return "HBO Max".to_string(),
            "discovery_plus" | "discovery" => return "Discovery+".to_string(),
            "uktv_play" | "u" => return "UKTV Play".to_string(),
            _ => {}
        }

        const AD_SUFFIXES: &[&str] = &[
            " standard with ads",
            " basic with ads",
            " free with ads",
            " (free with ads)",
            " (with ads)",
            " ad-supported",
            " with ads",
        ];
        for suffix in AD_SUFFIXES {
            if lower.ends_with(suffix) {
                let stripped = lower[..lower.len() - suffix.len()].trim();
                match stripped {
                    "paramount plus" | "paramount+" | "paramount" => {
                        return "Paramount+".to_string()
                    }
                    "bbc iplayer" | "bbc iplayer hd" => return "BBC iPlayer".to_string(),
                    "itvx" | "itv hub" => return "ITVX".to_string(),
                    "channel 4" | "channel4" | "all 4" | "all4" => return "Channel 4".to_string(),
                    "channel 5" | "channel5" | "my5" | "my 5" => return "Channel 5".to_string(),
                    "sky tv" | "sky go" | "sky" => return "Sky TV".to_string(),
                    "now" | "now tv" => return "NOW".to_string(),
                    "netflix" | "netflix uk" => return "Netflix UK".to_string(),
                    "disney+" | "disney plus" | "disney+ uk" => return "Disney+ UK".to_string(),
                    "apple tv+" | "apple tv plus" | "apple tv" => return "Apple TV+".to_string(),
                    "amazon prime video" | "prime video" | "prime video uk" | "amazon prime" => {
                        return "Prime Video UK".to_string();
                    }
                    _ => {}
                }
            }
        }

        name.to_string()
    }

    /// Returns true if this provider is a canonical UK provider (< 50 priority and no channel clutter).
    pub fn is_canonical(&self) -> bool {
        !self.is_flavour_or_channel_variant()
            && (self.is_curated_uk() || self.display_priority < 50)
    }
}

/// Request payload to update enabled provider subscriptions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SubscriptionUpdateRequest {
    pub enabled_provider_ids: Vec<String>,
}

/// Schedule item representing a UK TV broadcast or streaming drop.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScheduleItem {
    pub id: String,
    pub show_title: String,
    pub episode_title: String,
    pub season_number: u32,
    pub episode_number: u32,
    pub air_date: String,
    pub air_time: String,
    pub provider_id: String,
    pub provider_name: String,
    pub is_free_to_air: bool,
    pub deep_link: Option<String>,
    pub poster_url: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub network_name: Option<String>,
    #[serde(default)]
    pub show_id: Option<String>,
}

impl ScheduleItem {
    /// Returns the non-empty linear broadcast channel name if available.
    pub fn channel_name(&self) -> Option<&str> {
        self.network_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
    }

    /// Returns the primary badge display label: exact linear broadcast channel if present,
    /// or streaming provider name as fallback.
    pub fn display_badge_name(&self) -> &str {
        self.channel_name().unwrap_or(&self.provider_name)
    }

    /// Returns whether this schedule item represents a linear broadcast channel drop.
    pub fn is_linear_channel(&self) -> bool {
        self.channel_name().is_some()
    }
}

/// Search result for a TV show from the local FTS5 catalog.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ShowSearchResult {
    pub id: String,
    pub title: String,
    pub release_year: Option<u32>,
    pub overview: Option<String>,
    pub poster_url: Option<String>,
    pub provider_ids: Vec<String>,
    #[serde(default)]
    pub popularity: Option<f64>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub tvdb_id: Option<String>,
}

/// Statistics about the local show catalog.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogStats {
    pub total_shows: u64,
    #[serde(default)]
    pub detailed_shows: u64,
    pub last_synced_at: Option<String>,
    #[serde(default)]
    pub cached_images: u64,
    #[serde(default)]
    pub total_images: u64,
    #[serde(default)]
    pub shows_with_episodes: u64,
    #[serde(default)]
    pub pending_updates: u64,
}

/// Outcome of a catalog synchronization run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SyncOutcome {
    Success,
    PartialFailure(String),
    Failed(String),
}

/// Synchronization metadata for the catalog store.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogSyncMetadata {
    pub last_synced_at: String,
    pub outcome: SyncOutcome,
    pub total_synced: u64,
}

/// Telemetry status for an asynchronous background worker pipeline.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkerStatus {
    pub name: String,
    pub state: String,
    pub processed_count: u64,
    pub error_count: u64,
    pub is_throttled: bool,
}

/// Combined catalog status response payload.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CatalogStatusResponse {
    pub total_shows: u64,
    pub last_synced_at: Option<String>,
    pub sync_metadata: Option<CatalogSyncMetadata>,
    pub stats: CatalogStats,
    #[serde(default)]
    pub is_syncing: bool,
    #[serde(default)]
    pub pending_updates: u64,
    #[serde(default)]
    pub workers: Vec<WorkerStatus>,
}

/// Unified system status response payload combining health, catalog stats, and watchlist state.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SystemStatusResponse {
    pub health: HealthResponse,
    pub catalog: CatalogStatusResponse,
    pub watchlist_show_ids: Vec<String>,
}

/// Response payload for catalog sync request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncResponse {
    pub status: String,
    pub outcome: SyncOutcome,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schedule_item_linear_channel_present() {
        let item = ScheduleItem {
            network_name: Some("BBC One".into()),
            provider_name: "BBC iPlayer".into(),
            ..Default::default()
        };
        assert_eq!(item.channel_name(), Some("BBC One"));
        assert_eq!(item.display_badge_name(), "BBC One");
        assert!(item.is_linear_channel());
    }

    #[test]
    fn test_schedule_item_linear_channel_none_falls_back_to_provider() {
        let item = ScheduleItem {
            network_name: None,
            provider_name: "Netflix".into(),
            ..Default::default()
        };
        assert_eq!(item.channel_name(), None);
        assert_eq!(item.display_badge_name(), "Netflix");
        assert!(!item.is_linear_channel());
    }

    #[test]
    fn test_schedule_item_linear_channel_empty_or_whitespace_falls_back() {
        let empty = ScheduleItem {
            network_name: Some("".into()),
            provider_name: "Prime Video".into(),
            ..Default::default()
        };
        assert_eq!(empty.channel_name(), None);
        assert_eq!(empty.display_badge_name(), "Prime Video");
        assert!(!empty.is_linear_channel());

        let whitespace = ScheduleItem {
            network_name: Some("   \t\n ".into()),
            provider_name: "Apple TV+".into(),
            ..Default::default()
        };
        assert_eq!(whitespace.channel_name(), None);
        assert_eq!(whitespace.display_badge_name(), "Apple TV+");
        assert!(!whitespace.is_linear_channel());
    }

    #[test]
    fn test_infer_uk_provider_from_network() {
        assert_eq!(
            infer_uk_provider_from_network("Netflix", Some("GB")),
            Some("netflix_uk")
        );
        assert_eq!(
            infer_uk_provider_from_network("Prime Video", Some("US")),
            Some("prime_video_uk")
        );
        assert_eq!(
            infer_uk_provider_from_network("Apple TV+", Some("US")),
            Some("apple_tv_plus")
        );
        assert_eq!(
            infer_uk_provider_from_network("BBC One", Some("GB")),
            Some("bbc_iplayer")
        );
        assert_eq!(
            infer_uk_provider_from_network("CBC Television", Some("CA")),
            None
        );
        assert_eq!(
            infer_uk_provider_from_network("HBO", Some("US")),
            Some("hbo_max")
        );
        assert_eq!(
            infer_uk_provider_from_network("Hulu", Some("US")),
            Some("disney_plus_uk")
        );
        assert_eq!(canonical_provider_display_name("hbo_max"), Some("HBO Max"));
        assert_eq!(infer_uk_provider_from_network("NBC", Some("US")), None);
    }

    #[test]
    fn test_is_global_svod_network() {
        assert!(is_global_svod_network("Netflix"));
        assert!(is_global_svod_network("Prime Video"));
        assert!(is_global_svod_network("Apple TV+"));
        assert!(is_global_svod_network("Disney+"));
        assert!(is_global_svod_network("Hulu"));
        assert!(is_global_svod_network("Paramount+"));
        assert!(is_global_svod_network("Paramount Plus"));
        assert!(is_global_svod_network("HBO Max"));
        assert!(is_global_svod_network("HBO"));
        assert!(!is_global_svod_network("CBC Television"));
        assert!(!is_global_svod_network("NBC"));
        assert!(!is_global_svod_network("BBC One"));
    }

    #[test]
    fn test_is_uk_domestic_network() {
        assert!(is_uk_domestic_network("BBC One"));
        assert!(is_uk_domestic_network("BBC Three"));
        assert!(is_uk_domestic_network("ITV1"));
        assert!(is_uk_domestic_network("STV"));
        assert!(is_uk_domestic_network("Channel 4"));
        assert!(is_uk_domestic_network("E4"));
        assert!(is_uk_domestic_network("Channel 5"));
        assert!(is_uk_domestic_network("Sky Atlantic"));
        assert!(is_uk_domestic_network("U&Alibi"));
        assert!(!is_uk_domestic_network("CBC Television"));
        assert!(!is_uk_domestic_network("ABC"));
        assert!(!is_uk_domestic_network("HBO"));
    }

    #[test]
    fn test_matches_subscription_aliases() {
        let mut subs = std::collections::HashSet::new();
        subs.insert("5".into());
        subs.insert("paramount_plus".into());
        subs.insert("sky_tv".into());

        assert!(matches_subscription("channel5", &subs));
        assert!(matches_subscription("channel_5", &subs));
        assert!(matches_subscription("my5", &subs));
        assert!(matches_subscription("paramount_plus_uk", &subs));
        assert!(matches_subscription("paramount", &subs));
        assert!(matches_subscription("sky", &subs));
        assert!(!matches_subscription("netflix_uk", &subs));
    }

    #[test]
    fn test_matches_sky_or_now_subscription() {
        let sky_only: std::collections::HashSet<String> = ["sky_tv".into()].into_iter().collect();
        assert!(matches_sky_or_now_subscription("now_tv", &sky_only));
        assert!(matches_sky_or_now_subscription("now", &sky_only));
        assert!(matches_sky_or_now_subscription("sky_tv", &sky_only));
        assert!(!matches_sky_or_now_subscription(
            "disney_plus_uk",
            &sky_only
        ));

        let now_only: std::collections::HashSet<String> = ["now_tv".into()].into_iter().collect();
        assert!(matches_sky_or_now_subscription("sky_tv", &now_only));
        assert!(matches_sky_or_now_subscription("sky", &now_only));
        assert!(matches_sky_or_now_subscription("now_tv", &now_only));

        let netflix_only: std::collections::HashSet<String> =
            ["netflix_uk".into()].into_iter().collect();
        assert!(!matches_sky_or_now_subscription("now_tv", &netflix_only));
        assert!(!matches_sky_or_now_subscription("sky_tv", &netflix_only));
    }

    #[test]
    fn test_mgm_plus_uktv_u_and_fta_helpers() {
        assert!(is_global_svod_network("MGM+"));
        assert!(is_global_svod_provider("mgm_plus"));
        assert_eq!(
            infer_uk_provider_from_network("MGM+", Some("US")),
            Some("mgm_plus")
        );
        assert_eq!(
            infer_uk_provider_from_network("U", Some("GB")),
            Some("uktv_play")
        );
        assert_eq!(
            infer_uk_provider_from_network("FX", Some("US")),
            Some("disney_plus_uk")
        );
        assert_eq!(
            infer_uk_provider_from_network("FXX", Some("US")),
            Some("disney_plus_uk")
        );
        assert_eq!(
            infer_uk_provider_from_network("National Geographic", Some("US")),
            Some("disney_plus_uk")
        );
        assert_eq!(
            infer_uk_provider_from_network("Nat Geo", Some("US")),
            Some("disney_plus_uk")
        );
        assert!(is_global_svod_network("FX"));
        assert!(is_global_svod_network("National Geographic"));
        assert!(is_uk_domestic_network("U"));
        assert!(is_curated_uk_provider_id("uktv_play"));
        assert!(is_curated_uk_provider_id("hbo_max"));
        assert!(is_curated_uk_provider_id("discovery_plus"));
        assert!(is_curated_uk_provider_id("mgm_plus"));
        assert!(is_uk_free_to_air_provider("bbc_iplayer"));
        assert!(is_uk_free_to_air_provider("uktv_play"));
        assert!(!is_uk_free_to_air_provider("mgm_plus"));
        assert!(!is_uk_free_to_air_provider("sky_tv"));
    }
}
