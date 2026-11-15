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
    execute_hydration_with_queue(
        show_id,
        detail_store,
        hydrator,
        None,
        1,
        current_backoff,
        consecutive_failures,
        initial_backoff,
        max_backoff,
    )
    .await
}

pub async fn execute_hydration_with_queue(
    show_id: &str,
    detail_store: &dyn ShowDetailStore,
    hydrator: &dyn RichShowHydrator,
    queue_store: Option<&dyn engine::QueueStore>,
    priority: i32,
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

                    if let Some(q) = queue_store {
                        let popularity = p.detail.popularity.unwrap_or(0.0);
                        let latest_sn = p
                            .seasons
                            .iter()
                            .map(|s| s.season_number)
                            .max()
                            .unwrap_or(0);

                        // Enqueue sync_season jobs for remaining seasons in reverse order (batched in single transaction)
                        let mut season_jobs = Vec::new();
                        for s in p.seasons.iter().rev() {
                            let s_priority = if s.season_number == latest_sn {
                                priority
                            } else if s.season_number > 0 {
                                let diff = (latest_sn.saturating_sub(s.season_number) as i32).min(20);
                                (priority - diff).max(5)
                            } else {
                                (priority / 2).max(1)
                            };
                            season_jobs.push((
                                "season",
                                show_id,
                                s.season_number as i32,
                                s_priority,
                                popularity,
                            ));
                        }
                        let _ = q.push_tmdb_jobs_batch(&season_jobs).await;
                    }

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

pub async fn execute_season_hydration(
    show_id: &str,
    season_number: u32,
    detail_store: &dyn ShowDetailStore,
    hydrator: &dyn RichShowHydrator,
    _queue_store: Option<&dyn engine::QueueStore>,
    _priority: i32,
    current_backoff: &mut Duration,
    consecutive_failures: &mut u32,
    initial_backoff: Duration,
    max_backoff: Duration,
) -> Result<Option<String>, EngineError> {
    match hydrator.fetch_season_details(show_id, season_number).await {
        Ok(Some((season, episodes))) => {
            *consecutive_failures = 0;
            *current_backoff = initial_backoff;
            detail_store
                .upsert_season_and_episodes(show_id, &season, &episodes)
                .await?;
            Ok(Some(show_id.to_string()))
        }
        Ok(None) => {
            *consecutive_failures = 0;
            *current_backoff = initial_backoff;
            Ok(None)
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
        1,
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
    concurrency: usize,
    initial_backoff: Duration,
    max_backoff: Duration,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    // If persistent queue_store is active, run unified concurrent worker pool
    if let Some(ref q) = queue_store {
        let pool_size = concurrency.max(1);
        let mut join_set = tokio::task::JoinSet::new();

        for _ in 0..pool_size {
            let q = q.clone();
            let ds = detail_store.clone();
            let hyd = hydrator.clone();
            let prx = priority_rx.clone();
            let telem = telemetry.clone();
            let mut s_rx = shutdown_rx.clone();
            let mut cur_backoff = initial_backoff;
            let mut failures = 0u32;

            join_set.spawn(async move {
                loop {
                    if *s_rx.borrow() {
                        break;
                    }

                    // Atomically claim the highest priority job (ordered by priority DESC, popularity DESC, id ASC)
                    let claim_res = q.claim_tmdb_jobs(1, 120).await;
                    match claim_res {
                        Ok(jobs) => {
                            if let Some(job) = jobs.into_iter().next() {
                                telem.catalog.set_state("active");
                                let res = if job.job_type == "season" && job.season_number >= 0 {
                                    execute_season_hydration(
                                        &job.show_id,
                                        job.season_number as u32,
                                        &*ds,
                                        &*hyd,
                                        Some(&*q),
                                        job.priority,
                                        &mut cur_backoff,
                                        &mut failures,
                                        initial_backoff,
                                        max_backoff,
                                    )
                                    .await
                                } else {
                                    execute_hydration_with_queue(
                                        &job.show_id,
                                        &*ds,
                                        &*hyd,
                                        Some(&*q),
                                        job.priority,
                                        &mut cur_backoff,
                                        &mut failures,
                                        initial_backoff,
                                        max_backoff,
                                    )
                                    .await
                                };

                                match res {
                                    Ok(outcome) => {
                                        let _ = q.complete_tmdb_job(job.id).await;
                                        if outcome.is_some() {
                                            telem.catalog.record_processed(1);
                                        }
                                        telem.catalog.set_throttled(false);
                                        tracing::debug!(
                                            "Unified worker processed job {}: {} ({})",
                                            job.id,
                                            job.show_id,
                                            job.job_type
                                        );
                                    }
                                    Err(e) => {
                                        let err_str = e.to_string();
                                        if err_str.contains("429")
                                            || err_str.to_lowercase().contains("throttl")
                                        {
                                            telem.catalog.set_throttled(true);
                                        }
                                        let _ = q
                                            .fail_tmdb_job(
                                                job.id,
                                                Some(cur_backoff.as_secs().max(5)),
                                            )
                                            .await;
                                        telem.catalog.record_error();
                                        tracing::warn!(
                                            "Unified worker job {} error for {} ({}): {e}",
                                            job.id,
                                            job.show_id,
                                            job.job_type
                                        );
                                        tokio::select! {
                                            _ = s_rx.changed() => {
                                                if *s_rx.borrow() { break; }
                                            }
                                            _ = tokio::time::sleep(cur_backoff) => {}
                                        }
                                    }
                                }
                                continue;
                            }
                        }
                        Err(e) => {
                            telem.catalog.record_error();
                            tracing::warn!("Unified worker claim error: {e}");
                        }
                    }

                    // If queue is empty, sleep or await priority wakeup
                    telem.catalog.set_state("idle");
                    let recv_fut = async {
                        if let Ok(mut rx) = prx.try_lock() {
                            rx.recv().await
                        } else {
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            None
                        }
                    };

                    tokio::select! {
                        _ = s_rx.changed() => {
                            if *s_rx.borrow() {
                                break;
                            }
                        }
                        _ = recv_fut => {}
                        _ = tokio::time::sleep(Duration::from_millis(200)) => {}
                    }
                }
            });
        }

        while let Some(_) = join_set.join_next().await {}
        return;
    }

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
                    let res = if job.job_type == "season" && job.season_number >= 0 {
                        execute_season_hydration(
                            &job.show_id,
                            job.season_number as u32,
                            &*detail_store,
                            &*hydrator,
                            Some(&**q),
                            job.priority,
                            &mut current_backoff,
                            &mut consecutive_failures,
                            initial_backoff,
                            max_backoff,
                        )
                        .await
                    } else {
                        execute_hydration_with_queue(
                            &job.show_id,
                            &*detail_store,
                            &*hydrator,
                            Some(&**q),
                            job.priority,
                            &mut current_backoff,
                            &mut consecutive_failures,
                            initial_backoff,
                            max_backoff,
                        )
                        .await
                    };

                    match res {
                        Ok(outcome) => {
                            let _ = q.complete_tmdb_job(job.id).await;
                            if outcome.is_some() {
                                telemetry.catalog.record_processed(1);
                            }
                            telemetry.catalog.set_state("idle");
                            tracing::debug!(
                                "Worker coordinator Lane 1 processed queued job {}: {} ({})",
                                job.id,
                                job.show_id,
                                job.job_type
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
                                "Worker coordinator Lane 1 queued job {} error for {} ({}): {e}",
                                job.id,
                                job.show_id,
                                job.job_type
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
    // Lane 3 (image caching) is retired: all images are delivered directly via TMDB CDN.
    if queue_store.is_some() || concurrency == 0 {
        telemetry.images.set_state("idle");
        let _ = shutdown_rx.changed().await;
        return;
    }
    let http_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_default();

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
                        let raw_url = job.image_url.trim();
                        if raw_url.is_empty() || raw_url == "none" {
                            let _ = q.complete_image_job(job.id).await;
                            continue;
                        }

                        let outcome = match job.image_type.as_str() {
                            "still" => {
                                let filename = engine::LocalImageStore::sanitize_still_filename(raw_url);
                                if image_store.has_still(&filename).await.unwrap_or(false) {
                                    true
                                } else {
                                    let full_url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                                        raw_url.to_string()
                                    } else {
                                        format!("https://image.tmdb.org/t/p/w780/{}", raw_url.trim_start_matches('/'))
                                    };
                                    match http_client.get(&full_url).send().await {
                                        Ok(resp) if resp.status().is_success() => {
                                            if let Ok(bytes) = resp.bytes().await {
                                                image_store.save_still_bytes(&filename, &bytes).await.is_ok()
                                            } else {
                                                false
                                            }
                                        }
                                        Ok(resp) if resp.status() == reqwest::StatusCode::NOT_FOUND => {
                                            let _ = q.fail_image_job(job.id, None).await;
                                            continue;
                                        }
                                        _ => false,
                                    }
                                }
                            }
                            "poster" => {
                                let filename = format!("{}.jpg", job.show_id);
                                if image_store.has_poster(&filename).await.unwrap_or(false) {
                                    true
                                } else {
                                    let full_url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                                        raw_url.to_string()
                                    } else {
                                        format!("https://image.tmdb.org/t/p/w500/{}", raw_url.trim_start_matches('/'))
                                    };
                                    match http_client.get(&full_url).send().await {
                                        Ok(resp) if resp.status().is_success() => {
                                            if let Ok(bytes) = resp.bytes().await {
                                                image_store.save_poster_bytes(&filename, &bytes).await.is_ok()
                                            } else {
                                                false
                                            }
                                        }
                                        Ok(resp) if resp.status() == reqwest::StatusCode::NOT_FOUND => {
                                            let _ = q.fail_image_job(job.id, None).await;
                                            continue;
                                        }
                                        _ => false,
                                    }
                                }
                            }
                            "backdrop" => {
                                let filename = format!("{}.jpg", job.show_id);
                                if image_store.has_backdrop(&filename).await.unwrap_or(false) {
                                    true
                                } else {
                                    let full_url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
                                        raw_url.to_string()
                                    } else {
                                        format!("https://image.tmdb.org/t/p/w1280/{}", raw_url.trim_start_matches('/'))
                                    };
                                    match http_client.get(&full_url).send().await {
                                        Ok(resp) if resp.status().is_success() => {
                                            if let Ok(bytes) = resp.bytes().await {
                                                image_store.save_backdrop_bytes(&filename, &bytes).await.is_ok()
                                            } else {
                                                false
                                            }
                                        }
                                        Ok(resp) if resp.status() == reqwest::StatusCode::NOT_FOUND => {
                                            let _ = q.fail_image_job(job.id, None).await;
                                            continue;
                                        }
                                        _ => false,
                                    }
                                }
                            }
                            _ => true,
                        };

                        if outcome {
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
    queue_store: Option<Arc<dyn engine::QueueStore>>,
    telemetry: Arc<CoordinatorTelemetry>,
    interval: Duration,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut ticker = tokio::time::interval(interval);
    ticker.tick().await;

    let mut last_cat_processed: u64 = 0;
    let mut last_img_processed: u64 = 0;
    let mut is_idle_reported = false;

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

                let delta_cat = cat.processed_count.saturating_sub(last_cat_processed);
                let delta_img = img.processed_count.saturating_sub(last_img_processed);
                last_cat_processed = cat.processed_count;
                last_img_processed = img.processed_count;

                let (tmdb_pending, image_pending) = if let Some(ref q) = queue_store {
                    match q.get_queue_stats().await {
                        Ok(stats) => (
                            stats.tmdb_pending + stats.tmdb_in_progress,
                            stats.image_pending + stats.image_in_progress,
                        ),
                        Err(_) => (0, 0),
                    }
                } else {
                    (0, 0)
                };

                let total_pending = tmdb_pending + image_pending;
                let is_active = delta_cat > 0
                    || delta_img > 0
                    || total_pending > 0
                    || cat.state == "active"
                    || img.state == "active";

                if is_active {
                    is_idle_reported = false;
                    let secs = interval.as_secs();
                    let interval_label = if secs > 0 {
                        format!("{secs}s")
                    } else {
                        "cycle".to_string()
                    };

                    let mut extras = Vec::new();
                    if cat.error_count > 0 || img.error_count > 0 {
                        extras.push(format!("errors: cat={}, img={}", cat.error_count, img.error_count));
                    }
                    if cat.is_throttled || img.is_throttled {
                        extras.push(format!("throttled: cat={}, img={}", cat.is_throttled, img.is_throttled));
                    }
                    let extras_str = if extras.is_empty() {
                        String::new()
                    } else {
                        format!(" • {}", extras.join(", "))
                    };

                    if queue_store.is_some() {
                        tracing::info!(
                            "Worker coordinator {interval_label} summary: Catalog: +{delta_cat} processed ({tmdb_pending} remaining){extras_str}"
                        );
                    } else {
                        tracing::info!(
                            "Worker coordinator {interval_label} summary: Catalog Data: [state={}, processed={}, +{delta_cat}, errors={}, throttled={}]; Images: [state={}, processed={}, +{delta_img}, errors={}, throttled={}]{extras_str}",
                            cat.state, cat.processed_count, cat.error_count, cat.is_throttled,
                            img.state, img.processed_count, img.error_count, img.is_throttled,
                        );
                    }
                } else if !is_idle_reported {
                    is_idle_reported = true;
                    tracing::info!(
                        "Worker coordinator summary: All background jobs completed (0 remaining) • Engine idle"
                    );
                }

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
