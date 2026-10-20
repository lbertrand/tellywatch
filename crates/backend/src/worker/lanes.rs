use std::sync::Arc;
use std::time::{Duration, Instant};

use engine::traits::{
    CatalogEnricher, CatalogStore, ImageCacheStore, RichShowHydrator, ShowDetailStore,
};
use shared::models::EngineError;

use super::telemetry::CoordinatorTelemetry;

pub(crate) async fn execute_hydration(
    show_id: &str,
    detail_store: &dyn ShowDetailStore,
    hydrator: &dyn RichShowHydrator,
    current_backoff: &mut Duration,
    consecutive_failures: &mut u32,
    initial_backoff: Duration,
    max_backoff: Duration,
) -> Result<Option<String>, EngineError> {
    match hydrator.fetch_unified_show_detail(show_id).await {
        Ok(outcome) => {
            if let Some(detail) = outcome.detail() {
                let (seasons, episodes) = match &outcome {
                    engine::tmdb::details::RichHydrationOutcome::Hydrated(p) => {
                        (&p.seasons[..], &p.episodes[..])
                    }
                    _ => (&[][..], &[][..]),
                };
                detail_store
                    .upsert_rich_show_detail(detail, seasons, episodes)
                    .await?;
            }
            *consecutive_failures = 0;
            *current_backoff = initial_backoff;
            Ok(Some(show_id.to_string()))
        }
        Err(error) => {
            let _ = detail_store.record_last_attempted(show_id).await;
            *consecutive_failures += 1;
            let multiplier = 2u32.saturating_pow((*consecutive_failures).min(6));
            *current_backoff = (initial_backoff * multiplier).min(max_backoff);
            Err(error)
        }
    }
}

pub(crate) async fn run_lane1(
    priority_rx: Arc<tokio::sync::Mutex<tokio::sync::mpsc::Receiver<String>>>,
    detail_store: Arc<dyn ShowDetailStore>,
    hydrator: Arc<dyn RichShowHydrator>,
    telemetry: Arc<CoordinatorTelemetry>,
    initial_backoff: Duration,
    max_backoff: Duration,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut current_backoff = initial_backoff;
    let mut consecutive_failures = 0u32;
    loop {
        if *shutdown_rx.borrow() {
            break;
        }

        // Check priority channel
        let maybe_show = if let Ok(mut rx) = priority_rx.try_lock() {
            rx.try_recv().ok()
        } else {
            None
        };
        if let Some(show_id) = maybe_show {
            telemetry.episodes.set_state("active");
            match execute_hydration(
                &show_id,
                &*detail_store,
                &*hydrator,
                &mut current_backoff,
                &mut consecutive_failures,
                initial_backoff,
                max_backoff,
            )
            .await
            {
                Ok(_) => {
                    telemetry.episodes.record_processed(1);
                    telemetry.episodes.set_state("idle");
                    tracing::debug!("Worker coordinator Lane 1 processed priority show: {show_id}");
                }
                Err(e) => {
                    telemetry.episodes.record_error();
                    tracing::warn!(
                        "Worker coordinator Lane 1 priority hydration error for {show_id}: {e}"
                    );
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() { break; }
                        }
                        _ = tokio::time::sleep(current_backoff) => {}
                    }
                }
            }
            continue;
        }

        // Check delta queue
        if let Ok(delta_shows) = detail_store.get_shows_needing_update(1).await {
            if let Some(show_id) = delta_shows.into_iter().next() {
                telemetry.episodes.set_state("active");
                match execute_hydration(
                    &show_id,
                    &*detail_store,
                    &*hydrator,
                    &mut current_backoff,
                    &mut consecutive_failures,
                    initial_backoff,
                    max_backoff,
                )
                .await
                {
                    Ok(_) => {
                        telemetry.episodes.record_processed(1);
                        telemetry.episodes.set_state("idle");
                        tracing::debug!(
                            "Worker coordinator Lane 1 processed delta show: {show_id}"
                        );
                    }
                    Err(e) => {
                        telemetry.episodes.record_error();
                        tracing::warn!(
                            "Worker coordinator Lane 1 delta hydration error for {show_id}: {e}"
                        );
                        tokio::select! {
                            _ = shutdown_rx.changed() => {
                                if *shutdown_rx.borrow() { break; }
                            }
                            _ = tokio::time::sleep(current_backoff) => {}
                        }
                    }
                }
                continue;
            }
        }

        // Await incoming priority dispatch or sleep
        let recv_fut = async {
            let mut rx = priority_rx.lock().await;
            rx.recv().await
        };
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            maybe_show = recv_fut => {
                match maybe_show {
                    Some(show_id) => {
                        telemetry.episodes.set_state("active");
                        match execute_hydration(
                            &show_id,
                            &*detail_store,
                            &*hydrator,
                            &mut current_backoff,
                            &mut consecutive_failures,
                            initial_backoff,
                            max_backoff,
                        ).await {
                            Ok(_) => {
                                telemetry.episodes.record_processed(1);
                                telemetry.episodes.set_state("idle");
                                tracing::debug!("Worker coordinator Lane 1 processed priority show: {show_id}");
                            }
                            Err(e) => {
                                telemetry.episodes.record_error();
                                tracing::warn!("Worker coordinator Lane 1 priority hydration error for {show_id}: {e}");
                                tokio::select! {
                                    _ = shutdown_rx.changed() => {
                                        if *shutdown_rx.borrow() { break; }
                                    }
                                    _ = tokio::time::sleep(current_backoff) => {}
                                }
                            }
                        }
                    }
                    None => break,
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
        }
    }
}

