use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use shared::models::RichShowDetail;

pub use crate::state::ShowsState;

/// Evaluates whether a rich show detail represents an unhydrated record.
pub fn is_unhydrated(detail: &RichShowDetail) -> bool {
    !detail.is_hydrated
}

/// Handler for `GET /api/v1/shows/:id`.
///
/// Queries `ShowDetailStore` for cached show details in under 10ms.
/// If the show is unhydrated, dispatches the show ID to the priority metadata channel.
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
            let is_high_priority_queued = state
                .queue_store
                .has_high_priority_tmdb_job(&canonical_id, 100)
                .await
                .unwrap_or(false);

            let is_stale = if !unhydrated {
                state
                    .show_detail_store
                    .is_show_stale(&canonical_id, 86400)
                    .await
                    .unwrap_or(false)
            } else {
                true
            };

            if (unhydrated || is_stale) && !is_high_priority_queued {
                let reason = if unhydrated {
                    "unhydrated"
                } else {
                    "stale (> 24h)"
                };
                tracing::info!(
                    "Enqueued priority-100 hydration for show {} (\"{}\") [reason: {reason}]",
                    canonical_id,
                    detail.title
                );
                let _ = state
                    .queue_store
                    .push_tmdb_job(
                        "show",
                        &canonical_id,
                        -1,
                        100,
                        detail.popularity.unwrap_or(0.0),
                    )
                    .await;
                let _ = state.priority_tx.try_send(canonical_id.clone());
            }
            if !unhydrated {
                let is_non_uk = detail
                    .origin_country
                    .as_deref()
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(|c| !c.eq_ignore_ascii_case("GB") && !c.eq_ignore_ascii_case("UK"))
                    .unwrap_or(false);
                let lacks_uk = detail
                    .availability
                    .as_ref()
                    .map(|a| a.lacks_confirmed_uk_schedule)
                    .unwrap_or(false);

                if is_non_uk && lacks_uk {
                    if let (Some(ref tmdb_client), Some(ref wp_cache)) =
                        (&state.tmdb_client, &state.watch_provider_cache)
                    {
                        let latest_season = detail
                            .availability
                            .as_ref()
                            .and_then(|a| {
                                a.next_to_watch
                                    .as_ref()
                                    .map(|n| n.season_number)
                                    .or_else(|| a.episode_status.keys().map(|(s, _)| *s).max())
                            })
                            .filter(|&s| s > 0);
                        if let Some(season_num) = latest_season {
                            let client = tmdb_client.clone();
                            let cache = wp_cache.clone();
                            let region = state
                                .config_store
                                .get_region()
                                .await
                                .unwrap_or_else(|_| "GB".to_string());
                            let show_id_bg = canonical_id.clone();
                            let (tx, rx) = tokio::sync::oneshot::channel::<bool>();
                            tokio::spawn(async move {
                                let has_providers = match client
                                    .fetch_tv_watch_providers_cached(
                                        &show_id_bg,
                                        Some(season_num),
                                        &region,
                                        &*cache,
                                    )
                                    .await
                                {
                                    Ok(res) => !res.provider_ids.is_empty(),
                                    Err(e) => {
                                        tracing::debug!(
                                            "Background season watch/providers check failed for {show_id_bg} S{season_num}: {e}"
                                        );
                                        false
                                    }
                                };
                                let _ = tx.send(has_providers);
                            });

                            if let Ok(Ok(true)) = tokio::time::timeout(
                                std::time::Duration::from_millis(1500),
                                rx,
                            )
                            .await
                            {
                                if let Ok(Some(refreshed)) =
                                    state.show_detail_store.get_show_detail(&canonical_id).await
                                {
                                    detail = refreshed;
                                }
                            }
                        }
                    }
                }
            }

            detail.is_pending_hydration = unhydrated;
            Ok(Json(detail))
        }
        Ok(None) => match state.catalog_store.get_show_by_id(&id).await {
            Ok(Some(catalog_show)) => {
                let popularity = catalog_show.popularity.unwrap_or(0.0);
                tracing::info!(
                    "Enqueued priority-100 hydration for catalog show {} (\"{}\") [reason: initial view]",
                    catalog_show.id,
                    catalog_show.title
                );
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
                    .push_tmdb_job("show", &id, -1, 100, popularity)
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
