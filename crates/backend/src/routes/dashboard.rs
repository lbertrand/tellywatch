use axum::{extract::State, http::StatusCode, routing::get, Json, Router};
use shared::models::DashboardData;

pub use crate::state::DashboardState;

/// Handler for `GET /api/v1/dashboard`.
///
/// Queries `DashboardStore` for integrated upcoming drops, trending titles matching
/// enabled subscriptions, and continue watching / up next entries in an atomic payload.
pub async fn get_dashboard_handler(
    State(state): State<DashboardState>,
) -> Result<Json<DashboardData>, (StatusCode, String)> {
    match state.dashboard_store.get_dashboard_data().await {
        Ok(mut data) => {
            for entry in data
                .continue_watching
                .iter_mut()
                .chain(data.up_next.iter_mut())
            {
                if let Some(ref mut avail) = entry.availability {
                    avail.episode_status.clear();
                }
            }
            Ok(Json(data))
        }
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve dashboard data: {error}"),
        )),
    }
}

/// Router providing the `GET /api/v1/dashboard` route.
pub struct DashboardRouter;

impl DashboardRouter {
    pub fn router() -> Router<crate::state::ServerState> {
        Router::new().route("/api/v1/dashboard", get(get_dashboard_handler))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::MockDashboardStore;
    use shared::models::{
        AvailabilityBadge, DateSource, RegionalDate, ShowAvailability, ShowProgress, WatchCategory,
        WatchlistEntry,
    };
    use std::collections::BTreeMap;
    use std::sync::Arc;

    #[tokio::test]
    async fn get_dashboard_handler_strips_episode_status_while_preserving_summary_fields() {
        let mut episode_status = BTreeMap::new();
        episode_status.insert(
            (1, 1),
            RegionalDate::Confirmed {
                date: "2026-01-01".into(),
                air_time: None,
                network_or_provider: Some("BBC iPlayer".into()),
                source: DateSource::UkDomestic,
            },
        );
        let entry = WatchlistEntry {
            show_id: "101".into(),
            title: "Line of Duty".into(),
            poster_url: None,
            provider_ids: vec!["bbc_iplayer".into()],
            progress: ShowProgress {
                total_episodes: 6,
                watched_episodes: 1,
                percentage: 16.6,
                up_next: None,
                is_completed: false,
            },
            in_watchlist: true,
            status: Some("Returning Series".into()),
            availability: Some(ShowAvailability {
                show_id: "101".into(),
                category: WatchCategory::AvailableNow { in_progress: true },
                badge: AvailabilityBadge::AvailableNow,
                watch_on: vec!["BBC iPlayer".into()],
                episode_status,
                ..Default::default()
            }),
        };

        let store = MockDashboardStore::with_data(DashboardData {
            continue_watching: vec![entry.clone()],
            up_next: vec![entry],
            ..Default::default()
        });
        let state = DashboardState {
            dashboard_store: Arc::new(store),
        };

        let Json(data) = get_dashboard_handler(State(state)).await.unwrap();
        assert!(data.continue_watching[0]
            .availability
            .as_ref()
            .unwrap()
            .episode_status
            .is_empty());
        assert!(data.up_next[0]
            .availability
            .as_ref()
            .unwrap()
            .episode_status
            .is_empty());

        let json = serde_json::to_string(&data).unwrap();
        assert!(!json.contains("episode_status"));
        assert!(json.contains("AvailableNow"));
        assert!(json.contains("BBC iPlayer"));
    }
}
