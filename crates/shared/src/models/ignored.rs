use serde::{Deserialize, Serialize};

/// Normalizes a show title for case- and whitespace-insensitive ignore matching.
pub fn normalize_ignored_title(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Persisted ignored-show entry returned by the engine and REST API.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IgnoredShowEntry {
    pub id: i64,
    #[serde(default)]
    pub show_id: Option<String>,
    pub normalized_title: String,
    pub title: String,
    #[serde(default)]
    pub poster_url: Option<String>,
    pub created_at: String,
}

/// Request payload for ignoring or un-ignoring a show.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct IgnoreShowRequest {
    #[serde(default)]
    pub show_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub poster_url: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_ignored_titles_and_roundtrips_serde() {
        assert_eq!(
            normalize_ignored_title("  Celebrity   Ex on the   Beach  "),
            "celebrity ex on the beach"
        );
        assert_eq!(normalize_ignored_title("   "), "");

        let req = IgnoreShowRequest {
            show_id: Some("12345".to_string()),
            title: "EastEnders".to_string(),
            poster_url: Some("https://example.com/poster.jpg".to_string()),
        };
        let json = serde_json::to_string(&req).unwrap();
        let parsed: IgnoreShowRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, req);

        let entry = IgnoredShowEntry {
            id: 42,
            show_id: Some("12345".to_string()),
            normalized_title: "eastenders".to_string(),
            title: "EastEnders".to_string(),
            poster_url: None,
            created_at: "2026-12-27T14:40:00Z".to_string(),
        };
        let entry_json = serde_json::to_string(&entry).unwrap();
        let entry_parsed: IgnoredShowEntry = serde_json::from_str(&entry_json).unwrap();
        assert_eq!(entry_parsed, entry);
    }
}
