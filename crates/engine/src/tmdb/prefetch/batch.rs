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

#[derive(Debug, PartialEq, Eq)]
pub enum ImageTaskResult {
    Cached(String),
    Unavailable(ShowMetadataUpdate),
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
                    FetchTmdbOutcome::NotFound => {
                        let update = ShowMetadataUpdate {
                            id: show.id,
                            overview: Some("none".to_string()),
                            metadata_status: Some(ShowSyncStatus::Unavailable),
                            ..Default::default()
                        };
                        (Some(update), ShowOutcome::Skipped)
                    }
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
                            title: fetched.title,
                            original_title: fetched.original_title,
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

/// Downloads and caches remote poster and backdrop images to disk for shows needing artwork.
pub async fn cache_remote_images(
    prefetcher: &TmdbPrefetcher,
    store: &dyn CatalogStore,
    image_store: &dyn ImageCacheStore,
    limit: usize,
) -> Result<PrefetchOutcome, EngineError> {
    let shows = store.get_shows_needing_artwork_cache(limit).await?;
    if shows.is_empty() {
        return Ok(PrefetchOutcome::default());
    }

    let mut shows_enriched = 0;
    let mut skipped = 0;
    let mut is_throttled = false;
    let mut cached_poster_ids = Vec::new();
    let mut unavailable_poster_updates = Vec::new();
    let mut cached_backdrop_ids = Vec::new();
    let mut unavailable_backdrop_ids = Vec::new();

    let mut stream = futures::stream::iter(shows)
        .map(|show| {
            let client = &prefetcher.client;
            let delay = prefetcher.rate_limit_delay;
            async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                let poster_filename = format!("{}.jpg", show.id);
                let backdrop_filename = format!("{}.jpg", show.id);

                let mut show_enriched = false;
                let mut show_throttled = false;
                let mut poster_cached = None;
                let mut poster_unavail = None;
                let mut backdrop_cached = None;
                let mut backdrop_unavail = None;

                // 1. Process poster if needed
                if show.poster_status == 0 {
                    if image_store
                        .has_poster(&poster_filename)
                        .await
                        .unwrap_or(false)
                    {
                        poster_cached = Some(show.id.clone());
                    } else if let Some(ref remote_url) = show.poster_url {
                        match client.get(remote_url).send().await {
                            Ok(resp) => {
                                if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
                                    || resp.status().is_server_error()
                                {
                                    show_throttled = true;
                                } else if resp.status() == reqwest::StatusCode::NOT_FOUND
                                    || resp.status().is_client_error()
                                {
                                    poster_unavail = Some(ShowMetadataUpdate {
                                        id: show.id.clone(),
                                        poster_url: Some("none".to_string()),
                                        poster_status: Some(PosterStatus::Unavailable),
                                        ..Default::default()
                                    });
                                } else if resp.status().is_success() {
                                    if let Ok(bytes) = resp.bytes().await {
                                        if image_store
                                            .save_poster_bytes(&poster_filename, &bytes)
                                            .await
                                            .is_ok()
                                        {
                                            poster_cached = Some(show.id.clone());
                                            show_enriched = true;
                                        }
                                    }
                                }
                            }
                            Err(e) if e.is_timeout() || e.is_connect() => {
                                show_throttled = true;
                            }
                            Err(_) => {}
                        }
                    } else {
                        poster_unavail = Some(ShowMetadataUpdate {
                            id: show.id.clone(),
                            poster_status: Some(PosterStatus::Unavailable),
                            ..Default::default()
                        });
                    }
                }

                // 2. Process backdrop if needed
                if show.backdrop_status == 0 {
                    if image_store
                        .has_backdrop(&backdrop_filename)
                        .await
                        .unwrap_or(false)
                    {
                        backdrop_cached = Some(show.id.clone());
                    } else if let Some(ref remote_url) = show.backdrop_url {
                        match client.get(remote_url).send().await {
                            Ok(resp) => {
                                if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
                                    || resp.status().is_server_error()
                                {
                                    show_throttled = true;
                                } else if resp.status() == reqwest::StatusCode::NOT_FOUND
                                    || resp.status().is_client_error()
                                {
                                    backdrop_unavail = Some(show.id.clone());
                                } else if resp.status().is_success() {
                                    if let Ok(bytes) = resp.bytes().await {
                                        if image_store
                                            .save_backdrop_bytes(&backdrop_filename, &bytes)
                                            .await
                                            .is_ok()
                                        {
                                            backdrop_cached = Some(show.id.clone());
                                            show_enriched = true;
                                        }
                                    }
                                }
                            }
                            Err(e) if e.is_timeout() || e.is_connect() => {
                                show_throttled = true;
                            }
                            Err(_) => {}
                        }
                    } else {
                        backdrop_unavail = Some(show.id.clone());
                    }
                }

                let outcome = if show_throttled {
                    ShowOutcome::Throttled
                } else if show_enriched {
                    ShowOutcome::Enriched
                } else {
                    ShowOutcome::Skipped
                };

                (
                    (
                        poster_cached,
                        poster_unavail,
                        backdrop_cached,
                        backdrop_unavail,
                    ),
                    outcome,
                )
            }
        })
        .buffer_unordered(prefetcher.concurrency);

