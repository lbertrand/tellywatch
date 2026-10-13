use std::sync::Arc;
use std::time::Instant;

use engine::{
    CatalogEnricher, CatalogStore, ConfigStore, ImageCacheStore, MetadataProvider,
    ScheduleProvider, ScheduleStore, StorageEngine, SubscriptionStore, TmdbSeeder, TmdbValidator,
    WatchlistStore,
};

/// Application state shared across Axum routes.
#[derive(Clone)]
pub struct ServerState {
    pub engine: Arc<dyn StorageEngine>,
    pub subscription_store: Arc<dyn SubscriptionStore>,
    pub schedule_store: Arc<dyn ScheduleStore>,
    pub catalog_store: Arc<dyn CatalogStore>,
    pub watchlist_store: Arc<dyn WatchlistStore>,
    pub config_store: Arc<dyn ConfigStore>,
    pub tmdb_validator: Arc<dyn TmdbValidator>,
    pub schedule_provider: Arc<dyn ScheduleProvider>,
    pub tmdb_provider: Arc<dyn MetadataProvider>,
    pub tmdb_seeder: Arc<dyn TmdbSeeder>,
    pub catalog_enricher: Arc<dyn CatalogEnricher>,
    pub image_store: Arc<dyn ImageCacheStore>,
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
            catalog_store: Arc::new(engine::MockCatalogStore::new()),
            watchlist_store: Arc::new(engine::MockWatchlistStore::new()),
            config_store,
            tmdb_validator,
            schedule_provider,
            tmdb_provider,
            tmdb_seeder: Arc::new(engine::MockTmdbSeeder::new()),
            catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
            image_store: Arc::new(engine::MockImageStore::new()),
            start_time: Instant::now(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_catalog(
        engine: Arc<dyn StorageEngine>,
        subscription_store: Arc<dyn SubscriptionStore>,
        schedule_store: Arc<dyn ScheduleStore>,
        catalog_store: Arc<dyn CatalogStore>,
        config_store: Arc<dyn ConfigStore>,
        tmdb_validator: Arc<dyn TmdbValidator>,
        schedule_provider: Arc<dyn ScheduleProvider>,
        tmdb_provider: Arc<dyn MetadataProvider>,
        tmdb_seeder: Arc<dyn TmdbSeeder>,
    ) -> Self {
        Self {
            engine,
            subscription_store,
            schedule_store,
            catalog_store,
            watchlist_store: Arc::new(engine::MockWatchlistStore::new()),
            config_store,
            tmdb_validator,
            schedule_provider,
            tmdb_provider,
            tmdb_seeder,
            catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
            image_store: Arc::new(engine::MockImageStore::new()),
            start_time: Instant::now(),
        }
    }

    pub fn with_engine(engine: Arc<dyn StorageEngine>) -> Self {
        Self {
            engine,
            subscription_store: Arc::new(engine::MockSubscriptionStore::new()),
            schedule_store: Arc::new(engine::MockScheduleStore::new()),
            catalog_store: Arc::new(engine::MockCatalogStore::new()),
            watchlist_store: Arc::new(engine::MockWatchlistStore::new()),
            config_store: Arc::new(engine::MockConfigStore::new()),
            tmdb_validator: Arc::new(engine::MockTmdbValidator::new(true)),
            schedule_provider: Arc::new(engine::MockScheduleProvider::new()),
            tmdb_provider: Arc::new(engine::shell::MockMetadataProvider::new()),
            tmdb_seeder: Arc::new(engine::MockTmdbSeeder::new()),
            catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
            image_store: Arc::new(engine::MockImageStore::new()),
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
            catalog_store: Arc::new(engine::MockCatalogStore::new()),
            watchlist_store: Arc::new(engine::MockWatchlistStore::new()),
            config_store: Arc::new(engine::MockConfigStore::new()),
            tmdb_validator: Arc::new(engine::MockTmdbValidator::new(true)),
            schedule_provider: Arc::new(engine::MockScheduleProvider::new()),
            tmdb_provider: Arc::new(engine::shell::MockMetadataProvider::new()),
            tmdb_seeder: Arc::new(engine::MockTmdbSeeder::new()),
            catalog_enricher: Arc::new(engine::MockCatalogEnricher::new()),
            image_store: Arc::new(engine::MockImageStore::new()),
            start_time: Instant::now(),
        }
    }

    pub fn with_catalog_store(mut self, catalog_store: Arc<dyn CatalogStore>) -> Self {
        self.catalog_store = catalog_store;
        self
    }

    pub fn with_watchlist_store(mut self, watchlist_store: Arc<dyn WatchlistStore>) -> Self {
        self.watchlist_store = watchlist_store;
        self
    }

    pub fn with_tmdb_seeder(mut self, tmdb_seeder: Arc<dyn TmdbSeeder>) -> Self {
        self.tmdb_seeder = tmdb_seeder;
        self
    }

    pub fn with_catalog_enricher(mut self, catalog_enricher: Arc<dyn CatalogEnricher>) -> Self {
        self.catalog_enricher = catalog_enricher;
        self
    }

    pub fn with_image_store(mut self, image_store: Arc<dyn ImageCacheStore>) -> Self {
        self.image_store = image_store;
        self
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
    pub subscription_store: Arc<dyn SubscriptionStore>,
    pub tmdb_provider: Arc<dyn MetadataProvider>,
}

impl axum::extract::FromRef<ServerState> for ConfigState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            config_store: state.config_store.clone(),
            tmdb_validator: state.tmdb_validator.clone(),
            subscription_store: state.subscription_store.clone(),
            tmdb_provider: state.tmdb_provider.clone(),
        }
    }
}

