use futures::StreamExt;
use shared::models::{EngineError, PrefetchOutcome};

use super::TmdbPrefetcher;
use crate::traits::{CatalogStore, ImageCacheStore, ShowMetadataUpdate};

#[derive(Debug, PartialEq, Eq)]
pub enum ShowOutcome {
    Enriched,
    Skipped,
    Throttled,
    Failed,
}

/// Prefetches top popular shows, prioritizing local cache and falling back to TMDB.
pub async fn prefetch_top_popular(
    prefetcher: &TmdbPrefetcher,
    store: &dyn CatalogStore,
    image_store: &dyn ImageCacheStore,
    limit: usize,
) -> Result<PrefetchOutcome, EngineError> {
    let shows = store.get_unhydrated_shows_metadata(limit).await?;
    if shows.is_empty() {
        return Ok(PrefetchOutcome::default());
    }

    let api_key_opt = prefetcher.resolve_api_key().await;
    let mut shows_enriched = 0;
    let mut skipped = 0;
    let mut is_throttled = false;
    let mut pending_updates = Vec::new();
    let mut pending_cached_ids = Vec::new();

    for show in shows {
        let filename = format!("{}.jpg", show.id);
        if image_store.has_poster(&filename).await.unwrap_or(false) {
            pending_cached_ids.push(show.id.clone());
            skipped += 1;
            continue;
        }

        if !prefetcher.rate_limit_delay.is_zero() {
            tokio::time::sleep(prefetcher.rate_limit_delay).await;
        }

        let mut poster_path_or_url = show.poster_url.clone();
        let mut release_year = show.release_year;
        let mut overview = show.overview.clone();

        if poster_path_or_url.is_none() || overview.is_none() || release_year.is_none() {
            let mut api_url = format!(
                "{}/tv/{}",
                prefetcher.base_url.trim_end_matches('/'),
                show.id
            );
            if let Some(ref key) = api_key_opt {
                api_url.push_str(&format!("?api_key={key}"));
            }
            match prefetcher.client.get(&api_url).send().await {
                Ok(resp) => {
                    if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                        is_throttled = true;
                        break;
                    }
                    if resp.status().is_success() {
                        if let Ok(json) = resp.json::<serde_json::Value>().await {
                            if let Some(p) = json.get("poster_path").and_then(|v| v.as_str()) {
                                poster_path_or_url = Some(p.to_string());
                            }
                            if overview.is_none() {
                                overview = json
                                    .get("overview")
                                    .and_then(|v| v.as_str())
                                    .map(|s| s.to_string());
                            }
                            if release_year.is_none() {
                                release_year = json
                                    .get("first_air_date")
                                    .and_then(|v| v.as_str())
                                    .and_then(|d| {
                                        let s = d.trim();
                                        if s.len() >= 4 {
                                            s[..4].parse::<u32>().ok()
                                        } else {
                                            None
                                        }
                                    });
                            }
                        }
                    }
                }
                Err(_) => break,
            }
        }

        let mut remote_url_to_save = None;
        let mut is_cached = false;

        if let Some(poster_ref) = poster_path_or_url {
            let download_url =
                if poster_ref.starts_with("http://") || poster_ref.starts_with("https://") {
                    poster_ref.clone()
                } else {
                    format!(
                        "{}/{}",
                        prefetcher.image_base_url.trim_end_matches('/'),
                        poster_ref.trim_start_matches('/')
                    )
                };
            remote_url_to_save = Some(download_url.clone());

            if prefetcher.download_images {
                match prefetcher.client.get(&download_url).send().await {
                    Ok(resp) => {
                        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                            is_throttled = true;
                            break;
                        }
                        if resp.status().is_success() {
                            if let Ok(bytes) = resp.bytes().await {
                                if image_store
                                    .save_poster_bytes(&filename, &bytes)
                                    .await
                                    .is_ok()
                                {
                                    is_cached = true;
                                }
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
        }

        pending_updates.push(ShowMetadataUpdate {
            id: show.id.clone(),
            poster_url: remote_url_to_save,
            release_year,
            overview,
            poster_cached: Some(is_cached),
        });
        shows_enriched += 1;
    }

    if !pending_cached_ids.is_empty() {
        store.mark_posters_cached(&pending_cached_ids).await?;
    }
    if !pending_updates.is_empty() {
        store.update_shows_metadata_batch(&pending_updates).await?;
    }

    Ok(PrefetchOutcome {
        shows_enriched,
        skipped,
        is_throttled,
    })
}

/// Ingests metadata only (overview, release year, remote poster URL) in high-throughput concurrent batches.
pub async fn prefetch_metadata(
    prefetcher: &TmdbPrefetcher,
    store: &dyn CatalogStore,
    limit: usize,
) -> Result<PrefetchOutcome, EngineError> {
    let api_key_opt = prefetcher.resolve_api_key().await;
    let shows = store.get_shows_needing_metadata(limit).await?;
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
                let mut api_url = format!("{}/tv/{}", base_url.trim_end_matches('/'), show.id);
                if let Some(key) = api_key {
                    api_url.push_str(&format!("?api_key={key}"));
                }
                match client.get(&api_url).send().await {
                    Ok(resp) => {
                        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                            return (None, ShowOutcome::Throttled);
                        }
                        if resp.status().is_success() {
                            if let Ok(json) = resp.json::<serde_json::Value>().await {
                                let overview = json
                                    .get("overview")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                                let release_year = json
                                    .get("first_air_date")
                                    .and_then(|v| v.as_str())
                                    .and_then(|d| {
                                        let s = d.trim();
                                        if s.len() >= 4 {
                                            s[..4].parse::<u32>().ok()
                                        } else {
                                            None
                                        }
                                    });
                                let poster_url = if let Some(p) =
                                    json.get("poster_path").and_then(|v| v.as_str())
                                {
                                    format!(
                                        "{}/{}",
                                        image_base_url.trim_end_matches('/'),
                                        p.trim_start_matches('/')
                                    )
                                } else {
                                    "none".to_string()
                                };
                                let has_no_poster = poster_url == "none";
                                let update = ShowMetadataUpdate {
                                    id: show.id,
                                    poster_url: Some(poster_url),
                                    release_year,
                                    overview: Some(overview),
                                    poster_cached: if has_no_poster {
                                        Some(true)
                                    } else {
                                        Some(false)
                                    },
                                };
                                return (Some(update), ShowOutcome::Enriched);
                            }
                        }
                        (None, ShowOutcome::Failed)
                    }
                    Err(_) => (None, ShowOutcome::Failed),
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
