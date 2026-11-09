use async_trait::async_trait;
use shared::models::{
    DashboardData, EngineError, TrendingShowCard, UpcomingDropCard, WatchlistEntry,
};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::traits::DashboardStore;

/// In-memory mock implementation of `DashboardStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockDashboardStore {
    pub upcoming_drops: Arc<RwLock<Vec<UpcomingDropCard>>>,
    pub premieres: Arc<RwLock<Vec<UpcomingDropCard>>>,
    pub trending_shows: Arc<RwLock<Vec<TrendingShowCard>>>,
    pub continue_watching: Arc<RwLock<Vec<WatchlistEntry>>>,
    pub fail_query: Arc<std::sync::atomic::AtomicBool>,
}

impl MockDashboardStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_data(data: DashboardData) -> Self {
        Self {
            upcoming_drops: Arc::new(RwLock::new(data.upcoming_drops)),
            premieres: Arc::new(RwLock::new(data.premieres)),
            trending_shows: Arc::new(RwLock::new(data.trending_shows)),
            continue_watching: Arc::new(RwLock::new(data.continue_watching)),
            fail_query: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub fn with_failure(self, fail: bool) -> Self {
        self.fail_query
            .store(fail, std::sync::atomic::Ordering::SeqCst);
        self
    }
}

#[async_trait]
impl DashboardStore for MockDashboardStore {
    async fn get_upcoming_drops(&self) -> Result<Vec<UpcomingDropCard>, EngineError> {
        if self.fail_query.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(EngineError::DatabaseError(
                "Mock dashboard error".to_string(),
            ));
        }
        Ok(self.upcoming_drops.read().await.clone())
    }

    async fn get_upcoming_premieres(&self) -> Result<Vec<UpcomingDropCard>, EngineError> {
        if self.fail_query.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(EngineError::DatabaseError(
                "Mock dashboard error".to_string(),
            ));
        }
        Ok(self.premieres.read().await.clone())
    }

    async fn get_trending_shows(&self) -> Result<Vec<TrendingShowCard>, EngineError> {
        if self.fail_query.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(EngineError::DatabaseError(
                "Mock dashboard error".to_string(),
            ));
        }
        Ok(self.trending_shows.read().await.clone())
    }

    async fn get_continue_watching(&self) -> Result<Vec<WatchlistEntry>, EngineError> {
        if self.fail_query.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(EngineError::DatabaseError(
                "Mock dashboard error".to_string(),
            ));
        }
        Ok(self.continue_watching.read().await.clone())
    }

    async fn get_dashboard_data(&self) -> Result<DashboardData, EngineError> {
        if self.fail_query.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(EngineError::DatabaseError(
                "Mock dashboard error".to_string(),
            ));
        }
        let drops = self.upcoming_drops.read().await.clone();
        let premieres = self.premieres.read().await.clone();
        let trending = self.trending_shows.read().await.clone();
        let continue_watching = self.continue_watching.read().await.clone();
        Ok(DashboardData {
            upcoming_drops: drops,
            premieres,
            trending_shows: trending,
            continue_watching: continue_watching.clone(),
            up_next: continue_watching,
        })
    }
}