/// Extractor state for subscription endpoints.
#[derive(Clone)]
pub struct SubscriptionState {
    pub subscription_store: Arc<dyn SubscriptionStore>,
    pub config_store: Arc<dyn ConfigStore>,
}

impl axum::extract::FromRef<ServerState> for SubscriptionState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            subscription_store: state.subscription_store.clone(),
            config_store: state.config_store.clone(),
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

/// Extractor state for catalog and search endpoints.
#[derive(Clone)]
pub struct CatalogState {
    pub catalog_store: Arc<dyn CatalogStore>,
    pub tmdb_seeder: Arc<dyn TmdbSeeder>,
    pub catalog_enricher: Arc<dyn CatalogEnricher>,
    pub image_store: Arc<dyn ImageCacheStore>,
}

impl axum::extract::FromRef<ServerState> for CatalogState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            catalog_store: state.catalog_store.clone(),
            tmdb_seeder: state.tmdb_seeder.clone(),
            catalog_enricher: state.catalog_enricher.clone(),
            image_store: state.image_store.clone(),
        }
    }
}

/// Extractor state for image cache serving endpoints.
#[derive(Clone)]
pub struct ImageState {
    pub image_store: Arc<dyn ImageCacheStore>,
    pub catalog_store: Option<Arc<dyn CatalogStore>>,
}

impl axum::extract::FromRef<ServerState> for ImageState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            image_store: state.image_store.clone(),
            catalog_store: Some(state.catalog_store.clone()),
        }
    }
}

/// Extractor state for watchlist and progress tracking endpoints.
#[derive(Clone)]
pub struct WatchlistState {
    pub watchlist_store: Arc<dyn WatchlistStore>,
}