pub(crate) async fn run_lane2(
    catalog_store: Arc<dyn CatalogStore>,
    enricher: Arc<dyn CatalogEnricher>,
    telemetry: Arc<CoordinatorTelemetry>,
    concurrency: usize,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        telemetry.metadata.set_state("active");
        let sweep_result = tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
                continue;
            }
            res = enricher.prefetch_metadata(&*catalog_store, concurrency) => res,
        };

        match sweep_result {
            Ok(outcome) => {
                telemetry
                    .metadata
                    .record_processed(outcome.shows_enriched as u64);
                if outcome.is_throttled {
                    telemetry.metadata.set_throttled(true);
                    tracing::warn!("Worker coordinator Lane 2 throttled; backing off");
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() { break; }
                        }
                        _ = tokio::time::sleep(Duration::from_secs(15)) => {}
                    }
                } else {
                    telemetry.metadata.set_throttled(false);
                    if outcome.shows_enriched > 0 || outcome.skipped > 0 {
                        tracing::debug!(
                            "Worker coordinator Lane 2 completed batch: enriched={}, skipped={}, throttled={}",
                            outcome.shows_enriched, outcome.skipped, outcome.is_throttled
                        );
                    }
                    if outcome.shows_enriched > 0 {
                        tokio::select! {
                            _ = shutdown_rx.changed() => {
                                if *shutdown_rx.borrow() { break; }
                            }
                            _ = tokio::time::sleep(Duration::from_millis(10)) => {}
                        }
                    } else {
                        telemetry.metadata.set_state("idle");
                        tokio::select! {
                            _ = shutdown_rx.changed() => {
                                if *shutdown_rx.borrow() { break; }
                            }
                            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                        }
                    }
                }
            }
            Err(e) => {
                telemetry.metadata.record_error();
                tracing::warn!("Worker coordinator Lane 2 catalog sweep error: {e}");
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() { break; }
                    }
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
            }
        }
    }
}

pub(crate) async fn run_lane3(
    catalog_store: Arc<dyn CatalogStore>,
    image_store: Arc<dyn ImageCacheStore>,
    enricher: Arc<dyn CatalogEnricher>,
    telemetry: Arc<CoordinatorTelemetry>,
    concurrency: usize,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        telemetry.images.set_state("active");
        let sweep_result = tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
                continue;
            }
            res = enricher.cache_remote_images(&*catalog_store, &*image_store, concurrency) => res,
        };

        match sweep_result {
            Ok(outcome) => {
                telemetry
                    .images
                    .record_processed(outcome.shows_enriched as u64);
                if outcome.is_throttled {
                    telemetry.images.set_throttled(true);
                    tracing::warn!("Worker coordinator Lane 3 throttled; backing off");
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() { break; }
                        }
                        _ = tokio::time::sleep(Duration::from_secs(15)) => {}
                    }
                } else {
                    telemetry.images.set_throttled(false);
                    if outcome.shows_enriched > 0 || outcome.skipped > 0 {
                        tracing::debug!(
                            "Worker coordinator Lane 3 completed batch: cached={}, skipped={}, throttled={}",
                            outcome.shows_enriched, outcome.skipped, outcome.is_throttled
                        );
                    }
                    if outcome.shows_enriched > 0 {
                        tokio::select! {
                            _ = shutdown_rx.changed() => {
                                if *shutdown_rx.borrow() { break; }
                            }
                            _ = tokio::time::sleep(Duration::from_millis(10)) => {}
                        }
                    } else {
                        telemetry.images.set_state("idle");
                        tokio::select! {
                            _ = shutdown_rx.changed() => {
                                if *shutdown_rx.borrow() { break; }
                            }
                            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                        }
                    }
                }
            }
            Err(e) => {
                telemetry.images.record_error();
                tracing::warn!("Worker coordinator Lane 3 image cache error: {e}");
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() { break; }
                    }
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
            }
        }
    }
}

pub(crate) async fn run_summary_logger(
    telemetry: Arc<CoordinatorTelemetry>,
    interval: Duration,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut ticker = tokio::time::interval(interval);
    ticker.tick().await;
    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            _ = ticker.tick() => {
                let meta = telemetry.metadata.to_status();
                let img = telemetry.images.to_status();
                let ep = telemetry.episodes.to_status();
                tracing::info!(
                    "Worker coordinator 60s summary: Metadata: [state={}, processed={}, errors={}, throttled={}]; Images: [state={}, processed={}, errors={}, throttled={}]; Episodes: [state={}, processed={}, errors={}, throttled={}]",
                    meta.state, meta.processed_count, meta.error_count, meta.is_throttled,
                    img.state, img.processed_count, img.error_count, img.is_throttled,
                    ep.state, ep.processed_count, ep.error_count, ep.is_throttled,
                );
                telemetry.record_summary_log(Instant::now());
            }
        }
    }
}

#[cfg(test)]
#[path = "lanes_tests.rs"]
mod tests;