    while let Some(((p_cached, p_unavail, b_cached, b_unavail), outcome)) = stream.next().await {
        match outcome {
            ShowOutcome::Enriched => shows_enriched += 1,
            ShowOutcome::Skipped => skipped += 1,
            ShowOutcome::Throttled => {
                is_throttled = true;
                if let Some(id) = p_cached {
                    cached_poster_ids.push(id);
                }
                if let Some(u) = p_unavail {
                    unavailable_poster_updates.push(u);
                }
                if let Some(id) = b_cached {
                    cached_backdrop_ids.push(id);
                }
                if let Some(id) = b_unavail {
                    unavailable_backdrop_ids.push(id);
                }
                break;
            }
            ShowOutcome::Failed => {}
        }
        if let Some(id) = p_cached {
            cached_poster_ids.push(id);
            if cached_poster_ids.len() >= 50 {
                store.mark_posters_cached(&cached_poster_ids).await?;
                cached_poster_ids.clear();
            }
        }
        if let Some(u) = p_unavail {
            unavailable_poster_updates.push(u);
            if unavailable_poster_updates.len() >= 50 {
                store
                    .update_shows_metadata_batch(&unavailable_poster_updates)
                    .await?;
                unavailable_poster_updates.clear();
            }
        }
        if let Some(id) = b_cached {
            cached_backdrop_ids.push(id);
            if cached_backdrop_ids.len() >= 50 {
                for bid in &cached_backdrop_ids {
                    store.mark_backdrop_cached(bid).await?;
                }
                cached_backdrop_ids.clear();
            }
        }
        if let Some(id) = b_unavail {
            unavailable_backdrop_ids.push(id);
            if unavailable_backdrop_ids.len() >= 50 {
                for bid in &unavailable_backdrop_ids {
                    store.mark_backdrop_unavailable(bid).await?;
                }
                unavailable_backdrop_ids.clear();
            }
        }
    }

    if !cached_poster_ids.is_empty() {
        store.mark_posters_cached(&cached_poster_ids).await?;
    }
    if !unavailable_poster_updates.is_empty() {
        store
            .update_shows_metadata_batch(&unavailable_poster_updates)
            .await?;
    }
    for bid in &cached_backdrop_ids {
        store.mark_backdrop_cached(bid).await?;
    }
    for bid in &unavailable_backdrop_ids {
        store.mark_backdrop_unavailable(bid).await?;
    }

    Ok(PrefetchOutcome {
        shows_enriched,
        skipped,
        is_throttled,
    })
}
