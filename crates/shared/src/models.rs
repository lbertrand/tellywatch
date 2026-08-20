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
                Err(err) => {
                    assert!(
                        err.is_data() || err.is_syntax() || err.is_eof() || err.is_io(),
                        "Expected serde deserialization error, got: {err}"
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
            let err = EngineError::DatabaseError("disk I/O error".into());
            assert_eq!(format!("{err}"), "Database error: disk I/O error");

            let err = EngineError::MigrationError("syntax error".into());
            assert_eq!(format!("{err}"), "Migration error: syntax error");

            let err = EngineError::ConnectionFailed("timeout".into());
            assert_eq!(format!("{err}"), "Connection failed: timeout");

            let err = EngineError::NotFound("record 123".into());
            assert_eq!(format!("{err}"), "Entity not found: record 123");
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

        #[test]
        fn covers_traits_for_health_response_and_errors() {
            let resp = HealthResponse {
                status: HealthStatus::Ok,
                database: DbStatus::Connected,
                version: "1.0.0".into(),
                uptime_seconds: 10,
            };
            let cloned = resp.clone();
            assert_eq!(resp, cloned);
            assert!(format!("{resp:?}").contains("HealthResponse"));

            let err = EngineError::DatabaseError("test".into());
            let cloned_err = err.clone();
            assert_eq!(err, cloned_err);
            assert_eq!(format!("{err:?}"), "DatabaseError(\"test\")");
        }
    }
}
