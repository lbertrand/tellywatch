use std::sync::Arc;
use std::time::Instant;

use engine::{
    ConfigStore, MetadataProvider, ScheduleProvider, ScheduleStore, StorageEngine,
    SubscriptionStore, TmdbValidator,
};

/// Application state shared across Axum routes.
#[derive(Clone)]
pub struct ServerState {
    pub engine: Arc<dyn StorageEngine>,
    pub subscription_store: Arc<dyn SubscriptionStore>,
    pub schedule_store: Arc<dyn ScheduleStore>,
    pub config_store: Arc<dyn ConfigStore>,
    pub tmdb_validator: Arc<dyn TmdbValidator>,
    pub schedule_provider: Arc<dyn ScheduleProvider>,
    pub tmdb_provider: Arc<dyn MetadataProvider>,
    pub start_time: Instant,
}

impl ServerState {
    pub fn new(
        engine: Arc<dyn StorageEngine>,
        subscription_store: Arc<dyn SubscriptionStore>,
        schedule_store: Arc<dyn ScheduleStore>,
        config_store: Arc<dyn ConfigStore>,
        tmdb_validator: Arc<dyn TmdbValidator>,
        schedule_provider: Arc<dyn ScheduleProvider>,
        tmdb_provider: Arc<dyn MetadataProvider>,
    ) -> Self {
        Self {
            engine,
            subscription_store,
            schedule_store,
            config_store,
            tmdb_validator,
            schedule_provider,
            tmdb_provider,
            start_time: Instant::now(),
        }
    }

    pub fn with_engine(engine: Arc<dyn StorageEngine>) -> Self {
        Self {
            engine,
            subscription_store: Arc::new(engine::MockSubscriptionStore::new()),
            schedule_store: Arc::new(engine::MockScheduleStore::new()),
            config_store: Arc::new(engine::MockConfigStore::new()),
            tmdb_validator: Arc::new(engine::MockTmdbValidator::new(true)),
            schedule_provider: Arc::new(engine::MockScheduleProvider::new()),
            tmdb_provider: Arc::new(engine::shell::MockMetadataProvider::new()),
            start_time: Instant::now(),
        }
    }

    pub fn with_engine_and_subscriptions(
        engine: Arc<dyn StorageEngine>,
        subscription_store: Arc<dyn SubscriptionStore>,
    ) -> Self {
        Self {
            engine,
            subscription_store,
            schedule_store: Arc::new(engine::MockScheduleStore::new()),
            config_store: Arc::new(engine::MockConfigStore::new()),
            tmdb_validator: Arc::new(engine::MockTmdbValidator::new(true)),
            schedule_provider: Arc::new(engine::MockScheduleProvider::new()),
            tmdb_provider: Arc::new(engine::shell::MockMetadataProvider::new()),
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

/// Extractor state for subscription endpoints.
#[derive(Clone)]
pub struct SubscriptionState {
    pub subscription_store: Arc<dyn SubscriptionStore>,
}

impl axum::extract::FromRef<ServerState> for SubscriptionState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            subscription_store: state.subscription_store.clone(),
        }
    }
}

/// Extractor state for schedule endpoints.
#[derive(Clone)]
pub struct ScheduleState {
    pub schedule_store: Arc<dyn ScheduleStore>,
    pub schedule_provider: Arc<dyn ScheduleProvider>,
    pub tmdb_provider: Arc<dyn MetadataProvider>,
    pub subscription_store: Arc<dyn SubscriptionStore>,
    pub config_store: Arc<dyn ConfigStore>,
}

