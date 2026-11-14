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
            *consecutive_failures = 0;
            *current_backoff = initial_backoff;
            match outcome {
                engine::tmdb::details::RichHydrationOutcome::Hydrated(p) => {
                    detail_store
                        .upsert_rich_show_detail(&p.detail, &p.seasons, &p.episodes)
                        .await?;
                    Ok(Some(show_id.to_string()))
                }
                engine::tmdb::details::RichHydrationOutcome::Unavailable => {
                    detail_store.mark_show_unavailable(show_id).await?;
                    Ok(None)
                }
            }
        }
        Err(error) => {
            let err_msg = error.to_string();
            let is_locked = err_msg.contains("locked")
                || err_msg.contains("busy")
                || err_msg.contains("code: 5");

            if !is_locked {
                let _ = detail_store.record_last_attempted(show_id).await;
            }

            *consecutive_failures += 1;
            if err_msg.contains("401") || err_msg.to_lowercase().contains("unauthorized") {
                tracing::error!(
                    "TMDB API returned 401 Unauthorized for show {show_id}: please check your TMDB API key in settings or configuration"
                );
            }
            let is_upstream_overload = err_msg.contains("500")
                || err_msg.contains("502")
                || err_msg.contains("503")
                || err_msg.contains("504")
                || err_msg.contains("network request failed")
                || err_msg.contains("error sending request")
                || err_msg.contains("timed out")
                || err_msg.contains("429");

            if is_locked {
                let jitter_ms = (100 + ((*consecutive_failures % 5) * 50)) as u64;
                *current_backoff = Duration::from_millis(jitter_ms);
            } else if is_upstream_overload {
                let multiplier =
                    2u32.saturating_pow((*consecutive_failures).saturating_sub(1).min(4));
                *current_backoff = (Duration::from_secs(3) * multiplier).min(max_backoff);
            } else {
                let multiplier = 2u32.saturating_pow((*consecutive_failures).min(6));
                *current_backoff = (initial_backoff * multiplier).min(max_backoff);
            }
            Err(error)
        }
    }
}

#[allow(dead_code)]
pub(crate) async fn run_lane1(
    priority_rx: Arc<tokio::sync::Mutex<tokio::sync::mpsc::Receiver<String>>>,
    detail_store: Arc<dyn ShowDetailStore>,
    hydrator: Arc<dyn RichShowHydrator>,
    telemetry: Arc<CoordinatorTelemetry>,
    initial_backoff: Duration,
    max_backoff: Duration,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    run_lane1_with_queue(
        priority_rx,
        detail_store,
        hydrator,
        None,
        telemetry,
        initial_backoff,
        max_backoff,
        shutdown_rx,
    )
    .await
}

