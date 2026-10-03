use shared::models::ShowSearchResult;

/// TMDB CDN base image URL.
pub const TMDB_IMAGE_BASE_URL: &str = "https://image.tmdb.org/t/p/w500";

/// Pure parser for TMDB daily export dumps (newline-delimited JSON).
pub struct DailyExportParser;

impl DailyExportParser {
    /// Parses a single newline-delimited JSON line into a `ShowSearchResult`.
    ///
    /// Skips lines that are empty, malformed, or missing a valid identifier and title.
    pub fn parse_line(line: &str) -> Option<ShowSearchResult> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let value: serde_json::Value = serde_json::from_str(trimmed).ok()?;
        let obj = value.as_object()?;

        let is_adult = obj
            .get("adult")
            .and_then(|v| match v {
                serde_json::Value::Bool(b) => Some(*b),
                serde_json::Value::String(s) => s.parse::<bool>().ok(),
                _ => None,
            })
            .unwrap_or(false);
        if is_adult {
            return None;
        }

        let id = match obj.get("id")? {
            serde_json::Value::Number(num) => num.to_string(),
            serde_json::Value::String(s) if !s.trim().is_empty() => s.trim().to_string(),
            _ => return None,
        };

        let title = obj
            .get("name")
            .or_else(|| obj.get("title"))
            .or_else(|| obj.get("original_name"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())?
            .to_string();

        let popularity = obj.get("popularity").and_then(|v| v.as_f64()).or_else(|| {
            obj.get("popularity")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<f64>().ok())
        });

        let release_year = obj
            .get("release_year")
            .and_then(|v| v.as_u64())
            .map(|y| y as u32)
            .or_else(|| {
                obj.get("first_air_date")
                    .and_then(|v| v.as_str())
                    .and_then(|d| {
                        let trimmed = d.trim();
                        if trimmed.len() >= 4 {
                            trimmed[..4].parse::<u32>().ok()
                        } else {
                            None
                        }
                    })
            });

        let overview = obj
            .get("overview")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let poster_url = obj
            .get("poster_url")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                obj.get("poster_path")
                    .and_then(|v| v.as_str())
                    .map(|p| p.trim())
                    .filter(|p| !p.is_empty())
                    .map(|p| {
                        if p.starts_with("http://") || p.starts_with("https://") {
                            p.to_string()
                        } else {
                            format!(
                                "{}{}{}",
                                TMDB_IMAGE_BASE_URL,
                                if p.starts_with('/') { "" } else { "/" },
                                p
                            )
                        }
                    })
            });

        let provider_ids = obj
            .get("provider_ids")
            .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok())
            .unwrap_or_default();

        let imdb_id = obj
            .get("imdb_id")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let tvdb_id = obj
            .get("tvdb_id")
            .and_then(|v| {
                v.as_str()
                    .map(|s| s.trim().to_string())
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            })
            .filter(|s| !s.is_empty());

        Some(ShowSearchResult {
            id,
            title,
            release_year,
            overview,
            poster_url,
            provider_ids,
            popularity,
            imdb_id,
            tvdb_id,
        })
    }

    /// Parses an entire newline-delimited JSON document into a vector of `ShowSearchResult`s.
    pub fn parse(content: &str) -> Vec<ShowSearchResult> {
        content.lines().filter_map(Self::parse_line).collect()
    }

    /// Parses newline-delimited JSON from any `BufRead` reader into a vector of `ShowSearchResult`s.
    ///
    /// Reads and processes lines sequentially without buffering the entire payload in memory.
    pub fn parse_reader<R: std::io::BufRead>(reader: R) -> Vec<ShowSearchResult> {
        reader
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| Self::parse_line(&line))
            .collect()
    }
}

/// Converts days since Unix epoch (1970-01-01) into (year, month, day) in the Gregorian calendar.
pub fn days_to_ymd(days: u64) -> (i32, u32, u32) {
    let z = days as i64 + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m, d)
}

