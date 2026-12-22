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

        lower.ends_with(" store")
            || lower.contains(" store ")
            || lower == "store"
            || lower.contains(" buy")
            || lower.contains(" rent")
            || matches!(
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
                    | "amazon video"
            )
    }

    fn strip_suffixes(name: &str) -> String {
        const CHANNEL_SUFFIXES: &[&str] = &[
            " apple tv channel",
            " amazon channel",
            " on prime video",
            " roku channel",
            " on apple tv",
            " on amazon",
        ];

        const TIER_SUFFIXES: &[&str] = &[
            " standard with ads",
            " basic with ads",
            " free with ads",
            " (free with ads)",
            " (with ads)",
            " ad-supported",
            " with ads",
            " premium",
            " hd",
            " 4k",
        ];

        let mut current = name.trim().to_string();
        let mut stripped = true;

        while stripped {
            stripped = false;
            let lower = current.to_ascii_lowercase();
            for suffix in CHANNEL_SUFFIXES.iter().chain(TIER_SUFFIXES.iter()) {
                if lower.ends_with(suffix) {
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
        let is_international_bbc = lower.contains("america")
            || lower.contains("canada")
            || lower.contains("australia")
            || lower.contains("world")
            || lower.contains("first")
            || lower.contains("earth")
            || lower.contains("lifestyle")
            || lower.contains("brit")
            || lower.contains("select")
            || lower.contains("player")
            || lower.contains("studios");
        if lower == "cbbc"
            || lower == "cbeebies"
            || ((lower == "bbc" || lower.starts_with("bbc ")) && !is_international_bbc)
        {
            return c("bbc_iplayer", "BBC iPlayer");
        }

        if lower == "sky"
            || lower.starts_with("sky ")
            || matches!(
                lower.as_str(),
                "u&alibi" | "alibi" | "u&gold" | "comedy central" | "crime & investigation"
            )
        {
            return c("sky_tv", "Sky TV");
        }

        match lower.as_str() {
            "paramount+" | "paramount plus" | "paramount" => c("paramount_plus", "Paramount+"),
            "hbo max" | "max" => c("hbo_max", "HBO Max"),
            "itvx" | "itv hub" | "itv" | "itv1" | "itv2" | "itv3" | "itv4" | "itvbe" | "citv"
            | "stv" | "stv player" => c("itvx", "ITVX"),
            "channel 4" | "channel4" | "all 4" | "all4" | "e4" | "e4 extra" | "more4" | "film4"
            | "4seven" => c("channel4", "Channel 4"),
            "5" | "channel 5" | "channel5" | "my5" | "my 5" | "5star" | "5 star" | "5usa"
            | "5 usa" | "5action" | "5 action" | "5drama" | "5 drama" | "5select" | "5 select" => {
                c("channel5", "Channel 5")
            }
            "u" | "uktv play" | "u&w" | "u&yesterday" | "u&drama" | "u&dave" | "u&eden" => {
                c("uktv_play", "UKTV Play")
            }
            "now"
            | "now tv"
            | "now tv cinema"
            | "now tv entertainment"
            | "now entertainment"
            | "now sky"
            | "now tv sky" => c("now_tv", "NOW"),
            "netflix" | "netflix uk" | "netflix kids" => c("netflix_uk", "Netflix UK"),
            "disney+"
            | "disney plus"
            | "disney+ uk"
            | "national geographic"
            | "national geographic wild"
            | "nat geo"
            | "nat geo wild" => c("disney_plus_uk", "Disney+ UK"),
            "apple tv+" | "apple tv plus" | "apple tv" => c("apple_tv_plus", "Apple TV+"),
            "amazon prime video" | "prime video" | "prime video uk" | "amazon prime"
            | "amazon mx player" | "amazon freevee" | "freevee" => {
                c("prime_video_uk", "Prime Video UK")
            }
            "acorn tv" | "acorntv" => c("acorn_tv", "Acorn TV"),
            "curiosity stream" | "curiositystream" => c("curiosity_stream", "Curiosity Stream"),
            "discovery" | "discovery+" | "discovery plus" | "quest" | "tlc" => {
                c("discovery_plus", "Discovery+")
            }
            "mgm+" | "mgm plus" => c("mgm_plus", "MGM+"),
            "justwatch tv" | "justwatch tv free" | "justwatch tv plus" => {
                c("justwatch_tv", "JustWatch TV")
            }
            "filmbox now" | "filmbox+ now" => c("filmbox_now", "FilmBox Now"),
            "arrow" | "arrow video" | "arrow tv" => c("arrow", "ARROW"),
            "true crime" => c("true_crime", "True Crime"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    mod when_normalizing_provider_names {
        use super::*;

        mod given_digital_purchase_stores {
            use super::*;

            #[test]
            fn then_stores_and_empty_names_are_excluded() {
                let stores = [
                    "Apple TV Store",
                    "Sky Store",
                    "Google Play Movies",
                    "Google Play",
                    "YouTube Buy",
                    "Rakuten TV",
                    "Microsoft Store",
                    "Amazon Video",
                    "   ",
                    "",
                    "---",
                ];
                for s in stores {
                    assert_eq!(ProviderNormalizer::normalize(s), None);
                }
            }
        }

        mod given_channel_and_tier_suffixes {
            use super::*;

            #[test]
            fn then_suffixes_are_stripped_cleanly() {
                let cases = [
                    ("Paramount+ Amazon Channel", "paramount_plus", "Paramount+"),
                    ("Netflix Basic with Ads", "netflix_uk", "Netflix UK"),
                    ("Disney+ Standard with Ads", "disney_plus_uk", "Disney+ UK"),
                    ("Starz Apple TV Channel", "starz", "Starz"),
                    ("Discovery+ free with ads", "discovery_plus", "Discovery+"),
                    ("BritBox on Prime Video", "britbox", "BritBox"),
                    ("Discovery+ Free with Ads", "discovery_plus", "Discovery+"),
                    ("Paramount+ Roku Channel", "paramount_plus", "Paramount+"),
                ];
                for (raw, expected_slug, expected_name) in cases {
                    let p = ProviderNormalizer::normalize(raw).unwrap();
                    assert_eq!(p.slug, expected_slug);
                    assert_eq!(p.name, expected_name);
                }
            }
        }

        mod given_canonical_uk_providers {
            use super::*;

            #[test]
            fn then_canonical_slugs_and_names_are_mapped() {
                let cases = [
                    ("BBC iPlayer", "bbc_iplayer", "BBC iPlayer"),
                    ("ITVX Premium", "itvx", "ITVX"),
                    ("Channel 4", "channel4", "Channel 4"),
                    ("Sky Go", "sky_tv", "Sky TV"),
                    ("Sky One", "sky_tv", "Sky TV"),
                    ("Sky Showcase", "sky_tv", "Sky TV"),
                    ("NOW", "now_tv", "NOW"),
                    ("NOW Entertainment", "now_tv", "NOW"),
                    ("Amazon Prime Video", "prime_video_uk", "Prime Video UK"),
                    ("Amazon MX Player", "prime_video_uk", "Prime Video UK"),
                    ("Amazon Freevee", "prime_video_uk", "Prime Video UK"),
                    ("Freevee", "prime_video_uk", "Prime Video UK"),
                    ("Apple TV+", "apple_tv_plus", "Apple TV+"),
                    ("5", "channel5", "Channel 5"),
                    ("Channel 5", "channel5", "Channel 5"),
                    ("5STAR", "channel5", "Channel 5"),
                    ("5Drama", "channel5", "Channel 5"),
                    ("BBC Alba", "bbc_iplayer", "BBC iPlayer"),
                    ("BBC Scotland", "bbc_iplayer", "BBC iPlayer"),
                    ("BBC News (Europe)", "bbc_iplayer", "BBC iPlayer"),
                    ("STV Player", "itvx", "ITVX"),
                    ("E4 Extra", "channel4", "Channel 4"),
                    ("Netflix Kids", "netflix_uk", "Netflix UK"),
                    ("U&alibi", "sky_tv", "Sky TV"),
                    ("U&GOLD", "sky_tv", "Sky TV"),
                    ("U&W", "uktv_play", "UKTV Play"),
                    ("U&Yesterday", "uktv_play", "UKTV Play"),
                    ("UKTV Play", "uktv_play", "UKTV Play"),
                    ("AcornTV Amazon Channel", "acorn_tv", "Acorn TV"),
                    (
                        "CuriosityStream Amazon Channel",
                        "curiosity_stream",
                        "Curiosity Stream",
                    ),
                    ("Discovery", "discovery_plus", "Discovery+"),
                ];
                for (raw, expected_slug, expected_name) in cases {
                    let p = ProviderNormalizer::normalize(raw).unwrap();
                    assert_eq!(p.slug, expected_slug);
                    assert_eq!(p.name, expected_name);
                }

                let bbc_america = ProviderNormalizer::normalize("BBC America").unwrap();
                assert_eq!(bbc_america.slug, "bbc_america");
                assert_ne!(bbc_america.slug, "bbc_iplayer");
            }
        }

        mod given_unmapped_providers {
            use super::*;

            #[test]
            fn then_slugs_are_derived_deterministically() {
                let disc = ProviderNormalizer::normalize("Discovery+ Amazon Channel").unwrap();
                assert_eq!(disc.slug, "discovery_plus");
                assert_eq!(disc.name, "Discovery+");

                let britbox = ProviderNormalizer::normalize("BritBox").unwrap();
                assert_eq!(britbox.slug, "britbox");
                assert_eq!(britbox.name, "BritBox");

                let a_and_e = ProviderNormalizer::normalize("A & E").unwrap();
                assert_eq!(a_and_e.slug, "a_and_e");
            }
        }
    }

    mod when_grouping_provider_variants {
        use super::*;

        mod given_variants_in_same_family {
            use super::*;

            #[test]
            fn then_aggregates_into_single_group_with_minimum_priority() {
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
            fn then_channel_variant_priority_qualifies_under_threshold() {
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
        }

        mod given_digital_purchase_stores {
            use super::*;

            #[test]
            fn then_stores_are_excluded_from_grouped_output() {
                let variants = vec![
                    RawProviderVariant::tmdb("100", "Apple TV Store", Some(1)),
                    RawProviderVariant::tmdb("101", "Sky Store", Some(2)),
                    RawProviderVariant::tmdb("102", "Paramount+", Some(20)),
                ];

                let groups = ProviderNormalizer::group_tmdb_providers(&variants);
                assert_eq!(groups.len(), 1);
                assert_eq!(groups[0].slug, "paramount_plus");
            }
        }

        mod given_tier_variants_and_unmapped_providers {
            use super::*;

            #[test]
            fn then_normalizes_and_aggregates_correctly() {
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
        }

        mod given_empty_names_and_none_priorities {
            use super::*;

            #[test]
            fn then_filters_empty_and_falls_back_to_default_priority() {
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

        mod given_mgm_u_and_deduplicated_niche_families {
            use super::*;

            #[test]
            fn then_groups_mgm_uktv_discovery_and_niche_duplicates_cleanly() {
                let mgm = ProviderNormalizer::normalize("MGM Plus Amazon Channel").unwrap();
                assert_eq!(mgm.slug, "mgm_plus");
                assert_eq!(mgm.name, "MGM+");

                let u = ProviderNormalizer::normalize("U").unwrap();
                assert_eq!(u.slug, "uktv_play");
                assert_eq!(u.name, "UKTV Play");

                for disc in ["Quest", "TLC"] {
                    let p = ProviderNormalizer::normalize(disc).unwrap();
                    assert_eq!(p.slug, "discovery_plus");
                    assert_eq!(p.name, "Discovery+");
                }

                for jw in ["JustWatch TV", "JustWatch TV Free", "JustWatch TV Plus"] {
                    let p = ProviderNormalizer::normalize(jw).unwrap();
                    assert_eq!(p.slug, "justwatch_tv");
                    assert_eq!(p.name, "JustWatch TV");
                }

                for fb in ["FilmBox Now", "FILMBOX+ Now Amazon Channel"] {
                    let p = ProviderNormalizer::normalize(fb).unwrap();
                    assert_eq!(p.slug, "filmbox_now");
                    assert_eq!(p.name, "FilmBox Now");
                }

                for ar in [
                    "ARROW",
                    "Arrow Video Amazon Channel",
                    "Arrow tv Amazon Channel",
                ] {
                    let p = ProviderNormalizer::normalize(ar).unwrap();
                    assert_eq!(p.slug, "arrow");
                    assert_eq!(p.name, "ARROW");
                }

                for sky_ch in ["Comedy Central", "Crime & Investigation"] {
                    let p = ProviderNormalizer::normalize(sky_ch).unwrap();
                    assert_eq!(p.slug, "sky_tv");
                    assert_eq!(p.name, "Sky TV");
                }

                let tc = ProviderNormalizer::normalize("TRUE CRIME").unwrap();
                assert_eq!(tc.slug, "true_crime");
                assert_eq!(tc.name, "True Crime");

                let ng = ProviderNormalizer::normalize("National Geographic").unwrap();
                assert_eq!(ng.slug, "disney_plus_uk");
                assert_eq!(ng.name, "Disney+ UK");
            }
        }
    }
}
