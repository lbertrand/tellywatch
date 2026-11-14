use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use shared::models::RichShowDetail;

pub use crate::state::ShowsState;

/// Evaluates whether a rich show detail represents an unhydrated record (missing deep metadata).
pub fn is_unhydrated(detail: &RichShowDetail) -> bool {
    detail.status.is_none() && detail.backdrop_url.is_none() && detail.trailer.is_none()
}

/// Handler for `GET /api/v1/shows/:id`.
///
/// Queries `ShowDetailStore` for cached show details in under 10ms.
/// If the show is unhydrated, dispatches the show ID to the Lane 1 priority metadata channel.
/// If not found in `ShowDetailStore`, attempts to fallback to `CatalogStore`.
/// Returns 404 NOT FOUND if the show is unknown locally.
pub async fn get_show_detail(
    State(state): State<ShowsState>,
    Path(id): Path<String>,
) -> Result<Json<RichShowDetail>, (StatusCode, String)> {
    match state.show_detail_store.get_show_detail(&id).await {
        Ok(Some(mut detail)) => {
            let canonical_id = detail.id.clone();
            let unhydrated = is_unhydrated(&detail);
            let in_queue = state
                .queue_store
                .is_show_pending_hydration(&canonical_id)
                .await
                .unwrap_or(false);

            let is_stale_returning = detail.status.as_deref() == Some("Returning Series")
                && match &detail.next_episode_to_air {
                    None => true,
                    Some(ep) => {
                        let now_secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        let (y, m, d) = engine::pure::daily_export::days_to_ymd(now_secs / 86400);
                        let today = format!("{y:04}-{m:02}-{d:02}");
                        ep.air_date.as_str() <= today.as_str()
                    }
                };

            if (unhydrated || is_stale_returning) && !in_queue {
                let _ = state
                    .queue_store
                    .push_tmdb_job(
                        "sync_show",
                        &canonical_id,
                        -1,
                        100,
                        detail.popularity.unwrap_or(0.0),
                    )
                    .await;
                let _ = state.priority_tx.try_send(canonical_id.clone());
            }
            detail.is_hydrated = !unhydrated;
            detail.is_pending_hydration = unhydrated || in_queue;
            if detail.poster_url.is_some() {
                detail.poster_url = Some(format!("/api/v1/images/posters/{canonical_id}.jpg"));
            }
            if detail.backdrop_url.is_some() {
                detail.backdrop_url = Some(format!("/api/v1/images/backdrops/{canonical_id}.jpg"));
            }
            Ok(Json(detail))
        }
        Ok(None) => match state.catalog_store.get_show_by_id(&id).await {
            Ok(Some(catalog_show)) => {
                let popularity = catalog_show.popularity.unwrap_or(0.0);
                let rich = RichShowDetail {
                    id: catalog_show.id.clone(),
                    title: catalog_show.title,
                    release_year: catalog_show.release_year,
                    overview: catalog_show.overview,
                    poster_url: catalog_show.poster_url,
                    provider_ids: catalog_show.provider_ids,
                    popularity: catalog_show.popularity,
                    imdb_id: catalog_show.imdb_id,
                    tvdb_id: catalog_show.tvdb_id,
                    is_hydrated: false,
                    is_pending_hydration: true,
                    ..Default::default()
                };
                let _ = state
                    .queue_store
                    .push_tmdb_job("sync_show", &id, -1, 100, popularity)
                    .await;
                let _ = state.priority_tx.try_send(id.clone());
                Ok(Json(rich))
            }
            Ok(None) => Err((StatusCode::NOT_FOUND, format!("Show not found: {id}"))),
            Err(error) => Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to retrieve show from catalog: {error}"),
            )),
        },
        Err(error) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to retrieve show detail: {error}"),
        )),
    }
}

/// Router providing the `GET /api/v1/shows/:id` route.
pub struct ShowsRouter;

impl ShowsRouter {
    pub fn router() -> Router<crate::state::ServerState> {
        Router::new().route("/api/v1/shows/{id}", get(get_show_detail))
    }
}