/// Converts (year, month, day) into days since Unix epoch (1970-01-01).
pub fn ymd_to_days(y: i32, m: u32, d: u32) -> u64 {
    let y = (if m <= 2 { y - 1 } else { y }) as i64;
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = (y - era * 400) as u32;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe as i64 - 719468) as u64
}

/// Formats a Unix timestamp into TMDB export date format: `MM_DD_YYYY`.
pub fn format_date_tmdb(timestamp_secs: u64) -> String {
    let days = timestamp_secs / 86400;
    let (year, month, day) = days_to_ymd(days);
    format!("{month:02}_{day:02}_{year:04}")
}

/// Returns the timestamp exactly 24 hours prior (86,400 seconds).
pub fn yesterday_timestamp(timestamp_secs: u64) -> u64 {
    timestamp_secs.saturating_sub(86400)
}

/// Formats a Unix timestamp into standard ISO-8601 / RFC-3339 UTC string: `YYYY-MM-DDTHH:MM:SSZ`.
pub fn format_rfc3339(timestamp_secs: u64) -> String {
    let days = timestamp_secs / 86400;
    let rem_secs = timestamp_secs % 86400;
    let hours = rem_secs / 3600;
    let mins = (rem_secs % 3600) / 60;
    let secs = rem_secs % 60;
    let (year, month, day) = days_to_ymd(days);
    format!("{year:04}-{month:02}-{day:02}T{hours:02}:{mins:02}:{secs:02}Z")
}