pub(crate) async fn run_lane1_with_queue(
    priority_rx: Arc<tokio::sync::Mutex<tokio::sync::mpsc::Receiver<String>>>,
    detail_store: Arc<dyn ShowDetailStore>,
    hydrator: Arc<dyn RichShowHydrator>,
    queue_store: Option<Arc<dyn engine::QueueStore>>,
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

        // Check persistent tmdb_jobs queue first if available
        if let Some(ref q) = queue_store {
            if let Ok(jobs) = q.claim_tmdb_jobs(1, 120).await {
                if let Some(job) = jobs.into_iter().next() {
                    telemetry.catalog.set_state("active");
                    match execute_hydration(
                        &job.show_id,
                        &*detail_store,
                        &*hydrator,
                        &mut current_backoff,
                        &mut consecutive_failures,
                        initial_backoff,
                        max_backoff,
                    )
                    .await
                    {
                        Ok(outcome) => {
                            let _ = q.complete_tmdb_job(job.id).await;
                            if outcome.is_some() {
                                telemetry.catalog.record_processed(1);
                            }
                            telemetry.catalog.set_state("idle");
                            tracing::debug!(
                                "Worker coordinator Lane 1 processed queued job {}: {}",
                                job.id,
                                job.show_id
                            );
                            tokio::select! {
                                _ = shutdown_rx.changed() => {
                                    if *shutdown_rx.borrow() { break; }
                                }
                                _ = tokio::time::sleep(Duration::from_millis(10)) => {}
                            }
                        }
                        Err(e) => {
                            let _ = q
                                .fail_tmdb_job(job.id, Some(current_backoff.as_secs().max(5)))
                                .await;
                            telemetry.catalog.record_error();
                            tracing::warn!(
                                "Worker coordinator Lane 1 queued job {} error for {}: {e}",
                                job.id,
                                job.show_id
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
        }

        // Check priority channel
        let maybe_show = if let Ok(mut rx) = priority_rx.try_lock() {
            rx.try_recv().ok()
        } else {
            None
        };
        if let Some(show_id) = maybe_show {
            telemetry.catalog.set_state("active");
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
                Ok(outcome) => {
                    if outcome.is_some() {
                        telemetry.catalog.record_processed(1);
                    }
                    telemetry.catalog.set_state("idle");
                    tracing::debug!("Worker coordinator Lane 1 processed priority show: {show_id}");
                }
                Err(e) => {
                    telemetry.catalog.record_error();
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

        // If persistent queue_store is active, delta updates are queued in tmdb_jobs;
        // skip legacy get_shows_needing_update full-table scan.
        if queue_store.is_some() {
            telemetry.catalog.set_state("idle");
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() { break; }
                }
                _ = tokio::time::sleep(Duration::from_millis(50)) => {}
            }
            continue;
        }

        // Check delta queue
        if let Ok(delta_shows) = detail_store.get_shows_needing_update(1).await {
            if let Some(show_id) = delta_shows.into_iter().next() {
                telemetry.catalog.set_state("active");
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
                    Ok(outcome) => {
                        if outcome.is_some() {
                            telemetry.catalog.record_processed(1);
                        }
                        telemetry.catalog.set_state("idle");
                        tracing::debug!(
                            "Worker coordinator Lane 1 processed delta show: {show_id}"
                        );
                        tokio::select! {
                            _ = shutdown_rx.changed() => {
                                if *shutdown_rx.borrow() { break; }
                            }
                            _ = tokio::time::sleep(Duration::from_millis(10)) => {}
                        }
                    }
                    Err(e) => {
                        telemetry.catalog.record_error();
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
                        telemetry.catalog.set_state("active");
                        match execute_hydration(
                            &show_id,
                            &*detail_store,
                            &*hydrator,
                            &mut current_backoff,
                            &mut consecutive_failures,
                            initial_backoff,
                            max_backoff,
                        ).await {
                            Ok(outcome) => {
                                if outcome.is_some() {
                                    telemetry.catalog.record_processed(1);
                                }
                                telemetry.catalog.set_state("idle");
                                tracing::debug!("Worker coordinator Lane 1 processed priority show: {show_id}");
                            }
                            Err(e) => {
                                telemetry.catalog.record_error();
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

#[allow(dead_code)]
pub(crate) async fn run_lane2(
    catalog_store: Arc<dyn CatalogStore>,
    detail_store: Arc<dyn ShowDetailStore>,
    hydrator: Arc<dyn RichShowHydrator>,
    telemetry: Arc<CoordinatorTelemetry>,
    concurrency: usize,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    run_lane2_with_queue(
        catalog_store,
        detail_store,
        hydrator,
        None,
        telemetry,
        concurrency,
        shutdown_rx,
    )
    .await
}

pub(crate) async fn run_lane2_with_queue(
    catalog_store: Arc<dyn CatalogStore>,
    detail_store: Arc<dyn ShowDetailStore>,
    hydrator: Arc<dyn RichShowHydrator>,
    queue_store: Option<Arc<dyn engine::QueueStore>>,
    telemetry: Arc<CoordinatorTelemetry>,
    concurrency: usize,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    // If persistent queue_store is active, TMDB hydration is exclusively driven by tmdb_jobs in Lane 1.
    // Disconnect legacy get_shows_needing_hydration table scans.
    if queue_store.is_some() {
        telemetry.catalog.set_state("idle");
        let _ = shutdown_rx.changed().await;
        return;
    }

    let mut current_backoff = Duration::from_millis(50);
    let mut consecutive_failures = 0u32;
    let initial_backoff = Duration::from_millis(50);
    let max_backoff = Duration::from_secs(30);

    'lane2_loop: loop {
        if *shutdown_rx.borrow() {
            break 'lane2_loop;
        }
        telemetry.catalog.set_state("active");

        let shows_res = tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break 'lane2_loop;
                }
                continue 'lane2_loop;
            }
            res = catalog_store.get_shows_needing_hydration(concurrency) => res,
        };

        match shows_res {
            Ok(shows) if !shows.is_empty() => {
                let mut processed_count = 0;
                for show in shows {
                    if *shutdown_rx.borrow() {
                        break 'lane2_loop;
                    }
                    let hydration_res = tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                break 'lane2_loop;
                            }
                            continue;
                        }
                        res = execute_hydration(
                            &show.id,
                            &*detail_store,
                            &*hydrator,
                            &mut current_backoff,
                            &mut consecutive_failures,
                            initial_backoff,
                            max_backoff,
                        ) => res,
                    };

                    match hydration_res {
                        Ok(Some(_)) => {
                            processed_count += 1;
                            telemetry.catalog.record_processed(1);
                            telemetry.catalog.set_throttled(false);
                        }
                        Ok(None) => {}
                        Err(e) => {
                            telemetry.catalog.record_error();
                            let err_str = e.to_string();
                            if err_str.contains("401")
                                || err_str.to_lowercase().contains("unauthorized")
                            {
                                tracing::error!(
                                    "TMDB API returned 401 Unauthorized for catalog show {}: please check your TMDB API key in settings or configuration",
                                    show.id
                                );
                            } else if err_str.contains("429")
                                || err_str.to_lowercase().contains("throttl")
                            {
                                telemetry.catalog.set_throttled(true);
                                tracing::warn!("Worker coordinator Lane 2 throttled; backing off");
                            } else {
                                tracing::warn!(
                                    "Worker coordinator Lane 2 catalog sweep error for {}: {e}",
                                    show.id
                                );
                            }
                            if *shutdown_rx.borrow() {
                                break 'lane2_loop;
                            }
                            tokio::select! {
                                _ = shutdown_rx.changed() => {
                                    if *shutdown_rx.borrow() {
                                        break 'lane2_loop;
                                    }
                                }
                                _ = tokio::time::sleep(current_backoff) => {}
                            }
                        }
                    }
                }

                if *shutdown_rx.borrow() {
                    break 'lane2_loop;
                }

                if processed_count > 0 {
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                break 'lane2_loop;
                            }
                        }
                        _ = tokio::time::sleep(Duration::from_millis(10)) => {}
                    }
                } else {
                    telemetry.catalog.set_state("idle");
                    if *shutdown_rx.borrow() {
                        break 'lane2_loop;
                    }
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                break 'lane2_loop;
                            }
                        }
                        _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                    }
                }
            }
            Ok(_) => {
                telemetry.catalog.set_state("idle");
                if *shutdown_rx.borrow() {
                    break 'lane2_loop;
                }
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break 'lane2_loop;
                        }
                    }
                    _ = tokio::time::sleep(Duration::from_millis(500)) => {}
                }
            }
            Err(e) => {
                telemetry.catalog.record_error();
                tracing::warn!("Worker coordinator Lane 2 catalog query error: {e}");
                if *shutdown_rx.borrow() {
                    break 'lane2_loop;
                }
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break 'lane2_loop;
                        }
                    }
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                }
            }
        }
    }
}

