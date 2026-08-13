//! Frontend Leptos WASM Web UI crate.

pub mod components;

use components::App;
use leptos::prelude::*;

/// Mounts the Leptos WASM application shell.
pub fn mount_app() {
    console_error_panic_hook::set_once();
    mount_to_body(|| view! { <App /> });
}

#[cfg(test)]
mod tests {
    use super::*;
    use components::health_indicator::{format_health_status, health_badge_class};
    use shared::models::{DbStatus, HealthResponse, HealthStatus};
    use std::fs;

    #[test]
    fn scenario1_health_status_formatter_ok_connected() {
        let response = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Connected,
            version: "1.0.0".into(),
            uptime_seconds: 100,
        };

        let formatted = format_health_status(&response);
        assert_eq!(formatted, "System Ready | Database Connected");
    }

    #[test]
    fn scenario2_health_status_formatter_degraded() {
        let response = HealthResponse {
            status: HealthStatus::Degraded,
            database: DbStatus::Disconnected,
            version: "1.0.0".into(),
            uptime_seconds: 100,
        };

        let formatted = format_health_status(&response);
        assert_eq!(formatted, "System Degraded | Database Disconnected");
    }

    #[test]
    fn scenario3_health_status_formatter_down_error() {
        let response = HealthResponse {
            status: HealthStatus::Down,
            database: DbStatus::Error("Connection pool exhausted".into()),
            version: "1.0.0".into(),
            uptime_seconds: 0,
        };

        let formatted = format_health_status(&response);
        assert_eq!(
            formatted,
            "System Down | Database Error: Connection pool exhausted"
        );
    }

    #[test]
    fn scenario4_health_badge_class_mapping() {
        assert_eq!(health_badge_class(None), "badge-loading");

        let ok_res = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Connected,
            version: "1.0.0".into(),
            uptime_seconds: 42,
        };
        assert_eq!(health_badge_class(Some(&Ok(ok_res))), "badge-ok");

        let degraded_res = HealthResponse {
            status: HealthStatus::Degraded,
            database: DbStatus::Disconnected,
            version: "1.0.0".into(),
            uptime_seconds: 42,
        };
        assert_eq!(
            health_badge_class(Some(&Ok(degraded_res))),
            "badge-degraded"
        );

        assert_eq!(
            health_badge_class(Some(&Err("Network timeout".into()))),
            "badge-error"
        );
    }

    #[test]
    fn scenario5_midnight_theme_css_contains_mandated_colors() {
        let css_path = concat!(env!("CARGO_MANIFEST_DIR"), "/style/main.css");
        let css_content =
            fs::read_to_string(css_path).expect("Failed to read Midnight theme main.css file");

        assert!(
            css_content.contains("#121212"),
            "main.css must contain mandated #121212 background color"
        );
        assert!(
            css_content.contains("#e50914"),
            "main.css must contain mandated #e50914 Netflix Red accent color"
        );
        assert!(
            css_content.contains(".app-shell"),
            "main.css must contain .app-shell class rule"
        );
        assert!(
            css_content.contains(".midnight-header"),
            "main.css must contain .midnight-header class rule"
        );
        assert!(
            css_content.contains(".midnight-footer"),
            "main.css must contain .midnight-footer class rule"
        );
    }

    #[test]
    fn scenario6_index_html_structure() {
        let html_path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../index.html");
        let html_content = fs::read_to_string(html_path).expect("Failed to read index.html file");

        assert!(
            html_content.contains("WarpStream"),
            "index.html title must contain WarpStream"
        );
        assert!(
            html_content.contains("crates/frontend/style/main.css"),
            "index.html must link to crates/frontend/style/main.css"
        );
    }

    #[test]
    fn scenario7_format_health_status_ok_disconnected_and_error() {
        let ok_disconnected = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Disconnected,
            version: "1.0.0".into(),
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&ok_disconnected),
            "System Degraded | Database Disconnected"
        );

        let ok_error = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Error("Pool timeout".into()),
            version: "1.0.0".into(),
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&ok_error),
            "System Degraded | Database Error: Pool timeout"
        );
    }

    #[test]
    fn scenario8_format_health_status_catch_all() {
        let down_connected = HealthResponse {
            status: HealthStatus::Down,
            database: DbStatus::Connected,
            version: "1.0.0".into(),
            uptime_seconds: 100,
        };
        assert_eq!(
            format_health_status(&down_connected),
            "Status: Down | Database: Connected"
        );
    }

    #[test]
    fn scenario9_health_badge_class_uncovered_paths() {
        let ok_disconnected = HealthResponse {
            status: HealthStatus::Ok,
            database: DbStatus::Disconnected,
            version: "1.0.0".into(),
            uptime_seconds: 42,
        };
        assert_eq!(
            health_badge_class(Some(&Ok(ok_disconnected))),
            "badge-degraded"
        );

        let degraded_connected = HealthResponse {
            status: HealthStatus::Degraded,
            database: DbStatus::Connected,
            version: "1.0.0".into(),
            uptime_seconds: 42,
        };
        assert_eq!(
            health_badge_class(Some(&Ok(degraded_connected))),
            "badge-degraded"
        );

        let down_connected = HealthResponse {
            status: HealthStatus::Down,
            database: DbStatus::Connected,
            version: "1.0.0".into(),
            uptime_seconds: 42,
        };
        assert_eq!(health_badge_class(Some(&Ok(down_connected))), "badge-error");
    }
}
