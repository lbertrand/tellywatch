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
    pub status: String,
    pub database: String,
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

    #[test]
    fn test_health_response_serialization() {
        let response = HealthResponse {
            status: "ok".into(),
            database: "connected".into(),
            version: "1.0.0".into(),
            uptime_seconds: 42,
        };
        let json = serde_json::to_string(&response).expect("Failed to serialize HealthResponse");
        let expected =
            r#"{"status":"ok","database":"connected","version":"1.0.0","uptime_seconds":42}"#;
        assert_eq!(json, expected);
    }

    #[test]
    fn test_health_response_deserialization() {
        let json =
            r#"{"status":"ok","database":"connected","version":"1.0.0","uptime_seconds":42}"#;
        let response: HealthResponse =
            serde_json::from_str(json).expect("Failed to deserialize HealthResponse");
        assert_eq!(
            response,
            HealthResponse {
                status: "ok".into(),
                database: "connected".into(),
                version: "1.0.0".into(),
                uptime_seconds: 42,
            }
        );
    }

    #[test]
    fn test_health_response_invalid_json() {
        let json = r#"{"status":"ok","database":123}"#;
        let result: Result<HealthResponse, _> = serde_json::from_str(json);
        assert!(result.is_err());
    }

    #[test]
    fn test_db_status_serde() {
        let status = DbStatus::Connected;
        let json = serde_json::to_string(&status).expect("Failed to serialize DbStatus");
        assert_eq!(json, r#""connected""#);

        let deserialized: DbStatus =
            serde_json::from_str(&json).expect("Failed to deserialize DbStatus");
        assert_eq!(deserialized, status);

        let err_status = DbStatus::Error("connection reset".into());
        let err_json =
            serde_json::to_string(&err_status).expect("Failed to serialize DbStatus::Error");
        let err_deserialized: DbStatus =
            serde_json::from_str(&err_json).expect("Failed to deserialize DbStatus::Error");
        assert_eq!(err_deserialized, err_status);
    }

    #[test]
    fn test_health_status_serde() {
        let status = HealthStatus::Ok;
        let json = serde_json::to_string(&status).expect("Failed to serialize HealthStatus");
        assert_eq!(json, r#""ok""#);

        let deserialized: HealthStatus =
            serde_json::from_str(&json).expect("Failed to deserialize HealthStatus");
        assert_eq!(deserialized, status);
    }

    #[test]
    fn test_engine_error_display() {
        let err = EngineError::DatabaseError("disk I/O error".into());
        assert_eq!(format!("{err}"), "Database error: disk I/O error");

        let err = EngineError::MigrationError("syntax error".into());
        assert_eq!(format!("{err}"), "Migration error: syntax error");

        let err = EngineError::ConnectionFailed("timeout".into());
        assert_eq!(format!("{err}"), "Connection failed: timeout");

        let err = EngineError::NotFound("record 123".into());
        assert_eq!(format!("{err}"), "Entity not found: record 123");
    }

    #[test]
    fn test_health_response_edge_cases() {
        let response = HealthResponse {
            status: "".into(),
            database: "connected with special chars: {\"key\": \"value\"}".into(),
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
