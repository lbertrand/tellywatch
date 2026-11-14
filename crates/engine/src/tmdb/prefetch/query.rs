use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::Mutex;

use super::{FetchTmdbOutcome, TmdbPrefetcher};
use crate::traits::{
    CatalogStore, ImageCacheStore, PosterStatus, ShowMetadataUpdate, ShowSyncStatus,
};
use shared::models::{EngineError, ShowSearchResult};

/// Context parameters for enriching shows from a search query.
pub struct QueryEnrichContext<'a> {
    pub client: &'a reqwest::Client,
    pub base_url: &'a str,
    pub image_base_url: &'a str,
    pub api_key: Option<String>,
    pub in_flight: &'a Arc<Mutex<HashSet<String>>>,
}

/// Enriches search query results in the background, downloading posters and metadata.
pub async fn enrich_query_shows(
    ctx: QueryEnrichContext<'_>,
    query: &str,
    store: Arc<dyn CatalogStore>,
    image_store: Arc<dyn ImageCacheStore>,
) -> Result<Vec<ShowSearchResult>, EngineError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut results = store.search_shows(trimmed).await?;

    let mut shows_needing_enrichment = Vec::new();
    {
        let mut in_flight_guard = ctx.in_flight.lock().await;
        for show in &mut results {
            let filename = format!("{}.jpg", show.id);
            let has_local_poster = matches!(image_store.has_poster(&filename).await, Ok(true));
            if has_local_poster {
                let local_url = format!("/api/v1/images/posters/{filename}");
                show.poster_url = Some(local_url);
            }

            let needs_metadata =
                show.release_year.is_none() || show.overview.is_none() || show.imdb_id.is_none();
            if (!has_local_poster || needs_metadata) && !in_flight_guard.contains(&show.id) {
                in_flight_guard.insert(show.id.clone());
                shows_needing_enrichment.push((show.clone(), has_local_poster));
            }
        }
    }

    if !shows_needing_enrichment.is_empty() {
        let client = ctx.client.clone();
        let store = store.clone();
        let image_store = image_store.clone();
        let base_url = ctx.base_url.to_string();
        let image_base_url = ctx.image_base_url.to_string();
        let in_flight = ctx.in_flight.clone();
        let api_key_opt = ctx.api_key;

        tokio::spawn(async move {
            let semaphore = Arc::new(tokio::sync::Semaphore::new(3));
            let mut join_set = tokio::task::JoinSet::new();

            for (show_ref, has_local_poster_ref) in &shows_needing_enrichment {
                let sem = semaphore.clone();
                let client = client.clone();
                let store = store.clone();
                let image_store = image_store.clone();
                let base_url = base_url.clone();
                let image_base_url = image_base_url.clone();
                let api_key_opt = api_key_opt.clone();
                let show = show_ref.clone();
                let has_local_poster = *has_local_poster_ref;

                join_set.spawn(async move {
                    let _permit = sem.acquire().await.ok()?;
                    let filename = format!("{}.jpg", show.id);

                    let should_fetch_tmdb = api_key_opt.is_some()
                        || (!base_url.starts_with("https://api.themoviedb.org")
                            && !base_url.starts_with("http://api.themoviedb.org"));
                    let outcome = if should_fetch_tmdb {
                        TmdbPrefetcher::fetch_tmdb_show(
                            &client,
                            &base_url,
                            api_key_opt.as_deref(),
                            &show.id,
                        )
                        .await
                    } else {
                        FetchTmdbOutcome::NotFound
                    };

                    if let FetchTmdbOutcome::Success(fetched) = outcome {
                        let mut local_poster_url = if has_local_poster {
                            Some(format!("/api/v1/images/posters/{filename}"))
                        } else {
                            None
                        };

                        if !has_local_poster {
                            if let Some(ref path) = fetched.poster_path {
                                let download_url = format!(
                                    "{}{}{}",
                                    image_base_url.trim_end_matches('/'),
                                    if path.starts_with('/') { "" } else { "/" },
                                    path
                                );
                                if let Ok(img_resp) = client.get(&download_url).send().await {
                                    if img_resp.status().is_success() {
                                        if let Ok(bytes) = img_resp.bytes().await {
                                            if let Ok(saved_url) = image_store
                                                .save_poster_bytes(&filename, &bytes)
                                                .await
                                            {
                                                local_poster_url = Some(saved_url);
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        let is_cached = local_poster_url.is_some() || fetched.poster_path.is_none();
                        let remote_url_to_save = fetched.poster_path.as_ref().map(|p| {
                            format!(
                                "{}/{}",
                                image_base_url.trim_end_matches('/'),
                                p.trim_start_matches('/')
                            )
                        });

                        return Some(ShowMetadataUpdate {
                            id: show.id,
                            title: fetched.title.or(Some(show.title)),
                            original_title: fetched.original_title,
                            poster_url: remote_url_to_save,
                            release_year: fetched.release_year.or(show.release_year),
                            overview: fetched.overview.or(show.overview),
                            poster_status: Some(if is_cached {
                                PosterStatus::Cached
                            } else {
                                PosterStatus::Remote
                            }),
                            imdb_id: fetched.imdb_id.or(show.imdb_id),
                            tvdb_id: fetched.tvdb_id.or(show.tvdb_id),
                            metadata_status: Some(ShowSyncStatus::Completed),
                        });
                    } else if should_fetch_tmdb && outcome == FetchTmdbOutcome::NotFound {
                        return Some(ShowMetadataUpdate {
                            id: show.id,
                            metadata_status: Some(ShowSyncStatus::Unavailable),
                            ..Default::default()
                        });
                    } else {
                        let raw_poster = store.get_raw_poster_url(&show.id).await.ok().flatten();
                        let candidate_url = show
                            .poster_url
                            .as_deref()
                            .filter(|u| !u.starts_with('/') && *u != "none")
                            .or(raw_poster.as_deref());

                        if let Some(remote_url) = candidate_url {
                            let download_url = if remote_url.starts_with("http://")
                                || remote_url.starts_with("https://")
                            {
                                remote_url.to_string()
                            } else {
                                format!(
                                    "{}/{}",
                                    image_base_url.trim_end_matches('/'),
                                    remote_url.trim_start_matches('/')
                                )
                            };

                            let mut saved_poster_url = None;
                            let mut poster_unavailable = false;
                            if let Ok(resp) = client.get(&download_url).send().await {
                            if resp.status().is_success() {
                                if let Ok(bytes) = resp.bytes().await {
                                    if let Ok(local_url) =
                                        image_store.save_poster_bytes(&filename, &bytes).await
                                    {
                                        saved_poster_url = Some(local_url);
                                    }
                                }
                            } else if resp.status() == reqwest::StatusCode::NOT_FOUND
                                || (resp.status().is_client_error()
                                    && resp.status() != reqwest::StatusCode::TOO_MANY_REQUESTS)
                            {
                                poster_unavailable = true;
                            }
                        }

                        if poster_unavailable {
                            return Some(ShowMetadataUpdate {
                                id: show.id,
                                poster_url: None,
                                release_year: show.release_year,
                                overview: show.overview,
                                poster_status: Some(PosterStatus::Unavailable),
                                imdb_id: show.imdb_id,
                                tvdb_id: show.tvdb_id,
                                metadata_status: Some(ShowSyncStatus::Pending),
                                ..Default::default()
                            });
                        }

                        if saved_poster_url.is_some()
                            || show.release_year.is_some()
                            || show.overview.is_some()
                        {
                            return Some(ShowMetadataUpdate {
                                id: show.id,
                                poster_url: None,
                                release_year: show.release_year,
                                overview: show.overview,
                                poster_status: Some(if saved_poster_url.is_some() {
                                    PosterStatus::Cached
                                } else {
                                    PosterStatus::Remote
                                }),
                                imdb_id: show.imdb_id,
                                tvdb_id: show.tvdb_id,
                                metadata_status: Some(ShowSyncStatus::Pending),
                                ..Default::default()
                            });
                        }
                    }
                }

                None
            });
            }

            let mut updates = Vec::new();
            while let Some(res) = join_set.join_next().await {
                if let Ok(Some(update)) = res {
                    updates.push(update);
                }
            }

            if !updates.is_empty() {
                let _ = store.update_shows_metadata_batch(&updates).await;
            }

            let mut in_flight_guard = in_flight.lock().await;
            for (show, _) in &shows_needing_enrichment {
                in_flight_guard.remove(&show.id);
            }
        });
    }

    Ok(results)
}
