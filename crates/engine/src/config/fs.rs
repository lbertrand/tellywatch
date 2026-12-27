use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use shared::models::{ConfigError, GoogleDriveConfig};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::fs;
use tokio::sync::Mutex;

use crate::traits::ConfigStore;

const CONFIG_DIR_NAME: &str = ".tellywatch";
const CONFIG_FILE_NAME: &str = "tellywatch.toml";

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct TellywatchConfig {
    #[serde(default)]
    pub tmdb_api_key: Option<String>,
    #[serde(default)]
    pub prefetch_concurrency: Option<usize>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub google_drive: Option<GoogleDriveConfig>,
    #[serde(default)]
    pub xmltv_epg_url: Option<String>,
    #[serde(default)]
    pub streaming_availability_api_key: Option<String>,
    #[serde(default)]
    pub streaming_availability_use_rapidapi: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct FsConfigStore {
    config_path: PathBuf,
    write_lock: Arc<Mutex<()>>,
}

impl FsConfigStore {
    /// Creates a new `FsConfigStore` pointing to default `~/.tellywatch/tellywatch.toml`.
    pub fn new() -> Result<Self, ConfigError> {
        let home_dir = dirs::home_dir()
            .ok_or_else(|| ConfigError::IoError("Unable to resolve home directory".into()))?;
        let config_path = home_dir.join(CONFIG_DIR_NAME).join(CONFIG_FILE_NAME);
        Ok(Self {
            config_path,
            write_lock: Arc::new(Mutex::new(())),
        })
    }

    /// Creates a new `FsConfigStore` with an explicit configuration file path.
    pub fn with_path<P: AsRef<Path>>(path: P) -> Self {
        Self {
            config_path: path.as_ref().to_path_buf(),
            write_lock: Arc::new(Mutex::new(())),
        }
    }

    /// Returns the path to the configuration file.
    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    async fn read_config(&self) -> Result<TellywatchConfig, ConfigError> {
        if !self.config_path.exists() {
            return Ok(TellywatchConfig::default());
        }

        let content = fs::read_to_string(&self.config_path)
            .await
            .map_err(|error| {
                ConfigError::IoError(format!(
                    "Failed to read config file {}: {}",
                    self.config_path.display(),
                    error
                ))
            })?;

        toml::from_str(&content).map_err(|error| {
            ConfigError::SerializationError(format!(
                "Failed to deserialize config file {}: {}",
                self.config_path.display(),
                error
            ))
        })
    }

    async fn write_config(&self, config: &TellywatchConfig) -> Result<(), ConfigError> {
        if self.config_path.is_dir() {
            return Err(ConfigError::IoError(format!(
                "Target config path {} is a directory",
                self.config_path.display()
            )));
        }

        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent).await.map_err(|error| {
                ConfigError::IoError(format!(
                    "Failed to create config directory {}: {}",
                    parent.display(),
                    error
                ))
            })?;
        }

        let serialized = toml::to_string_pretty(config).map_err(|error| {
            ConfigError::SerializationError(format!("Failed to serialize config: {}", error))
        })?;

        let tmp_name = format!(
            ".{}.tmp.{}",
            self.config_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(CONFIG_FILE_NAME),
            uuid::Uuid::new_v4()
        );
        let tmp_path = match self.config_path.parent() {
            Some(parent) => parent.join(tmp_name),
            None => PathBuf::from(tmp_name),
        };

        if let Err(error) = fs::write(&tmp_path, serialized).await {
            let _ = fs::remove_file(&tmp_path).await;
            return Err(ConfigError::IoError(format!(
                "Failed to write config file {}: {}",
                self.config_path.display(),
                error
            )));
        }

        if let Err(error) = fs::rename(&tmp_path, &self.config_path).await {
            let _ = fs::remove_file(&tmp_path).await;
            return Err(ConfigError::IoError(format!(
                "Failed to replace config file {}: {}",
                self.config_path.display(),
                error
            )));
        }

        Ok(())
    }
}

#[async_trait]
impl ConfigStore for FsConfigStore {
    async fn get_tmdb_api_key(&self) -> Result<Option<String>, ConfigError> {
        let config = self.read_config().await?;
        let key = config
            .tmdb_api_key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
        Ok(key)
    }

