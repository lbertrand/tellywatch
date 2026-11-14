use shared::models::*;

mod when_serializing_health_response {
    use super::*;

    #[test]
    fn produces_expected_json_schema() {
        let response = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Connected,
            version: "1.0.0".into(),
            uptime_seconds: 42,
        };
        let json = serde_json::to_string(&response).expect("Failed to serialize HealthResponse");
        let expected =
            r#"{"status":"ok","database":"connected","version":"1.0.0","uptime_seconds":42}"#;
        assert_eq!(json, expected);
    }
}

mod when_deserializing_health_response {
    use super::*;

    #[test]
    fn reconstructs_struct_from_json() {
        let json =
            r#"{"status":"ok","database":"connected","version":"1.0.0","uptime_seconds":42}"#;
        let response: HealthResponse =
            serde_json::from_str(json).expect("Failed to deserialize HealthResponse");
        assert_eq!(
            response,
            HealthResponse {
                status: HealthStatus::Ok,
                database: DbStatus::Connected,
                version: "1.0.0".into(),
                uptime_seconds: 42,
            }
        );
    }
}

mod when_deserializing_invalid_json {
    use super::*;

    #[test]
    fn returns_serde_json_error() {
        let json = r#"{"status":"ok","database":123}"#;
        let result: Result<HealthResponse, serde_json::Error> = serde_json::from_str(json);
        match result {
            Err(error) => {
                assert!(
                    error.is_data() || error.is_syntax() || error.is_eof() || error.is_io(),
                    "Expected serde deserialization error, got: {error}"
                );
            }
            Ok(_) => panic!("Expected serde_json::Error on invalid JSON, got Ok"),
        }
    }
}

mod when_testing_health_status_serde {
    use super::*;