#[allow(dead_code)]
pub(crate) async fn run_lane3(
    catalog_store: Arc<dyn CatalogStore>,
    image_store: Arc<dyn ImageCacheStore>,
    enricher: Arc<dyn CatalogEnricher>,
    telemetry: Arc<CoordinatorTelemetry>,
    concurrency: usize,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    run_lane3_with_queue(
        catalog_store,
        image_store,
        enricher,
        None,
        telemetry,
        concurrency,
        shutdown_rx,
    )
    .await
}

pub(crate) async fn run_lane3_with_queue(
    catalog_store: Arc<dyn CatalogStore>,
    image_store: Arc<dyn ImageCacheStore>,
    enricher: Arc<dyn CatalogEnricher>,
    queue_store: Option<Arc<dyn engine::QueueStore>>,
    telemetry: Arc<CoordinatorTelemetry>,
    concurrency: usize,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    loop {
        if *shutdown_rx.borrow() {
            break;
        }

        // Check persistent image_jobs queue first if available
        if let Some(ref q) = queue_store {
            if let Ok(jobs) = q.claim_image_jobs(concurrency, 120).await {
                if !jobs.is_empty() {
                    let mut processed = 0;
                    for job in &jobs {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                        let filename = format!("{}.jpg", job.show_id);
                        let has_img = match job.image_type.as_str() {
                            "poster" => image_store.has_poster(&filename).await.unwrap_or(false),
                            "backdrop" => image_store.has_backdrop(&filename).await.unwrap_or(false),
                            "still" => image_store.has_still(&filename).await.unwrap_or(false),
                            _ => image_store.has_poster(&filename).await.unwrap_or(false),
                        };
                        if has_img {
                            let _ = q.complete_image_job(job.id).await;
                            processed += 1;
                        } else {
                            let _ = q.fail_image_job(job.id, Some(30)).await;
                        }
                    }

                    if processed > 0 {
                        telemetry.images.record_processed(processed as u64);
                    }
                }
            }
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
    catalog_store: Arc<dyn CatalogStore>,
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
                let cat = telemetry.catalog.to_status();
                let img = telemetry.images.to_status();
                tracing::info!(
                    "Worker coordinator 60s summary: Catalog Data: [state={}, processed={}, errors={}, throttled={}]; Images: [state={}, processed={}, errors={}, throttled={}]",
                    cat.state, cat.processed_count, cat.error_count, cat.is_throttled,
                    img.state, img.processed_count, img.error_count, img.is_throttled,
                );
                telemetry.record_summary_log(Instant::now());

                // Periodic SQLite WAL checkpoint to keep WAL bounded under heavy background writes
                if let Err(error) = catalog_store.checkpoint().await {
                    tracing::debug!("Periodic WAL checkpoint notice: {error}");
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "lanes_tests.rs"]
mod tests;
