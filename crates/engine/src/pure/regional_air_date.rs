use std::collections::HashSet;

use serde::{Deserialize, Serialize};

/// Regional air date classification status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionalAirDateStatus {
    /// Show originated in the UK; domestic release date is authoritative.
    UkOrigin,
    /// Foreign show with a verified UK broadcast or streaming schedule entry.
    UkVerified,
    /// Foreign show lacking verified UK schedule metadata.
    ForeignOriginOnly {
        origin_country: String,
        original_network: Option<String>,
    },
}

impl std::fmt::Display for RegionalAirDateStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UkOrigin => write!(f, "UK Origin"),
            Self::UkVerified => write!(f, "UK Verified"),
            Self::ForeignOriginOnly {
                origin_country,
                original_network,
            } => {
                if let Some(net) = original_network {
                    write!(f, "Foreign Origin Only ({origin_country} - {net})")
                } else {
                    write!(f, "Foreign Origin Only ({origin_country})")
                }
            }
        }
    }
}

/// Pure validator evaluating show origin country and verified UK schedule status.
pub struct RegionalAirDateValidator;

impl RegionalAirDateValidator {
    /// Evaluates show origin country and verified UK schedule presence to derive regional status.
    pub fn evaluate_regional_air_date(
        origin_country: Option<&str>,
        original_network: Option<&str>,
        has_uk_schedule: bool,
    ) -> RegionalAirDateStatus {
        evaluate_regional_air_date(origin_country, original_network, has_uk_schedule)
    }

    /// Determines whether the show's episode drops should be included in upcoming UK drops.
    pub fn is_included_in_drops(
        origin_country: Option<&str>,
        original_network: Option<&str>,
        has_uk_schedule: bool,
    ) -> bool {
        !matches!(
            Self::evaluate_regional_air_date(origin_country, original_network, has_uk_schedule),
            RegionalAirDateStatus::ForeignOriginOnly { .. }
        )
    }
}

/// Convenience standalone evaluation function.
pub fn evaluate_regional_air_date(
    origin_country: Option<&str>,
    original_network: Option<&str>,
    has_uk_schedule: bool,
) -> RegionalAirDateStatus {
    let country = origin_country.map(str::trim).filter(|c| !c.is_empty());
    let is_global_svod = original_network
        .map(shared::models::is_global_svod_network)
        .unwrap_or(false);

    match country {
        Some(c) if c.eq_ignore_ascii_case("GB") => RegionalAirDateStatus::UkOrigin,
        Some(c) => {
            if has_uk_schedule || is_global_svod {
                RegionalAirDateStatus::UkVerified
            } else {
                RegionalAirDateStatus::ForeignOriginOnly {
                    origin_country: c.to_uppercase(),
                    original_network: original_network
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(ToString::to_string),
                }
            }
        }
        None => {
            if has_uk_schedule || is_global_svod {
                RegionalAirDateStatus::UkVerified
            } else {
                RegionalAirDateStatus::UkOrigin
            }
        }
    }
}

/// Returns true when a US/foreign ABC original show has `disney_plus_uk` in `provider_ids`
/// and `disney_plus_uk` is enabled in user subscriptions, matching `ShowAvailabilityResolver`'s
/// day-and-date ABC -> Disney+ UK rule.
pub fn is_abc_disney_plus_uk_candidate(
    original_network: Option<&str>,
    provider_ids: &[String],
    enabled_providers: &HashSet<String>,
) -> bool {
    let is_abc = original_network
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .any(|seg| seg.eq_ignore_ascii_case("abc"));
    if !is_abc {
        return false;
    }

    provider_ids.iter().any(|p| {
        let clean = p.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        (clean == "disney_plus_uk" || clean == "disney_plus")
            && shared::models::matches_subscription(p, enabled_providers)
    })
}
