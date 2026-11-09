use async_trait::async_trait;
use shared::models::EngineError;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::cache::image_store::LocalImageStore;
use crate::traits::ImageCacheStore;

/// In-memory mock implementation of `ImageCacheStore` for testing.
#[derive(Debug, Clone, Default)]
pub struct MockImageStore {
    images: Arc<RwLock<HashMap<String, Vec<u8>>>>,
}

impl MockImageStore {
    /// Creates a new empty `MockImageStore`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Pre-seeds an image in the mock store.
    pub async fn seed_image(&self, filename: &str, data: Vec<u8>) {
        let clean = LocalImageStore::sanitize_filename(filename);
        let mut guard = self.images.write().await;
        guard.insert(clean, data);
    }
}

#[async_trait]
impl ImageCacheStore for MockImageStore {
    async fn get_poster_bytes(&self, filename: &str) -> Result<Option<Vec<u8>>, EngineError> {
        let clean = LocalImageStore::sanitize_filename(filename);
        let guard = self.images.read().await;
        Ok(guard.get(&clean).cloned())
    }

    async fn save_poster_bytes(&self, filename: &str, data: &[u8]) -> Result<String, EngineError> {
        let clean = LocalImageStore::sanitize_filename(filename);
        let mut guard = self.images.write().await;
        guard.insert(clean.clone(), data.to_vec());
        Ok(format!("/api/v1/images/posters/{clean}"))
    }

    async fn has_poster(&self, filename: &str) -> Result<bool, EngineError> {
        let clean = LocalImageStore::sanitize_filename(filename);
        let guard = self.images.read().await;
        Ok(guard.contains_key(&clean))
    }

    async fn get_backdrop_bytes(&self, filename: &str) -> Result<Option<Vec<u8>>, EngineError> {
        let clean = format!(
            "backdrop:{}",
            LocalImageStore::sanitize_backdrop_filename(filename)
        );
        let guard = self.images.read().await;
        Ok(guard.get(&clean).cloned())
    }

    async fn save_backdrop_bytes(
        &self,
        filename: &str,
        data: &[u8],
    ) -> Result<String, EngineError> {
        let clean_name = LocalImageStore::sanitize_backdrop_filename(filename);
        let clean = format!("backdrop:{clean_name}");
        let mut guard = self.images.write().await;
        guard.insert(clean, data.to_vec());
        Ok(format!("/api/v1/images/backdrops/{clean_name}"))
    }

    async fn has_backdrop(&self, filename: &str) -> Result<bool, EngineError> {
        let clean = format!(
            "backdrop:{}",
            LocalImageStore::sanitize_backdrop_filename(filename)
        );
        let guard = self.images.read().await;
        Ok(guard.contains_key(&clean))
    }

    async fn get_still_bytes(&self, filename: &str) -> Result<Option<Vec<u8>>, EngineError> {
        let clean = format!(
            "still:{}",
            LocalImageStore::sanitize_still_filename(filename)
        );
        let guard = self.images.read().await;
        Ok(guard.get(&clean).cloned())
    }

    async fn save_still_bytes(&self, filename: &str, data: &[u8]) -> Result<String, EngineError> {
        let clean_name = LocalImageStore::sanitize_still_filename(filename);
        let clean = format!("still:{clean_name}");
        let mut guard = self.images.write().await;
        guard.insert(clean, data.to_vec());
        Ok(format!("/api/v1/images/stills/{clean_name}"))
    }

    async fn has_still(&self, filename: &str) -> Result<bool, EngineError> {
        let clean = format!(
            "still:{}",
            LocalImageStore::sanitize_still_filename(filename)
        );
        let guard = self.images.read().await;
        Ok(guard.contains_key(&clean))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_mock_image_store_operations() {
        let store = MockImageStore::new();
        assert!(!store.has_poster("pic.jpg").await.unwrap());
        assert!(store.get_poster_bytes("pic.jpg").await.unwrap().is_none());

        store.seed_image("pic.jpg", vec![1, 2, 3]).await;
        assert!(store.has_poster("pic.jpg").await.unwrap());
        assert_eq!(
            store.get_poster_bytes("pic.jpg").await.unwrap(),
            Some(vec![1, 2, 3])
        );

        let url = store.save_poster_bytes("saved", &[4, 5, 6]).await.unwrap();
        assert_eq!(url, "/api/v1/images/posters/saved.jpg");
        assert!(store.has_poster("saved.jpg").await.unwrap());
        assert_eq!(
            store.get_poster_bytes("saved.jpg").await.unwrap(),
            Some(vec![4, 5, 6])
        );
    }
}
