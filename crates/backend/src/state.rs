use std::sync::Arc;
use std::time::Instant;

use engine::{ConfigStore, StorageEngine, TmdbValidator};

/// Application state shared across Axum routes.
#[derive(Clone)]
pub struct ServerState {
    pub engine: Arc<dyn StorageEngine>,
    pub config_store: Arc<dyn ConfigStore>,
    pub tmdb_validator: Arc<dyn TmdbValidator>,
    pub start_time: Instant,
}

impl ServerState {
    pub fn new(
        engine: Arc<dyn StorageEngine>,
        config_store: Arc<dyn ConfigStore>,
        tmdb_validator: Arc<dyn TmdbValidator>,
    ) -> Self {
        Self {
            engine,
            config_store,
            tmdb_validator,
            start_time: Instant::now(),
        }
    }

    pub fn with_engine(engine: Arc<dyn StorageEngine>) -> Self {
        Self {
            engine,
            config_store: Arc::new(engine::MockConfigStore::new()),
            tmdb_validator: Arc::new(engine::MockTmdbValidator::new(true)),
            start_time: Instant::now(),
        }
    }

    pub fn uptime_seconds(&self) -> u64 {
        self.start_time.elapsed().as_secs()
    }
}

/// Extractor state for configuration endpoints.
#[derive(Clone)]
pub struct ConfigState {
    pub config_store: Arc<dyn ConfigStore>,
    pub tmdb_validator: Arc<dyn TmdbValidator>,
}

impl axum::extract::FromRef<ServerState> for ConfigState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            config_store: state.config_store.clone(),
            tmdb_validator: state.tmdb_validator.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::FromRef;
    use engine::{MockConfigStore, MockStorageEngine, MockTmdbValidator};

    #[test]
    fn server_state_new_and_uptime() {
        let engine = Arc::new(MockStorageEngine::new());
        let config_store = Arc::new(MockConfigStore::new());
        let tmdb_validator = Arc::new(MockTmdbValidator::new(true));

        let state = ServerState::new(engine, config_store, tmdb_validator);
        assert_eq!(state.uptime_seconds(), 0);
    }

    #[test]
    fn server_state_with_engine_and_from_ref() {
        let engine = Arc::new(MockStorageEngine::new());
        let state = ServerState::with_engine(engine);

        let config_state = ConfigState::from_ref(&state);
        assert!(Arc::ptr_eq(&state.config_store, &config_state.config_store));
        assert!(Arc::ptr_eq(
            &state.tmdb_validator,
            &config_state.tmdb_validator
        ));
    }

    #[test]
    fn server_state_clone_and_accessors() {
        let engine = Arc::new(MockStorageEngine::new());
        let config_store = Arc::new(MockConfigStore::new());
        let tmdb_validator = Arc::new(MockTmdbValidator::new(true));

        let state = ServerState::new(engine, config_store, tmdb_validator);
        let cloned_state = state.clone();
        assert_eq!(cloned_state.uptime_seconds(), state.uptime_seconds());

        let config_state = ConfigState::from_ref(&cloned_state);
        let cloned_config_state = config_state.clone();
        assert!(Arc::ptr_eq(
            &config_state.config_store,
            &cloned_config_state.config_store
        ));
    }

    #[test]
    fn config_state_ptr_equality_and_sharing() {
        let engine = Arc::new(MockStorageEngine::new());
        let config_store: Arc<dyn ConfigStore> = Arc::new(MockConfigStore::new());
        let tmdb_validator: Arc<dyn TmdbValidator> = Arc::new(MockTmdbValidator::new(true));

        let state = ServerState::new(engine, config_store.clone(), tmdb_validator.clone());
        assert!(Arc::ptr_eq(&state.config_store, &config_store));
        assert!(Arc::ptr_eq(&state.tmdb_validator, &tmdb_validator));
    }
}
