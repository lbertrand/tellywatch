use gloo_net::http::Request;
use leptos::prelude::*;
use shared::models::{DbStatus, HealthResponse, HealthStatus};

/// Formats the health status response into a user-friendly string.
pub fn format_health_status(response: &HealthResponse) -> String {
    match (&response.status, &response.database) {
        (HealthStatus::Ok, DbStatus::Connected) => "System Ready | Database Connected".to_string(),
        (HealthStatus::Degraded, DbStatus::Disconnected) => {
            "System Degraded | Database Disconnected".to_string()
        }
        (HealthStatus::Down, DbStatus::Error(database_error)) => {
            format!("System Down | Database Error: {database_error}")
        }
        (HealthStatus::Ok, DbStatus::Disconnected) => {
            "System Degraded | Database Disconnected".to_string()
        }
        (HealthStatus::Ok, DbStatus::Error(database_error)) => {
            format!("System Degraded | Database Error: {database_error}")
        }
        (status, db) => {
            format!("Status: {status:?} | Database: {db:?}")
        }
    }
}

/// Returns the CSS class corresponding to the health status response state.
pub fn health_badge_class(response: Option<&Result<HealthResponse, String>>) -> &'static str {
    match response {
        None => "badge-loading",
        Some(Ok(health)) => match (&health.status, &health.database) {
            (HealthStatus::Ok, DbStatus::Connected) => "badge-ok",
            (HealthStatus::Degraded, _) | (_, DbStatus::Disconnected) => "badge-degraded",
            _ => "badge-error",
        },
        Some(Err(_)) => "badge-error",
    }
}

/// Renders the health badge element from a Result<HealthResponse, String>.
pub fn render_health_badge(health_result: &Result<HealthResponse, String>) -> impl IntoView {
    let badge_class = health_badge_class(Some(health_result));
    let text = match health_result {
        Ok(health_response) => format_health_status(health_response),
        Err(error_message) => format!("Disconnected | {error_message}"),
    };
    view! {
        <span class=badge_class>{text}</span>
    }
}

