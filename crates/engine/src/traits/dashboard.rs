use async_trait::async_trait;
use shared::models::{
    DashboardData, EngineError, TrendingShowCard, UpcomingDropCard, WatchlistEntry,
};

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

    /// Retrieves upcoming season 1 episode 1 premieres within a 30-day lookahead window.
    async fn get_upcoming_premieres(&self) -> Result<Vec<UpcomingDropCard>, EngineError> {
        Ok(Vec::new())
    }

    /// Retrieves upcoming season 1 episode 1 premieres within a 30-day lookahead window from a reference date.
    async fn get_upcoming_premieres_from(
        &self,
        start_date: &str,
    ) -> Result<Vec<UpcomingDropCard>, EngineError> {
        let _ = start_date;
        self.get_upcoming_premieres().await
    }

    /// Retrieves trending shows filtered to user-enabled subscriptions.
    async fn get_trending_shows(&self) -> Result<Vec<TrendingShowCard>, EngineError> {
        Ok(Vec::new())
    }

    /// Retrieves continue watching / up next entries from watchlist with active watch history.
    async fn get_continue_watching(&self) -> Result<Vec<WatchlistEntry>, EngineError> {
        Ok(Vec::new())
    }

    /// Retrieves atomic dashboard data payload combining upcoming drops, trending shows, and up next.
    async fn get_dashboard_data(&self) -> Result<DashboardData, EngineError> {
        let upcoming_drops = self.get_upcoming_drops().await?;
        let premieres = self.get_upcoming_premieres().await?;
        let trending_shows = self.get_trending_shows().await?;
        let continue_watching = self.get_continue_watching().await?;
        Ok(DashboardData {
            upcoming_drops,
            premieres,
            trending_shows,
            continue_watching: continue_watching.clone(),
            up_next: continue_watching,
        })
    }

    /// Retrieves atomic dashboard data payload referencing a specific start date for drops lookahead.
    async fn get_dashboard_data_from(
        &self,
        start_date: &str,
    ) -> Result<DashboardData, EngineError> {
        let upcoming_drops = self.get_upcoming_drops_from(start_date).await?;
        let premieres = self.get_upcoming_premieres_from(start_date).await?;
        let trending_shows = self.get_trending_shows().await?;
        let continue_watching = self.get_continue_watching().await?;
        Ok(DashboardData {
            upcoming_drops,
            premieres,
            trending_shows,
            continue_watching: continue_watching.clone(),
            up_next: continue_watching,
        })
    }
}
