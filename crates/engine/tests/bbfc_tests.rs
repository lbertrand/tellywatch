use engine::pure::bbfc::{extract_bbfc_rating, parse_bbfc_rating, BbfcRating};

#[test]
fn given_tmdb_response_with_gb_content_rating_15_when_parsed_then_bbfc_rating_is_15() {
    let payload = serde_json::json!({
        "results": [
            { "iso_3166_1": "US", "rating": "TV-MA" },
            { "iso_3166_1": "GB", "rating": "15" }
        ]
    });

    let rating = parse_bbfc_rating(&payload);
    assert_eq!(rating.as_deref(), Some("15"));
    assert_eq!(extract_bbfc_rating(&payload), Some(BbfcRating::Fifteen));
}

#[test]
fn given_show_without_gb_certification_when_parsed_then_rating_returns_none() {
    let no_gb = serde_json::json!({
        "results": [
            { "iso_3166_1": "US", "rating": "TV-14" },
            { "iso_3166_1": "DE", "rating": "16" }
        ]
    });
    assert_eq!(parse_bbfc_rating(&no_gb), None);

    let empty_results = serde_json::json!({ "results": [] });
    assert_eq!(parse_bbfc_rating(&empty_results), None);

    let missing_results = serde_json::json!({});
    assert_eq!(parse_bbfc_rating(&missing_results), None);
}

#[test]
fn given_all_official_bbfc_classifications_when_parsed_then_maps_correctly() {
    let cases = [
        ("U", BbfcRating::U, "U"),
        ("u", BbfcRating::U, "U"),
        ("UC", BbfcRating::U, "U"),
        ("PG", BbfcRating::Pg, "PG"),
        (" pg ", BbfcRating::Pg, "PG"),
        ("12", BbfcRating::Twelve, "12"),
        ("12A", BbfcRating::Twelve, "12"),
        ("12a", BbfcRating::Twelve, "12"),
        ("15", BbfcRating::Fifteen, "15"),
        ("18", BbfcRating::Eighteen, "18"),
        ("R18", BbfcRating::Eighteen, "18"),
    ];

    for (raw, expected_enum, expected_str) in cases {
        let parsed = BbfcRating::parse(raw);
        assert_eq!(parsed, Some(expected_enum), "Failed for raw={raw}");
        assert_eq!(parsed.unwrap().as_str(), expected_str);
        assert_eq!(parsed.unwrap().to_string(), expected_str);

        let full_show_payload = serde_json::json!({
            "content_ratings": {
                "results": [
                    { "iso_3166_1": "gb", "rating": raw }
                ]
            }
        });
        assert_eq!(
            parse_bbfc_rating(&full_show_payload).as_deref(),
            Some(expected_str)
        );
    }
}

#[test]
fn given_unrecognized_or_malformed_entries_when_parsed_then_skips_or_returns_none() {
    let invalid_gb = serde_json::json!({
        "results": [
            { "iso_3166_1": "GB", "rating": "NR" },
            { "iso_3166_1": "GB", "rating": "" },
            { "iso_3166_1": "GB", "rating": "TV-MA" }
        ]
    });
    assert_eq!(parse_bbfc_rating(&invalid_gb), None);

    // First entry has missing iso_3166_1 or non-string rating, second is valid GB
    let mixed_entries = serde_json::json!([
        { "rating": "15" },
        { "iso_3166_1": "GB", "rating": 15 },
        { "iso_3166_1": "GB", "rating": "UNRATED" },
        { "iso_3166_1": "GB", "rating": "12" }
    ]);
    assert_eq!(parse_bbfc_rating(&mixed_entries).as_deref(), Some("12"));
}

#[test]
fn given_rich_show_detail_dtos_when_populated_with_parsed_bbfc_rating_then_serializes_cleanly() {
    use shared::models::{NextEpisodeAirInfo, ProviderDeepLink, RichShowDetail, TrailerMetadata};

    let tmdb_payload = serde_json::json!({
        "results": [
            { "iso_3166_1": "GB", "rating": "15" }
        ]
    });

    let bbfc_rating = parse_bbfc_rating(&tmdb_payload);

    let trailer = TrailerMetadata {
        key: "dQw4w9WgXcQ".to_string(),
        site: "YouTube".to_string(),
        name: "Official Trailer".to_string(),
        official: true,
    };

    let deep_link = ProviderDeepLink {
        provider_id: "apple_tv_plus".to_string(),
        provider_name: "Apple TV+".to_string(),
        icon_slug: Some("apple_tv_plus".to_string()),
        url: "https://www.themoviedb.org/tv/113988-slow-horses/watch?locale=GB".to_string(),
    };

    let next_ep = NextEpisodeAirInfo {
        season_number: 4,
        episode_number: 2,
        name: "Footprints".to_string(),
        air_date: "2024-09-11".to_string(),
        ..Default::default()
    };

    let detail = RichShowDetail {
        id: "113988".to_string(),
        title: "Slow Horses".to_string(),
        release_year: Some(2022),
        overview: Some("British espionage drama.".to_string()),
        poster_url: Some("/api/v1/images/posters/113988.jpg".to_string()),
        backdrop_url: Some("https://image.tmdb.org/t/p/w1280/backdrop.jpg".to_string()),
        tagline: Some("Spies with nowhere left to fall.".to_string()),
        status: Some("Returning Series".to_string()),
        bbfc_rating,
        genres: vec!["Drama".to_string(), "Crime".to_string()],
        episode_run_time: Some(45),
        vote_average: Some(8.1),
        popularity: Some(145.2),
        provider_ids: vec!["apple_tv_plus".to_string()],
        provider_links: vec![deep_link.clone()],
        trailer: Some(trailer.clone()),
        next_episode_to_air: Some(next_ep.clone()),
        imdb_id: Some("tt5875444".to_string()),
        tvdb_id: Some("382328".to_string()),
        ..Default::default()
    };

    assert_eq!(detail.bbfc_rating.as_deref(), Some("15"));
    assert_eq!(detail.trailer, Some(trailer));
    assert_eq!(detail.provider_links, vec![deep_link]);
    assert_eq!(detail.next_episode_to_air, Some(next_ep));

    let serialized = serde_json::to_string(&detail).expect("Failed to serialize RichShowDetail");
    let roundtrip: RichShowDetail =
        serde_json::from_str(&serialized).expect("Failed to deserialize RichShowDetail");
    assert_eq!(roundtrip, detail);

    // Also verify minimal JSON deserialization with serde(default)
    let minimal_json = r#"{"id":"42","title":"Doctor Who"}"#;
    let minimal: RichShowDetail =
        serde_json::from_str(minimal_json).expect("Failed minimal RichShowDetail deserialize");
    assert_eq!(minimal.id, "42");
    assert_eq!(minimal.title, "Doctor Who");
    assert_eq!(minimal.bbfc_rating, None);
    assert!(minimal.genres.is_empty());
    assert!(minimal.provider_links.is_empty());
    assert_eq!(minimal.trailer, None);
    assert_eq!(minimal.next_episode_to_air, None);
}
