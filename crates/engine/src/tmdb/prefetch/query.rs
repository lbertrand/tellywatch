use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::traits::{CatalogStore, ImageCacheStore, ShowMetadataUpdate};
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
    if trimmed.len() < 2 {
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

            let needs_metadata = show.release_year.is_none() || show.overview.is_none();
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
                let image_store = image_store.clone();
                let base_url = base_url.clone();
                let image_base_url = image_base_url.clone();
                let api_key_opt = api_key_opt.clone();
                let show = show_ref.clone();
                let has_local_poster = *has_local_poster_ref;

                join_set.spawn(async move {
                    let _permit = sem.acquire().await.ok()?;
                    let filename = format!("{}.jpg", show.id);

                    if let Some(ref remote_url) = show
                        .poster_url
                        .as_deref()
                        .filter(|u| !u.starts_with('/') && *u != "none")
                    {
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
                        if let Ok(resp) = client.get(&download_url).send().await {
                            if resp.status().is_success() {
                                if let Ok(bytes) = resp.bytes().await {
                                    if let Ok(local_url) =
                                        image_store.save_poster_bytes(&filename, &bytes).await
                                    {
                                        saved_poster_url = Some(local_url);
                                    }
                                }
                            }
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
                                poster_cached: Some(saved_poster_url.is_some()),
                            });
                        }
                    } else if let Some(ref api_key) = api_key_opt {
                        let tv_url = format!(
                            "{}/tv/{}?api_key={api_key}",
                            base_url.trim_end_matches('/'),
                            show.id
                        );

                        if let Ok(resp) = client.get(&tv_url).send().await {
                            if resp.status().is_success() {
                                if let Ok(json) = resp.json::<serde_json::Value>().await {
                                    let fetched_poster = json
                                        .get("poster_path")
                                        .and_then(|v| v.as_str())
                                        .map(|p| p.to_string());
                                    let fetched_year = json
                                        .get("first_air_date")
                                        .and_then(|v| v.as_str())
                                        .and_then(|d| {
                                            let s = d.trim();
                                            if s.len() >= 4 {
                                                s[..4].parse::<u32>().ok()
                                            } else {
                                                None
                                            }
                                        })
                                        .or(show.release_year);
                                    let fetched_overview = json
                                        .get("overview")
                                        .and_then(|v| v.as_str())
                                        .map(|o| o.to_string())
                                        .or(show.overview);

                                    let mut local_poster_url = if has_local_poster {
                                        Some(format!("/api/v1/images/posters/{filename}"))
                                    } else {
                                        None
                                    };

                                    if !has_local_poster {
                                        if let Some(ref path) = fetched_poster {
                                            let download_url = format!(
                                                "{}{}{}",
                                                image_base_url.trim_end_matches('/'),
                                                if path.starts_with('/') { "" } else { "/" },
                                                path
                                            );
                                            if let Ok(img_resp) =
                                                client.get(&download_url).send().await
                                            {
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

                                    let is_cached = local_poster_url.is_some();
                                    let remote_url_to_save = fetched_poster.map(|p| {
                                        format!(
                                            "{}/{}",
                                            image_base_url.trim_end_matches('/'),
                                            p.trim_start_matches('/')
                                        )
                                    });
                                    return Some(ShowMetadataUpdate {
                                        id: show.id,
                                        poster_url: remote_url_to_save,
                                        release_year: fetched_year,
                                        overview: fetched_overview,
                                        poster_cached: Some(is_cached),
                                    });
                                }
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
