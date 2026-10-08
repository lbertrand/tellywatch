use serde::{Deserialize, Serialize};
use shared::models::ExternalProviderSource;

/// Pure canonical provider representation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalProvider {
    pub slug: String,
    pub name: String,
    pub icon_slug: Option<String>,
}

/// Raw provider variant representing an upstream provider entry (TMDB or TVmaze).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawProviderVariant {
    pub source: ExternalProviderSource,
    pub external_id: String,
    pub raw_name: String,
    pub display_priority: Option<u32>,
}

impl RawProviderVariant {
    pub fn new(
        source: ExternalProviderSource,
        external_id: impl Into<String>,
        raw_name: impl Into<String>,
        display_priority: Option<u32>,
    ) -> Self {
        Self {
            source,
            external_id: external_id.into(),
            raw_name: raw_name.into(),
            display_priority,
        }
    }

    pub fn tmdb(
        external_id: impl Into<String>,
        raw_name: impl Into<String>,
        display_priority: Option<u32>,
    ) -> Self {
        Self::new(
            ExternalProviderSource::Tmdb,
            external_id,
            raw_name,
            display_priority,
        )
    }

    pub fn tvmaze(
        external_id: impl Into<String>,
        raw_name: impl Into<String>,
        display_priority: Option<u32>,
    ) -> Self {
        Self::new(
            ExternalProviderSource::TvMaze,
            external_id,
            raw_name,
            display_priority,
        )
    }
}

/// Unified provider family entity aggregating multiple raw upstream variants under a canonical slug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupedProvider {
    pub slug: String,
    pub name: String,
    pub display_priority: u32,
    pub icon_slug: Option<String>,
    pub raw_variants: Vec<RawProviderVariant>,
}

/// Normalizer for streaming watch providers and broadcast networks.
pub struct ProviderNormalizer;

impl ProviderNormalizer {
    /// Groups raw TMDB providers into canonical families, aggregating display priority.
    pub fn group_tmdb_providers(raw_variants: &[RawProviderVariant]) -> Vec<GroupedProvider> {
        Self::group_raw_variants(raw_variants)
    }

    /// Groups raw provider variants into canonical families, calculating the minimum display priority across variants.
    /// Excludes digital purchase/rental stores and invalid/empty names.
    pub fn group_raw_variants(raw_variants: &[RawProviderVariant]) -> Vec<GroupedProvider> {
        let mut groups: Vec<GroupedProvider> = Vec::new();

        for variant in raw_variants {
            let canonical = match Self::normalize(&variant.raw_name) {
                Some(c) => c,
                None => continue,
            };

            if let Some(existing) = groups.iter_mut().find(|g| g.slug == canonical.slug) {
                existing.raw_variants.push(variant.clone());
                if let Some(priority) = variant.display_priority {
                    existing.display_priority = existing.display_priority.min(priority);
                }
            } else {
                let initial_priority = variant.display_priority.unwrap_or(999);
                groups.push(GroupedProvider {
                    slug: canonical.slug,
                    name: canonical.name,
                    display_priority: initial_priority,
                    icon_slug: canonical.icon_slug,
                    raw_variants: vec![variant.clone()],
                });
            }
        }

        groups
    }
    /// Normalizes a raw provider name into a deterministic canonical provider representation.
    /// Returns `None` if the provider is a digital purchase/rental store or empty.
    pub fn normalize(raw_name: &str) -> Option<CanonicalProvider> {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            return None;
        }

        if Self::is_digital_purchase_store(trimmed) {
            return None;
        }

        let cleaned = Self::strip_suffixes(trimmed);

        if let Some(canonical) = Self::canonical_uk_mapping(&cleaned) {
            return Some(canonical);
        }

        let slug = Self::derive_slug(&cleaned);
        if slug.is_empty() {
            return None;
        }