#[component]
pub fn HealthIndicator() -> impl IntoView {
    let health_resource = LocalResource::new(|| async move {
        match Request::get("/api/v1/health").send().await {
            Ok(http_response) => {
                if http_response.ok() {
                    http_response
                        .json::<HealthResponse>()
                        .await
                        .map_err(|error| error.to_string())
                } else {
                    Err(format!("HTTP Error {}", http_response.status()))
                }
            }
            Err(error) => Err(error.to_string()),
        }
    });

    view! {
        <div class="health-indicator">
            <Suspense fallback=move || view! {
                <span class="badge-loading">"Checking health status..."</span>
            }>
                {move || {
                    health_resource.get().map(|response| render_health_badge(&response))
                }}
            </Suspense>
        </div>
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]

mod tests {
    use super::*;
    use shared::models::{DbStatus, HealthResponse, HealthStatus};

    mod when_formatting_health_status {
        use super::*;

        #[test]
        fn handles_ok_and_connected_status() {
            let response = HealthResponse {
                status: HealthStatus::Ok,
                database: DbStatus::Connected,
                version: "1.0.0".into(),
                uptime_seconds: 100,
            };
            assert_eq!(
                format_health_status(&response),
                "System Ready | Database Connected"
            );
        }

        #[test]
        fn handles_degraded_and_disconnected_status() {
            let response = HealthResponse {
                status: HealthStatus::Degraded,
                database: DbStatus::Disconnected,
                version: "1.0.0".into(),
                uptime_seconds: 100,
            };
            assert_eq!(
                format_health_status(&response),
                "System Degraded | Database Disconnected"
            );
        }

        #[test]
        fn handles_down_and_error_status() {
            let response = HealthResponse {
                status: HealthStatus::Down,
                database: DbStatus::Error("Connection pool exhausted".into()),
                version: "1.0.0".into(),
                uptime_seconds: 0,
            };
            assert_eq!(
                format_health_status(&response),
                "System Down | Database Error: Connection pool exhausted"
            );
        }

        #[test]
        fn handles_ok_with_disconnected_or_error_database() {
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
        fn handles_catch_all_fallback_cases() {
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

            let degraded_connected = HealthResponse {
                status: HealthStatus::Degraded,
                database: DbStatus::Connected,
                version: "1.0.0".into(),
                uptime_seconds: 100,
            };
            assert_eq!(
                format_health_status(&degraded_connected),
                "Status: Degraded | Database: Connected"
            );

            let down_disconnected = HealthResponse {
                status: HealthStatus::Down,
                database: DbStatus::Disconnected,
                version: "1.0.0".into(),
                uptime_seconds: 100,
            };
            assert_eq!(
                format_health_status(&down_disconnected),
                "Status: Down | Database: Disconnected"
            );
        }
    }

    mod when_mapping_health_badge_class {
        use super::*;

        #[test]
        fn returns_loading_badge_when_response_is_none() {
            assert_eq!(health_badge_class(None), "badge-loading");
        }

        #[test]
        fn returns_ok_badge_when_ok_and_connected() {
            let ok_response = HealthResponse {
                status: HealthStatus::Ok,
                database: DbStatus::Connected,
                version: "1.0.0".into(),
                uptime_seconds: 42,
            };
            assert_eq!(health_badge_class(Some(&Ok(ok_response))), "badge-ok");
        }

        #[test]
        fn returns_degraded_badge_when_degraded_or_disconnected() {
            let degraded_response = HealthResponse {
                status: HealthStatus::Degraded,
                database: DbStatus::Disconnected,
                version: "1.0.0".into(),
                uptime_seconds: 42,
            };
            assert_eq!(
                health_badge_class(Some(&Ok(degraded_response))),
                "badge-degraded"
            );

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

            let down_disconnected = HealthResponse {
                status: HealthStatus::Down,
                database: DbStatus::Disconnected,
                version: "1.0.0".into(),
                uptime_seconds: 42,
            };
            assert_eq!(
                health_badge_class(Some(&Ok(down_disconnected))),
                "badge-degraded"
            );
        }

        #[test]
        fn returns_error_badge_for_error_responses_or_down_status() {
            assert_eq!(
                health_badge_class(Some(&Err("Network timeout".into()))),
                "badge-error"
            );

            let down_connected = HealthResponse {
                status: HealthStatus::Down,
                database: DbStatus::Connected,
                version: "1.0.0".into(),
                uptime_seconds: 42,
            };
            assert_eq!(health_badge_class(Some(&Ok(down_connected))), "badge-error");

            let down_error = HealthResponse {
                status: HealthStatus::Down,
                database: DbStatus::Error("disk fault".into()),
                version: "1.0.0".into(),
                uptime_seconds: 42,
            };
            assert_eq!(health_badge_class(Some(&Ok(down_error))), "badge-error");

            let ok_error = HealthResponse {
                status: HealthStatus::Ok,
                database: DbStatus::Error("db offline".into()),
                version: "1.0.0".into(),
                uptime_seconds: 42,
            };
            assert_eq!(health_badge_class(Some(&Ok(ok_error))), "badge-error");
        }

        #[tokio::test]
        async fn renders_health_indicator_in_local_set() {
            let local = tokio::task::LocalSet::new();
            local
                .run_until(async {
                    let _ = any_spawner::Executor::init_tokio();
                    let _owner = leptos::reactive::owner::Owner::new();
                    _owner.set();

                    let html = HealthIndicator().into_view().to_html();
                    assert!(html.contains("health-indicator"));
                    assert!(html.contains("badge-loading"));

                    let ok_response = HealthResponse {
                        status: HealthStatus::Ok,
                        database: DbStatus::Connected,
                        version: "1.0.0".into(),
                        uptime_seconds: 10,
                    };
                    let ok_html = render_health_badge(&Ok(ok_response)).into_view().to_html();
                    assert!(ok_html.contains("badge-ok"));
                    assert!(ok_html.contains("System Ready | Database Connected"));

                    let error_html = render_health_badge(&Err("Timeout".to_string()))
                        .into_view()
                        .to_html();
                    assert!(error_html.contains("badge-error"));
                    assert!(error_html.contains("Disconnected | Timeout"));

                    let degraded_html = render_health_badge(&Ok(HealthResponse {
                        status: HealthStatus::Degraded,
                        database: DbStatus::Disconnected,
                        version: "1.0.0".into(),
                        uptime_seconds: 10,
                    }))
                    .into_view()
                    .to_html();
                    assert!(degraded_html.contains("badge-degraded"));
                })
                .await;
        }
    }
}