    async fn set_tmdb_api_key(&self, key: &str) -> Result<(), ConfigError> {
        let _guard = self.write_lock.lock().await;
        let mut config = self.read_config().await.unwrap_or_default();
        config.tmdb_api_key = Some(key.to_string());
        self.write_config(&config).await
    }

    async fn get_region(&self) -> Result<String, ConfigError> {
        let config = self.read_config().await?;
        let region = config
            .region
            .map(|r| r.trim().to_uppercase())
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| "GB".to_string());
        Ok(region)
    }

    async fn set_region(&self, region: &str) -> Result<(), ConfigError> {
        let _guard = self.write_lock.lock().await;
        let mut config = self.read_config().await.unwrap_or_default();
        config.region = Some(region.trim().to_uppercase());
        self.write_config(&config).await
    }

    async fn get_prefetch_concurrency(&self) -> Result<Option<usize>, ConfigError> {
        let config = self.read_config().await?;
        Ok(config.prefetch_concurrency)
    }

    async fn set_prefetch_concurrency(&self, concurrency: usize) -> Result<(), ConfigError> {
        let _guard = self.write_lock.lock().await;
        let mut config = self.read_config().await.unwrap_or_default();
        config.prefetch_concurrency = Some(concurrency);
        self.write_config(&config).await
    }

    async fn get_google_drive_config(&self) -> Result<GoogleDriveConfig, ConfigError> {
        let config = self.read_config().await?;
        Ok(config.google_drive.unwrap_or_default())
    }

    async fn set_google_drive_config(&self, gdrive: &GoogleDriveConfig) -> Result<(), ConfigError> {
        let _guard = self.write_lock.lock().await;
        let mut config = self.read_config().await.unwrap_or_default();
        config.google_drive = Some(gdrive.clone());
        self.write_config(&config).await
    }

    async fn get_xmltv_epg_url(&self) -> Result<Option<String>, ConfigError> {
        let config = self.read_config().await?;
        let from_file = config
            .xmltv_epg_url
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        if from_file.is_some() {
            return Ok(from_file);
        }
        Ok(std::env::var("TELLYWATCH_XMLTV_URL")
            .ok()
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty()))
    }

    async fn set_xmltv_epg_url(&self, url: Option<&str>) -> Result<(), ConfigError> {
        let _guard = self.write_lock.lock().await;
        let mut config = self.read_config().await.unwrap_or_default();
        config.xmltv_epg_url = url.map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
        self.write_config(&config).await
    }

    async fn get_streaming_availability_api_key(&self) -> Result<Option<String>, ConfigError> {
        let config = self.read_config().await?;
        let from_file = config
            .streaming_availability_api_key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
        if from_file.is_some() {
            return Ok(from_file);
        }
        Ok(std::env::var("TELLYWATCH_STREAMING_AVAILABILITY_API_KEY")
            .ok()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty()))
    }

    async fn set_streaming_availability_api_key(
        &self,
        key: Option<&str>,
    ) -> Result<(), ConfigError> {
        let _guard = self.write_lock.lock().await;
        let mut config = self.read_config().await.unwrap_or_default();
        config.streaming_availability_api_key =
            key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
        self.write_config(&config).await
    }

    async fn get_streaming_availability_use_rapidapi(&self) -> Result<bool, ConfigError> {
        let config = self.read_config().await?;
        Ok(config.streaming_availability_use_rapidapi.unwrap_or(false))
    }

    async fn set_streaming_availability_use_rapidapi(
        &self,
        use_rapidapi: bool,
    ) -> Result<(), ConfigError> {
        let _guard = self.write_lock.lock().await;
        let mut config = self.read_config().await.unwrap_or_default();
        config.streaming_availability_use_rapidapi = Some(use_rapidapi);
        self.write_config(&config).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    mod when_instantiating_fs_config_store {
        use super::*;

        #[test]
        fn with_path_sets_custom_config_path() {
            let custom_path = PathBuf::from("/tmp/test_tellywatch/config.toml");
            let store = FsConfigStore::with_path(&custom_path);
            assert_eq!(store.config_path(), custom_path.as_path());
        }

        #[test]
        fn new_points_to_home_dot_tellywatch() {
            let store = FsConfigStore::new();
            if dirs::home_dir().is_some() {
                assert!(store.is_ok());
                let store = store.unwrap();
                assert!(store.config_path().ends_with(".tellywatch/tellywatch.toml"));
            }
        }
    }

    mod when_reading_non_existent_config {
        use super::*;

        #[tokio::test]
        async fn returns_ok_none() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_path = temp_dir.path().join("missing_dir").join("tellywatch.toml");
            let store = FsConfigStore::with_path(&config_path);

            let result = store.get_tmdb_api_key().await;
            assert!(result.is_ok());
            assert_eq!(result.unwrap(), None);
        }
    }

    mod when_writing_and_reading_config {
        use super::*;

        #[tokio::test]
        async fn creates_directories_and_persists_key() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_path = temp_dir
                .path()
                .join("nested")
                .join("sub")
                .join("tellywatch.toml");
            let store = FsConfigStore::with_path(&config_path);

            assert!(!config_path.exists());

            store
                .set_tmdb_api_key("test_api_key_12345")
                .await
                .expect("Failed to set API key");

            assert!(config_path.exists());

            let loaded_key = store
                .get_tmdb_api_key()
                .await
                .expect("Failed to get API key");
            assert_eq!(loaded_key, Some("test_api_key_12345".to_string()));
        }

        #[tokio::test]
        async fn overwrites_existing_key_successfully() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_path = temp_dir.path().join("tellywatch.toml");
            let store = FsConfigStore::with_path(&config_path);

            store
                .set_tmdb_api_key("initial_key")
                .await
                .expect("Failed to set initial key");
            assert_eq!(
                store.get_tmdb_api_key().await.unwrap(),
                Some("initial_key".to_string())
            );

            store
                .set_tmdb_api_key("updated_key")
                .await
                .expect("Failed to update key");
            assert_eq!(
                store.get_tmdb_api_key().await.unwrap(),
                Some("updated_key".to_string())
            );
        }
    }

    mod when_handling_edge_cases {
        use super::*;

        #[tokio::test]
        async fn returns_none_when_key_is_empty_or_whitespace() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_path = temp_dir.path().join("tellywatch.toml");
            tokio::fs::write(&config_path, "tmdb_api_key = \"   \"\n")
                .await
                .expect("Failed to write toml");

            let store = FsConfigStore::with_path(&config_path);
            let result = store.get_tmdb_api_key().await.unwrap();
            assert_eq!(result, None);
        }

        #[tokio::test]
        async fn returns_serialization_error_on_corrupt_toml() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_path = temp_dir.path().join("tellywatch.toml");
            tokio::fs::write(&config_path, "invalid [ [ toml syntax :::")
                .await
                .expect("Failed to write invalid toml");

            let store = FsConfigStore::with_path(&config_path);
            let result = store.get_tmdb_api_key().await;
            match result {
                Err(ConfigError::SerializationError(_)) => {}
                other => panic!("Expected ConfigError::SerializationError, got: {other:?}"),
            }
        }

        #[tokio::test]
        async fn returns_io_error_when_reading_directory_as_file() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let dir_as_file = temp_dir.path().join("directory_path");
            tokio::fs::create_dir(&dir_as_file)
                .await
                .expect("Failed to create dir");

            let store = FsConfigStore::with_path(&dir_as_file);
            let result = store.get_tmdb_api_key().await;
            match result {
                Err(ConfigError::IoError(_)) => {}
                other => panic!("Expected ConfigError::IoError, got: {other:?}"),
            }
        }

        #[tokio::test]
        async fn returns_io_error_when_writing_to_directory_path() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let dir_as_file = temp_dir.path().join("directory_path");
            tokio::fs::create_dir(&dir_as_file)
                .await
                .expect("Failed to create dir");

            let store = FsConfigStore::with_path(&dir_as_file);
            let result = store.set_tmdb_api_key("some_key").await;
            match result {
                Err(ConfigError::IoError(_)) => {}
                other => panic!("Expected ConfigError::IoError, got: {other:?}"),
            }
        }

        #[tokio::test]
        async fn overwrites_corrupted_existing_file_when_setting_key() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_path = temp_dir.path().join("tellywatch.toml");
            tokio::fs::write(&config_path, "not a valid toml = = =")
                .await
                .expect("Failed to write corrupt toml");

            let store = FsConfigStore::with_path(&config_path);
            store
                .set_tmdb_api_key("recovered_key")
                .await
                .expect("Failed to set key");

            assert_eq!(
                store.get_tmdb_api_key().await.unwrap(),
                Some("recovered_key".to_string())
            );
        }

        #[tokio::test]
        async fn returns_io_error_when_parent_directory_creation_fails() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let file_blocking_dir = temp_dir.path().join("file_parent");
            tokio::fs::write(&file_blocking_dir, "blocking content")
                .await
                .expect("Failed to write blocking file");

            let config_path = file_blocking_dir.join("sub").join("tellywatch.toml");
            let store = FsConfigStore::with_path(&config_path);
            let result = store.set_tmdb_api_key("some_key").await;
            match result {
                Err(ConfigError::IoError(_)) => {}
                other => panic!("Expected ConfigError::IoError, got: {other:?}"),
            }
        }

        #[test]
        fn tellywatch_config_traits() {
            let config = TellywatchConfig::default();
            assert_eq!(config.tmdb_api_key, None);
            let cloned = config.clone();
            assert_eq!(config, cloned);
            assert!(format!("{config:?}").contains("TellywatchConfig"));

            let default_store = FsConfigStore::new();
            assert!(default_store.is_ok());
            let store = default_store.unwrap();
            assert!(store
                .config_path()
                .to_string_lossy()
                .contains(".tellywatch"));
            let debug_store = format!("{store:?}");
            assert!(debug_store.contains("FsConfigStore"));
        }

        #[tokio::test]
        async fn fs_config_store_custom_path_getter_and_persistence() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_path = temp_dir.path().join("custom_config.toml");
            let store = FsConfigStore::with_path(&config_path);

            assert_eq!(store.config_path(), config_path);
            assert_eq!(store.get_tmdb_api_key().await.unwrap(), None);

            store.set_tmdb_api_key("custom_key_123").await.unwrap();
            assert_eq!(
                store.get_tmdb_api_key().await.unwrap(),
                Some("custom_key_123".to_string())
            );

            let content = tokio::fs::read_to_string(&config_path).await.unwrap();
            assert!(content.contains("custom_key_123"));
        }

        #[tokio::test]
        async fn persists_and_retrieves_prefetch_concurrency() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_path = temp_dir.path().join("tellywatch.toml");
            let store = FsConfigStore::with_path(&config_path);

            assert_eq!(store.get_prefetch_concurrency().await.unwrap(), None);

            store.set_prefetch_concurrency(16).await.unwrap();
            assert_eq!(store.get_prefetch_concurrency().await.unwrap(), Some(16));

            let content = tokio::fs::read_to_string(&config_path).await.unwrap();
            assert!(content.contains("prefetch_concurrency = 16"));
        }

        #[tokio::test]
        async fn persists_and_retrieves_region() {
            let temp_dir = TempDir::new().expect("Failed to create temp dir");
            let config_path = temp_dir.path().join("tellywatch.toml");
            let store = FsConfigStore::with_path(&config_path);

            // Default is "GB"
            assert_eq!(store.get_region().await.unwrap(), "GB");

            // Persist US
            store.set_region("us").await.unwrap();
            assert_eq!(store.get_region().await.unwrap(), "US");

            let content = tokio::fs::read_to_string(&config_path).await.unwrap();
            assert!(content.contains(r#"region = "US""#));
        }

        #[tokio::test]
        async fn returns_io_error_when_writing_config_file_fails() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let temp_dir = TempDir::new().expect("Failed to create temp dir");
                let readonly_dir = temp_dir.path().join("readonly");
                tokio::fs::create_dir(&readonly_dir).await.unwrap();
                let mut perms = tokio::fs::metadata(&readonly_dir)
                    .await
                    .unwrap()
                    .permissions();
                perms.set_mode(0o555);
                let _ = tokio::fs::set_permissions(&readonly_dir, perms).await;

                let config_path = readonly_dir.join("tellywatch.toml");
                let store = FsConfigStore::with_path(&config_path);
                let result = store.set_tmdb_api_key("some_key").await;

                let mut restore_perms = tokio::fs::metadata(&readonly_dir)
                    .await
                    .unwrap()
                    .permissions();
                restore_perms.set_mode(0o755);
                let _ = tokio::fs::set_permissions(&readonly_dir, restore_perms).await;

                assert!(result.is_err());
            }
        }
    }
}