        let icon_slug = Some(slug.clone());
        Some(CanonicalProvider {
            slug,
            name: cleaned,
            icon_slug,
        })
    }

    /// Derives a deterministic slug from a provider name.
    pub fn derive_slug(name: &str) -> String {
        let mut result = String::with_capacity(name.len() + 8);
        for ch in name.chars() {
            match ch {
                '+' => result.push_str("_plus_"),
                '&' => result.push_str("_and_"),
                c if c.is_ascii_alphanumeric() => result.push(c.to_ascii_lowercase()),
                _ => result.push('_'),
            }
        }

        // Collapse multiple underscores and trim
        let mut collapsed = String::with_capacity(result.len());
        let mut prev_underscore = true; // trims leading underscores
        for ch in result.chars() {
            if ch == '_' {
                if !prev_underscore {
                    collapsed.push('_');
                    prev_underscore = true;
                }
            } else {
                collapsed.push(ch);
                prev_underscore = false;
            }
        }

        if collapsed.ends_with('_') {
            collapsed.pop();
        }

        collapsed
    }

    fn is_digital_purchase_store(name: &str) -> bool {
        let lower = name.to_ascii_lowercase();

        if lower.ends_with(" store")
            || lower.contains(" store ")
            || lower == "store"
            || lower.contains(" buy")
            || lower.contains(" rent")
        {
            return true;
        }

        matches!(
            lower.as_str(),
            "google play movies"
                | "google play"
                | "apple itunes"
                | "itunes"
                | "rakuten tv"
                | "chili"
                | "curzon home cinema"
                | "microsoft store"
                | "sky store"
        )
    }

    fn strip_suffixes(name: &str) -> String {
        const CHANNEL_SUFFIXES: &[&str] = &[
            " Apple TV Channel",
            " Amazon Channel",
            " on Prime Video",
            " Roku Channel",
            " on Apple TV",
            " on Amazon",
        ];

        const TIER_SUFFIXES: &[&str] = &[
            " Standard with Ads",
            " standard with ads",
            " Basic with Ads",
            " basic with ads",
            " free with ads",
            " Free with Ads",
            " (free with ads)",
            " (Free with Ads)",
            " (with Ads)",
            " (with ads)",
            " Ad-Supported",
            " ad-supported",
            " with Ads",
            " with ads",
            " With Ads",
            " Premium",
            " premium",
            " HD",
            " hd",
            " 4K",
            " 4k",
        ];

        let mut current = name.trim().to_string();
        let mut stripped = true;

        while stripped {
            stripped = false;

            for suffix in CHANNEL_SUFFIXES {
                if current.ends_with(suffix) {
                    current.truncate(current.len() - suffix.len());
                    current = current.trim().to_string();
                    stripped = true;
                    break;
                }
            }

            if stripped {
                continue;
            }

            for suffix in TIER_SUFFIXES {
                if current.ends_with(suffix) {
                    current.truncate(current.len() - suffix.len());
                    current = current.trim().to_string();
                    stripped = true;
                    break;
                }
            }
        }

        current
    }

    fn canonical_uk_mapping(name: &str) -> Option<CanonicalProvider> {
        let lower = name.to_ascii_lowercase();
        let c = |slug: &str, name: &str| {
            Some(CanonicalProvider {
                slug: slug.to_string(),
                name: name.to_string(),
                icon_slug: Some(slug.to_string()),
            })
        };
        match lower.as_str() {
            "paramount+" | "paramount plus" | "paramount" => c("paramount_plus", "Paramount+"),
            "bbc iplayer" | "bbc iplayer hd" => c("bbc_iplayer", "BBC iPlayer"),
            "itvx" | "itv hub" | "itv" => c("itvx", "ITVX"),
            "channel 4" | "channel4" | "all 4" | "all4" => c("channel4", "Channel 4"),
            "sky tv" | "sky go" | "sky" => c("sky_tv", "Sky TV"),
            "now" | "now tv" | "now tv cinema" | "now tv entertainment" => c("now_tv", "NOW"),
            "netflix" | "netflix uk" => c("netflix_uk", "Netflix UK"),
            "disney+" | "disney plus" | "disney+ uk" => c("disney_plus_uk", "Disney+ UK"),
            "apple tv+" | "apple tv plus" | "apple tv" => c("apple_tv_plus", "Apple TV+"),
            "amazon prime video" | "prime video" | "prime video uk" | "amazon prime" => {
                c("prime_video_uk", "Prime Video UK")
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_provider_normalizer_digital_purchase_stores_excluded() {
        assert_eq!(ProviderNormalizer::normalize("Apple TV Store"), None);
        assert_eq!(ProviderNormalizer::normalize("Sky Store"), None);
        assert_eq!(ProviderNormalizer::normalize("Google Play Movies"), None);
        assert_eq!(ProviderNormalizer::normalize("Google Play"), None);
        assert_eq!(ProviderNormalizer::normalize("YouTube Buy"), None);
        assert_eq!(ProviderNormalizer::normalize("Rakuten TV"), None);
        assert_eq!(ProviderNormalizer::normalize("Microsoft Store"), None);
        assert_eq!(ProviderNormalizer::normalize("   "), None);
        assert_eq!(ProviderNormalizer::normalize(""), None);
        assert_eq!(ProviderNormalizer::normalize("---"), None);
    }

    #[test]
    fn test_provider_normalizer_channel_suffixes_and_plan_tiers_stripped() {
        let p1 = ProviderNormalizer::normalize("Paramount+ Amazon Channel").unwrap();
        assert_eq!(p1.slug, "paramount_plus");
        assert_eq!(p1.name, "Paramount+");

        let p2 = ProviderNormalizer::normalize("Netflix Basic with Ads").unwrap();
        assert_eq!(p2.slug, "netflix_uk");
        assert_eq!(p2.name, "Netflix UK");

        let p3 = ProviderNormalizer::normalize("Disney+ Standard with Ads").unwrap();
        assert_eq!(p3.slug, "disney_plus_uk");
        assert_eq!(p3.name, "Disney+ UK");

        let p4 = ProviderNormalizer::normalize("Starz Apple TV Channel").unwrap();
        assert_eq!(p4.slug, "starz");
        assert_eq!(p4.name, "Starz");

        let p5 = ProviderNormalizer::normalize("Discovery+ free with ads").unwrap();
        assert_eq!(p5.slug, "discovery_plus");
        assert_eq!(p5.name, "Discovery+");

        let p6 = ProviderNormalizer::normalize("BritBox on Prime Video").unwrap();
        assert_eq!(p6.slug, "britbox");
        assert_eq!(p6.name, "BritBox");

        let p7 = ProviderNormalizer::normalize("Discovery+ Free with Ads").unwrap();
        assert_eq!(p7.slug, "discovery_plus");
        assert_eq!(p7.name, "Discovery+");

        let p8 = ProviderNormalizer::normalize("Paramount+ Roku Channel").unwrap();
        assert_eq!(p8.slug, "paramount_plus");
        assert_eq!(p8.name, "Paramount+");
    }

    #[test]
    fn test_provider_normalizer_canonical_uk_slug_mappings() {
        let bbc = ProviderNormalizer::normalize("BBC iPlayer").unwrap();
        assert_eq!(bbc.slug, "bbc_iplayer");
        assert_eq!(bbc.name, "BBC iPlayer");

        let itvx = ProviderNormalizer::normalize("ITVX Premium").unwrap();
        assert_eq!(itvx.slug, "itvx");
        assert_eq!(itvx.name, "ITVX");

        let c4 = ProviderNormalizer::normalize("Channel 4").unwrap();
        assert_eq!(c4.slug, "channel4");
        assert_eq!(c4.name, "Channel 4");

        let sky = ProviderNormalizer::normalize("Sky Go").unwrap();
        assert_eq!(sky.slug, "sky_tv");
        assert_eq!(sky.name, "Sky TV");

        let now = ProviderNormalizer::normalize("NOW").unwrap();
        assert_eq!(now.slug, "now_tv");
        assert_eq!(now.name, "NOW");

        let prime = ProviderNormalizer::normalize("Amazon Prime Video").unwrap();
        assert_eq!(prime.slug, "prime_video_uk");
        assert_eq!(prime.name, "Prime Video UK");

        let apple = ProviderNormalizer::normalize("Apple TV+").unwrap();
        assert_eq!(apple.slug, "apple_tv_plus");
        assert_eq!(apple.name, "Apple TV+");
    }

    #[test]
    fn test_provider_normalizer_deterministic_slug_derivation() {
        let disc = ProviderNormalizer::normalize("Discovery+ Amazon Channel").unwrap();
        assert_eq!(disc.slug, "discovery_plus");
        assert_eq!(disc.name, "Discovery+");

        let britbox = ProviderNormalizer::normalize("BritBox").unwrap();
        assert_eq!(britbox.slug, "britbox");
        assert_eq!(britbox.name, "BritBox");

        let a_and_e = ProviderNormalizer::normalize("A & E").unwrap();
        assert_eq!(a_and_e.slug, "a_and_e");
    }

    #[test]
    fn test_provider_grouping_aggregates_family_and_calculates_min_priority() {
        let variants = vec![
            RawProviderVariant::tmdb("1", "Paramount Plus", Some(13)),
            RawProviderVariant::tmdb("2", "Paramount+ Amazon Channel", Some(65)),
        ];

        let groups = ProviderNormalizer::group_tmdb_providers(&variants);
        assert_eq!(groups.len(), 1);

        let group = &groups[0];
        assert_eq!(group.slug, "paramount_plus");
        assert_eq!(group.name, "Paramount+");
        assert_eq!(group.display_priority, 13);
        assert_eq!(group.icon_slug, Some("paramount_plus".to_string()));
        assert_eq!(group.raw_variants.len(), 2);
        assert_eq!(group.raw_variants[0].raw_name, "Paramount Plus");
        assert_eq!(group.raw_variants[1].raw_name, "Paramount+ Amazon Channel");
    }

    #[test]
    fn test_provider_grouping_qualifies_under_50_threshold() {
        let variants = vec![
            RawProviderVariant::tmdb("10", "Acorn TV", Some(75)),
            RawProviderVariant::tmdb("11", "Acorn TV Amazon Channel", Some(35)),
        ];

        let groups = ProviderNormalizer::group_tmdb_providers(&variants);
        assert_eq!(groups.len(), 1);

        let group = &groups[0];
        assert_eq!(group.display_priority, 35);
        assert!(group.display_priority < 50);
    }

    #[test]
    fn test_provider_grouping_excludes_digital_stores() {
        let variants = vec![
            RawProviderVariant::tmdb("100", "Apple TV Store", Some(1)),
            RawProviderVariant::tmdb("101", "Sky Store", Some(2)),
            RawProviderVariant::tmdb("102", "Paramount+", Some(20)),
        ];

        let groups = ProviderNormalizer::group_tmdb_providers(&variants);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].slug, "paramount_plus");
    }

    #[test]
    fn test_provider_grouping_handles_unmapped_providers_and_tier_stripping() {
        let variants = vec![
            RawProviderVariant::tmdb("200", "Discovery+ free with ads", Some(60)),
            RawProviderVariant::tmdb("201", "Discovery+ Amazon Channel", Some(25)),
        ];

        let groups = ProviderNormalizer::group_tmdb_providers(&variants);
        assert_eq!(groups.len(), 1);

        let group = &groups[0];
        assert_eq!(group.slug, "discovery_plus");
        assert_eq!(group.name, "Discovery+");
        assert_eq!(group.display_priority, 25);
    }

    #[test]
    fn test_provider_grouping_handles_none_priorities_and_empty_names() {
        let variants = vec![
            RawProviderVariant::tmdb("300", "", Some(10)),
            RawProviderVariant::tmdb("301", "   ", Some(10)),
            RawProviderVariant::tmdb("302", "Custom Channel", None),
            RawProviderVariant::tmdb("303", "Custom Channel on Amazon", Some(40)),
            RawProviderVariant::tmdb("304", "All None Channel", None),
            RawProviderVariant::tvmaze("305", "BBC iPlayer", Some(5)),
        ];

        let groups = ProviderNormalizer::group_tmdb_providers(&variants);
        assert_eq!(groups.len(), 3);

        let bbc = groups.iter().find(|g| g.slug == "bbc_iplayer").unwrap();
        assert_eq!(bbc.display_priority, 5);

        let custom = groups.iter().find(|g| g.slug == "custom_channel").unwrap();
        assert_eq!(custom.display_priority, 40);
        assert_eq!(custom.raw_variants.len(), 2);

        let all_none = groups
            .iter()
            .find(|g| g.slug == "all_none_channel")
            .unwrap();
        assert_eq!(all_none.display_priority, 999);
        assert_eq!(all_none.raw_variants.len(), 1);
    }
}
