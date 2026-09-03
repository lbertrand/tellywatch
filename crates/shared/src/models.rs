use serde::{Deserialize, Serialize};

/// Represents the overall health status of the application.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Ok,
    Degraded,
    Down,
}

/// Represents the status of the storage database.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DbStatus {
    Connected,
    Disconnected,
    Error(String),
}

/// System health API response payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthResponse {
    pub status: HealthStatus,
    pub database: DbStatus,
    pub version: String,
    pub uptime_seconds: u64,
}

/// Engine errors across storage, migrations, and operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    #[error("Database error: {0}")]
    DatabaseError(String),
    #[error("Migration error: {0}")]
    MigrationError(String),
    #[error("Connection failed: {0}")]
    ConnectionFailed(String),
    #[error("Entity not found: {0}")]
    NotFound(String),
}

/// Configuration status API response payload.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConfigResponse {
    pub is_configured: bool,
}

/// Request payload to set or update the TMDB API key.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TmdbKeyRequest {
    pub api_key: String,
}

/// Configuration and persistence errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("I/O error: {0}")]
    IoError(String),
    #[error("Serialization error: {0}")]
    SerializationError(String),
    #[error("Invalid configuration: {0}")]
    InvalidConfig(String),
}

/// TMDB API Key validation errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ValidatorError {
    #[error("TMDB validation timed out")]
    Timeout,
    #[error("Network error during TMDB validation: {0}")]
    Network(String),
    #[error("TMDB API error ({status}): {message}")]
    Api { status: u16, message: String },
    #[error("Serialization error: {0}")]
    Serialization(String),
    #[error("Invalid response: {0}")]
    InvalidResponse(String),
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let json =
                serde_json::to_string(&response).expect("Failed to serialize HealthResponse");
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
                let json =
                    serde_json::to_string(&status).expect("Failed to serialize HealthStatus");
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
                database: DbStatus::Error(
                    "connected with special chars: {\"key\": \"value\"}".into(),
                ),
                version: "0.0.0-alpha.1+build.123".into(),
                uptime_seconds: u64::MAX,
            };
            let json = serde_json::to_string(&response)
                .expect("Failed to serialize HealthResponse edge case");
            let deserialized: HealthResponse = serde_json::from_str(&json)
                .expect("Failed to deserialize HealthResponse edge case");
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
}