    #[test]
    fn covers_all_enum_variants() {
        let variants = vec![
            (HealthStatus::Ok, r#""ok""#),
            (HealthStatus::Degraded, r#""degraded""#),
            (HealthStatus::Down, r#""down""#),
        ];

        for (status, expected_json) in variants {
            let json = serde_json::to_string(&status).expect("Failed to serialize HealthStatus");
            assert_eq!(json, expected_json);

            let deserialized: HealthStatus =
                serde_json::from_str(&json).expect("Failed to deserialize HealthStatus");
            assert_eq!(deserialized, status);
        }
    }
}

mod when_testing_db_status_serde {
    use super::*;

    #[test]
    fn covers_all_enum_variants() {
        let variants = vec![
            (DbStatus::Connected, r#""connected""#),
            (DbStatus::Disconnected, r#""disconnected""#),
            (
                DbStatus::Error("connection reset".into()),
                r#"{"error":"connection reset"}"#,
            ),
        ];

        for (status, expected_json) in variants {
            let json = serde_json::to_string(&status).expect("Failed to serialize DbStatus");
            assert_eq!(json, expected_json);

            let deserialized: DbStatus =
                serde_json::from_str(&json).expect("Failed to deserialize DbStatus");
            assert_eq!(deserialized, status);
        }
    }
}

mod when_testing_engine_error {
    use super::*;

    #[test]
    fn formats_display_strings_correctly() {
        let error = EngineError::DatabaseError("disk I/O error".into());
        assert_eq!(format!("{error}"), "Database error: disk I/O error");

        let error = EngineError::MigrationError("syntax error".into());
        assert_eq!(format!("{error}"), "Migration error: syntax error");

        let error = EngineError::ConnectionFailed("timeout".into());
        assert_eq!(format!("{error}"), "Connection failed: timeout");

        let error = EngineError::NotFound("record 123".into());
        assert_eq!(format!("{error}"), "Entity not found: record 123");
    }
}

mod when_testing_edge_cases {
    use super::*;

    #[test]
    fn handles_extreme_uptime_and_special_chars() {
        let response = HealthResponse {
            status: HealthStatus::Degraded,
            database: DbStatus::Error("connected with special chars: {\"key\": \"value\"}".into()),
            version: "0.0.0-alpha.1+build.123".into(),
            uptime_seconds: u64::MAX,
        };
        let json =
            serde_json::to_string(&response).expect("Failed to serialize HealthResponse edge case");
        let deserialized: HealthResponse =
            serde_json::from_str(&json).expect("Failed to deserialize HealthResponse edge case");
        assert_eq!(response, deserialized);
    }
}

mod when_testing_config_response {
    use super::*;

    #[test]
    fn serializes_and_deserializes_correctly() {
        let config = ConfigResponse {
            is_configured: true,
        };
        let json = serde_json::to_string(&config).expect("Failed to serialize ConfigResponse");
        assert_eq!(json, r#"{"is_configured":true}"#);

        let deserialized: ConfigResponse =
            serde_json::from_str(&json).expect("Failed to deserialize ConfigResponse");
        assert_eq!(deserialized, config);
    }
}

mod when_testing_tmdb_key_request {
    use super::*;

    #[test]
    fn serializes_and_deserializes_correctly() {
        let request = TmdbKeyRequest {
            api_key: "test_key_abc123".to_string(),
        };
        let json = serde_json::to_string(&request).expect("Failed to serialize TmdbKeyRequest");
        assert_eq!(json, r#"{"api_key":"test_key_abc123"}"#);

        let deserialized: TmdbKeyRequest =
            serde_json::from_str(&json).expect("Failed to deserialize TmdbKeyRequest");
        assert_eq!(deserialized, request);
    }
}

mod when_testing_config_error {
    use super::*;

    #[test]
    fn formats_display_strings_correctly() {
        let io_error = ConfigError::IoError("permission denied".into());
        assert_eq!(format!("{io_error}"), "I/O error: permission denied");

        let serialization_error = ConfigError::SerializationError("invalid syntax".into());
        assert_eq!(
            format!("{serialization_error}"),
            "Serialization error: invalid syntax"
        );

        let invalid_config_error = ConfigError::InvalidConfig("missing key".into());
        assert_eq!(
            format!("{invalid_config_error}"),
            "Invalid configuration: missing key"
        );
    }
}

mod when_testing_validator_error {
    use super::*;

    #[test]
    fn formats_display_strings_correctly() {
        let timeout_error = ValidatorError::Timeout;
        assert_eq!(format!("{timeout_error}"), "TMDB validation timed out");

        let network_error = ValidatorError::Network("connection refused".into());
        assert_eq!(
            format!("{network_error}"),
            "Network error during TMDB validation: connection refused"
        );

        let api_error = ValidatorError::Api {
            status: 401,
            message: "Invalid API key".into(),
        };
        assert_eq!(
            format!("{api_error}"),
            "TMDB API error (401): Invalid API key"
        );

        let serialization_error = ValidatorError::Serialization("failed to parse".into());
        assert_eq!(
            format!("{serialization_error}"),
            "Serialization error: failed to parse"
        );

        let response_error = ValidatorError::InvalidResponse("empty body".into());
        assert_eq!(format!("{response_error}"), "Invalid response: empty body");
    }
}

mod when_testing_canonical_provider_names_and_curated_titles {
    use super::*;

    #[test]
    fn tests_is_curated_uk_title_and_canonical_ad_suffixes() {
        assert!(is_curated_uk_title("BBC iPlayer"));
        assert!(is_curated_uk_title("ITVX"));
        assert!(is_curated_uk_title("Channel 4"));
        assert!(is_curated_uk_title("Channel 5"));
        assert!(is_curated_uk_title("Sky TV"));
        assert!(is_curated_uk_title("Netflix UK"));
        assert!(is_curated_uk_title("Disney+ UK"));
        assert!(is_curated_uk_title("Apple TV+"));
        assert!(is_curated_uk_title("Prime Video UK"));
        assert!(is_curated_uk_title("NOW"));
        assert!(!is_curated_uk_title("Unknown Service"));

        let clean = |name: &str| {
            ProviderInfo {
                id: "test".into(),
                name: name.into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: None,
                display_priority: 10,
            }
            .clean_title()
        };

        assert_eq!(clean("Paramount Plus with ads"), "Paramount+");
        assert_eq!(clean("BBC iPlayer with ads"), "BBC iPlayer");
        assert_eq!(clean("ITVX with ads"), "ITVX");
        assert_eq!(clean("Channel 4 with ads"), "Channel 4");
        assert_eq!(clean("Channel 5 with ads"), "Channel 5");
        assert_eq!(clean("Sky TV with ads"), "Sky TV");
        assert_eq!(clean("NOW with ads"), "NOW");
        assert_eq!(clean("Netflix with ads"), "Netflix UK");
        assert_eq!(clean("Disney+ with ads"), "Disney+ UK");
        assert_eq!(clean("Apple TV+ with ads"), "Apple TV+");
        assert_eq!(clean("Prime Video with ads"), "Prime Video UK");
        assert_eq!(
            clean("Unknown Network with ads"),
            "Unknown Network with ads"
        );
    }
}

mod when_testing_clones_and_equality {
    use super::*;

    #[test]
    fn tests_clone_and_partial_eq_for_all_types() {
        let health_response = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Connected,
            version: "1.0.0".into(),
            uptime_seconds: 123,
        };
        let cloned_health = health_response.clone();
        assert_eq!(health_response, cloned_health);

        let engine_error = EngineError::DatabaseError("error".into());
        let cloned_engine_error = engine_error.clone();
        assert_eq!(engine_error, cloned_engine_error);

        let config_error = ConfigError::IoError("io".into());
        let cloned_config_error = config_error.clone();
        assert_eq!(config_error, cloned_config_error);

        let validator_error = ValidatorError::Timeout;
        let cloned_validator_error = validator_error.clone();
        assert_eq!(validator_error, cloned_validator_error);

        let config_response = ConfigResponse {
            is_configured: true,
        };
        let cloned_config_response = config_response.clone();
        assert_eq!(config_response, cloned_config_response);

        let key_request = TmdbKeyRequest {
            api_key: "abc".into(),
        };
        let cloned_key_request = key_request.clone();
        assert_eq!(key_request, cloned_key_request);
    }

    #[test]
    fn tests_debug_and_formatting_for_all_types() {
        let health_response = HealthResponse {
            status: HealthStatus::Degraded,
            database: DbStatus::Disconnected,
            version: "2.0.0".into(),
            uptime_seconds: 999,
        };
        let debug_string = format!("{health_response:?}");
        assert!(debug_string.contains("Degraded"));
        assert!(debug_string.contains("Disconnected"));

        let engine_error = EngineError::MigrationError("failed table creation".into());
        assert_eq!(
            format!("{engine_error}"),
            "Migration error: failed table creation"
        );

        let connection_error = EngineError::ConnectionFailed("pool timeout".into());
        assert_eq!(
            format!("{connection_error}"),
            "Connection failed: pool timeout"
        );

        let not_found_error = EngineError::NotFound("item 42".into());
        assert_eq!(format!("{not_found_error}"), "Entity not found: item 42");

        let io_error = ConfigError::IoError("disk full".into());
        assert_eq!(format!("{io_error}"), "I/O error: disk full");

        let serialization_error = ConfigError::SerializationError("bad toml".into());
        assert_eq!(
            format!("{serialization_error}"),
            "Serialization error: bad toml"
        );

        let invalid_config_error = ConfigError::InvalidConfig("missing section".into());
        assert_eq!(
            format!("{invalid_config_error}"),
            "Invalid configuration: missing section"
        );

        let key_request = TmdbKeyRequest {
            api_key: "my_tmdb_key".to_string(),
        };
        let key_request_debug = format!("{key_request:?}");
        assert!(key_request_debug.contains("my_tmdb_key"));

        let config_response = ConfigResponse {
            is_configured: false,
        };
        let config_response_debug = format!("{config_response:?}");
        assert!(config_response_debug.contains("is_configured: false"));
    }

    #[test]
    fn tests_json_value_serialization_roundtrips() {
        let health_down = HealthResponse {
            status: HealthStatus::Down,
            database: DbStatus::Error("disk corrupted".into()),
            version: "3.1.0".into(),
            uptime_seconds: 5,
        };
        let json_string = serde_json::to_string(&health_down).unwrap();
        let parsed_health: HealthResponse = serde_json::from_str(&json_string).unwrap();
        assert_eq!(health_down, parsed_health);

        let key_request = TmdbKeyRequest {
            api_key: "bearer_token_xyz".into(),
        };
        let request_json = serde_json::to_string(&key_request).unwrap();
        let parsed_request: TmdbKeyRequest = serde_json::from_str(&request_json).unwrap();
        assert_eq!(key_request, parsed_request);

        let config_response = ConfigResponse {
            is_configured: true,
        };
        let response_json = serde_json::to_string(&config_response).unwrap();
        let parsed_response: ConfigResponse = serde_json::from_str(&response_json).unwrap();
        assert_eq!(config_response, parsed_response);
    }

    #[test]
    fn tests_db_status_and_health_status_display_and_equality() {
        let status_ok = HealthStatus::Ok;
        assert_eq!(status_ok, HealthStatus::Ok);
        assert_ne!(status_ok, HealthStatus::Degraded);
        assert_ne!(status_ok, HealthStatus::Down);

        let db_connected = DbStatus::Connected;
        assert_eq!(db_connected, DbStatus::Connected);
        assert_ne!(db_connected, DbStatus::Disconnected);

        let db_error_a = DbStatus::Error("err_a".into());
        let db_error_b = DbStatus::Error("err_a".into());
        let db_error_c = DbStatus::Error("err_c".into());
        assert_eq!(db_error_a, db_error_b);
        assert_ne!(db_error_a, db_error_c);
    }
}

mod when_testing_provider_info_and_subscriptions {
    use super::*;

    #[test]
    fn serializes_and_deserializes_provider_info() {
        let provider = ProviderInfo {
            id: "bbc_iplayer".into(),
            name: "BBC iPlayer".into(),
            provider_type: "free_to_air".into(),
            is_enabled: true,
            icon_slug: Some("bbc_iplayer".into()),
            display_priority: 1,
        };

        let json = serde_json::to_string(&provider).expect("Failed to serialize ProviderInfo");
        let expected = r#"{"id":"bbc_iplayer","name":"BBC iPlayer","provider_type":"free_to_air","is_enabled":true,"icon_slug":"bbc_iplayer","display_priority":1}"#;
        assert_eq!(json, expected);

        let deserialized: ProviderInfo =
            serde_json::from_str(&json).expect("Failed to deserialize ProviderInfo");
        assert_eq!(deserialized, provider);
        assert!(deserialized.is_canonical());
    }

    #[test]
    fn serializes_and_deserializes_subscription_update_request() {
        let request = SubscriptionUpdateRequest {
            enabled_provider_ids: vec!["bbc_iplayer".into(), "itvx".into()],
        };

        let json =
            serde_json::to_string(&request).expect("Failed to serialize SubscriptionUpdateRequest");
        let expected = r#"{"enabled_provider_ids":["bbc_iplayer","itvx"]}"#;
        assert_eq!(json, expected);

        let deserialized: SubscriptionUpdateRequest =
            serde_json::from_str(&json).expect("Failed to deserialize SubscriptionUpdateRequest");
        assert_eq!(deserialized, request);
    }

    #[test]
    fn tests_provider_info_clone_and_debug() {
        let provider = ProviderInfo {
            id: "netflix_uk".into(),
            name: "Netflix UK".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: None,
            display_priority: 5,
        };
        let cloned = provider.clone();
        assert_eq!(provider, cloned);
        let debug_str = format!("{provider:?}");
        assert!(debug_str.contains("Netflix UK"));
        assert!(debug_str.contains("subscription"));
    }

    #[test]
    fn tests_canonical_display_priority_and_default() {
        assert_eq!(default_display_priority(), 100);
        assert_eq!(canonical_display_priority("bbc_iplayer"), 1);
        assert_eq!(canonical_display_priority("itvx"), 2);
        assert_eq!(canonical_display_priority("channel4"), 3);
        assert_eq!(canonical_display_priority("sky_tv"), 4);
        assert_eq!(canonical_display_priority("netflix_uk"), 5);
        assert_eq!(canonical_display_priority("disney_plus_uk"), 6);
        assert_eq!(canonical_display_priority("apple_tv_plus"), 7);
        assert_eq!(canonical_display_priority("prime_video_uk"), 8);
        assert_eq!(canonical_display_priority("now_tv"), 9);
        assert_eq!(canonical_display_priority("paramount_plus"), 10);
        assert_eq!(canonical_display_priority("unknown_custom"), 100);
    }

    #[test]
    fn tests_provider_info_clean_title_and_flavour_detection() {
        let p_paramount = ProviderInfo {
            id: "paramount_plus".into(),
            name: "Paramount Plus".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: None,
            display_priority: 10,
        };
        assert_eq!(p_paramount.clean_title(), "Paramount+");
        assert!(!p_paramount.is_flavour_or_channel_variant());
        assert!(p_paramount.is_canonical());

        let p_channel = ProviderInfo {
            id: "paramount_plus_amazon_channel".into(),
            name: "Paramount+ Amazon Channel".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: None,
            display_priority: 15,
        };
        assert!(p_channel.is_flavour_or_channel_variant());
        assert!(!p_channel.is_canonical());

        let p_niche = ProviderInfo {
            id: "niche_indie".into(),
            name: "Niche Indie".into(),
            provider_type: "subscription".into(),
            is_enabled: false,
            icon_slug: None,
            display_priority: 80,
        };
        assert_eq!(p_niche.clean_title(), "Niche Indie");
        assert!(!p_niche.is_flavour_or_channel_variant());
        assert!(!p_niche.is_canonical()); // Priority >= 50

        // Test all other clean title mappings
        let titles = vec![
            ("BBC iPlayer", "BBC iPlayer"),
            ("bbc iplayer hd", "BBC iPlayer"),
            ("ITVX", "ITVX"),
            ("itv hub", "ITVX"),
            ("Channel 4", "Channel 4"),
            ("channel4", "Channel 4"),
            ("all 4", "Channel 4"),
            ("all4", "Channel 4"),
            ("Sky TV", "Sky TV"),
            ("sky go", "Sky TV"),
            ("sky", "Sky TV"),
            ("NOW", "NOW"),
            ("now tv", "NOW"),
            ("Netflix", "Netflix UK"),
            ("netflix uk", "Netflix UK"),
            ("Disney+", "Disney+ UK"),
            ("disney plus", "Disney+ UK"),
            ("disney+ uk", "Disney+ UK"),
            ("Apple TV+", "Apple TV+"),
            ("apple tv plus", "Apple TV+"),
            ("apple tv", "Apple TV+"),
            ("Amazon Prime Video", "Prime Video UK"),
            ("prime video", "Prime Video UK"),
            ("prime video uk", "Prime Video UK"),
            ("amazon prime", "Prime Video UK"),
            ("Custom Service", "Custom Service"),
        ];

        for (raw, expected) in titles {
            let p = ProviderInfo {
                id: "test".into(),
                name: raw.into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: None,
                display_priority: 10,
            };
            assert_eq!(p.clean_title(), expected);
        }

        // Test channel variant suffixes
        let variants = vec![
            "Shudder Apple TV Channel",
            "BritBox on Prime Video",
            "MUBI Roku Channel",
            "Discovery on Apple TV",
            "Hayu on Amazon",
            "Netflix Standard with Ads",
            "Max Basic with Ads",
            "Pluto Free with Ads",
            "Freevee (free with ads)",
            "Tubi (with ads)",
            "ITVX Ad-Supported",
            "Peacock with ads",
        ];

        for name in variants {
            let p = ProviderInfo {
                id: "variant".into(),
                name: name.into(),
                provider_type: "subscription".into(),
                is_enabled: true,
                icon_slug: None,
                display_priority: 10,
            };
            assert!(
                p.is_flavour_or_channel_variant(),
                "Expected {name} to be variant"
            );
            assert!(!p.is_canonical());
        }

        let apple_channel_id = ProviderInfo {
            id: "paramount_apple_channel".into(),
            name: "Paramount".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: None,
            display_priority: 10,
        };
        assert!(apple_channel_id.is_flavour_or_channel_variant());

        let roku_channel_id = ProviderInfo {
            id: "paramount_roku_channel".into(),
            name: "Paramount".into(),
            provider_type: "subscription".into(),
            is_enabled: true,
            icon_slug: None,
            display_priority: 10,
        };
        assert!(roku_channel_id.is_flavour_or_channel_variant());
    }
}

mod when_testing_schedule_item {
    use super::*;

    #[test]
    fn serializes_and_deserializes_schedule_item() {
        let item = ScheduleItem {
            id: "tvmaze_12345".into(),
            show_title: "Doctor Who".into(),
            episode_title: "Space Babies".into(),
            season_number: 14,
            episode_number: 1,
            air_date: "2024-05-11".into(),
            air_time: "19:00".into(),
            provider_id: "bbc_iplayer".into(),
            provider_name: "BBC iPlayer".into(),
            is_free_to_air: true,
            deep_link: Some("https://www.bbc.co.uk/iplayer/episodes/b006q2x0".into()),
            poster_url: Some(
                "https://static.tvmaze.com/uploads/images/medium_portrait/doctor_who.jpg".into(),
            ),
            description: Some("Fifteenth Doctor and Ruby Sunday embark on adventures.".into()),
            network_name: None,
            show_id: None,
        };

        let json = serde_json::to_string(&item).expect("Failed to serialize ScheduleItem");
        assert!(json.contains("\"show_title\":\"Doctor Who\""));
        assert!(json.contains("\"is_free_to_air\":true"));
        assert!(json.contains("\"provider_id\":\"bbc_iplayer\""));
        assert!(json.contains("\"description\":"));

        let deserialized: ScheduleItem =
            serde_json::from_str(&json).expect("Failed to deserialize ScheduleItem");
        assert_eq!(deserialized, item);
    }

    #[test]
    fn tests_schedule_item_clone_and_debug() {
        let item = ScheduleItem {
            id: "sched_99".into(),
            show_title: "Slow Horses".into(),
            episode_title: "Bad Dates".into(),
            season_number: 1,
            episode_number: 1,
            air_date: "2024-06-01".into(),
            air_time: "20:00".into(),
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            is_free_to_air: false,
            deep_link: None,
            poster_url: None,
            description: None,
            network_name: None,
            show_id: None,
        };
        let cloned = item.clone();
        assert_eq!(cloned, item);
        let debug_str = format!("{item:?}");
        assert!(debug_str.contains("Slow Horses"));
        assert!(debug_str.contains("apple_tv_plus"));
    }
}

mod when_testing_catalog_models {
    use super::*;

    #[test]
    fn serializes_and_deserializes_show_search_result() {
        let result = ShowSearchResult {
            id: "show_123".into(),
            title: "Doctor Who".into(),
            release_year: Some(2005),
            overview: Some("Time lord travels in TARDIS".into()),
            poster_url: Some("https://example.com/poster.jpg".into()),
            provider_ids: vec!["bbc_iplayer".into()],
            popularity: Some(85.5),
            imdb_id: None,
            tvdb_id: None,
        };
        let json = serde_json::to_string(&result).expect("Failed to serialize ShowSearchResult");
        let deserialized: ShowSearchResult =
            serde_json::from_str(&json).expect("Failed to deserialize ShowSearchResult");
        assert_eq!(deserialized, result);
        let cloned = result.clone();
        assert_eq!(cloned, result);
        let debug_str = format!("{result:?}");
        assert!(debug_str.contains("Doctor Who"));
        assert!(debug_str.contains("bbc_iplayer"));
    }

    #[test]
    fn serializes_and_deserializes_catalog_stats() {
        let stats = CatalogStats {
            total_shows: 100,
            detailed_shows: 45,
            last_synced_at: Some("2026-09-16T12:00:00Z".into()),
            cached_images: 40,
            total_images: 45,
            shows_with_episodes: 0,
            pending_updates: 0,
        };
        let json = serde_json::to_string(&stats).expect("Failed to serialize CatalogStats");
        let deserialized: CatalogStats =
            serde_json::from_str(&json).expect("Failed to deserialize CatalogStats");
        assert_eq!(deserialized, stats);
        let cloned = stats.clone();
        assert_eq!(cloned, stats);
        let debug_str = format!("{stats:?}");
        assert!(debug_str.contains("100"));
    }

    #[test]
    fn serializes_and_deserializes_catalog_stats_with_shows_with_episodes() {
        let stats = CatalogStats {
            total_shows: 100,
            detailed_shows: 45,
            last_synced_at: Some("2026-09-16T12:00:00Z".into()),
            cached_images: 40,
            total_images: 45,
            shows_with_episodes: 28,
            pending_updates: 5,
        };
        let json = serde_json::to_string(&stats).expect("Failed to serialize CatalogStats");
        assert!(json.contains("\"shows_with_episodes\":28"));
        assert!(json.contains("\"pending_updates\":5"));
        let deserialized: CatalogStats =
            serde_json::from_str(&json).expect("Failed to deserialize CatalogStats");
        assert_eq!(deserialized.shows_with_episodes, 28);
        assert_eq!(deserialized.pending_updates, 5);
        assert_eq!(deserialized, stats);

        // Verify default deserialization when shows_with_episodes and pending_updates are absent from JSON
        let legacy_json = r#"{"total_shows":50,"last_synced_at":null}"#;
        let legacy_stats: CatalogStats =
            serde_json::from_str(legacy_json).expect("Failed to deserialize legacy CatalogStats");
        assert_eq!(legacy_stats.shows_with_episodes, 0);
        assert_eq!(legacy_stats.pending_updates, 0);
    }

    #[test]
    fn serializes_and_deserializes_sync_outcome_and_metadata() {
        let outcomes = vec![
            SyncOutcome::Success,
            SyncOutcome::PartialFailure("1 provider timeout".into()),
            SyncOutcome::Failed("all providers failed".into()),
        ];
        for outcome in outcomes {
            let meta = CatalogSyncMetadata {
                last_synced_at: "2026-09-16T12:00:00Z".into(),
                outcome: outcome.clone(),
                total_synced: 42,
            };
            let json =
                serde_json::to_string(&meta).expect("Failed to serialize CatalogSyncMetadata");
            let deserialized: CatalogSyncMetadata =
                serde_json::from_str(&json).expect("Failed to deserialize CatalogSyncMetadata");
            assert_eq!(deserialized, meta);
            let cloned = meta.clone();
            assert_eq!(cloned, meta);
            let debug_str = format!("{meta:?}");
            assert!(debug_str.contains("42"));
        }
    }

    #[test]
    fn serializes_and_deserializes_catalog_status_response_and_sync_response() {
        let status = CatalogStatusResponse {
            total_shows: 250,
            last_synced_at: Some("2026-09-19T20:00:00Z".into()),
            sync_metadata: Some(CatalogSyncMetadata {
                last_synced_at: "2026-09-19T20:00:00Z".into(),
                outcome: SyncOutcome::Success,
                total_synced: 250,
            }),
            stats: CatalogStats {
                total_shows: 250,
                detailed_shows: 180,
                last_synced_at: Some("2026-09-19T20:00:00Z".into()),
                cached_images: 120,
                total_images: 180,
                shows_with_episodes: 95,
                pending_updates: 12,
            },
            is_syncing: false,
            pending_updates: 12,
            worker_lanes: Vec::new(),
        };
        let json =
            serde_json::to_string(&status).expect("Failed to serialize CatalogStatusResponse");
        let deserialized: CatalogStatusResponse =
            serde_json::from_str(&json).expect("Failed to deserialize CatalogStatusResponse");
        assert_eq!(deserialized, status);
        assert_eq!(deserialized.pending_updates, 12);

        let sync_resp = SyncResponse {
            status: "ok".into(),
            outcome: SyncOutcome::Success,
        };
        let sync_json =
            serde_json::to_string(&sync_resp).expect("Failed to serialize SyncResponse");
        let deserialized_sync: SyncResponse =
            serde_json::from_str(&sync_json).expect("Failed to deserialize SyncResponse");
        assert_eq!(deserialized_sync, sync_resp);
    }

    #[test]
    fn catalog_status_response_includes_is_syncing_and_engine_error_conflict() {
        let status = CatalogStatusResponse {
            total_shows: 100,
            last_synced_at: None,
            sync_metadata: None,
            stats: CatalogStats::default(),
            is_syncing: true,
            pending_updates: 0,
            worker_lanes: Vec::new(),
        };
        assert!(status.is_syncing);

        let json = serde_json::to_string(&status).expect("Failed to serialize");
        let deserialized: CatalogStatusResponse =
            serde_json::from_str(&json).expect("Failed to deserialize");
        assert!(deserialized.is_syncing);
        assert_eq!(deserialized.pending_updates, 0);

        // Deserializing older payload without is_syncing and pending_updates defaults to false and 0
        let legacy_json = r#"{"total_shows":50,"last_synced_at":null,"sync_metadata":null,"stats":{"total_shows":50,"last_synced_at":null}}"#;
        let legacy_status: CatalogStatusResponse =
            serde_json::from_str(legacy_json).expect("Failed legacy deserialize");
        assert!(!legacy_status.is_syncing);
        assert_eq!(legacy_status.pending_updates, 0);

        let conflict = EngineError::Conflict("Catalog synchronization already in progress".into());
        assert_eq!(
            format!("{conflict}"),
            "Conflict: Catalog synchronization already in progress"
        );
    }
}

mod when_using_external_provider_source {
    use super::*;

    #[test]
    fn serializes_and_deserializes_tmdb_and_tvmaze() {
        let tmdb = ExternalProviderSource::Tmdb;
        let tvmaze = ExternalProviderSource::TvMaze;

        assert_eq!(tmdb.as_str(), "tmdb");
        assert_eq!(tvmaze.as_str(), "tvmaze");
        assert_eq!(format!("{tmdb}"), "tmdb");
        assert_eq!(format!("{tvmaze}"), "tvmaze");

        assert_eq!(
            "tmdb".parse::<ExternalProviderSource>().unwrap(),
            ExternalProviderSource::Tmdb
        );
        assert_eq!(
            "TMDB".parse::<ExternalProviderSource>().unwrap(),
            ExternalProviderSource::Tmdb
        );
        assert_eq!(
            "tvmaze".parse::<ExternalProviderSource>().unwrap(),
            ExternalProviderSource::TvMaze
        );
        assert_eq!(
            "TVMaze".parse::<ExternalProviderSource>().unwrap(),
            ExternalProviderSource::TvMaze
        );

        let serialized_tmdb = serde_json::to_string(&tmdb).unwrap();
        assert_eq!(serialized_tmdb, r#""tmdb""#);
        let deserialized_tmdb: ExternalProviderSource =
            serde_json::from_str(&serialized_tmdb).unwrap();
        assert_eq!(deserialized_tmdb, ExternalProviderSource::Tmdb);

        let serialized_tvmaze = serde_json::to_string(&tvmaze).unwrap();
        assert_eq!(serialized_tvmaze, r#""tvmaze""#);
        let deserialized_tvmaze: ExternalProviderSource =
            serde_json::from_str(&serialized_tvmaze).unwrap();
        assert_eq!(deserialized_tvmaze, ExternalProviderSource::TvMaze);

        assert!("unknown".parse::<ExternalProviderSource>().is_err());
    }

    #[test]
    fn generates_valid_v4_uuid() {
        let id = uuid::Uuid::new_v4().to_string();
        assert_eq!(id.len(), 36);
        assert!(uuid::Uuid::parse_str(&id).is_ok());
    }
}

mod when_testing_watchlist_models {
    use super::*;

    #[test]
    fn serializes_and_deserializes_episode_sync_status() {
        for (status, expected_json, expected_db) in [
            (EpisodeSyncStatus::Pending, r#""pending""#, 0),
            (EpisodeSyncStatus::Completed, r#""completed""#, 1),
            (EpisodeSyncStatus::Unavailable, r#""unavailable""#, 2),
        ] {
            let json = serde_json::to_string(&status).unwrap();
            assert_eq!(json, expected_json);
            let parsed: EpisodeSyncStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(parsed, status);
            assert_eq!(status.as_db_value(), expected_db);
            assert_eq!(EpisodeSyncStatus::from_db_value(expected_db), status);
        }
        assert_eq!(
            EpisodeSyncStatus::from_db_value(999),
            EpisodeSyncStatus::Pending
        );
    }

    #[test]
    fn serializes_and_deserializes_show_progress_and_up_next() {
        let up_next = UpNextEpisode {
            season_number: 2,
            episode_number: 1,
            title: "A Scandal in Belgravia".into(),
            air_date: Some("2012-01-01".into()),
        };
        let progress = ShowProgress {
            total_episodes: 6,
            watched_episodes: 3,
            percentage: 50.0,
            up_next: Some(up_next.clone()),
            is_completed: false,
        };

        let json = serde_json::to_string(&progress).unwrap();
        let parsed: ShowProgress = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, progress);

        let default_progress = ShowProgress::default();
        assert_eq!(default_progress.total_episodes, 0);
        assert_eq!(default_progress.watched_episodes, 0);
        assert_eq!(default_progress.percentage, 0.0);
        assert!(!default_progress.is_completed);
        assert!(default_progress.up_next.is_none());
    }

    #[test]
    fn serializes_and_deserializes_watchlist_entry() {
        let entry = WatchlistEntry {
            show_id: "show-123".into(),
            title: "Doctor Who".into(),
            poster_url: Some("https://image.tmdb.org/t/p/w500/dw.jpg".into()),
            provider_ids: vec!["bbc_iplayer".into()],
            progress: ShowProgress {
                total_episodes: 10,
                watched_episodes: 10,
                percentage: 100.0,
                up_next: None,
                is_completed: true,
            },
            in_watchlist: true,
            status: Some("Ended".into()),
        };

        let json = serde_json::to_string(&entry).unwrap();
        let parsed: WatchlistEntry = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, entry);
    }

    #[test]
    fn serializes_and_deserializes_season_summary_and_episode_record() {
        let season = SeasonSummary {
            season_number: 1,
            episode_count: 6,
            name: "Series 1".into(),
            poster_url: Some("https://example.com/s1.jpg".into()),
            overview: Some("Overview of series 1".into()),
        };
        let s_json = serde_json::to_string(&season).unwrap();
        let s_parsed: SeasonSummary = serde_json::from_str(&s_json).unwrap();
        assert_eq!(s_parsed, season);

        let ep = EpisodeRecord {
            show_id: "show-123".into(),
            season_number: 1,
            episode_number: 1,
            name: "Rose".into(),
            air_date: Some("2005-03-26".into()),
            overview: Some("When ordinary shop girl Rose Tyler...".into()),
            still_path: Some("/still.jpg".into()),
            runtime: Some(45),
        };
        let ep_json = serde_json::to_string(&ep).unwrap();
        let ep_parsed: EpisodeRecord = serde_json::from_str(&ep_json).unwrap();
        assert_eq!(ep_parsed, ep);

        let watched = WatchedEpisode {
            season_number: 1,
            episode_number: 1,
            watched_at: 1700000000,
        };
        let w_json = serde_json::to_string(&watched).unwrap();
        let w_parsed: WatchedEpisode = serde_json::from_str(&w_json).unwrap();
        assert_eq!(w_parsed, watched);
    }

    #[test]
    fn serializes_and_deserializes_episode_outcomes() {
        let outcome = EpisodePrefetchOutcome::Success {
            episodes_stored: 12,
        };
        let json = serde_json::to_string(&outcome).unwrap();
        let parsed: EpisodePrefetchOutcome = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, outcome);

        let batch_outcome = EpisodeBatchOutcome {
            shows_processed: 5,
            episodes_stored: 25,
            skipped: 1,
            unavailable: 0,
        };
        let b_json = serde_json::to_string(&batch_outcome).unwrap();
        let b_parsed: EpisodeBatchOutcome = serde_json::from_str(&b_json).unwrap();
        assert_eq!(b_parsed, batch_outcome);
    }
}

mod when_testing_worker_lane_telemetry_models {
    use super::*;

    #[test]
    fn serializes_and_deserializes_worker_lane_status() {
        let lane = WorkerLaneStatus {
            name: "Metadata".into(),
            state: "active".into(),
            processed_count: 42,
            error_count: 1,
            is_throttled: false,
        };
        let json = serde_json::to_string(&lane).expect("Failed to serialize WorkerLaneStatus");
        let parsed: WorkerLaneStatus =
            serde_json::from_str(&json).expect("Failed to deserialize WorkerLaneStatus");
        assert_eq!(parsed, lane);
    }

    #[test]
    fn catalog_status_response_includes_worker_lanes_with_backwards_compatible_default() {
        let response = CatalogStatusResponse {
            total_shows: 100,
            last_synced_at: None,
            sync_metadata: None,
            stats: CatalogStats::default(),
            is_syncing: false,
            pending_updates: 0,
            worker_lanes: vec![
                WorkerLaneStatus {
                    name: "Metadata".into(),
                    state: "active".into(),
                    processed_count: 10,
                    error_count: 0,
                    is_throttled: false,
                },
                WorkerLaneStatus {
                    name: "Images".into(),
                    state: "idle".into(),
                    processed_count: 5,
                    error_count: 0,
                    is_throttled: false,
                },
                WorkerLaneStatus {
                    name: "Episodes".into(),
                    state: "throttled".into(),
                    processed_count: 2,
                    error_count: 1,
                    is_throttled: true,
                },
            ],
        };
        let json =
            serde_json::to_string(&response).expect("Failed to serialize CatalogStatusResponse");
        let parsed: CatalogStatusResponse =
            serde_json::from_str(&json).expect("Failed to deserialize CatalogStatusResponse");
        assert_eq!(parsed.worker_lanes.len(), 3);
        assert_eq!(parsed.worker_lanes[0].name, "Metadata");
        assert_eq!(parsed.worker_lanes[1].name, "Images");
        assert_eq!(parsed.worker_lanes[2].name, "Episodes");
        assert!(parsed.worker_lanes[2].is_throttled);

        // Backwards compatibility: payload without worker_lanes deserializes to empty vec
        let legacy_json = r#"{"total_shows":50,"last_synced_at":null,"stats":{"total_shows":50}}"#;
        let legacy: CatalogStatusResponse = serde_json::from_str(legacy_json).unwrap();
        assert!(legacy.worker_lanes.is_empty());
    }

    #[test]
    fn test_dashboard_models_serialization_and_methods() {
        use shared::models::{
            DashboardData, RawScheduleDrop, ScheduleItem, TrendingShowCard, UpcomingDropCard,
        };

        let item = ScheduleItem {
            id: "sched-1".into(),
            show_id: Some("show-1".into()),
            show_title: "Slow Horses".into(),
            episode_title: "Bad Dates".into(),
            season_number: 1,
            episode_number: 2,
            air_date: "2026-11-10".into(),
            air_time: "20:00".into(),
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            network_name: Some("Apple TV+".into()),
            poster_url: Some("https://example.com/poster.jpg".into()),
            is_free_to_air: false,
            deep_link: None,
            description: None,
        };

        let raw_owned: RawScheduleDrop = item.clone().into();
        assert_eq!(raw_owned.show_title, "Slow Horses");
        assert_eq!(raw_owned.air_time, Some("20:00".into()));

        let raw_borrowed: RawScheduleDrop = (&item).into();
        assert_eq!(raw_borrowed.show_title, "Slow Horses");
        assert_eq!(raw_borrowed.air_time, Some("20:00".into()));

        let empty_time_item = ScheduleItem {
            air_time: "   ".into(),
            ..item.clone()
        };
        let raw_empty: RawScheduleDrop = empty_time_item.into();
        assert_eq!(raw_empty.air_time, None);

        let mut card = UpcomingDropCard {
            show_id: Some("show-1".into()),
            show_title: "Slow Horses".into(),
            episode_title: "Bad Dates".into(),
            season_number: 1,
            episode_number: 2,
            air_date: "2026-11-10".into(),
            air_time: Some("20:00".into()),
            provider_id: "apple_tv_plus".into(),
            provider_name: "Apple TV+".into(),
            network_name: None,
            poster_url: None,
            drop_subtitle: "Tue, 10 Nov".into(),
            total_episodes_in_window: 1,
            in_watchlist: false,
            is_priority: false,
            watchlist_priority: false,
        };
        assert!(!card.is_prioritized());

        card.mark_watchlist_priority();
        assert!(card.is_prioritized());
        assert!(card.in_watchlist);
        assert!(card.is_priority);
        assert!(card.watchlist_priority);

        let card_json = serde_json::to_string(&card).unwrap();
        let parsed_card: UpcomingDropCard = serde_json::from_str(&card_json).unwrap();
        assert_eq!(parsed_card, card);

        let trending = TrendingShowCard {
            id: "show-1".into(),
            title: "Slow Horses".into(),
            poster_url: None,
            backdrop_url: None,
            provider_ids: vec!["apple_tv_plus".into()],
            popularity: Some(99.5),
            overview: Some("British intelligence agents...".into()),
            in_watchlist: true,
        };
        let trending_json = serde_json::to_string(&trending).unwrap();
        let parsed_trending: TrendingShowCard = serde_json::from_str(&trending_json).unwrap();
        assert_eq!(parsed_trending, trending);

        let dashboard_data = DashboardData {
            upcoming_drops: vec![card],
            premieres: vec![],
            trending_shows: vec![trending],
            continue_watching: vec![],
            up_next: vec![],
        };
        let dash_json = serde_json::to_string(&dashboard_data).unwrap();
        let parsed_dash: DashboardData = serde_json::from_str(&dash_json).unwrap();
        assert_eq!(parsed_dash, dashboard_data);
    }
}
