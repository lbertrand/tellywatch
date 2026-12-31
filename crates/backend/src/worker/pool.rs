use std::sync::Arc;
use std::time::{Duration, Instant};

use engine::traits::{RichShowHydrator, ShowDetailStore};
use shared::models::EngineError;

use super::telemetry::CoordinatorTelemetry;

#[allow(dead_code)]
pub async fn execute_hydration(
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

#[allow(clippy::too_many_arguments)]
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
                        let latest_sn =
                            p.seasons.iter().map(|s| s.season_number).max().unwrap_or(0);

                        // Enqueue season jobs for all seasons in reverse order (batched in single transaction)
                        let mut season_jobs = Vec::new();
                        for s in p.seasons.iter().rev() {
                            let s_priority = if s.season_number == latest_sn {
                                priority
                            } else if s.season_number > 0 {
                                let diff =
                                    (latest_sn.saturating_sub(s.season_number) as i32).min(20);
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
                        if !season_jobs.is_empty() {
                            let _ = q.push_tmdb_jobs_batch(&season_jobs).await;
                        }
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

            if !is_locked && queue_store.is_none() {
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

#[allow(clippy::too_many_arguments)]
pub async fn execute_season_hydration(
    show_id: &str,
    season_number: u32,
    detail_store: &dyn ShowDetailStore,
    hydrator: &dyn RichShowHydrator,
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
            if hydrator.season_none_is_authoritative_not_found() {
                if let Err(e) = detail_store
                    .delete_season_if_unwatched(show_id, season_number)
                    .await
                {
                    tracing::debug!("Failed to prune 404 season {show_id} S{season_number}: {e}");
                }
            }
            Ok(None)
        }
        Err(error) => {
            let err_msg = error.to_string();
            let is_locked = err_msg.contains("locked")
                || err_msg.contains("busy")
                || err_msg.contains("code: 5");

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

#[allow(clippy::too_many_arguments)]
pub(crate) async fn run_worker_pool(
    priority_rx: Arc<tokio::sync::Mutex<tokio::sync::mpsc::Receiver<String>>>,
    detail_store: Arc<dyn ShowDetailStore>,
    catalog_store: Arc<dyn engine::traits::CatalogStore>,
    hydrator: Arc<dyn RichShowHydrator>,
    queue_store: Option<Arc<dyn engine::QueueStore>>,
    telemetry: Arc<CoordinatorTelemetry>,
    concurrency: usize,
    initial_backoff: Duration,
    max_backoff: Duration,
    pause_lock: Arc<tokio::sync::RwLock<()>>,
    shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let pool_size = concurrency.max(1);
    let mut join_set = tokio::task::JoinSet::new();

    for worker_idx in 0..pool_size {
        let q = queue_store.clone();
        let ds = detail_store.clone();
        let cs = catalog_store.clone();
        let hyd = hydrator.clone();
        let prx = priority_rx.clone();
        let telem = telemetry.clone();
        let p_lock = pause_lock.clone();
        let mut s_rx = shutdown_rx.clone();
        let mut cur_backoff = initial_backoff;
        let mut failures = 0u32;

        join_set.spawn(async move {
            loop {
                if *s_rx.borrow() {
                    break;
                }

                let mut sleep_after_step: Option<Duration> = None;
                let mut did_work = false;

                {
                    let _pause_guard = p_lock.read().await;
                    if *s_rx.borrow() {
                        break;
                    }

                    // 1. Priority channel wakeup (handled via persistent queue when queue_store is present,
                    //    or directly when running without a persistent queue)
                    let priority_show = {
                        if let Ok(mut guard) = prx.try_lock() {
                            guard.try_recv().ok()
                        } else {
                            None
                        }
                    };
                    if q.is_none() {
                        if let Some(show_id) = priority_show {
                            let _active_guard = telem.catalog.enter_active();
                            let res = execute_hydration_with_queue(
                                &show_id,
                                &*ds,
                                &*hyd,
                                None,
                                100,
                                &mut cur_backoff,
                                &mut failures,
                                initial_backoff,
                                max_backoff,
                            )
                            .await;
                            match res {
                                Ok(outcome) => {
                                    if outcome.is_some() {
                                        telem.catalog.record_processed(1);
                                    }
                                }
                                Err(err) => {
                                    telem.catalog.record_error();
                                    tracing::warn!("Priority worker hydration error for {show_id}: {err}");
                                }
                            }
                            did_work = true;
                        }
                    }

                    // 2. Persistent priority queue if configured
                    if !did_work {
                        if let Some(ref q) = q {
                            let claim_res = q.claim_tmdb_jobs(1, 120).await;
                            match claim_res {
                                Ok(jobs) => {
                                    if let Some(job) = jobs.into_iter().next() {
                                        did_work = true;
                                        let _active_guard = telem.catalog.enter_active();
                                        let res = if job.job_type == "season" && job.season_number >= 0 {
                                            execute_season_hydration(
                                                &job.show_id,
                                                job.season_number as u32,
                                                &*ds,
                                                &*hyd,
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
                                                Some(&**q),
                                                job.priority,
                                                &mut cur_backoff,
                                                &mut failures,
                                                initial_backoff,
                                                max_backoff,
                                            )
                                            .await
                                        };

                                        match res {
                                            Ok(Some(_)) | Ok(None) => {
                                                let _ = q.complete_tmdb_job(job.id).await;
                                                telem.catalog.record_processed(1);
                                                tokio::task::yield_now().await;
                                            }
                                            Err(err) => {
                                                telem.catalog.record_error();
                                                tracing::warn!(
                                                    "Unified worker job {} error for {} ({}): {err}",
                                                    job.id,
                                                    job.show_id,
                                                    job.job_type
                                                );
                                                let backoff_secs = cur_backoff.as_secs().max(5);
                                                let _ = q.fail_tmdb_job(job.id, Some(backoff_secs)).await;
                                                sleep_after_step = Some(cur_backoff);
                                            }
                                        }
                                    }
                                }
                                Err(e) => {
                                    tracing::warn!("Unified worker pool failed to claim job: {e}");
                                    did_work = true;
                                    sleep_after_step = Some(Duration::from_millis(500));
                                }
                            }
                        } else if worker_idx == 0 {
                            // 3. Fallback when queue_store is None: only worker 0 sweeps unleased catalog to prevent duplicates
                            if let Ok(delta_shows) = ds.get_shows_needing_update(1).await {
                                if let Some(show_id) = delta_shows.into_iter().next() {
                                    did_work = true;
                                    let _active_guard = telem.catalog.enter_active();
                                    let res = execute_hydration_with_queue(
                                        &show_id,
                                        &*ds,
                                        &*hyd,
                                        None,
                                        50,
                                        &mut cur_backoff,
                                        &mut failures,
                                        initial_backoff,
                                        max_backoff,
                                    )
                                    .await;
                                    match res {
                                        Ok(outcome) => {
                                            if outcome.is_some() {
                                                telem.catalog.record_processed(1);
                                            }
                                        }
                                        Err(e) => {
                                            telem.catalog.record_error();
                                            tracing::warn!("Delta hydration error for {show_id}: {e}");
                                        }
                                    }
                                }
                            }

                            if !did_work {
                                if let Ok(shows) = cs.get_shows_needing_hydration(1).await {
                                    if let Some(show) = shows.into_iter().next() {
                                        did_work = true;
                                        let _active_guard = telem.catalog.enter_active();
                                        let res = execute_hydration_with_queue(
                                            &show.id,
                                            &*ds,
                                            &*hyd,
                                            None,
                                            1,
                                            &mut cur_backoff,
                                            &mut failures,
                                            initial_backoff,
                                            max_backoff,
                                        )
                                        .await;
                                        match res {
                                            Ok(outcome) => {
                                                if outcome.is_some() {
                                                    telem.catalog.record_processed(1);
                                                }
                                            }
                                            Err(e) => {
                                                telem.catalog.record_error();
                                                let err_str = e.to_string();
                                                if err_str.contains("401")
                                                    || err_str.to_lowercase().contains("unauthorized")
                                                {
                                                    tracing::error!(
                                                        "TMDB API returned 401 Unauthorized for catalog show {}: please check your TMDB API key in settings or configuration",
                                                        show.id
                                                    );
                                                } else {
                                                    tracing::warn!(
                                                        "Catalog hydration error for {}: {e}",
                                                        show.id
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if let Some(delay) = sleep_after_step {
                    tokio::select! {
                        _ = s_rx.changed() => {
                            if *s_rx.borrow() { break; }
                        }
                        _ = tokio::time::sleep(delay) => {}
                    }
                    continue;
                }
                if did_work {
                    continue;
                }

                telem.catalog.set_idle_if_none_active();

                // If queue was empty, wait for a priority notification or poll interval
                let recv_fut = async {
                    let mut guard = prx.lock().await;
                    guard.recv().await
                };

                tokio::select! {
                    _ = s_rx.changed() => {
                        if *s_rx.borrow() {
                            break;
                        }
                    }
                    maybe_priority = recv_fut => {
                        if q.is_none() {
                            if let Some(show_id) = maybe_priority {
                                let _pause_guard = p_lock.read().await;
                                let _active_guard = telem.catalog.enter_active();
                                let res = execute_hydration_with_queue(
                                    &show_id,
                                    &*ds,
                                    &*hyd,
                                    None,
                                    100,
                                    &mut cur_backoff,
                                    &mut failures,
                                    initial_backoff,
                                    max_backoff,
                                )
                                .await;
                                match res {
                                    Ok(outcome) => {
                                        if outcome.is_some() {
                                            telem.catalog.record_processed(1);
                                        }
                                    }
                                    Err(err) => {
                                        telem.catalog.record_error();
                                        tracing::warn!("Priority worker hydration error for {show_id}: {err}");
                                    }
                                }
                            }
                        }
                    }
                    _ = tokio::time::sleep(Duration::from_millis(50)) => {}
                }
            }
        });
    }

    while join_set.join_next().await.is_some() {}
}

pub(crate) fn format_summary_extras(
    delta_errors: u64,
    total_errors: u64,
    is_throttled: bool,
) -> String {
    let mut extras = Vec::new();
    if delta_errors > 0 {
        let label = if delta_errors == 1 { "error" } else { "errors" };
        extras.push(format!("+{delta_errors} {label} ({total_errors} total)"));
    }
    if is_throttled {
        extras.push("throttled".to_string());
    }
    if extras.is_empty() {
        String::new()
    } else {
        format!(" • {}", extras.join(", "))
    }
}

pub(crate) async fn run_summary_logger(
    catalog_store: Arc<dyn engine::traits::CatalogStore>,
    queue_store: Option<Arc<dyn engine::QueueStore>>,
    telemetry: Arc<CoordinatorTelemetry>,
    interval: Duration,
    pause_lock: Arc<tokio::sync::RwLock<()>>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let mut ticker = tokio::time::interval(interval);
    ticker.tick().await;

    let mut last_cat_processed: u64 = 0;
    let mut last_cat_errors: u64 = 0;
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
                let _pause_guard = pause_lock.read().await;
                let cat = telemetry.catalog.to_status();
                let delta_cat = cat.processed_count.saturating_sub(last_cat_processed);
                last_cat_processed = cat.processed_count;
                let delta_errors = cat.error_count.saturating_sub(last_cat_errors);
                last_cat_errors = cat.error_count;

                let tmdb_pending = if let Some(ref q) = queue_store {
                    match q.get_queue_stats().await {
                        Ok(stats) => stats.tmdb_pending + stats.tmdb_in_progress,
                        Err(_) => 0,
                    }
                } else {
                    0
                };

                let is_active =
                    delta_cat > 0 || delta_errors > 0 || tmdb_pending > 0 || cat.state == "active";

                if is_active {
                    is_idle_reported = false;
                    let secs = interval.as_secs();
                    let interval_label = if secs > 0 {
                        format!("{secs}s")
                    } else {
                        "cycle".to_string()
                    };

                    let extras_str =
                        format_summary_extras(delta_errors, cat.error_count, cat.is_throttled);

                    if queue_store.is_some() {
                        tracing::info!(
                            "Worker coordinator {interval_label} summary: Catalog: +{delta_cat} processed ({tmdb_pending} remaining){extras_str}"
                        );
                    } else {
                        tracing::info!(
                            "Worker coordinator {interval_label} summary: Catalog Data: [state={}, processed={}, +{delta_cat}, errors={}, throttled={}]{extras_str}",
                            cat.state, cat.processed_count, cat.error_count, cat.is_throttled,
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
#[path = "pool_tests.rs"]
mod tests;
