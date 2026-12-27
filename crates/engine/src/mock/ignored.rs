use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use shared::models::{normalize_ignored_title, EngineError, IgnoredShowEntry};
use tokio::sync::RwLock;

use crate::traits::IgnoredShowStore;

/// In-memory mock implementation of `IgnoredShowStore` for tests.
#[derive(Debug, Clone, Default)]
pub struct MockIgnoredShowStore {
    entries: Arc<RwLock<Vec<IgnoredShowEntry>>>,
    next_id: Arc<AtomicI64>,
}

impl MockIgnoredShowStore {
    pub fn new() -> Self {
        Self {
            entries: Arc::new(RwLock::new(Vec::new())),
            next_id: Arc::new(AtomicI64::new(1)),
        }
    }
}

#[async_trait]
impl IgnoredShowStore for MockIgnoredShowStore {
    async fn get_ignored_shows(&self) -> Result<Vec<IgnoredShowEntry>, EngineError> {
        let mut items = self.entries.read().await.clone();
        items.sort_by(|a, b| {
            a.title
                .to_ascii_lowercase()
                .cmp(&b.title.to_ascii_lowercase())
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(items)
    }

    async fn add_ignored_show(
        &self,
        show_id: Option<&str>,
        title: &str,
        poster_url: Option<&str>,
    ) -> Result<IgnoredShowEntry, EngineError> {
        let clean_sid = show_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let resolved_title = if !title.trim().is_empty() {
            title.trim().to_string()
        } else if let Some(ref sid) = clean_sid {
            sid.clone()
        } else {
            return Err(EngineError::DatabaseError(
                "Ignored show requires a non-empty title or show_id".to_string(),
            ));
        };
        let norm = normalize_ignored_title(&resolved_title);
        let clean_poster = poster_url
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let mut guard = self.entries.write().await;
        if let Some(existing) = guard.iter_mut().find(|e| e.normalized_title == norm) {
            if clean_sid.is_some() {
                existing.show_id = clean_sid;
            }
            if clean_poster.is_some() {
                existing.poster_url = clean_poster;
            }
            existing.title = resolved_title;
            return Ok(existing.clone());
        }

        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let entry = IgnoredShowEntry {
            id,
            show_id: clean_sid,
            normalized_title: norm,
            title: resolved_title,
            poster_url: clean_poster,
            created_at: "2026-12-27T00:00:00Z".to_string(),
        };
        guard.push(entry.clone());
        Ok(entry)
    }

    async fn remove_ignored_show(&self, id: i64) -> Result<bool, EngineError> {
        let mut guard = self.entries.write().await;
        let before = guard.len();
        guard.retain(|e| e.id != id);
        Ok(guard.len() < before)
    }

    async fn remove_ignored_show_by_key(
        &self,
        show_id: Option<&str>,
        title: Option<&str>,
    ) -> Result<u64, EngineError> {
        let clean_sid = show_id.map(str::trim).filter(|s| !s.is_empty());
        let clean_norm = title.map(normalize_ignored_title).filter(|s| !s.is_empty());
        let mut guard = self.entries.write().await;
        let before = guard.len();
        guard.retain(|e| {
            let sid_match = clean_sid.is_some_and(|sid| e.show_id.as_deref() == Some(sid));
            let title_match = clean_norm
                .as_deref()
                .is_some_and(|norm| e.normalized_title == norm);
            !(sid_match || title_match)
        });
        Ok((before - guard.len()) as u64)
    }
}