/// Parses an RFC-3339 UTC string (`YYYY-MM-DDTHH:MM:SSZ`) or Unix timestamp string into seconds since epoch.
pub fn parse_rfc3339_to_timestamp(s: &str) -> Option<u64> {
    let trimmed = s.trim();
    if let Ok(num) = trimmed.parse::<u64>() {
        return Some(num);
    }

    if trimmed.len() < 20 {
        return None;
    }

    let year = trimmed[0..4].parse::<i32>().ok()?;
    let month = trimmed[5..7].parse::<u32>().ok()?;
    let day = trimmed[8..10].parse::<u32>().ok()?;
    let hour = trimmed[11..13].parse::<u64>().ok()?;
    let min = trimmed[14..16].parse::<u64>().ok()?;
    let sec = trimmed[17..19].parse::<u64>().ok()?;

    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }

    let days = ymd_to_days(year, month, day);
    Some(days * 86400 + hour * 3600 + min * 60 + sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_valid_json_line() {
        let json_line = r#"{"id":1399,"name":"Game of Thrones","original_name":"Game of Thrones","popularity":108.384,"first_air_date":"2011-04-17","overview":"Seven noble families fight for control of the mythical land of Westeros.","poster_path":"/u3bZgnGQ9T01sWNhyveQz0wH0Hl.jpg"}"#;
        let item = DailyExportParser::parse_line(json_line).expect("Should parse valid line");
        assert_eq!(item.id, "1399");
        assert_eq!(item.title, "Game of Thrones");
        assert_eq!(item.release_year, Some(2011));
        assert_eq!(
            item.overview.as_deref(),
            Some("Seven noble families fight for control of the mythical land of Westeros.")
        );
        assert_eq!(
            item.poster_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w500/u3bZgnGQ9T01sWNhyveQz0wH0Hl.jpg")
        );
    }

    #[test]
    fn test_parse_id_as_string_and_title_fallbacks() {
        let json_line_with_original_name = r#"{"id":"98765","original_name":"Doctor Who","release_year":2005,"poster_url":"https://custom.cdn/pic.jpg","provider_ids":["bbc_iplayer"]}"#;
        let item = DailyExportParser::parse_line(json_line_with_original_name).unwrap();
        assert_eq!(item.id, "98765");
        assert_eq!(item.title, "Doctor Who");
        assert_eq!(item.release_year, Some(2005));
        assert_eq!(
            item.poster_url.as_deref(),
            Some("https://custom.cdn/pic.jpg")
        );
        assert_eq!(item.provider_ids, vec!["bbc_iplayer"]);

        let json_line_with_title = r#"{"id":123,"title":"The Crown"}"#;
        let item2 = DailyExportParser::parse_line(json_line_with_title).unwrap();
        assert_eq!(item2.id, "123");
        assert_eq!(item2.title, "The Crown");
        assert_eq!(item2.release_year, None);
        assert_eq!(item2.overview, None);
        assert_eq!(item2.poster_url, None);
    }

    #[test]
    fn test_parse_skips_invalid_lines() {
        assert!(DailyExportParser::parse_line("").is_none());
        assert!(DailyExportParser::parse_line("   \t\n").is_none());
        assert!(DailyExportParser::parse_line("not json").is_none());
        assert!(DailyExportParser::parse_line(r#"{"name":"Missing ID"}"#).is_none());
        assert!(DailyExportParser::parse_line(r#"{"id":123}"#).is_none()); // missing name/title
        assert!(DailyExportParser::parse_line(r#"{"id":123,"name":""}"#).is_none());
    }

    #[test]
    fn test_parse_multiple_lines_in_document() {
        let content = "{\"id\":1,\"name\":\"Show A\"}\n\n{\"id\":2,\"name\":\"Show B\"}\ncorrupt\n{\"id\":3,\"name\":\"Show C\"}";
        let results = DailyExportParser::parse(content);
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].title, "Show A");
        assert_eq!(results[1].title, "Show B");
        assert_eq!(results[2].title, "Show C");
    }

    #[test]
    fn test_parse_reader_multiple_lines() {
        let content = "{\"id\":10,\"name\":\"Streamed Show A\"}\n\ncorrupt\n{\"id\":20,\"name\":\"Streamed Show B\"}";
        let cursor = std::io::Cursor::new(content.as_bytes());
        let results = DailyExportParser::parse_reader(cursor);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].id, "10");
        assert_eq!(results[0].title, "Streamed Show A");
        assert_eq!(results[1].id, "20");
        assert_eq!(results[1].title, "Streamed Show B");
    }

    #[test]
    fn test_date_formatting_and_ymd_conversion() {
        // 2026-09-16 12:00:00 UTC = 1789560000
        let ts = 1789560000;
        let formatted = format_date_tmdb(ts);
        assert_eq!(formatted, "09_16_2026");

        let y_ts = yesterday_timestamp(ts);
        let y_formatted = format_date_tmdb(y_ts);
        assert_eq!(y_formatted, "09_15_2026");

        let rfc = format_rfc3339(ts);
        assert_eq!(rfc, "2026-09-16T12:00:00Z");

        let parsed = parse_rfc3339_to_timestamp(&rfc).unwrap();
        assert_eq!(parsed, ts);
    }

    #[test]
    fn test_parse_rfc3339_unix_and_invalid() {
        assert_eq!(parse_rfc3339_to_timestamp("1789560000"), Some(1789560000));
        assert_eq!(
            parse_rfc3339_to_timestamp("2026-01-01T00:00:00Z"),
            Some(1767225600)
        );
        assert!(parse_rfc3339_to_timestamp("invalid").is_none());
        assert!(parse_rfc3339_to_timestamp("2026-99-99T00:00:00Z").is_none());
    }

    #[test]
    fn test_ymd_roundtrip_edge_dates() {
        // Epoch day 0
        let (y, m, d) = days_to_ymd(0);
        assert_eq!((y, m, d), (1970, 1, 1));
        assert_eq!(ymd_to_days(1970, 1, 1), 0);

        // Leap day 2024-02-29
        let days_leap = ymd_to_days(2024, 2, 29);
        assert_eq!(days_to_ymd(days_leap), (2024, 2, 29));
    }

    #[test]
    fn test_daily_export_parser_filters_adult_and_extracts_popularity() {
        let adult_line = r#"{"adult":true,"id":999,"name":"Adult Content Show","popularity":50.0}"#;
        assert!(DailyExportParser::parse_line(adult_line).is_none());

        let adult_str_line = r#"{"adult":"true","id":1000,"name":"Adult Show Str"}"#;
        assert!(DailyExportParser::parse_line(adult_str_line).is_none());

        let non_adult_str_line =
            r#"{"adult":"false","id":1001,"name":"Non Adult Str","popularity":"75.25"}"#;
        let parsed_str = DailyExportParser::parse_line(non_adult_str_line).expect("Should parse");
        assert_eq!(parsed_str.id, "1001");
        assert_eq!(parsed_str.popularity, Some(75.25));

        let invalid_adult_type_line =
            r#"{"adult":123,"id":1002,"name":"Invalid Adult Type","popularity":"invalid_num"}"#;
        let parsed_invalid_adult =
            DailyExportParser::parse_line(invalid_adult_type_line).expect("Should parse");
        assert_eq!(parsed_invalid_adult.id, "1002");
        assert_eq!(parsed_invalid_adult.popularity, None);

        let non_adult_line =
            r#"{"adult":false,"id":1399,"name":"Game of Thrones","popularity":108.384}"#;
        let parsed = DailyExportParser::parse_line(non_adult_line).expect("Should parse");
        assert_eq!(parsed.id, "1399");
        assert_eq!(parsed.title, "Game of Thrones");
        assert_eq!(parsed.popularity, Some(108.384));
    }

    #[test]
    fn test_parse_line_edge_cases_for_100_percent_coverage() {
        // Invalid IDs
        assert!(DailyExportParser::parse_line(r#"{"id":[],"name":"Test"}"#).is_none());
        assert!(DailyExportParser::parse_line(r#"{"id":"   ","name":"Test"}"#).is_none());

        // first_air_date edge cases
        let short_date = r#"{"id":1,"name":"Short Date","first_air_date":"20"}"#;
        assert_eq!(
            DailyExportParser::parse_line(short_date)
                .unwrap()
                .release_year,
            None
        );
        let invalid_date = r#"{"id":1,"name":"Bad Date","first_air_date":"abcd-01-01"}"#;
        assert_eq!(
            DailyExportParser::parse_line(invalid_date)
                .unwrap()
                .release_year,
            None
        );

        // poster_path variants: http://, https://, and relative without leading slash
        let http_poster = r#"{"id":1,"name":"Http","poster_path":"http://img.com/p.jpg"}"#;
        assert_eq!(
            DailyExportParser::parse_line(http_poster)
                .unwrap()
                .poster_url
                .as_deref(),
            Some("http://img.com/p.jpg")
        );
        let https_poster = r#"{"id":1,"name":"Https","poster_path":"https://img.com/p.jpg"}"#;
        assert_eq!(
            DailyExportParser::parse_line(https_poster)
                .unwrap()
                .poster_url
                .as_deref(),
            Some("https://img.com/p.jpg")
        );
        let unslashed_poster = r#"{"id":1,"name":"NoSlash","poster_path":"poster.jpg"}"#;
        assert_eq!(
            DailyExportParser::parse_line(unslashed_poster)
                .unwrap()
                .poster_url
                .as_deref(),
            Some("https://image.tmdb.org/t/p/w500/poster.jpg")
        );

        // yesterday_timestamp saturating sub
        assert_eq!(yesterday_timestamp(50), 0);

        // parse_rfc3339_to_timestamp boundary branches
        assert!(parse_rfc3339_to_timestamp("2026-00-01T00:00:00Z").is_none());
        assert!(parse_rfc3339_to_timestamp("2026-13-01T00:00:00Z").is_none());
        assert!(parse_rfc3339_to_timestamp("2026-01-00T00:00:00Z").is_none());
        assert!(parse_rfc3339_to_timestamp("2026-01-32T00:00:00Z").is_none());
        assert!(parse_rfc3339_to_timestamp("2026-01-01T24:00:00Z").is_none());
        assert!(parse_rfc3339_to_timestamp("2026-01-01T00:60:00Z").is_none());
        assert!(parse_rfc3339_to_timestamp("2026-01-01T00:00:61Z").is_none());
        assert!(parse_rfc3339_to_timestamp("2026-XX-01T00:00:00Z").is_none());
    }
}
