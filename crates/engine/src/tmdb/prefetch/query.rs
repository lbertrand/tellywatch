use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::Mutex;

use super::{FetchTmdbOutcome, TmdbPrefetcher};
use crate::traits::{
    CatalogStore, PosterStatus, ShowMetadataUpdate, ShowSyncStatus,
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

/// Enriches search query results in the background with TMDB CDN artwork and metadata.
pub async fn enrich_query_shows(
    ctx: QueryEnrichContext<'_>,
    query: &str,
    store: Arc<dyn CatalogStore>,
) -> Result<Vec<ShowSearchResult>, EngineError> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let results = store.search_shows(trimmed).await?;

    let mut shows_needing_enrichment = Vec::new();
    {
        let mut in_flight_guard = ctx.in_flight.lock().await;
        for show in &results {
            let has_poster = show
                .poster_url
                .as_deref()
                .map(|u| !u.trim().is_empty() && u != "none")
                .unwrap_or(false);

            let needs_metadata =
                show.release_year.is_none() || show.overview.is_none() || show.imdb_id.is_none();
            if (!has_poster || needs_metadata) && !in_flight_guard.contains(&show.id) {
                in_flight_guard.insert(show.id.clone());
                shows_needing_enrichment.push(show.clone());
            }
        }
    }

    if !shows_needing_enrichment.is_empty() {
        let client = ctx.client.clone();
        let store = store.clone();
        let base_url = ctx.base_url.to_string();
        let image_base_url = ctx.image_base_url.to_string();
        let in_flight = ctx.in_flight.clone();
        let api_key_opt = ctx.api_key;

        tokio::spawn(async move {
            let semaphore = Arc::new(tokio::sync::Semaphore::new(3));
            let mut join_set = tokio::task::JoinSet::new();

            for show_ref in &shows_needing_enrichment {
                let sem = semaphore.clone();
                let client = client.clone();
                let base_url = base_url.clone();
                let image_base_url = image_base_url.clone();
                let api_key_opt = api_key_opt.clone();
                let show = show_ref.clone();

                join_set.spawn(async move {
                    let _permit = sem.acquire().await.ok()?;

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
                            poster_status: Some(PosterStatus::Remote),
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
            for show in &shows_needing_enrichment {
                in_flight_guard.remove(&show.id);
            }
        });
    }

    Ok(results)
}