impl axum::extract::FromRef<ServerState> for WatchlistState {
    fn from_ref(state: &ServerState) -> Self {
        Self {
            watchlist_store: state.watchlist_store.clone(),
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
                let catalog_store = Arc::new(engine::MockCatalogStore::new());
                let config_store = Arc::new(MockConfigStore::new());
                let tmdb_validator = Arc::new(MockTmdbValidator::new(true));
                let schedule_provider = Arc::new(MockScheduleProvider::new());
                let tmdb_provider = Arc::new(engine::shell::MockMetadataProvider::new());
                let tmdb_seeder = Arc::new(engine::MockTmdbSeeder::new());

                let state = ServerState::with_catalog(
                    engine,
                    subscription_store,
                    schedule_store,
                    catalog_store,
                    config_store,
                    tmdb_validator,
                    schedule_provider,
                    tmdb_provider,
                    tmdb_seeder,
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

                let cat_state = CatalogState::from_ref(&state);
                assert!(Arc::ptr_eq(&state.catalog_store, &cat_state.catalog_store));
                assert!(Arc::ptr_eq(&state.tmdb_seeder, &cat_state.tmdb_seeder));
                assert!(Arc::ptr_eq(
                    &state.catalog_enricher,
                    &cat_state.catalog_enricher
                ));
                assert!(Arc::ptr_eq(&state.image_store, &cat_state.image_store));

                let img_state = ImageState::from_ref(&state);
                assert!(Arc::ptr_eq(&state.image_store, &img_state.image_store));

                let wl_state = WatchlistState::from_ref(&state);
                assert!(Arc::ptr_eq(
                    &state.watchlist_store,
                    &wl_state.watchlist_store
                ));
            }
        }

        mod given_cloned_server_state {
            use super::*;

            #[test]
            fn server_state_clone_and_accessors() {
                let engine = Arc::new(MockStorageEngine::new());
                let subscription_store = Arc::new(MockSubscriptionStore::new());
                let schedule_store = Arc::new(MockScheduleStore::new());
                let catalog_store = Arc::new(engine::MockCatalogStore::new());
                let config_store = Arc::new(MockConfigStore::new());
                let tmdb_validator = Arc::new(MockTmdbValidator::new(true));
                let schedule_provider = Arc::new(MockScheduleProvider::new());
                let tmdb_provider = Arc::new(engine::shell::MockMetadataProvider::new());
                let tmdb_seeder = Arc::new(engine::MockTmdbSeeder::new());

                let state = ServerState::with_catalog(
                    engine,
                    subscription_store,
                    schedule_store,
                    catalog_store,
                    config_store,
                    tmdb_validator,
                    schedule_provider,
                    tmdb_provider,
                    tmdb_seeder,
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

                let cat_state = CatalogState::from_ref(&cloned_state);
                let cloned_cat_state = cat_state.clone();
                assert!(Arc::ptr_eq(
                    &cat_state.catalog_store,
                    &cloned_cat_state.catalog_store
                ));
                assert!(Arc::ptr_eq(
                    &cat_state.tmdb_seeder,
                    &cloned_cat_state.tmdb_seeder
                ));
                assert!(Arc::ptr_eq(
                    &cat_state.catalog_enricher,
                    &cloned_cat_state.catalog_enricher
                ));
                assert!(Arc::ptr_eq(
                    &cat_state.image_store,
                    &cloned_cat_state.image_store
                ));

                let img_state = ImageState::from_ref(&cloned_state);
                let cloned_img_state = img_state.clone();
                assert!(Arc::ptr_eq(
                    &img_state.image_store,
                    &cloned_img_state.image_store
                ));

                let wl_state = WatchlistState::from_ref(&cloned_state);
                let cloned_wl_state = wl_state.clone();
                assert!(Arc::ptr_eq(
                    &wl_state.watchlist_store,
                    &cloned_wl_state.watchlist_store
                ));
            }

            #[test]
            fn config_state_ptr_equality_and_sharing() {
                let engine = Arc::new(MockStorageEngine::new());
                let subscription_store: Arc<dyn SubscriptionStore> =
                    Arc::new(MockSubscriptionStore::new());
                let schedule_store: Arc<dyn ScheduleStore> = Arc::new(MockScheduleStore::new());
                let catalog_store: Arc<dyn CatalogStore> =
                    Arc::new(engine::MockCatalogStore::new());
                let config_store: Arc<dyn ConfigStore> = Arc::new(MockConfigStore::new());
                let tmdb_validator: Arc<dyn TmdbValidator> = Arc::new(MockTmdbValidator::new(true));
                let schedule_provider: Arc<dyn ScheduleProvider> =
                    Arc::new(MockScheduleProvider::new());
                let tmdb_provider: Arc<dyn MetadataProvider> =
                    Arc::new(engine::shell::MockMetadataProvider::new());
                let tmdb_seeder: Arc<dyn TmdbSeeder> = Arc::new(engine::MockTmdbSeeder::new());

                let state = ServerState::with_catalog(
                    engine,
                    subscription_store.clone(),
                    schedule_store.clone(),
                    catalog_store.clone(),
                    config_store.clone(),
                    tmdb_validator.clone(),
                    schedule_provider.clone(),
                    tmdb_provider.clone(),
                    tmdb_seeder.clone(),
                );
                assert!(Arc::ptr_eq(&state.config_store, &config_store));
                assert!(Arc::ptr_eq(&state.tmdb_validator, &tmdb_validator));
                assert!(Arc::ptr_eq(&state.subscription_store, &subscription_store));
                assert!(Arc::ptr_eq(&state.schedule_store, &schedule_store));
                assert!(Arc::ptr_eq(&state.catalog_store, &catalog_store));
                assert!(Arc::ptr_eq(&state.schedule_provider, &schedule_provider));
                assert!(Arc::ptr_eq(&state.tmdb_provider, &tmdb_provider));
                assert!(Arc::ptr_eq(&state.tmdb_seeder, &tmdb_seeder));

                let custom_img_store: Arc<dyn ImageCacheStore> =
                    Arc::new(engine::MockImageStore::new());
                let state_with_img = state.clone().with_image_store(custom_img_store.clone());
                assert!(Arc::ptr_eq(&state_with_img.image_store, &custom_img_store));

                let custom_wl_store: Arc<dyn WatchlistStore> =
                    Arc::new(engine::MockWatchlistStore::new());
                let state_with_wl = state.with_watchlist_store(custom_wl_store.clone());
                assert!(Arc::ptr_eq(
                    &state_with_wl.watchlist_store,
                    &custom_wl_store
                ));
            }
        }
    }
}
