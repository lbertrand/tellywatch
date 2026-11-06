use async_trait::async_trait;
use shared::models::{EngineError, UpcomingDropCard};

/// Storage interface for dashboard data, upcoming release drops, and watchlist cross-referencing.
#[async_trait]
pub trait DashboardStore: Send + Sync {
    /// Retrieves upcoming release drops within the 14-day lookahead window from current date,
    /// filtered to user-enabled subscriptions and prioritizing shows on the user's watchlist.
    async fn get_upcoming_drops(&self) -> Result<Vec<UpcomingDropCard>, EngineError>;

    /// Retrieves upcoming release drops within the 14-day lookahead window from a specific reference date.
    async fn get_upcoming_drops_from(
        &self,
        start_date: &str,
    ) -> Result<Vec<UpcomingDropCard>, EngineError> {
        let _ = start_date;
        self.get_upcoming_drops().await
    }
}