impl axum::extract::FromRef<ServerState> for ScheduleState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            schedule_store: state.schedule_store.clone(),
            schedule_provider: state.schedule_provider.clone(),
            tmdb_provider: state.tmdb_provider.clone(),
            subscription_store: state.subscription_store.clone(),
            config_store: state.config_store.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::FromRef;
    use engine::{
        MockConfigStore, MockScheduleProvider, MockScheduleStore, MockStorageEngine,
        MockSubscriptionStore, MockTmdbValidator,
    };

    mod when_calculating_server_uptime {
        use super::*;

        mod given_initialized_server_state {
            use super::*;

            #[test]
            fn server_state_new_and_uptime() {
                let engine = Arc::new(MockStorageEngine::new());
                let subscription_store = Arc::new(MockSubscriptionStore::new());
                let schedule_store = Arc::new(MockScheduleStore::new());
                let config_store = Arc::new(MockConfigStore::new());
                let tmdb_validator = Arc::new(MockTmdbValidator::new(true));
                let schedule_provider = Arc::new(MockScheduleProvider::new());
                let tmdb_provider = Arc::new(engine::shell::MockMetadataProvider::new());

                let state = ServerState::new(
                    engine,
                    subscription_store,
                    schedule_store,
                    config_store,
                    tmdb_validator,
                    schedule_provider,
                    tmdb_provider,
                );
                assert_eq!(state.uptime_seconds(), 0);
                std::thread::sleep(std::time::Duration::from_millis(1050));
                assert!(state.uptime_seconds() >= 1);
            }
        }
    }

    mod when_extracting_state_slices {
        use super::*;

        mod given_server_state_with_engine {
            use super::*;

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

                let sub_state = SubscriptionState::from_ref(&state);
                assert!(Arc::ptr_eq(
                    &state.subscription_store,
                    &sub_state.subscription_store
                ));

                let sched_state = ScheduleState::from_ref(&state);
                assert!(Arc::ptr_eq(
                    &state.schedule_store,
                    &sched_state.schedule_store
                ));
                assert!(Arc::ptr_eq(
                    &state.schedule_provider,
                    &sched_state.schedule_provider
                ));
                assert!(Arc::ptr_eq(
                    &state.tmdb_provider,
                    &sched_state.tmdb_provider
                ));
                assert!(Arc::ptr_eq(
                    &state.subscription_store,
                    &sched_state.subscription_store
                ));
                assert!(Arc::ptr_eq(&state.config_store, &sched_state.config_store));
            }
        }

        mod given_cloned_server_state {
            use super::*;

            #[test]
            fn server_state_clone_and_accessors() {
                let engine = Arc::new(MockStorageEngine::new());
                let subscription_store = Arc::new(MockSubscriptionStore::new());
                let schedule_store = Arc::new(MockScheduleStore::new());
                let config_store = Arc::new(MockConfigStore::new());
                let tmdb_validator = Arc::new(MockTmdbValidator::new(true));
                let schedule_provider = Arc::new(MockScheduleProvider::new());
                let tmdb_provider = Arc::new(engine::shell::MockMetadataProvider::new());

                let state = ServerState::new(
                    engine,
                    subscription_store,
                    schedule_store,
                    config_store,
                    tmdb_validator,
                    schedule_provider,
                    tmdb_provider,
                );
                let cloned_state = state.clone();
                assert_eq!(cloned_state.uptime_seconds(), state.uptime_seconds());

                let config_state = ConfigState::from_ref(&cloned_state);
                let cloned_config_state = config_state.clone();
                assert!(Arc::ptr_eq(
                    &config_state.config_store,
                    &cloned_config_state.config_store
                ));

                let sub_state = SubscriptionState::from_ref(&cloned_state);
                let cloned_sub_state = sub_state.clone();
                assert!(Arc::ptr_eq(
                    &sub_state.subscription_store,
                    &cloned_sub_state.subscription_store
                ));

                let sched_state = ScheduleState::from_ref(&cloned_state);
                let cloned_sched_state = sched_state.clone();
                assert!(Arc::ptr_eq(
                    &sched_state.schedule_store,
                    &cloned_sched_state.schedule_store
                ));
                assert!(Arc::ptr_eq(
                    &sched_state.schedule_provider,
                    &cloned_sched_state.schedule_provider
                ));
                assert!(Arc::ptr_eq(
                    &sched_state.tmdb_provider,
                    &cloned_sched_state.tmdb_provider
                ));
            }

            #[test]
            fn config_state_ptr_equality_and_sharing() {
                let engine = Arc::new(MockStorageEngine::new());
                let subscription_store: Arc<dyn SubscriptionStore> =
                    Arc::new(MockSubscriptionStore::new());
                let schedule_store: Arc<dyn ScheduleStore> = Arc::new(MockScheduleStore::new());
                let config_store: Arc<dyn ConfigStore> = Arc::new(MockConfigStore::new());
                let tmdb_validator: Arc<dyn TmdbValidator> = Arc::new(MockTmdbValidator::new(true));
                let schedule_provider: Arc<dyn ScheduleProvider> =
                    Arc::new(MockScheduleProvider::new());
                let tmdb_provider: Arc<dyn MetadataProvider> =
                    Arc::new(engine::shell::MockMetadataProvider::new());

                let state = ServerState::new(
                    engine,
                    subscription_store.clone(),
                    schedule_store.clone(),
                    config_store.clone(),
                    tmdb_validator.clone(),
                    schedule_provider.clone(),
                    tmdb_provider.clone(),
                );
                assert!(Arc::ptr_eq(&state.config_store, &config_store));
                assert!(Arc::ptr_eq(&state.tmdb_validator, &tmdb_validator));
                assert!(Arc::ptr_eq(&state.subscription_store, &subscription_store));
                assert!(Arc::ptr_eq(&state.schedule_store, &schedule_store));
                assert!(Arc::ptr_eq(&state.schedule_provider, &schedule_provider));
                assert!(Arc::ptr_eq(&state.tmdb_provider, &tmdb_provider));
            }
        }
    }
}
