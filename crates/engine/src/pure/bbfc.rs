use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Official UK BBFC age classifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BbfcRating {
    #[serde(rename = "U")]
    U,
    #[serde(rename = "PG")]
    Pg,
    #[serde(rename = "12")]
    Twelve,
    #[serde(rename = "15")]
    Fifteen,
    #[serde(rename = "18")]
    Eighteen,
}

impl BbfcRating {
    /// Parses a raw certification string into an official `BbfcRating` if it matches
    /// a valid UK BBFC classification (`U`, `PG`, `12`, `15`, `18`).
    pub fn parse(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_uppercase();
        match normalized.as_str() {
            "U" | "UC" => Some(Self::U),
            "PG" => Some(Self::Pg),
            "12" | "12A" => Some(Self::Twelve),
            "15" => Some(Self::Fifteen),
            "18" | "R18" => Some(Self::Eighteen),
            _ => None,
        }
    }

    /// Returns the canonical BBFC classification string (`"U"`, `"PG"`, `"12"`, `"15"`, or `"18"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::U => "U",
            Self::Pg => "PG",
            Self::Twelve => "12",
            Self::Fifteen => "15",
            Self::Eighteen => "18",
        }
    }
}

impl std::fmt::Display for BbfcRating {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Parses and validates the UK BBFC certification rating from a TMDB content rating payload.
///
/// Accepts either a full TMDB show JSON object (with `"content_ratings": { "results": [...] }`),
/// a `content_ratings` object (`{ "results": [...] }`), or a direct JSON array of rating entries.
/// Returns `Some(String)` with the canonical BBFC rating (`"U"`, `"PG"`, `"12"`, `"15"`, `"18"`)
/// if a valid `"GB"` certification is present, or `None` otherwise.
pub fn parse_bbfc_rating(payload: &Value) -> Option<String> {
    extract_bbfc_rating(payload).map(|r| r.as_str().to_string())
}

/// Parses and validates the UK BBFC certification enum from a TMDB content rating payload.
pub fn extract_bbfc_rating(payload: &Value) -> Option<BbfcRating> {
    let results = payload
        .get("content_ratings")
        .and_then(|cr| cr.get("results"))
        .and_then(|r| r.as_array())
        .or_else(|| payload.get("results").and_then(|r| r.as_array()))
        .or_else(|| payload.as_array())?;

    for entry in results {
        let Some(country) = entry
            .get("iso_3166_1")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
        else {
            continue;
        };
        if country.eq_ignore_ascii_case("GB") {
            if let Some(raw_rating) = entry.get("rating").and_then(|v| v.as_str()) {
                if let Some(bbfc) = BbfcRating::parse(raw_rating) {
                    return Some(bbfc);
                }
            }
        }
    }

    None
}
