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
        (HealthStatus::Down, DbStatus::Error(err)) => {
            format!("System Down | Database Error: {err}")
        }
        (HealthStatus::Ok, DbStatus::Disconnected) => {
            "System Degraded | Database Disconnected".to_string()
        }
        (HealthStatus::Ok, DbStatus::Error(err)) => {
            format!("System Degraded | Database Error: {err}")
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
        Some(Ok(res)) => match (&res.status, &res.database) {
            (HealthStatus::Ok, DbStatus::Connected) => "badge-ok",
            (HealthStatus::Degraded, _) | (_, DbStatus::Disconnected) => "badge-degraded",
            _ => "badge-error",
        },
        Some(Err(_)) => "badge-error",
    }
}

#[component]
pub fn HealthIndicator() -> impl IntoView {
    let health_resource = LocalResource::new(|| async move {
        match Request::get("/api/v1/health").send().await {
            Ok(resp) => {
                if resp.ok() {
                    resp.json::<HealthResponse>()
                        .await
                        .map_err(|err| err.to_string())
                } else {
                    Err(format!("HTTP Error {}", resp.status()))
                }
            }
            Err(err) => Err(err.to_string()),
        }
    });

    view! {
        <div class="health-indicator">
            <Suspense fallback=move || view! {
                <span class="badge-loading">"Checking health status..."</span>
            }>
                {move || {
                    health_resource.get().map(|res| {
                        let inner_res = &*res;
                        let badge_cls = health_badge_class(Some(inner_res));
                        let text = match inner_res {
                            Ok(health_resp) => format_health_status(health_resp),
                            Err(err) => format!("Disconnected | {err}"),
                        };
                        view! {
                            <span class=badge_cls>{text}</span>
                        }
                    })
                }}
            </Suspense>
        </div>
    }
}
