/// Pure canonical provider representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalProvider {
    pub slug: String,
    pub name: String,
    pub icon_slug: Option<String>,
}

/// Normalizer for streaming watch providers and broadcast networks.
pub struct ProviderNormalizer;

impl ProviderNormalizer {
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
        if cleaned.is_empty() {
            return None;
        }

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
        let channel_suffixes = [
            " Amazon Channel",
            " Apple TV Channel",
            " Roku Channel",
            " on Amazon",
            " on Apple TV",
        ];

        let tier_suffixes = [
            " Basic with Ads",
            " Standard with Ads",
            " with Ads",
            " With Ads",
            " (with Ads)",
            " (with ads)",
            " Ad-Supported",
            " ad-supported",
            " Premium",
            " HD",
            " 4K",
        ];

        let mut current = name.trim().to_string();
        let mut stripped = true;

        while stripped {
            stripped = false;

            for suffix in channel_suffixes {
                if current.ends_with(suffix) {
                    let new_len = current.len() - suffix.len();
                    current.truncate(new_len);
                    current = current.trim().to_string();
                    stripped = true;
                    break;
                }
            }

            if stripped {
                continue;
            }

            for suffix in tier_suffixes {
                if current.ends_with(suffix) {
                    let new_len = current.len() - suffix.len();
                    current.truncate(new_len);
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
        match lower.as_str() {
            "paramount+" | "paramount plus" | "paramount" => Some(CanonicalProvider {
                slug: "paramount_plus".to_string(),
                name: "Paramount+".to_string(),
                icon_slug: Some("paramount_plus".to_string()),
            }),
            "bbc iplayer" | "bbc iplayer hd" => Some(CanonicalProvider {
                slug: "bbc_iplayer".to_string(),
                name: "BBC iPlayer".to_string(),
                icon_slug: Some("bbc_iplayer".to_string()),
            }),
            "itvx" | "itv hub" | "itv" => Some(CanonicalProvider {
                slug: "itvx".to_string(),
                name: "ITVX".to_string(),
                icon_slug: Some("itvx".to_string()),
            }),
            "channel 4" | "channel4" | "all 4" | "all4" => Some(CanonicalProvider {
                slug: "channel4".to_string(),
                name: "Channel 4".to_string(),
                icon_slug: Some("channel4".to_string()),
            }),
            "sky tv" | "sky go" | "sky" => Some(CanonicalProvider {
                slug: "sky_tv".to_string(),
                name: "Sky TV".to_string(),
                icon_slug: Some("sky_tv".to_string()),
            }),
            "now" | "now tv" | "now tv cinema" | "now tv entertainment" => {
                Some(CanonicalProvider {
                    slug: "now_tv".to_string(),
                    name: "NOW".to_string(),
                    icon_slug: Some("now_tv".to_string()),
                })
            }
            "netflix" | "netflix uk" => Some(CanonicalProvider {
                slug: "netflix_uk".to_string(),
                name: "Netflix UK".to_string(),
                icon_slug: Some("netflix_uk".to_string()),
            }),
            "disney+" | "disney plus" | "disney+ uk" => Some(CanonicalProvider {
                slug: "disney_plus_uk".to_string(),
                name: "Disney+ UK".to_string(),
                icon_slug: Some("disney_plus_uk".to_string()),
            }),
            "apple tv+" | "apple tv plus" | "apple tv" => Some(CanonicalProvider {
                slug: "apple_tv_plus".to_string(),
                name: "Apple TV+".to_string(),
                icon_slug: Some("apple_tv_plus".to_string()),
            }),
            "amazon prime video" | "prime video" | "prime video uk" | "amazon prime" => {
                Some(CanonicalProvider {
                    slug: "prime_video_uk".to_string(),
                    name: "Prime Video UK".to_string(),
                    icon_slug: Some("prime_video_uk".to_string()),
                })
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
    }
}
