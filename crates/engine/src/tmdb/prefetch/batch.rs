use futures::StreamExt;
use shared::models::{EngineError, PrefetchOutcome};

use super::{FetchTmdbOutcome, TmdbPrefetcher};
use crate::traits::{
    CatalogStore, ImageCacheStore, PosterStatus, ShowMetadataUpdate, ShowSyncStatus,
};

#[derive(Debug, PartialEq, Eq)]
pub enum ShowOutcome {
    Enriched,
    Skipped,
    Throttled,
    Failed,
}

/// Ingests metadata only (overview, release year, remote poster URL, external IDs) in high-throughput concurrent batches.
pub async fn prefetch_metadata(
    prefetcher: &TmdbPrefetcher,
    store: &dyn CatalogStore,
    limit: usize,
) -> Result<PrefetchOutcome, EngineError> {
    let api_key_opt = prefetcher.resolve_api_key().await;
    let shows = store.get_shows_missing_metadata(limit).await?;
    if shows.is_empty() {
        return Ok(PrefetchOutcome::default());
    }

    let mut shows_enriched = 0;
    let mut skipped = 0;
    let mut is_throttled = false;
    let mut pending_batch = Vec::new();

    let mut stream = futures::stream::iter(shows)
        .map(|show| {
            let client = &prefetcher.client;
            let base_url = &prefetcher.base_url;
            let image_base_url = &prefetcher.image_base_url;
            let api_key = api_key_opt.as_deref();
            let delay = prefetcher.rate_limit_delay;
            async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let outcome =
                    TmdbPrefetcher::fetch_tmdb_show(client, base_url, api_key, &show.id).await;
                match outcome {
                    FetchTmdbOutcome::Throttled => (None, ShowOutcome::Throttled),
                    FetchTmdbOutcome::Success(fetched) => {
                        let poster_url = fetched.poster_path.map(|p| {
                            format!(
                                "{}/{}",
                                image_base_url.trim_end_matches('/'),
                                p.trim_start_matches('/')
                            )
                        });
                        let has_no_poster = poster_url.is_none();
                        let update = ShowMetadataUpdate {
                            id: show.id,
                            poster_url,
                            release_year: fetched.release_year,
                            overview: fetched.overview,
                            poster_status: Some(if has_no_poster {
                                PosterStatus::Unavailable
                            } else {
                                PosterStatus::Remote
                            }),
                            imdb_id: fetched.imdb_id,
                            tvdb_id: fetched.tvdb_id,
                            metadata_status: Some(ShowSyncStatus::Completed),
                        };
                        (Some(update), ShowOutcome::Enriched)
                    }
                    _ => (None, ShowOutcome::Failed),
                }
            }
        })
        .buffer_unordered(prefetcher.concurrency);

    while let Some((update_opt, outcome)) = stream.next().await {
        match outcome {
            ShowOutcome::Enriched => shows_enriched += 1,
            ShowOutcome::Skipped => skipped += 1,
            ShowOutcome::Throttled => {
                is_throttled = true;
                if let Some(update) = update_opt {
                    pending_batch.push(update);
                }
                break;
            }
            ShowOutcome::Failed => {}
        }
        if let Some(update) = update_opt {
            pending_batch.push(update);
            if pending_batch.len() >= 50 {
                store.update_shows_metadata_batch(&pending_batch).await?;
                pending_batch.clear();
            }
        }
    }

    if !pending_batch.is_empty() {
        store.update_shows_metadata_batch(&pending_batch).await?;
    }

    Ok(PrefetchOutcome {
        shows_enriched,
        skipped,
        is_throttled,
    })
}

/// Downloads and caches remote poster images to disk for shows that have remote poster URLs.
pub async fn cache_remote_images(
    prefetcher: &TmdbPrefetcher,
    store: &dyn CatalogStore,
    image_store: &dyn ImageCacheStore,
    limit: usize,
) -> Result<PrefetchOutcome, EngineError> {
    let shows = store.get_shows_needing_image_cache(limit).await?;
    if shows.is_empty() {
        return Ok(PrefetchOutcome::default());
    }

    let mut shows_enriched = 0;
    let mut skipped = 0;
    let mut is_throttled = false;
    let mut cached_ids = Vec::new();

    let mut stream = futures::stream::iter(shows)
        .map(|show| {
            let client = &prefetcher.client;
            let delay = prefetcher.rate_limit_delay;
            async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let filename = format!("{}.jpg", show.id);
                if image_store.has_poster(&filename).await.unwrap_or(false) {
                    return (Some(show.id), ShowOutcome::Skipped);
                }
                if let Some(ref remote_url) = show.poster_url {
                    match client.get(remote_url).send().await {
                        Ok(resp) => {
                            if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                                return (None, ShowOutcome::Throttled);
                            }
                            if resp.status().is_success() {
                                if let Ok(bytes) = resp.bytes().await {
                                    if image_store
                                        .save_poster_bytes(&filename, &bytes)
                                        .await
                                        .is_ok()
                                    {
                                        return (Some(show.id), ShowOutcome::Enriched);
                                    }
                                }
                            }
                            (None, ShowOutcome::Failed)
                        }
                        Err(_) => (None, ShowOutcome::Failed),
                    }
                } else {
                    (None, ShowOutcome::Skipped)
                }
            }
        })
        .buffer_unordered(prefetcher.concurrency);

    while let Some((id_opt, outcome)) = stream.next().await {
        match outcome {
            ShowOutcome::Enriched => shows_enriched += 1,
            ShowOutcome::Skipped => skipped += 1,
            ShowOutcome::Throttled => {
                is_throttled = true;
                if let Some(id) = id_opt {
                    cached_ids.push(id);
                }
                break;
            }
            ShowOutcome::Failed => {}
        }
        if let Some(id) = id_opt {
            cached_ids.push(id);
            if cached_ids.len() >= 50 {
                store.mark_posters_cached(&cached_ids).await?;
                cached_ids.clear();
            }
        }
    }

    if !cached_ids.is_empty() {
        store.mark_posters_cached(&cached_ids).await?;
    }

    Ok(PrefetchOutcome {
        shows_enriched,
        skipped,
        is_throttled,
    })
}
