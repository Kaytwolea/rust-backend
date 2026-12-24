use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use async_trait::async_trait;

use redis::{aio::ConnectionManager, AsyncCommands};

use crate::{
    error::{AppError, AppResult},
    providers::traits::CacheProvider,
};

struct CacheEntry {
    value: Vec<u8>,
    expires_at: Instant,
}

/// In-process TTL cache. Expired entries are dropped on read, write, and delete.
#[derive(Default)]
pub struct InMemoryCacheProvider {
    store: Mutex<HashMap<String, CacheEntry>>,
}

impl InMemoryCacheProvider {
    pub fn new() -> Self {
        Self::default()
    }

    fn purge_expired(store: &mut HashMap<String, CacheEntry>) {
        let now = Instant::now();
        store.retain(|_, entry| entry.expires_at > now);
    }
}

#[async_trait]
impl CacheProvider for InMemoryCacheProvider {
    fn driver_name(&self) -> &'static str {
        "memory"
    }

    async fn get(&self, key: &str) -> AppResult<Option<Vec<u8>>> {
        let mut store = self.store.lock().expect("in-memory cache lock poisoned");
        Self::purge_expired(&mut store);
        Ok(store.get(key).map(|entry| entry.value.clone()))
    }

    async fn set_with_ttl(&self, key: &str, value: Vec<u8>, ttl: Duration) -> AppResult<()> {
        let mut store = self.store.lock().expect("in-memory cache lock poisoned");
        Self::purge_expired(&mut store);
        store.insert(
            key.to_string(),
            CacheEntry {
                value,
                expires_at: Instant::now() + ttl,
            },
        );
        Ok(())
    }

    async fn delete(&self, key: &str) -> AppResult<()> {
        let mut store = self.store.lock().expect("in-memory cache lock poisoned");
        Self::purge_expired(&mut store);
        store.remove(key);
        Ok(())
    }
}

/// Redis-backed TTL cache using `SET EX` / `GET` / `DEL`.
#[derive(Clone)]
pub struct RedisCacheProvider {
    manager: ConnectionManager,
}

impl RedisCacheProvider {
    pub async fn connect(redis_url: &str) -> AppResult<Self> {
        let client = redis::Client::open(redis_url)
            .map_err(|e| AppError::Internal(format!("invalid REDIS_URL: {e}")))?;
        let manager = ConnectionManager::new(client)
            .await
            .map_err(|e| AppError::Provider(format!("failed to connect to Redis: {e}")))?;
        Ok(Self { manager })
    }
}

#[async_trait]
impl CacheProvider for RedisCacheProvider {
    fn driver_name(&self) -> &'static str {
        "redis"
    }

    async fn get(&self, key: &str) -> AppResult<Option<Vec<u8>>> {
        let mut conn = self.manager.clone();
        conn.get(key)
            .await
            .map_err(|e| AppError::Provider(format!("redis GET failed: {e}")))
    }

    async fn set_with_ttl(&self, key: &str, value: Vec<u8>, ttl: Duration) -> AppResult<()> {
        let mut conn = self.manager.clone();
        let ttl_secs = ttl.as_secs().max(1);
        redis::cmd("SET")
            .arg(key)
            .arg(value)
            .arg("EX")
            .arg(ttl_secs)
            .query_async::<()>(&mut conn)
            .await
            .map_err(|e| AppError::Provider(format!("redis SET EX failed: {e}")))?;
        Ok(())
    }

    async fn delete(&self, key: &str) -> AppResult<()> {
        let mut conn = self.manager.clone();
        conn.del::<_, ()>(key)
            .await
            .map_err(|e| AppError::Provider(format!("redis DEL failed: {e}")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn memory_cache_expires_entries_after_ttl() {
        let cache = InMemoryCacheProvider::new();
        cache
            .set_with_ttl("otp:demo", b"secret".to_vec(), Duration::from_millis(40))
            .await
            .unwrap();

        assert_eq!(
            cache.get("otp:demo").await.unwrap(),
            Some(b"secret".to_vec())
        );
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(cache.get("otp:demo").await.unwrap(), None);
    }
}
