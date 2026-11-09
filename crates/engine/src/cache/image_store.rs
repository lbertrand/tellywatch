use async_trait::async_trait;
use shared::models::EngineError;
use std::path::{Path, PathBuf};

use crate::traits::ImageCacheStore;

/// Persistent local disk image cache store located by default at `~/.tellywatch/cache/posters/`.
#[derive(Debug, Clone)]
pub struct LocalImageStore {
    base_dir: PathBuf,
}

impl LocalImageStore {
    /// Creates a new `LocalImageStore` targeting the specified directory path.
    pub fn new(base_dir: impl Into<PathBuf>) -> Self {
        Self {
            base_dir: base_dir.into(),
        }
    }

    /// Resolves the default persistent poster cache path: `~/.tellywatch/cache/posters/`.
    pub fn default_path() -> Result<PathBuf, EngineError> {
        let home = dirs::home_dir().ok_or_else(|| {
            EngineError::DatabaseError("Unable to locate user home directory".to_string())
        })?;
        Ok(home.join(".tellywatch").join("cache").join("posters"))
    }

    /// Creates a new `LocalImageStore` configured with the default cache path.
    pub fn new_default() -> Result<Self, EngineError> {
        Ok(Self::new(Self::default_path()?))
    }

    /// Returns a reference to the configured base directory.
    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    /// Sanitizes an input filename or URL path to prevent directory traversal and ensure a valid image filename.
    pub fn sanitize_filename(filename: &str) -> String {
        let stripped = filename
            .trim()
            .trim_start_matches("/api/v1/images/posters/")
            .trim_start_matches("api/v1/images/posters/");

        let cleaned = Path::new(stripped)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(stripped)
            .trim();

        if cleaned.is_empty() {
            "unnamed.jpg".to_string()
        } else if !cleaned.contains('.') {
            format!("{cleaned}.jpg")
        } else {
            cleaned.to_string()
        }
    }

    /// Resolves the full filesystem path for the given poster filename.
    pub fn poster_path(&self, filename: &str) -> PathBuf {
        let clean_name = Self::sanitize_filename(filename);
        self.base_dir.join(clean_name)
    }

    /// Resolves the base directory for cached show backdrops.
    pub fn backdrop_dir(&self) -> PathBuf {
        if self.base_dir.ends_with("posters") {
            self.base_dir
                .parent()
                .unwrap_or(&self.base_dir)
                .join("backdrops")
        } else {
            self.base_dir.join("backdrops")
        }
    }

    /// Sanitizes an input backdrop filename or URL path.
    pub fn sanitize_backdrop_filename(filename: &str) -> String {
        let stripped = filename
            .trim()
            .trim_start_matches("/api/v1/images/backdrops/")
            .trim_start_matches("api/v1/images/backdrops/");

        let cleaned = Path::new(stripped)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(stripped)
            .trim();

        if cleaned.is_empty() {
            "unnamed.jpg".to_string()
        } else if !cleaned.contains('.') {
            format!("{cleaned}.jpg")
        } else {
            cleaned.to_string()
        }
    }

    /// Resolves the full filesystem path for the given backdrop filename.
    pub fn backdrop_path(&self, filename: &str) -> PathBuf {
        let clean_name = Self::sanitize_backdrop_filename(filename);
        self.backdrop_dir().join(clean_name)
    }

    /// Resolves the base directory for cached episode stills.
    pub fn still_dir(&self) -> PathBuf {
        if self.base_dir.ends_with("posters") {
            self.base_dir
                .parent()
                .unwrap_or(&self.base_dir)
                .join("stills")
        } else {
            self.base_dir.join("stills")
        }
    }

    /// Sanitizes an input still filename or URL path.
    pub fn sanitize_still_filename(filename: &str) -> String {
        let stripped = filename
            .trim()
            .trim_start_matches("/api/v1/images/stills/")
            .trim_start_matches("api/v1/images/stills/");

        let cleaned = Path::new(stripped)
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(stripped)
            .trim();

        if cleaned.is_empty() {
            "unnamed.jpg".to_string()
        } else if !cleaned.contains('.') {
            format!("{cleaned}.jpg")
        } else {
            cleaned.to_string()
        }
    }

    /// Resolves the full filesystem path for the given still filename.
    pub fn still_path(&self, filename: &str) -> PathBuf {
        let clean_name = Self::sanitize_still_filename(filename);
        self.still_dir().join(clean_name)
    }
}

#[async_trait]
impl ImageCacheStore for LocalImageStore {
    async fn get_poster_bytes(&self, filename: &str) -> Result<Option<Vec<u8>>, EngineError> {
        let file_path = self.poster_path(filename);
        if !file_path.exists() {
            return Ok(None);
        }

        let bytes = tokio::fs::read(&file_path).await.map_err(|error| {
            EngineError::DatabaseError(format!("Failed to read poster image: {error}"))
        })?;

        Ok(Some(bytes))
    }

    async fn save_poster_bytes(&self, filename: &str, data: &[u8]) -> Result<String, EngineError> {
        tokio::fs::create_dir_all(&self.base_dir)
            .await
            .map_err(|error| {
                EngineError::DatabaseError(format!("Failed to create cache directory: {error}"))
            })?;

        let clean_name = Self::sanitize_filename(filename);
        let file_path = self.base_dir.join(&clean_name);

        tokio::fs::write(&file_path, data).await.map_err(|error| {
            EngineError::DatabaseError(format!("Failed to write poster image: {error}"))
        })?;

        Ok(format!("/api/v1/images/posters/{clean_name}"))
    }

