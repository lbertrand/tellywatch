use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use shared::models::EngineError;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{ConnectOptions, Connection};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use crate::sqlite::{SqliteEngine, SqliteMigrator};
use crate::traits::{generate_random_token, SnapshotExportArtifact};

const SQLITE_HEADER_MAGIC: &[u8; 16] = b"SQLite format 3\0";
const STREAM_BUFFER_BYTES: usize = 64 * 1024;

struct TempDirCleanupGuard(Option<PathBuf>);

impl TempDirCleanupGuard {
    fn disarm(&mut self) -> PathBuf {
        self.0.take().unwrap_or_default()
    }
}

impl Drop for TempDirCleanupGuard {
    fn drop(&mut self) {
        if let Some(ref dir) = self.0 {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

struct StagingCleanupGuard {
    path: Option<PathBuf>,
}

impl StagingCleanupGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn disarm(&mut self) {
        if let Some(ref path) = self.path {
            cleanup_sqlite_sidecars(path);
        }
        self.path = None;
    }
}

impl Drop for StagingCleanupGuard {
    fn drop(&mut self) {
        if let Some(ref path) = self.path {
            let _ = std::fs::remove_file(path);
            cleanup_sqlite_sidecars(path);
        }
    }
}

fn sqlite_sidecar_path(db_path: &Path, suffix: &str) -> PathBuf {
    let mut os = db_path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn cleanup_sqlite_sidecars(db_path: &Path) {
    for suffix in ["-wal", "-shm"] {
        let sidecar = sqlite_sidecar_path(db_path, suffix);
        if let Err(err) = std::fs::remove_file(&sidecar) {
            if err.kind() != std::io::ErrorKind::NotFound {
                tracing::debug!("Failed to remove sidecar {}: {err}", sidecar.display());
            }
        }
    }
}

fn compress_file_streaming(raw_path: &Path, gzip_path: &Path) -> Result<u64, EngineError> {
    let input = std::fs::File::open(raw_path).map_err(|e| {
        EngineError::DatabaseError(format!(
            "Failed to open snapshot {}: {e}",
            raw_path.display()
        ))
    })?;
    let mut reader = BufReader::with_capacity(STREAM_BUFFER_BYTES, input);

    let output = std::fs::File::create(gzip_path).map_err(|e| {
        EngineError::DatabaseError(format!(
            "Failed to create gzip file {}: {e}",
            gzip_path.display()
        ))
    })?;
    let writer = BufWriter::with_capacity(STREAM_BUFFER_BYTES, output);
    let mut encoder = GzEncoder::new(writer, Compression::new(3));

    let raw_bytes = std::io::copy(&mut reader, &mut encoder)
        .map_err(|e| EngineError::DatabaseError(format!("Failed to compress snapshot: {e}")))?;

    let mut buf_writer = encoder
        .finish()
        .map_err(|e| EngineError::DatabaseError(format!("Failed to finish gzip stream: {e}")))?;
    buf_writer
        .flush()
        .map_err(|e| EngineError::DatabaseError(format!("Failed to flush gzip stream: {e}")))?;
    let file = buf_writer
        .into_inner()
        .map_err(|e| EngineError::DatabaseError(format!("Failed to flush buffer: {e}")))?;
    file.sync_all()
        .map_err(|e| EngineError::DatabaseError(format!("Failed to sync gzip file: {e}")))?;

    Ok(raw_bytes)
}

fn decompress_gzip_and_verify_header(
    gzip_path: &Path,
    dest_path: &Path,
) -> Result<u64, EngineError> {
    let input = std::fs::File::open(gzip_path).map_err(|e| {
        EngineError::DatabaseError(format!(
            "Failed to open downloaded snapshot {}: {e}",
            gzip_path.display()
        ))
    })?;
    let reader = BufReader::with_capacity(STREAM_BUFFER_BYTES, input);
    let mut decoder = GzDecoder::new(reader);

    let output = std::fs::File::create(dest_path).map_err(|e| {
        EngineError::DatabaseError(format!(
            "Failed to create staging DB {}: {e}",
            dest_path.display()
        ))
    })?;
    let mut writer = BufWriter::with_capacity(STREAM_BUFFER_BYTES, output);

    let restored_bytes = std::io::copy(&mut decoder, &mut writer).map_err(|e| {
        EngineError::DatabaseError(format!("Corrupt or invalid gzip snapshot stream: {e}"))
    })?;
    writer
        .flush()
        .map_err(|e| EngineError::DatabaseError(format!("Failed to flush staging DB: {e}")))?;
    let file = writer
        .into_inner()
        .map_err(|e| EngineError::DatabaseError(format!("Failed to unwrap staging writer: {e}")))?;
    file.sync_all()
        .map_err(|e| EngineError::DatabaseError(format!("Failed to sync staging DB: {e}")))?;

    if restored_bytes < 100 {
        return Err(EngineError::DatabaseError(format!(
            "Decompressed file is too small ({restored_bytes} bytes) to be a valid SQLite database"
        )));
    }

    let mut header = [0u8; 16];
    let mut check_file = std::fs::File::open(dest_path)
        .map_err(|e| EngineError::DatabaseError(format!("Failed to inspect staging DB: {e}")))?;
    check_file.read_exact(&mut header).map_err(|e| {
        EngineError::DatabaseError(format!("Failed to read SQLite header from staging DB: {e}"))
    })?;

    if &header != SQLITE_HEADER_MAGIC {
        return Err(EngineError::DatabaseError(
            "Staging file does not have a valid SQLite 3 header".to_string(),
        ));
    }

    Ok(restored_bytes)
}

async fn verify_staged_sqlite(staging_path: &Path) -> Result<(), EngineError> {
    let options = SqliteConnectOptions::new()
        .filename(staging_path)
        .read_only(true);
    let verify_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .map_err(|e| {
            EngineError::DatabaseError(format!("Failed to open staged SQLite snapshot: {e}"))
        })?;

    let quick_check: Result<(String,), _> = sqlx::query_as("PRAGMA quick_check")
        .fetch_one(&verify_pool)
        .await;
    let schema_check: Result<(i64,), _> = sqlx::query_as(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('schema_metadata', 'shows')",
    )
    .fetch_one(&verify_pool)
    .await;

    verify_pool.close().await;

    let (check_status,) = quick_check.map_err(|e| {
        EngineError::DatabaseError(format!("PRAGMA quick_check failed on staged DB: {e}"))
    })?;
    if !check_status.eq_ignore_ascii_case("ok") {
        return Err(EngineError::DatabaseError(format!(
            "PRAGMA quick_check returned non-ok status: {check_status}"
        )));
    }

    let (table_count,) = schema_check.map_err(|e| {
        EngineError::DatabaseError(format!("Failed to inspect tables in staged DB: {e}"))
    })?;
    if table_count < 2 {
        return Err(EngineError::DatabaseError(
            "Staged SQLite file is missing required TellyWatch schema tables".to_string(),
        ));
    }

    Ok(())
}

impl SqliteEngine {
    pub(crate) async fn export_full_database_snapshot_impl(
        &self,
    ) -> Result<SnapshotExportArtifact, EngineError> {
        let _pool = self.pool().await.ok_or_else(|| {
            EngineError::ConnectionFailed("Database pool is uninitialized".to_string())
        })?;

        let parent_dir = self
            .db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        tokio::fs::create_dir_all(&parent_dir).await.map_err(|e| {
            EngineError::DatabaseError(format!(
                "Failed to prepare snapshot parent dir {}: {e}",
                parent_dir.display()
            ))
        })?;

        let snap_dir = parent_dir.join(format!(".tellywatch-snap-{}", generate_random_token()));
        tokio::fs::create_dir_all(&snap_dir).await.map_err(|e| {
            EngineError::DatabaseError(format!(
                "Failed to create snapshot staging dir {}: {e}",
                snap_dir.display()
            ))
        })?;
        let mut dir_guard = TempDirCleanupGuard(Some(snap_dir.clone()));

        let raw_path = snap_dir.join("tellywatch.snapshot.db");
        let gzip_path = snap_dir.join("tellywatch.db.gz");
        let raw_path_str = raw_path.to_string_lossy().to_string();

        let vacuum_started = std::time::Instant::now();
        tracing::info!("Full DB backup: running online VACUUM INTO snapshot...");
        let vacuum_options = SqliteConnectOptions::new()
            .filename(&self.db_path)
            .busy_timeout(std::time::Duration::from_secs(30))
            .disable_statement_logging();
        let mut vacuum_conn = vacuum_options.connect().await.map_err(|e| {
            EngineError::DatabaseError(format!("Failed to open connection for VACUUM INTO: {e}"))
        })?;
        let vacuum_res = sqlx::query("VACUUM INTO ?")
            .bind(&raw_path_str)
            .execute(&mut vacuum_conn)
            .await;
        let _ = vacuum_conn.close().await;
        vacuum_res
            .map_err(|e| EngineError::DatabaseError(format!("VACUUM INTO snapshot failed: {e}")))?;
        tracing::info!(
            "Full DB backup: VACUUM INTO finished in {:.1}s; compressing with gzip...",
            vacuum_started.elapsed().as_secs_f64()
        );

        let compress_started = std::time::Instant::now();
        let raw_clone = raw_path.clone();
        let gzip_clone = gzip_path.clone();
        let raw_db_bytes = tokio::task::spawn_blocking(move || {
            let bytes = compress_file_streaming(&raw_clone, &gzip_clone)?;
            let _ = std::fs::remove_file(&raw_clone);
            Ok::<u64, EngineError>(bytes)
        })
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Compression task panicked: {e}")))??;

        let compressed_bytes = tokio::fs::metadata(&gzip_path)
            .await
            .map_err(|e| {
                EngineError::DatabaseError(format!("Failed to stat compressed snapshot: {e}"))
            })?
            .len();
        tracing::info!(
            "Full DB backup: gzip compression finished in {:.1}s ({:.1} MB -> {:.1} MB)",
            compress_started.elapsed().as_secs_f64(),
            raw_db_bytes as f64 / 1_048_576.0,
            compressed_bytes as f64 / 1_048_576.0,
        );

        let owned_dir = dir_guard.disarm();
        Ok(SnapshotExportArtifact::new(
            owned_dir,
            gzip_path,
            raw_db_bytes,
            compressed_bytes,
        ))
    }

    pub(crate) async fn replace_database_from_gzip_impl(
        &self,
        gzip_path: &Path,
    ) -> Result<u64, EngineError> {
        let parent_dir = self
            .db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        tokio::fs::create_dir_all(&parent_dir).await.map_err(|e| {
            EngineError::DatabaseError(format!(
                "Failed to create DB directory {}: {e}",
                parent_dir.display()
            ))
        })?;

        let staging_path = parent_dir.join(format!(
            ".tellywatch-restore-{}.db",
            generate_random_token()
        ));
        let mut staging_guard = StagingCleanupGuard::new(staging_path.clone());

        let started = std::time::Instant::now();
        tracing::info!("Full DB restore: decompressing gzip snapshot...");
        let gzip_owned = gzip_path.to_path_buf();
        let staging_clone = staging_path.clone();
        let restored_db_bytes = tokio::task::spawn_blocking(move || {
            decompress_gzip_and_verify_header(&gzip_owned, &staging_clone)
        })
        .await
        .map_err(|e| EngineError::DatabaseError(format!("Decompression task panicked: {e}")))??;
        tracing::info!(
            "Full DB restore: decompressed {:.1} MB in {:.1}s; running PRAGMA quick_check...",
            restored_db_bytes as f64 / 1_048_576.0,
            started.elapsed().as_secs_f64(),
        );

        verify_staged_sqlite(&staging_path).await?;
        tracing::info!(
            "Full DB restore: integrity verified; atomically swapping SQLite database..."
        );

        let mut pool_guard = self.pool.write().await;
        if let Some(old_pool) = pool_guard.take() {
            old_pool.close().await;
        }

        cleanup_sqlite_sidecars(&self.db_path);

        if let Err(err) = std::fs::rename(&staging_path, &self.db_path) {
            if let Ok(reopened) = self.open_wal_pool().await {
                *pool_guard = Some(reopened);
            }
            return Err(EngineError::DatabaseError(format!(
                "Failed to atomically replace database {}: {err}",
                self.db_path.display()
            )));
        }
        staging_guard.disarm();

        let new_pool = self.open_wal_pool().await?;
        SqliteMigrator::run(&new_pool).await?;

        let shows_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM shows")
            .fetch_one(&new_pool)
            .await
            .unwrap_or((0,));
        let fts_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM shows_fts")
            .fetch_one(&new_pool)
            .await
            .unwrap_or((0,));
        if shows_count.0 != fts_count.0 {
            tracing::info!(
                "Full DB restore: rebuilding shows_fts index ({} shows)...",
                shows_count.0
            );
            let _ = sqlx::query("INSERT INTO shows_fts(shows_fts) VALUES('rebuild')")
                .execute(&new_pool)
                .await;
        }

        *pool_guard = Some(new_pool);
        Ok(restored_db_bytes)
    }
}