    async fn has_poster(&self, filename: &str) -> Result<bool, EngineError> {
        let file_path = self.poster_path(filename);
        Ok(file_path.exists())
    }

    async fn get_backdrop_bytes(&self, filename: &str) -> Result<Option<Vec<u8>>, EngineError> {
        let file_path = self.backdrop_path(filename);
        if !file_path.exists() {
            return Ok(None);
        }

        let bytes = tokio::fs::read(&file_path).await.map_err(|error| {
            EngineError::DatabaseError(format!("Failed to read backdrop image: {error}"))
        })?;

        Ok(Some(bytes))
    }

    async fn save_backdrop_bytes(
        &self,
        filename: &str,
        data: &[u8],
    ) -> Result<String, EngineError> {
        let dir = self.backdrop_dir();
        tokio::fs::create_dir_all(&dir).await.map_err(|error| {
            EngineError::DatabaseError(format!(
                "Failed to create backdrop cache directory: {error}"
            ))
        })?;

        let clean_name = Self::sanitize_backdrop_filename(filename);
        let file_path = dir.join(&clean_name);

        tokio::fs::write(&file_path, data).await.map_err(|error| {
            EngineError::DatabaseError(format!("Failed to write backdrop image: {error}"))
        })?;

        Ok(format!("/api/v1/images/backdrops/{clean_name}"))
    }

    async fn has_backdrop(&self, filename: &str) -> Result<bool, EngineError> {
        let file_path = self.backdrop_path(filename);
        Ok(file_path.exists())
    }

    async fn get_still_bytes(&self, filename: &str) -> Result<Option<Vec<u8>>, EngineError> {
        let file_path = self.still_path(filename);
        if !file_path.exists() {
            return Ok(None);
        }

        let bytes = tokio::fs::read(&file_path).await.map_err(|error| {
            EngineError::DatabaseError(format!("Failed to read still image: {error}"))
        })?;

        Ok(Some(bytes))
    }

    async fn save_still_bytes(&self, filename: &str, data: &[u8]) -> Result<String, EngineError> {
        let dir = self.still_dir();
        tokio::fs::create_dir_all(&dir).await.map_err(|error| {
            EngineError::DatabaseError(format!("Failed to create still cache directory: {error}"))
        })?;

        let clean_name = Self::sanitize_still_filename(filename);
        let file_path = dir.join(&clean_name);

        tokio::fs::write(&file_path, data).await.map_err(|error| {
            EngineError::DatabaseError(format!("Failed to write still image: {error}"))
        })?;

        Ok(format!("/api/v1/images/stills/{clean_name}"))
    }

    async fn has_still(&self, filename: &str) -> Result<bool, EngineError> {
        let file_path = self.still_path(filename);
        Ok(file_path.exists())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_filename_variations() {
        assert_eq!(LocalImageStore::sanitize_filename(""), "unnamed.jpg");
        assert_eq!(LocalImageStore::sanitize_filename("   "), "unnamed.jpg");
        assert_eq!(LocalImageStore::sanitize_filename("1001"), "1001.jpg");
        assert_eq!(LocalImageStore::sanitize_filename("1001.jpg"), "1001.jpg");
        assert_eq!(LocalImageStore::sanitize_filename("1001.png"), "1001.png");
        assert_eq!(
            LocalImageStore::sanitize_filename("/api/v1/images/posters/1001.jpg"),
            "1001.jpg"
        );
        assert_eq!(
            LocalImageStore::sanitize_filename("api/v1/images/posters/1001.jpg"),
            "1001.jpg"
        );
        assert_eq!(
            LocalImageStore::sanitize_filename("../../../etc/passwd.jpg"),
            "passwd.jpg"
        );
    }

    #[test]
    fn test_default_path_and_constructor() {
        let path = LocalImageStore::default_path().unwrap();
        assert!(path.ends_with("cache/posters") || path.ends_with("cache\\posters"));

        let default_store = LocalImageStore::new_default().unwrap();
        assert_eq!(default_store.base_dir(), path.as_path());
    }

    #[tokio::test]
    async fn test_store_basic_operations() {
        let temp = tempfile::tempdir().unwrap();
        let store = LocalImageStore::new(temp.path().join("sub/posters"));

        assert_eq!(store.base_dir(), temp.path().join("sub/posters").as_path());
        assert!(!store.has_poster("test.jpg").await.unwrap());
        assert!(store.get_poster_bytes("test.jpg").await.unwrap().is_none());

        let url = store.save_poster_bytes("test", b"hello").await.unwrap();
        assert_eq!(url, "/api/v1/images/posters/test.jpg");
        assert!(store.has_poster("test.jpg").await.unwrap());

        let bytes = store.get_poster_bytes("test.jpg").await.unwrap().unwrap();
        assert_eq!(bytes, b"hello");
    }

    #[tokio::test]
    async fn test_store_error_conditions() {
        let temp = tempfile::tempdir().unwrap();
        let file_path = temp.path().join("blocking_file");
        std::fs::write(&file_path, b"not a dir").unwrap();

        // Trying to save where base_dir is a file will fail create_dir_all / write
        let store = LocalImageStore::new(file_path.join("invalid_sub"));
        let result = store.save_poster_bytes("test.jpg", b"data").await;
        assert!(result.is_err());

        // Test reading when target path is a directory instead of a file
        let dir_store = LocalImageStore::new(temp.path());
        std::fs::create_dir_all(temp.path().join("dir_as_file.jpg")).unwrap();
        let read_res = dir_store.get_poster_bytes("dir_as_file.jpg").await;
        assert!(read_res.is_err());
    }
}
